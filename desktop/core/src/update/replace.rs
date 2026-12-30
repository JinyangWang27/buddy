//! Puts a new `Buddy.app` into the place of the one that runs, and a new `buddy` into that of the download beside it.
//!
//! Everything is fetched and checked first, in a hidden folder beside the app. Until then, nothing else on the device has
//! changed. The app then changes places with the new one in one step of the system, so there is one at any moment. The
//! old one stays in that folder until the new one runs. If it does not, the old one comes back.
//!
//! The app is signed, and `buddy` is not. So the app says which `buddy` belongs to it: it holds the sums of the archives
//! of its release, and is trusted only after its own check.

use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self as system, Command, Stdio};
use std::time::Duration;

use rustix::fs::{CWD, RenameFlags, renameat_with};

use super::release::Releases;
use super::{Failure, NOT_UPDATED, UPDATED, Version};
use crate::process;

/// The sums of the archives of `buddy`, in the format of `shasum`. `packaging/macos/sign.sh` writes them.
const SUMS: &str = "Contents/Resources/buddy.sha256";
/// How long it may take to unpack an archive, or to work out its sum.
const PATIENCE: Duration = Duration::from_secs(120);

/// Waits until the old app has ended, and starts the new one. It runs once it has been seen for some seconds. If it is
/// not, the old one takes its place again.
///
///   PID APP PROGRAM OLD WORK UPDATED NOT_UPDATED
const RESTART: &str = r#"
export LC_ALL=en_US.UTF-8
runs() { /bin/ps -wwaxo comm= | /usr/bin/grep -Fxq -- "$1"; }
while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
/usr/bin/open "$2" --args "$6"
tries=0
until runs "$3" || [ "$tries" = 60 ]; do sleep 0.5; tries=$((tries + 1)); done
sleep 5
if ! runs "$3"; then
    mv "$2" "$5/failed" && mv "$4" "$2"
    /usr/bin/open "$2" --args "$7"
fi
[ -d "$2" ] && rm -rf "$5"
"#;

/// What is to be replaced.
pub struct Wanted<'a> {
    pub version: Version,
    /// The app that runs. Its folder has no links in it.
    pub app: &'a Path,
    /// The `buddy` to replace, if the pet may.
    pub program: Option<&'a Path>,
    /// The part of the names of its archives, such as `aarch64-apple-darwin`.
    pub target: &'a str,
}

/// The new files, fetched and checked.
pub struct Ready {
    work: Work,
    /// The place of the app, and the new one. After `put`, the old one.
    app: (PathBuf, PathBuf),
    /// The same for `buddy`.
    program: Option<(PathBuf, PathBuf)>,
}

/// A folder that goes with this, whatever has failed.
struct Work(PathBuf);

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Fetches and checks everything. `check` says whether a new app may take the place of this one, or why not.
pub fn prepare(
    releases: &Releases,
    wanted: &Wanted,
    check: impl Fn(&Path, Version) -> Result<(), String>,
) -> Result<Ready, Failure> {
    let version = wanted.version;
    let work = work_beside(wanted.app)?;
    let name = format!("buddy-desktop-{version}-universal-apple-darwin");
    let app = unpacked(releases, version, &name, &work.0)?.join("Buddy.app");
    if !is_plain(&app, true) {
        return Err(Failure::Broken(format!("{name} holds no Buddy.app")));
    }
    check(&app, version)
        .map_err(|why| Failure::Refused(format!("The new app was refused, because {why}")))?;

    let name = format!("buddy-{version}-{}", wanted.target);
    // A later release may leave this to others. Then the pet says afterwards that `buddy` is older.
    let sum = fs::read_to_string(app.join(SUMS)).ok();
    let sum = sum.and_then(|sums| sum_of(&sums, &format!("{name}.tar.gz")));
    let program = match (wanted.program, sum) {
        (Some(place), Some(sum)) => {
            let archive = releases.fetch(version, &format!("{name}.tar.gz"), &work.0)?;
            if sha256(&archive)? != sum {
                return Err(Failure::Refused(format!(
                    "{name} is not the file that was released"
                )));
            }
            unpack(&archive, &work.0)?;
            let new = work.0.join(&name).join("buddy");
            if !is_plain(&new, false) || Version::of_program(&new, &[]) != Some(version) {
                return Err(Failure::Broken(
                    "The new buddy does not run on this device".into(),
                ));
            }
            Some((place.to_path_buf(), new))
        }
        _ => None,
    };
    Ok(Ready {
        work,
        app: (wanted.app.to_path_buf(), app),
        program,
    })
}

