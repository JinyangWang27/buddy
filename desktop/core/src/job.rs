//! A job object of Windows that ends `buddy frames` with the app, also if the app crashes or is killed.

use std::mem;
use std::os::windows::io::AsRawHandle;
use std::process::Child;
use std::ptr;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};

/// The handle of the job. Nobody closes it, so the system does when the app ends, and that ends what is in the job.
struct Job(HANDLE);

// SAFETY: a handle belongs to the process and may be used on any of its threads.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

static JOB: OnceLock<Option<Job>> = OnceLock::new();

/// Puts a child into the job. If that fails, or the app is killed right before it, the child only ends later.
pub fn add(child: &Child) {
    if let Some(job) = JOB.get_or_init(create) {
        // SAFETY: both handles are open, the one of the child for as long as `child` lives.
        unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) };
    }
}

fn create() -> Option<Job> {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // What `buddy` starts itself, such as a sync that may outlive the view, stays out of the job.
    limits.BasicLimitInformation.LimitFlags =
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
    // SAFETY: the pointers are null, which stands for the defaults, or lead to `limits`, whose size is given.
    unsafe {
        let job = CreateJobObjectW(ptr::null(), ptr::null());
        if job.is_null() {
            return None;
        }
        let is_set = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            ptr::from_ref(&limits).cast(),
            mem::size_of_val(&limits) as u32,
        );
        if is_set == 0 {
            CloseHandle(job);
            return None;
        }
        Some(Job(job))
    }
}
