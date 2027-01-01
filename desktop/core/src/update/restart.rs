//! The last part of an update: once the app has ended, the new one starts, and the old one comes back if that does not run.
//!
//! This is done by the program of the old app, from the folder that it was moved to. A script would do as well, but since
//! macOS 13, only a program of the same team may change a notarized app.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self as system, Command, Stdio};
use std::thread;
use std::time::Duration;

use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::process::{Pid, test_kill_process};

use crate::process;
use crate::start::{NOT_UPDATED, UPDATED};

/// The first argument of the program that does this. The rest is what `Restart` holds.
const FINISH: &str = "--finish-update";
/// How often an app is opened until it runs, and how often it is looked for in between. The first start of a new app can
/// take long, because macOS looks at it.
const TRIES: (u32, u32) = (6, 10);
const PAUSE: Duration = Duration::from_millis(500);
/// How long it has to run to count. Whoever quits it sooner gets the old one back.
const PROOF: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, PartialEq)]
pub struct Restart {
    /// The process that has to end first.
    pub process: u32,
    /// The place of the app, with the new one.
    pub app: PathBuf,
    /// Where the old one is now.
    pub old: PathBuf,
    /// The folder that goes in the end, with what is left in it.
    pub work: PathBuf,
}

/// Two files or folders change places in one step.
pub fn swap(one: &Path, other: &Path) -> io::Result<()> {
    Ok(renameat_with(CWD, one, CWD, other, RenameFlags::EXCHANGE)?)
}

impl Restart {
    /// Starts the program of the old app for it, which outlives this one.
    pub fn spawn(&self, program: &Path) -> io::Result<()> {
        let mut command = Command::new(program);
        command.arg(FINISH).arg(self.process.to_string());
        command.args([&self.app, &self.old, &self.work]);
        command.stdin(Stdio::null()).stdout(Stdio::null());
        // launchd ends the group of an app that it started at login.
        command.stderr(Stdio::null()).process_group(0);
        process::start(&mut command).map(drop)
    }

    /// Reads the arguments of a program that was started for this. `None` for any other start.
    pub fn of(mut args: impl Iterator<Item = OsString>) -> Option<Self> {
        if args.next()? != FINISH {
            return None;
        }
        Some(Self {
            process: args.next()?.to_str()?.parse().ok()?,
            app: args.next()?.into(),
            old: args.next()?.into(),
            work: args.next()?.into(),
        })
    }

    pub fn finish(&self) {
        while is_there(self.process) {
            thread::sleep(PAUSE);
        }
        self.start(&mut Mac);
    }

    fn start(&self, apps: &mut impl Apps) {
        if !apps.start(&self.app, UPDATED) {
            // The new one may be gone by now, such as into the Trash.
            let is_back =
                swap(&self.old, &self.app).is_ok() || fs::rename(&self.old, &self.app).is_ok();
            if !is_back {
                // It cannot come back to its place, but it can run from where it is.
                apps.start(&self.old, NOT_UPDATED);
                return;
            }
            apps.start(&self.app, NOT_UPDATED);
        }
        let _ = fs::remove_dir_all(&self.work);
    }
}

fn is_there(process: u32) -> bool {
    let id = i32::try_from(process).ok().and_then(Pid::from_raw);
    id.is_some_and(|id| test_kill_process(id).is_ok())
}

/// What a test has a stand-in for.
trait Apps {
    /// Opens an app with this argument. Whether it runs, and still does after a while.
    fn start(&mut self, app: &Path, arg: &str) -> bool;
}

struct Mac;

impl Apps for Mac {
    fn start(&mut self, app: &Path, arg: &str) -> bool {
        let (opens, looks) = TRIES;
        // Right after an app has ended, macOS may still take it for running, and then opens nothing.
        for _ in 0..opens {
            let mut open = Command::new("/usr/bin/open");
            open.arg(app).args(["--args", arg]);
            let _ = process::run(open, Duration::from_secs(30));
            for _ in 0..looks {
                thread::sleep(PAUSE);
                if runs(app) == Some(true) {
                    thread::sleep(PROOF);
                    // If nothing tells, it stays: taking away an app that runs would be worse.
                    return runs(app) != Some(false);
                }
            }
        }
        false
    }
}