impl Ready {
    /// Changes the device. If any of it fails, everything is as before.
    pub fn put(self) -> Result<Replaced, String> {
        self.swap_app()?;
        if let Some((place, new)) = &self.program
            && let Err(e) = put_file(new, place)
        {
            self.swap_app()?;
            return Err(format!("{} cannot be replaced: {e}", place.display()));
        }
        Ok(Replaced(self))
    }

    /// The two change places.
    fn swap_app(&self) -> Result<(), String> {
        let (place, other) = &self.app;
        renameat_with(CWD, other, CWD, place, RenameFlags::EXCHANGE)
            .map_err(|e| format!("{} cannot be replaced: {e}", place.display()))
    }
}

/// The new files are in their places.
pub struct Replaced(Ready);

impl Replaced {
    /// Has the new app start as soon as this one ends, which it has to do next.
    pub fn restart(self) -> Result<(), String> {
        let Self(ready) = self;
        let (place, old) = &ready.app;
        let started = Command::new("/bin/sh")
            .args(["-c", RESTART, "sh"])
            .arg(system::id().to_string())
            .args([
                place,
                &place.join("Contents/MacOS/buddy-desktop"),
                old,
                &ready.work.0,
            ])
            .args([UPDATED, NOT_UPDATED])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            // launchd ends the group of an app that it started at login.
            .process_group(0)
            .spawn();
        if let Err(e) = started {
            ready.swap_app()?;
            return Err(format!("The new app cannot be started: {e}"));
        }
        // The script takes the folder away.
        std::mem::forget(ready.work);
        Ok(())
    }
}

/// A hidden folder beside the app, so that both are on one disk. Also finds out whether the app may be replaced at all.
fn work_beside(app: &Path) -> Result<Work, String> {
    let folder = app.parent().ok_or("The app has no folder")?;
    // Of an app that was quit meanwhile.
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(WORK) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    let work = folder.join(format!("{WORK}{}", system::id()));
    match fs::create_dir(&work) {
        Ok(()) => Ok(Work(work)),
        Err(e) => Err(format!("{} cannot be changed: {e}", folder.display())),
    }
}

/// The beginning of its name.
const WORK: &str = ".Buddy.app.update-";

/// Whether it is there itself, and no link to elsewhere.
fn is_plain(path: &Path, is_folder: bool) -> bool {
    path.symlink_metadata().is_ok_and(|meta| {
        if is_folder {
            meta.is_dir()
        } else {
            meta.is_file()
        }
    })
}

/// Fetches an archive and unpacks it. Its one folder has the same name.
fn unpacked(
    releases: &Releases,
    version: Version,
    name: &str,
    work: &Path,
) -> Result<PathBuf, String> {
    let archive = releases.fetch(version, &format!("{name}.tar.gz"), work)?;
    unpack(&archive, work)?;
    Ok(work.join(name))
}

fn unpack(archive: &Path, work: &Path) -> Result<(), String> {
    let mut command = Command::new("/usr/bin/tar");
    command.arg("-xzf").arg(archive).arg("-C").arg(work);
    match process::run(command, PATIENCE) {
        Ok(finished) if finished.code == Some(0) => Ok(()),
        _ => Err("A file of the release could not be unpacked".into()),
    }
}

