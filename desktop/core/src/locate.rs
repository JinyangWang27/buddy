//! Finds `buddy`, and the environment its processes get.
//!
//! An app started from the Finder or the Dock has only `/usr/bin:/bin:/usr/sbin:/sbin` on its `PATH`, and none of
//! the variables the user's shell sets. The hooks run with the agent's environment, so the pet has to be told about
//! a `BUDDY_HOME` or `REX_CLIENT` that differs, and both of its processes get the same environment, so that what is
//! read and what is written is the same data directory. On Windows, an app gets the variables of the user, `PATH`
//! included, and only what a shell sets for itself is missing.

use std::env;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

#[cfg(not(windows))]
const NAME: &str = "buddy";
#[cfg(windows)]
const NAME: &str = "buddy.exe";
/// Folders in the home where `buddy` usually is, after the `PATH`: that of `cargo install`, then that of a download.
#[cfg(not(windows))]
const BELOW_HOME: &[&str] = &[".cargo/bin", ".local/bin"];
#[cfg(windows)]
const BELOW_HOME: &[&str] = &[r".cargo\bin", r".local\bin"];
/// The folders after those: Homebrew on Apple silicon, on Intel and on Linux. They are also added to the end of the `PATH` of
/// the pet's processes, so that `buddy` finds `tmux`, `git` and the commands of the terminals as it does in a shell.
const FOLDERS: &[&str] = if cfg!(windows) {
    &[]
} else {
    &[
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/home/linuxbrew/.linuxbrew/bin",
    ]
};

/// Whether the file is one this user may start.
pub fn can_run(file: &Path) -> bool {
    let Ok(meta) = file.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// The `buddy` to run: the one in the settings, else the first on the `PATH`, else one at a usual place. The setting
/// counts only if it can run, so that a wrong one is not silently replaced by another `buddy`.
pub fn find_buddy(
    setting: Option<&Path>,
    path: Option<&OsStr>,
    home: Option<&Path>,
) -> Result<PathBuf, Missing> {
    if let Some(setting) = setting {
        return if setting.is_absolute() && can_run(setting) {
            Ok(setting.to_path_buf())
        } else {
            Err(Missing::Setting(setting.to_path_buf()))
        };
    }
    let on_path = path
        .into_iter()
        .flat_map(env::split_paths)
        .filter(|folder| folder.is_absolute());
    on_path
        .chain(below(home))
        .chain(FOLDERS.iter().map(PathBuf::from))
        .map(|folder| folder.join(NAME))
        .find(|file| can_run(file))
        .ok_or(Missing::Nowhere)
}

/// The usual folders in the home. A relative home counts for nothing.
fn below(home: Option<&Path>) -> impl Iterator<Item = PathBuf> {
    home.filter(|home| home.is_absolute())
        .into_iter()
        .flat_map(|home| BELOW_HOME.iter().map(|folder| home.join(folder)))
}

/// Where a download of `buddy` goes, by hand and with npx.
pub fn download(home: Option<&Path>) -> Option<PathBuf> {
    below(home).last().map(|folder| folder.join(NAME))
}

/// Where `cargo install` puts `buddy` if the user has not told cargo another place.
pub fn from_cargo(home: Option<&Path>) -> Option<PathBuf> {
    below(home).next().map(|folder| folder.join(NAME))
}

/// The first program with this name in the folders of a `PATH`, such as that of `child_env`, which has the usual ones too.
pub fn on_path(name: &str, path: &OsStr) -> Option<PathBuf> {
    env::split_paths(path)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name).with_extension(env::consts::EXE_EXTENSION))
        .find(|file| can_run(file))
}

/// Why there is no `buddy` to run.
#[derive(Debug, PartialEq)]
pub enum Missing {
    /// The settings name one that is not there or cannot run.
    Setting(PathBuf),
    Nowhere,
}

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Setting(path) => write!(
                f,
                "the buddy in the settings cannot run: {}",
                path.display()
            ),
            Self::Nowhere => write!(
                f,
                "buddy is not installed. Install it first, then restart the pet"
            ),
        }
    }
}

/// The `PATH` of the pet's processes: the app's own, then the usual folders it lacks, those in the home last.
pub fn child_path(path: Option<&OsStr>, home: Option<&Path>) -> OsString {
    let mut folders: Vec<PathBuf> = path.into_iter().flat_map(env::split_paths).collect();
    for folder in FOLDERS.iter().map(PathBuf::from).chain(below(home)) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    // A folder with the separator in its name cannot be on a `PATH`, and is left out rather than lose the rest.
    folders.retain(|folder| env::join_paths([folder]).is_ok());
    env::join_paths(folders).unwrap_or_default()
}

