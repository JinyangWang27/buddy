//! Short runs of this binary that hooks and views start and do not wait for.

use std::env;
use std::io;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;

use signal_hook::consts::{SIGINT, SIGTERM};
use signal_hook::flag;

use crate::store::Store;

/// Runs a hidden command in a process of its own that holds none of this one's pipes. Never waits and
/// never fails. The command has to call `leave_terminal` first. It inherits the environment, in which
/// each of `variables` is set or, without a value, removed.
pub fn start(store: &Store, args: &[&str], variables: &[(&str, Option<&str>)]) {
    let spawn = || -> io::Result<Child> {
        let home = store.absolute_home()?;
        let mut command = Command::new(env::current_exe()?);
        for (name, value) in variables {
            match value {
                Some(value) => command.env(name, value),
                None => command.env_remove(name),
            };
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            // It gets a console of its own that nobody sees, or closing the terminal would end it. Without
            // the last call it would hold the pipes of this process, although its own lead nowhere, and an
            // agent would wait for the hook until the sync is over.
            #[allow(
                clippy::incompatible_msrv,
                reason = "the package names the version for Unix"
            )]
            command
                .creation_flags(CREATE_NO_WINDOW)
                .inherit_handles(false);
        }
        command
            .args(args)
            // It may outlive the directory this process was started in.
            .current_dir(&home)
            .env("BUDDY_HOME", home)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    };
    if let Ok(mut child) = spawn() {
        // A view runs for days and must not collect dead processes. A hook just ends before this.
        let _ = thread::Builder::new().spawn(move || child.wait());
    }
}

/// Moves this process to a session without a terminal, so that nothing it runs can ask anything in the
/// middle of the user's work, and closing the pane does not end it. Fails in a process that leads its
/// group, which `start` never makes.
#[cfg(unix)]
pub fn leave_terminal() -> bool {
    rustix::process::setsid().is_ok()
}

/// On Windows, `start` has done this already.
#[cfg(not(unix))]
pub fn leave_terminal() -> bool {
    true
}

/// The signals that ask a process to end.
pub const STOPPING: &[i32] = &[
    SIGINT,
    SIGTERM,
    #[cfg(unix)]
    signal_hook::consts::SIGHUP,
];

/// While `is_so`, a signal ends this process at once, as if nothing were registered for it.
pub fn end_by_signals_while(is_so: &Arc<AtomicBool>) -> io::Result<()> {
    for &signal in STOPPING {
        flag::register_conditional_default(signal, Arc::clone(is_so))?;
    }
    Ok(())
}

/// A signal ends the command this process runs first, so that it never outlives this one.
pub fn cancelled_by_signals() -> io::Result<Arc<AtomicBool>> {
    let cancelled = Arc::new(AtomicBool::new(false));
    for &signal in STOPPING {
        flag::register(signal, Arc::clone(&cancelled))?;
    }
    Ok(cancelled)
}

/// Changes when the parent is gone. Its end of stdout may live on in another process.
#[cfg(unix)]
pub fn parent() -> Option<rustix::process::Pid> {
    rustix::process::getppid()
}

/// Elsewhere only a closed stdout tells.
#[cfg(not(unix))]
pub fn parent() -> Option<u32> {
    None
}
