//! Finds the command of a terminal, which usually is on the `PATH` of its own panes only.

use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// What to start: the command on the `PATH`, else the one at the place its terminal is known to keep it.
/// Without either, the name alone, and starting it fails.
///
/// `known` must not come from a record, a log or another program, since it decides what runs.
pub fn find(name: &str, known: Option<PathBuf>) -> PathBuf {
    find_among(name, known)
}

/// The same with several known places, tried in their order. The first one that can be started counts.
pub fn find_among(name: &str, known: impl IntoIterator<Item = PathBuf>) -> PathBuf {
    find_on(env::var_os("PATH").as_deref(), name, known)
}

fn find_on(path: Option<&OsStr>, name: &str, known: impl IntoIterator<Item = PathBuf>) -> PathBuf {
    let is_there = path
        .is_some_and(|path| env::split_paths(path).any(|directory| can_run(&directory.join(name))));
    // Without the command on the `PATH`, no known place is even looked at.
    let known = (!is_there).then(|| known.into_iter().find(|known| can_run(known)));
    known.flatten().unwrap_or_else(|| name.into())
}

/// The endings of what can be started, the first one first. Windows needs one of them, and starts nothing else: beside
/// its `.cmd`, npm puts a script for a Unix shell whose name has none.
const ENDINGS: &[&str] = if cfg!(windows) {
    &[".exe", ".cmd", ".bat"]
} else {
    &[""]
};

/// The absolute path at which the command is on the `PATH` now. Folders that are not absolute do not count: what they
/// mean depends on where one stands.
pub fn on_path(name: &str) -> Option<PathBuf> {
    first_on(&env::var_os("PATH")?, name, ENDINGS)
}

/// The first folder that has the command counts, whichever ending it has there.
fn first_on(path: &OsStr, name: &str, endings: &[&str]) -> Option<PathBuf> {
    env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .flat_map(|folder| {
            endings
                .iter()
                .map(move |end| folder.join(format!("{name}{end}")))
        })
        .find(|file| can_run(file))
}

/// Whether the file is one that can be started. Another file of that name must not hide the known one.
pub fn can_run(file: &Path) -> bool {
    let Ok(meta) = file.metadata() else {
        return false;
    };
    // Asked for this user: a file that only others may start must not hide the known one either.
    #[cfg(unix)]
    let is_allowed = rustix::fs::access(file, rustix::fs::Access::EXEC_OK).is_ok();
    #[cfg(not(unix))]
    let is_allowed = true;
    meta.is_file() && is_allowed
}

#[cfg(test)]
mod endings {
    use std::fs;

    use super::*;

    #[test]
    fn only_absolute_folders_and_files_with_an_ending_that_can_be_started_count() {
        let dir = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|folder| dir.path().join(folder));
        let set = |folder: &Path, name: &str| {
            fs::create_dir_all(folder).unwrap();
            let file = folder.join(name);
            fs::write(&file, "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            }
            file
        };
        let path = env::join_paths([Path::new("."), Path::new(""), &first, &second]).unwrap();
        let windows = || first_on(&path, "tool", &[".exe", ".cmd"]);
        // What npm puts there for a Unix shell and for PowerShell.
        set(&first, "tool");
        set(&first, "tool.ps1");
        assert_eq!(windows(), None);
        let exe = set(&second, "tool.exe");
        assert_eq!(windows(), Some(exe));
        // The folder comes before the ending.
        let cmd = set(&first, "tool.cmd");
        assert_eq!(windows(), Some(cmd));

        // `Cargo.toml` is in the working directory of the tests.
        let here = |path: &str| first_on(path.as_ref(), "Cargo", &[".toml"]);
        assert!(Path::new("Cargo.toml").is_file());
        assert_eq!((here("."), here("")), (None, None));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn the_path_comes_before_the_known_place_and_only_what_can_run_counts() {
        let dir = tempfile::tempdir().unwrap();
        let (on_path, known) = (dir.path().join("bin/rex"), dir.path().join("app/rex"));
        let set = |file: &Path, mode| {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(mode)).unwrap();
        };
        let path = env::join_paths([dir.path().join("empty"), dir.path().join("bin")]).unwrap();
        let found = |path| find_on(path, "rex", Some(known.clone()));
        let bare = Path::new("rex");

        assert_eq!(found(Some(&path)), bare);
        set(&known, 0o644);
        assert_eq!(found(Some(&path)), bare);
        set(&known, 0o755);
        assert_eq!(found(Some(&path)), known);
        assert_eq!(found(None), known);
        set(&on_path, 0o644);
        assert_eq!(found(Some(&path)), known);
        // Others may start it, this user may not. Root may start whatever anyone may.
        set(&on_path, 0o611);
        if !rustix::process::geteuid().is_root() {
            assert_eq!(found(Some(&path)), known);
        }
        set(&on_path, 0o755);
        assert_eq!(found(Some(&path)), bare);
        assert_eq!(find_on(None, "rex", None), bare);
    }

    #[test]
    fn the_first_known_place_that_can_run_counts() {
        let dir = tempfile::tempdir().unwrap();
        let [first, second, third] =
            ["a", "b", "c"].map(|folder| dir.path().join(folder).join("tmux"));
        let set = |file: &Path, mode| {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(mode)).unwrap();
        };
        let known = || [first.clone(), second.clone(), third.clone()];
        let bare = Path::new("tmux");
        assert_eq!(find_on(None, "tmux", known()), bare);
        set(&third, 0o755);
        assert_eq!(find_on(None, "tmux", known()), third);
        set(&second, 0o755);
        assert_eq!(find_on(None, "tmux", known()), second);
        // One that cannot be started is passed over, also if it comes first.
        set(&first, 0o644);
        assert_eq!(find_on(None, "tmux", known()), second);
        // On the `PATH`, the command runs from there.
        let path = env::join_paths([dir.path().join("c")]).unwrap();
        assert_eq!(find_on(Some(&path), "tmux", known()), bare);
    }
}