fn sha256(file: &Path) -> Result<String, String> {
    let mut command = Command::new("/usr/bin/shasum");
    command.args(["-a", "256"]).arg(file);
    let finished = process::run(command, PATIENCE).map_err(|e| format!("shasum failed: {e}"))?;
    let said = String::from_utf8_lossy(&finished.stdout);
    let sum = said.split_whitespace().next().unwrap_or_default();
    Ok(sum.to_string())
}

/// The sum of the file with this name, in lines as `shasum` writes them.
fn sum_of(sums: &str, name: &str) -> Option<String> {
    let mut lines = sums.lines().filter_map(|line| line.split_once("  "));
    lines
        .find(|(_, file)| *file == name)
        .map(|(sum, _)| sum.to_string())
}

/// Puts a file into the place of another in one step. It may come from another disk.
fn put_file(from: &Path, place: &Path) -> io::Result<()> {
    let fresh = place.with_file_name(format!(".buddy.new-{}", system::id()));
    let put = fs::copy(from, &fresh).and_then(|_| fs::rename(&fresh, place));
    if put.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    put
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::super::release::tests::serve;
    use super::*;

    const TARGET: &str = "aarch64-apple-darwin";

    /// A device with an app and a `buddy`, both 0.6.0, and a release 0.7.0 in a folder.
    struct Device {
        dir: tempfile::TempDir,
        app: PathBuf,
        buddy: PathBuf,
        releases: Releases,
    }

    fn write(file: &Path, content: &str) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn version() -> Version {
        "0.7.0".parse().unwrap()
    }

    impl Device {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let app = dir.path().join("Applications/Buddy.app");
            write(&app.join("Contents/MacOS/buddy-desktop"), "old");
            let buddy = dir.path().join("bin/buddy");
            write(&buddy, "old");
            let device = Self {
                app,
                buddy,
                releases: serve("/tag/v0.7.0", &dir.path().join("releases")),
                dir,
            };
            device.pack_buddy("buddy 0.7.0");
            let sum = sha256(&device.release(&format!("buddy-0.7.0-{TARGET}.tar.gz"))).unwrap();
            device.pack_app(&format!("{sum}  buddy-0.7.0-{TARGET}.tar.gz\n"));
            device
        }

        fn release(&self, name: &str) -> PathBuf {
            self.dir.path().join("releases/v0.7.0").join(name)
        }

        fn pack(&self, name: &str) {
            let archive = self.release(&format!("{name}.tar.gz"));
            fs::create_dir_all(archive.parent().unwrap()).unwrap();
            let mut tar = Command::new("/usr/bin/tar");
            tar.arg("-czf").arg(archive).arg("-C").arg(self.dir.path());
            assert!(tar.arg(name).status().unwrap().success());
        }

        fn pack_app(&self, sums: &str) {
            let name = "buddy-desktop-0.7.0-universal-apple-darwin";
            let app = self.dir.path().join(name).join("Buddy.app");
            write(&app.join("Contents/MacOS/buddy-desktop"), "new");
            write(&app.join(SUMS), sums);
            self.pack(name);
        }

        fn pack_buddy(&self, says: &str) {
            let name = format!("buddy-0.7.0-{TARGET}");
            let file = self.dir.path().join(&name).join("buddy");
            write(&file, &format!("#!/bin/sh\necho {says}\n"));
            self.pack(&name);
        }

        fn prepare(&self, check: Result<(), String>) -> Result<Ready, Failure> {
            let wanted = Wanted {
                version: version(),
                app: &self.app,
                program: Some(&self.buddy),
                target: TARGET,
            };
            prepare(&self.releases, &wanted, |_, _| check.clone())
        }

        /// What the app and `buddy` are now, and how many files lie beside the app.
        fn state(&self) -> (String, bool, usize) {
            let app = fs::read_to_string(self.app.join("Contents/MacOS/buddy-desktop")).unwrap();
            let is_new = fs::read_to_string(&self.buddy).unwrap() != "old";
            let folder = self.app.parent().unwrap();
            (app, is_new, fs::read_dir(folder).unwrap().count())
        }

        /// It fails, says this, and leaves the device as it was.
        fn refuses(&self, check: Result<(), String>, why: &str) {
            let (Failure::Refused(said) | Failure::Broken(said)) =
                self.prepare(check).err().unwrap();
            assert!(said.contains(why), "{said}");
            assert_eq!(self.state(), ("old".into(), false, 1));
        }
    }

    #[test]
    fn both_are_replaced_once_everything_is_checked() {
        let device = Device::new();
        let ready = device.prepare(Ok(())).ok().unwrap();
        assert_eq!(device.state(), ("old".into(), false, 2));
        let replaced = ready.put().unwrap();
        assert_eq!(device.state(), ("new".into(), true, 2));
        assert_eq!(Version::of_program(&device.buddy, &[]), Some(version()));
        // The old app is still there until the new one runs.
        let old = replaced.0.app.1.join("Contents/MacOS/buddy-desktop");
        assert_eq!(fs::read_to_string(old).unwrap(), "old");
        drop(replaced);
        assert_eq!(device.state().2, 1);
    }

    #[test]
    fn nothing_changes_if_anything_is_wrong() {
        let device = Device::new();
        device.refuses(
            Err("it is another version".into()),
            "because it is another version",
        );
        let is_refused = |check| matches!(device.prepare(check), Err(Failure::Refused(_)));
        assert!(is_refused(Err("it is another version".into())));
        // A `buddy` that is not the one of this release, though it says so.
        device.pack_buddy("buddy 0.7.0 # changed");
        device.refuses(Ok(()), "is not the file that was released");
        assert!(is_refused(Ok(())));
        fs::remove_file(device.release(&format!("buddy-0.7.0-{TARGET}.tar.gz"))).unwrap();
        device.refuses(Ok(()), "GitHub answered with 404");
        assert!(!is_refused(Ok(())));
        let app = device.release("buddy-desktop-0.7.0-universal-apple-darwin.tar.gz");
        fs::write(&app, "no archive").unwrap();
        device.refuses(Ok(()), "could not be unpacked");
    }

    #[test]
    fn a_buddy_that_does_not_run_here_changes_nothing() {
        let device = Device::new();
        device.pack_buddy("buddy 0.6.9");
        let sum = sha256(&device.release(&format!("buddy-0.7.0-{TARGET}.tar.gz"))).unwrap();
        device.pack_app(&format!("{sum}  buddy-0.7.0-{TARGET}.tar.gz\n"));
        device.refuses(Ok(()), "does not run on this device");
    }

    #[test]
    fn the_old_app_comes_back_if_buddy_cannot_be_replaced() {
        let device = Device::new();
        let ready = device.prepare(Ok(())).ok().unwrap();
        // Nothing can take the place of a folder with something in it.
        fs::remove_file(&device.buddy).unwrap();
        write(&device.buddy.join("file"), "");
        assert!(ready.put().err().unwrap().contains("cannot be replaced"));
        let app = fs::read_to_string(device.app.join("Contents/MacOS/buddy-desktop")).unwrap();
        assert_eq!(app, "old");
        let left = fs::read_dir(device.buddy.parent().unwrap())
            .unwrap()
            .count();
        assert_eq!(left, 1);
    }

    #[test]
    fn a_release_that_says_nothing_about_buddy_updates_the_app_alone() {
        let device = Device::new();
        device.pack_app("");
        let _replaced = device.prepare(Ok(())).ok().unwrap().put().unwrap();
        assert_eq!(device.state(), ("new".into(), false, 2));
    }

    #[test]
    fn what_an_update_left_behind_goes_with_the_next() {
        let device = Device::new();
        let left = device.app.with_file_name(format!("{WORK}1"));
        write(&left.join("file"), "");
        drop(device.prepare(Ok(())).ok().unwrap());
        assert_eq!(device.state(), ("old".into(), false, 1));
    }
}
