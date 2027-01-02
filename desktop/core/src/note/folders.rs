//! The folders in the list that a note can be for, which the user adds and removes with `buddy notes`. Where notes go is
//! something else.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::in_one_line;
use super::sessions::{self, Folder};
use crate::process::{self, Finished, PATIENCE, USAGE};

const NAME: &str = "buddy notes";

/// Adds this folder to the list, and returns it as it is there. Or says why it may not be there.
pub fn add(folder: &Path, buddy: &Path, env: &[(OsString, OsString)]) -> Result<Folder, String> {
    change(PATIENCE, "--add-folder", folder, buddy, env)?;
    let listed = sessions::list(buddy, env).and_then(|listed| listed.folders);
    find(listed.unwrap_or_default(), folder)
        .ok_or_else(|| "The folder was added, but buddy does not list it.".into())
}

/// Takes the folder with this path out of the list.
pub fn remove(path: &str, buddy: &Path, env: &[(OsString, OsString)]) -> Result<(), String> {
    change(PATIENCE, "--remove-folder", Path::new(path), buddy, env)
}

/// The folder in the list that this one is. It may be there with another path, such as one through a link.
fn find(mut listed: Vec<Folder>, folder: &Path) -> Option<Folder> {
    let exact = listed.iter().position(|one| Path::new(&one.path) == folder);
    let place = exact.or_else(|| {
        let real = fs::canonicalize(folder).ok()?;
        let is_it = |one: &Folder| fs::canonicalize(&one.path).is_ok_and(|other| other == real);
        listed.iter().position(is_it)
    })?;
    Some(listed.swap_remove(place))
}

fn change(
    patience: Duration,
    option: &str,
    folder: &Path,
    buddy: &Path,
    env: &[(OsString, OsString)],
) -> Result<(), String> {
    // In one argument, so that no path is taken for an option.
    let mut argument = OsString::from(option);
    argument.push(OsStr::new("="));
    argument.push(folder);
    let mut command = Command::new(buddy);
    command.arg("notes").arg(argument);
    command.envs(env.iter().cloned());
    outcome(process::run(command, patience))
}

fn outcome(finished: io::Result<Finished>) -> Result<(), String> {
    let finished = finished.map_err(|e| match e.kind() {
        ErrorKind::TimedOut => format!("{NAME} took too long. Look whether the list has changed."),
        _ => format!("{NAME} did not start: {e}."),
    })?;
    let why = in_one_line(&String::from_utf8_lossy(&finished.stderr), NAME);
    match finished.code {
        Some(0) => Ok(()),
        Some(USAGE) => Err("This buddy has no list of folders yet. Update it.".into()),
        _ if why.is_empty() => Err(format!("{NAME} ended without a reason.")),
        _ => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ended(code: Option<i32>, stderr: &str) -> Result<(), String> {
        outcome(Ok(Finished {
            code,
            stdout: b"Notes can be for \"/a\" already.\n".into(),
            stderr: stderr.into(),
        }))
    }

    #[test]
    fn a_change_that_failed_gives_its_reason() {
        assert_eq!(ended(Some(0), ""), Ok(()));
        let why = "buddy notes: the folder \"/a\" is not there. The list stays as it is\n";
        let expected = "the folder \"/a\" is not there. The list stays as it is";
        assert_eq!(ended(Some(1), why), Err(expected.into()));
        let older = ended(
            Some(2),
            "error: unexpected argument '--add-folder' found\n\nUsage: buddy notes\n",
        );
        assert!(older.is_err_and(|why| why.contains("Update it") && !why.contains("Usage")));
        for code in [Some(1), None] {
            assert!(ended(code, "").is_err_and(|why| why.contains("without a reason")));
        }
        let late = outcome(Err(ErrorKind::TimedOut.into()));
        assert!(late.is_err_and(|why| why.contains("took too long")));
        let missing = outcome(Err(ErrorKind::NotFound.into()));
        assert!(missing.is_err_and(|why| why.contains("did not start")));
    }

    /// A stand-in that keeps its arguments, one per line, and lists these folders.
    #[cfg(unix)]
    fn buddy(home: &Path, folders: &[&str]) -> std::path::PathBuf {
        let buddy = home.join("buddy");
        let folders: Vec<_> = folders
            .iter()
            .map(|path| serde_json::json!({"path": path, "text": "web"}))
            .collect();
        let answer = serde_json::json!({"v": 1, "sessions": [], "folders": folders});
        std::fs::write(home.join("answer"), answer.to_string()).unwrap();
        let script = r#"#!/bin/sh
case "$2" in --sessions) cat "$HOME_OF_TEST/answer";; *) printf '%s|' "$@" > "$HOME_OF_TEST/args";; esac
"#;
        process::write_script(&buddy, script);
        buddy
    }

    #[cfg(unix)]
    #[test]
    fn a_path_is_one_argument_whatever_is_in_it() {
        let home = tempfile::tempdir().unwrap();
        let env = [("HOME_OF_TEST".into(), home.path().into())];
        for path in ["/a/web", "-x", "/a b/$(id)/\"'\n;", "/日本"] {
            let buddy = buddy(home.path(), &[path]);
            let args = || std::fs::read_to_string(home.path().join("args")).unwrap();
            let added = add(Path::new(path), &buddy, &env).unwrap();
            assert_eq!(added.path, path);
            assert_eq!(args(), format!("notes|--add-folder={path}|"));
            remove(path, &buddy, &env).unwrap();
            assert_eq!(args(), format!("notes|--remove-folder={path}|"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_is_there_by_another_path_is_found() {
        let home = tempfile::tempdir().unwrap();
        let (real, link) = (home.path().join("real"), home.path().join("link"));
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let env = [("HOME_OF_TEST".into(), home.path().into())];
        let listed = link.to_str().unwrap();
        let program = buddy(home.path(), &["/gone", listed]);
        assert_eq!(add(&real, &program, &env).unwrap().path, listed);
        let program = buddy(home.path(), &["/gone"]);
        assert!(add(&real, &program, &env).is_err());
    }
}