/// The variables the pet's processes get beside what they inherit. A setting that is set replaces an inherited
/// value, and one that is not set leaves it as it is.
pub fn child_env(
    path: Option<&OsStr>,
    home: Option<&Path>,
    buddy_home: Option<&Path>,
    rex_client: Option<&str>,
) -> Vec<(OsString, OsString)> {
    let mut vars = vec![("PATH".into(), child_path(path, home))];
    if let Some(buddy_home) = buddy_home.filter(|dir| !dir.as_os_str().is_empty()) {
        vars.push(("BUDDY_HOME".into(), buddy_home.into()));
    }
    if let Some(client) = rex_client.filter(|client| !client.is_empty()) {
        vars.push(("REX_CLIENT".into(), client.into()));
    }
    vars
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn put(file: &Path, mode: u32) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "").unwrap();
        fs::set_permissions(file, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn buddy_is_found_by_the_setting_then_the_path_then_below_the_home() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let on_path = dir.path().join("bin/buddy");
        let [below_home, downloaded] = [0, 1].map(|n| home.join(BELOW_HOME[n]).join(NAME));
        let path = env::join_paths([dir.path().join("empty"), dir.path().join("bin")]).unwrap();
        let find = |setting: Option<&Path>| find_buddy(setting, Some(&path), Some(&home));

        put(&downloaded, 0o755);
        assert_eq!(find(None), Ok(downloaded));
        put(&below_home, 0o755);
        assert_eq!(find(None), Ok(below_home.clone()));
        put(&on_path, 0o644);
        assert_eq!(find(None), Ok(below_home.clone()));
        put(&on_path, 0o755);
        assert_eq!(find(None), Ok(on_path.clone()));
        assert_eq!(find(Some(&below_home)), Ok(below_home.clone()));
        // A setting that is wrong is said to be, not replaced.
        let gone = dir.path().join("gone/buddy");
        assert_eq!(find(Some(&gone)), Err(Missing::Setting(gone.clone())));
        assert_eq!(
            find(Some(Path::new("buddy"))),
            Err(Missing::Setting("buddy".into()))
        );
        // A relative folder on the `PATH` and a relative home count for nothing.
        let relative = env::join_paths(["bin"]).unwrap();
        let found = find_buddy(None, Some(&relative), Some(Path::new("home")));
        let mut places = FOLDERS.iter().map(|folder| Path::new(folder).join(NAME));
        assert!(found.is_err() || places.any(|place| found == Ok(place)));
    }

    #[test]
    fn another_program_is_the_first_on_the_path_that_can_run() {
        let dir = tempfile::tempdir().unwrap();
        let folders = ["one", "two", "three"].map(|name| dir.path().join(name));
        let path = env::join_paths(&folders).unwrap();
        assert_eq!(on_path("cargo", &path), None);
        put(&folders[0].join("cargo"), 0o644);
        put(&folders[2].join("cargo"), 0o755);
        assert_eq!(on_path("cargo", &path), Some(folders[2].join("cargo")));
        put(&folders[1].join("cargo"), 0o755);
        assert_eq!(on_path("cargo", &path), Some(folders[1].join("cargo")));
        assert_eq!(on_path("sh", OsStr::new("bin")), None);
    }

    #[test]
    fn the_processes_get_the_usual_folders_and_the_settings() {
        let home = Path::new("/Users/pat");
        let path = OsString::from("/usr/bin:/bin:/usr/local/bin");
        assert_eq!(
            child_path(Some(&path), Some(home)),
            OsString::from(
                "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin:/home/linuxbrew/.linuxbrew/bin:\
                 /Users/pat/.cargo/bin:/Users/pat/.local/bin"
            )
        );
        assert_eq!(
            child_path(None, None),
            OsString::from("/opt/homebrew/bin:/usr/local/bin:/home/linuxbrew/.linuxbrew/bin")
        );

        let vars = child_env(
            Some(&path),
            Some(home),
            Some(Path::new("/data/buddy")),
            Some("studio"),
        );
        let names: Vec<_> = vars
            .iter()
            .map(|(name, _)| name.to_str().unwrap())
            .collect();
        assert_eq!(names, ["PATH", "BUDDY_HOME", "REX_CLIENT"]);
        assert_eq!(vars[1].1, "/data/buddy");
        // Settings that are empty leave what is inherited alone.
        assert_eq!(
            child_env(None, None, Some(Path::new("")), Some("")).len(),
            1
        );
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn buddy_has_an_ending_and_is_found_on_the_path_then_below_the_home() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let on_path = dir.path().join(r"bin\buddy.exe");
        let [below_home, downloaded] = [0, 1].map(|n| home.join(BELOW_HOME[n]).join(NAME));
        let path = env::join_paths([dir.path().join("empty"), dir.path().join("bin")]).unwrap();
        let find = || find_buddy(None, Some(&path), Some(&home));
        let put = |file: &Path| {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        };

        assert_eq!(find(), Err(Missing::Nowhere));
        put(&downloaded);
        assert_eq!(find(), Ok(downloaded));
        put(&below_home);
        // The script that a Unix shell would start is not it.
        put(&dir.path().join(r"bin\buddy"));
        assert_eq!(find(), Ok(below_home.clone()));
        put(&on_path);
        assert_eq!(find(), Ok(on_path.clone()));
        // Other programs have the same ending, such as `claude.exe`.
        assert_eq!(super::on_path("buddy", &path), Some(on_path));
    }

    #[test]
    fn the_processes_get_only_the_folders_in_the_home_beside_their_own() {
        assert_eq!(
            child_path(
                Some(OsStr::new(r"C:\Windows")),
                Some(Path::new(r"C:\Users\pat"))
            ),
            OsString::from(r"C:\Windows;C:\Users\pat\.cargo\bin;C:\Users\pat\.local\bin")
        );
        assert_eq!(child_path(None, None), OsString::new());
    }
}