/// Whether a program of this app runs for this user. It is known by its folder itself, because the same path can be
/// written in several ways. `None` if nothing tells.
fn runs(app: &Path) -> Option<bool> {
    let identity = |path: &Path| path.metadata().ok().map(|meta| (meta.dev(), meta.ino()));
    let Some(folder) = identity(&app.join("Contents/MacOS")) else {
        return Some(false);
    };
    let mut list = Command::new("/bin/ps");
    list.env("LC_ALL", "en_US.UTF-8")
        .args(["-wwxo", "pid=,comm="]);
    let listed = process::run(list, Duration::from_secs(10)).ok()?;
    let listed = String::from_utf8_lossy(&listed.stdout);
    if listed.is_empty() {
        return None;
    }
    let own = system::id().to_string();
    Some(listed.lines().any(|line| {
        let (id, program) = line.trim_start().split_once(' ').unwrap_or_default();
        let parent = Path::new(program.trim_start()).parent();
        // Looks at no other folder, because one on a drive that is gone may never answer.
        let parent = parent.filter(|parent| parent.ends_with("Contents/MacOS"));
        id != own && parent.and_then(identity) == Some(folder)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Notes what is opened. An app runs if its file says so.
    #[derive(Default)]
    struct Noted(Vec<(PathBuf, String)>);

    impl Apps for Noted {
        fn start(&mut self, app: &Path, arg: &str) -> bool {
            self.0.push((app.into(), arg.into()));
            fs::read_to_string(app.join("state")).is_ok_and(|state| state != "broken")
        }
    }

    fn after_an_update(new: &str) -> (tempfile::TempDir, Restart) {
        let dir = tempfile::tempdir().unwrap();
        let work = dir.path().join("work");
        let restart = Restart {
            process: 1,
            app: dir.path().join("Buddy.app"),
            old: work.join("Buddy.app"),
            work,
        };
        for (app, state) in [(&restart.app, new), (&restart.old, "old")] {
            fs::create_dir_all(app).unwrap();
            fs::write(app.join("state"), state).unwrap();
        }
        (dir, restart)
    }

    fn state(app: &Path) -> String {
        fs::read_to_string(app.join("state")).unwrap()
    }

    #[test]
    fn a_new_app_that_runs_stays_and_the_old_one_goes() {
        let (_dir, restart) = after_an_update("new");
        let mut apps = Noted::default();
        restart.start(&mut apps);
        assert_eq!(apps.0, [(restart.app.clone(), UPDATED.into())]);
        assert_eq!(state(&restart.app), "new");
        assert!(!restart.work.exists());
    }

    #[test]
    fn the_old_app_comes_back_if_the_new_one_does_not_run() {
        let (_dir, restart) = after_an_update("broken");
        let mut apps = Noted::default();
        restart.start(&mut apps);
        assert_eq!(apps.0[1..], [(restart.app.clone(), NOT_UPDATED.into())]);
        assert_eq!(state(&restart.app), "old");
        assert!(!restart.work.exists());
    }

    #[test]
    fn the_old_app_comes_back_also_if_the_new_one_is_gone() {
        let (_dir, restart) = after_an_update("broken");
        fs::remove_dir_all(&restart.app).unwrap();
        restart.start(&mut Noted::default());
        assert_eq!(state(&restart.app), "old");
        assert!(!restart.work.exists());
    }

    #[test]
    fn an_old_app_that_cannot_come_back_runs_where_it_is_and_is_kept() {
        let (_dir, mut restart) = after_an_update("broken");
        restart.app = restart.app.with_file_name("gone/Buddy.app");
        let mut apps = Noted::default();
        restart.start(&mut apps);
        assert_eq!(apps.0[1..], [(restart.old.clone(), NOT_UPDATED.into())]);
        assert_eq!(state(&restart.old), "old");
    }

    #[test]
    fn its_arguments_say_what_to_do_and_other_starts_have_none() {
        let args = [
            "--finish-update",
            "7",
            "/a/Buddy.app",
            "/a/w/Buddy.app",
            "/a/w",
        ];
        let of = |args: &[&str]| Restart::of(args.iter().map(OsString::from));
        let restart = of(&args).unwrap();
        assert_eq!((restart.process, restart.work), (7, "/a/w".into()));
        for other in [&args[..4], &["--at-login"], &[]] {
            assert_eq!(of(other), None);
        }
    }

    #[test]
    fn a_process_is_there_until_it_has_ended() {
        assert!(is_there(system::id()));
        let mut child = Command::new("/bin/sh");
        let mut child = process::start(child.args(["-c", "exit"])).unwrap();
        let id = child.id();
        child.wait().unwrap();
        assert!(!is_there(id) && !is_there(0));
    }
}
