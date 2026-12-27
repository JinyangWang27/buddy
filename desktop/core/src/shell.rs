//! Asks the user's shell for its `BUDDY_HOME`, which an app from the Finder does not see.
//!
//! The shell runs once, only when the user asks for it. What its start-up files print is told apart from the answer
//! by two markers, so that "not set" is said only when the shell really got as far as saying so.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::process;

const PATIENCE: Duration = Duration::from_secs(10);
const START: &str = "buddy-home-starts";
const END: &str = "buddy-home-ends";

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Set(PathBuf),
    NotSet,
    /// It is set to something that is no absolute path, so it means another folder in each place.
    Relative(String),
    /// The shell did not answer.
    Unknown,
}

/// Asks the shell as a terminal starts it: interactive, since many set their variables in `.zshrc`, which a login
/// shell alone does not read. If that gives no answer, for example because `.zshrc` starts something else, a login
/// shell is asked, whose word counts only if it finds one.
pub fn ask(shell: &OsStr) -> Found {
    match run(shell, &["-l", "-i", "-c"]) {
        Found::Unknown => match run(shell, &["-l", "-c"]) {
            Found::NotSet => Found::Unknown,
            found => found,
        },
        found => found,
    }
}

fn run(shell: &OsStr, options: &[&str]) -> Found {
    let mut command = Command::new(shell);
    // Words that zsh, bash and fish read in the same way.
    command
        .args(options)
        .arg(format!("echo {START}; printenv BUDDY_HOME; echo {END}"));
    #[cfg(unix)]
    leave_the_terminal(&mut command);
    process::run(command, PATIENCE).map_or(Found::Unknown, |finished| parse(&finished.stdout))
}

/// An interactive shell takes over the terminal it is started from, if there is one, and would leave it unusable.
#[cfg(unix)]
fn leave_the_terminal(command: &mut Command) {
    use std::os::unix::process::CommandExt;

    // SAFETY: `setsid` is a system call and safe between `fork` and `exec`.
    unsafe {
        command.pre_exec(|| {
            let _ = rustix::process::setsid();
            Ok(())
        });
    }
}

fn parse(output: &[u8]) -> Found {
    let output = String::from_utf8_lossy(output);
    let mut lines = output.lines();
    // `ends_with`, because something may have been printed before it without a new line.
    if !lines.any(|line| line.ends_with(START)) {
        return Found::Unknown;
    }
    let rest: Vec<&str> = lines.collect();
    let Some(end) = rest.iter().position(|line| *line == END) else {
        return Found::Unknown;
    };
    match rest[..end] {
        [] | [""] => Found::NotSet,
        [home] if Path::new(home).is_absolute() => Found::Set(home.into()),
        [home] => Found::Relative(home.into()),
        _ => Found::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_stands_between_the_markers_counts() {
        for (output, found) in [
            (
                "buddy-home-starts\n/data/buddy\nbuddy-home-ends\n",
                Found::Set("/data/buddy".into()),
            ),
            (
                "Welcome!\n\x1b]0;~\x07buddy-home-starts\n/data/my buddy\nbuddy-home-ends\nbye\n",
                Found::Set("/data/my buddy".into()),
            ),
            ("buddy-home-starts\nbuddy-home-ends\n", Found::NotSet),
            // Set to nothing is as good as not set, for `buddy` too.
            ("buddy-home-starts\n\nbuddy-home-ends\n", Found::NotSet),
            (
                "buddy-home-starts\ndata\nbuddy-home-ends\n",
                Found::Relative("data".into()),
            ),
            ("", Found::Unknown),
            ("/data/buddy\n", Found::Unknown),
            ("buddy-home-starts\n/data/buddy\n", Found::Unknown),
            (
                "buddy-home-starts\n/data\nbuddy\nbuddy-home-ends\n",
                Found::Unknown,
            ),
        ] {
            assert_eq!(parse(output.as_bytes()), found, "{output:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_is_asked_as_a_terminal_starts_it() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let stand_in = |name: &str, script: &str| {
            let file = dir.path().join(name);
            fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            ask(file.as_os_str())
        };
        // Like zsh, which reads the file with the variable only if it is interactive.
        let rc = r#"if [ "$2" = -i ]; then export BUDDY_HOME=/from/rc; shift; fi
echo noise
eval "$3""#;
        assert_eq!(stand_in("zsh", rc), Found::Set("/from/rc".into()));
        // Interactive, it becomes something else. Then the login shell is asked, but its "not set" proves nothing.
        let other = r#"[ "$2" = -i ] && exit 1
unset BUDDY_HOME
eval "$3""#;
        assert_eq!(stand_in("other", other), Found::Unknown);
        let login = r#"[ "$2" = -i ] && exit 1
export BUDDY_HOME=/from/profile
eval "$3""#;
        assert_eq!(stand_in("login", login), Found::Set("/from/profile".into()));
        let none = r#"unset BUDDY_HOME
eval "$4""#;
        assert_eq!(stand_in("none", none), Found::NotSet);
        assert_eq!(ask(OsStr::new("/no/such/shell")), Found::Unknown);
    }
}
