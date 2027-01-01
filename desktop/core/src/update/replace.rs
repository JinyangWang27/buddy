//! Puts a new `Buddy.app` into the place of the one that runs, and a new `buddy` into that of the download beside it.
//!
//! Everything is fetched and checked first, in a hidden folder beside the app. Until then, nothing else on the device has
//! changed. The app then changes places with the new one in one step of the system, so there is one at any moment. The
//! old one stays in that folder until the new one runs. If it does not, `restart` brings the old one back.
//!
//! The app is signed, and `buddy` is not. So the app says which `buddy` belongs to it: it holds the sums of the archives
//! of its release, and is trusted only after its own check.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self as system, Command};
use std::time::Duration;

use super::release::Releases;
use super::restart::{Restart, swap};
use super::{Failure, Version};
use crate::process;

/// The sums of the archives of `buddy`, in the format of `shasum`. `packaging/macos/sign.sh` writes them.
const SUMS: &str = "Contents/Resources/buddy.sha256";
/// How long it may take to unpack an archive, or to work out its sum.
const PATIENCE: Duration = Duration::from_secs(120);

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

/// Fetches and checks everything. `check` says why a new app may not take the place of this one.
pub fn prepare(
    releases: &Releases,
    wanted: &Wanted,
    check: impl Fn(&Path, Version) -> Result<(), Failure>,
) -> Result<Ready, Failure> {
    let version = wanted.version;
    let work = work_beside(wanted.app)?;
    let name = format!("buddy-desktop-{version}-universal-apple-darwin");
    let app = unpacked(releases, version, &name, &work.0)?.join("Buddy.app");
    if !is_plain(&app, true) {
        return Err(Failure::Broken(format!("{name} holds no Buddy.app")));
    }
    check(&app, version)?;

    let name = format!("buddy-{version}-{}", wanted.target);
    // A later release may leave this to others. Then the pet says afterwards that `buddy` is older.
    let sum = fs::read_to_string(app.join(SUMS)).ok();
    let sum = sum.and_then(|sums| sum_of(&sums, &format!("{name}.tar.gz")));
    let mut program = None;
    if let (Some(place), Some(sum)) = (wanted.program, sum) {
        let archive = releases.fetch(version, &format!("{name}.tar.gz"), &work.0)?;
        // Without the tool for the sums, which a later macOS may not have, `buddy` stays as it is too.
        if let Some(real) = sha256(&archive) {
            if real != sum {
                let why = format!("{name} is not the file that was released");
                return Err(Failure::Refused(why));
            }
            unpack(&archive, &work.0)?;
            let new = work.0.join(&name).join("buddy");
            if !is_plain(&new, false) || Version::of_program(&new, &[]) != Some(version) {
                let why = "The new buddy does not run on this device".to_string();
                return Err(Failure::Broken(why));
            }
            program = Some((place.to_path_buf(), new));
        }
    }
    Ok(Ready {
        work,
        app: (wanted.app.to_path_buf(), app),
        program,
    })
}

impl Ready {
    /// Changes the device. If any of it fails, everything is as before.
    pub fn put(self) -> Result<Replaced, Failure> {
        self.swap_app()?;
        if let Some((place, new)) = &self.program
            && let Err(e) = put_file(new, place)
        {
            let why = format!("{} cannot be replaced: {e}", place.display());
            return Err(self.back(why));
        }
        Ok(Replaced(self))
    }

    /// Puts the old app back, because something has failed after the exchange.
    fn back(self, why: String) -> Failure {
        if let Err(e) = self.swap_app() {
            // The old app is in that folder now, so it stays.
            std::mem::forget(self.work);
            return Failure::Broken(format!("{why}. {e}"));
        }
        Failure::Broken(why)
    }

    /// The two change places.
    fn swap_app(&self) -> Result<(), String> {
        let (place, other) = &self.app;
        swap(other, place).map_err(|e| format!("{} cannot be replaced: {e}", place.display()))
    }
}

/// The new files are in their places.
pub struct Replaced(Ready);

impl Replaced {
    /// Has the new app start as soon as this one ends, which it has to do next. `program` is the way to the program that
    /// runs, from its app on.
    pub fn restart(self, program: &Path) -> Result<(), Failure> {
        let Self(ready) = self;
        let (app, old) = ready.app.clone();
        let restart = Restart {
            process: system::id(),
            app,
            old: old.clone(),
            work: ready.work.0.clone(),
        };
        if let Err(e) = restart.spawn(&old.join(program)) {
            return Err(ready.back(format!("The new app cannot be started: {e}")));
        }
        // It takes the folder away in the end.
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
pub const WORK: &str = ".Buddy.app.update-";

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

fn sha256(file: &Path) -> Option<String> {
    let mut command = Command::new("/usr/bin/shasum");
    command.args(["-a", "256"]).arg(file);
    let finished = process::run(command, PATIENCE).ok()?;
    let said = String::from_utf8_lossy(&finished.stdout);
    let sum = said.split_whitespace().next()?;
    (finished.code == Some(0)).then(|| sum.to_string())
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
    let fresh = place.with_file_name(".buddy.new");
    // The program is run right after.
    let copied = process::while_nothing_starts(|| fs::copy(from, &fresh));
    let put = copied.and_then(|_| fs::rename(&fresh, place));
    if put.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    put
}

#[cfg(test)]
mod tests {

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
        process::write_script(file, content);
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
            tar.arg(name);
            let packed = process::run(tar, PATIENCE).unwrap();
            assert_eq!(packed.code, Some(0));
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

        fn prepare(&self, check: Result<(), Failure>) -> Result<Ready, Failure> {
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
        fn refuses(&self, check: Result<(), Failure>, why: &str) {
            let (Failure::Refused(said) | Failure::Unfit(said) | Failure::Broken(said)) =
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
        let other = || Err(Failure::Refused("it is another version".into()));
        device.refuses(other(), "it is another version");
        let is_refused = |check| matches!(device.prepare(check), Err(Failure::Refused(_)));
        assert!(is_refused(other()));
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
        assert!(matches!(ready.put(), Err(Failure::Broken(_))));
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
