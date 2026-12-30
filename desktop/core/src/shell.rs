//! Asks the user's shell for its `BUDDY_HOME`, which an app from the Finder does not see.
//!
//! The shell runs once, only when the user asks for it. What its start-up files print is told apart from the answer
//! by two markers, so that "not set" is said only when the shell really got as far as saying so.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::{process, text};

/// Whether there is such a shell. On Windows, an app gets the variables of the user as a terminal does.
pub const CAN_ASK: bool = cfg!(unix);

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

impl Found {
    /// What to tell the user who had this shell asked. `setting` is the `buddy_home` of the pet's own settings.
    pub fn answer(&self, shell: &OsStr, setting: Option<&Path>) -> String {
        let answer = match (self, setting) {
            (Self::Set(home), _) => format!(
                "Your shell sets BUDDY_HOME to {}. The pet reads it now.",
                home.display()
            ),
            (Self::NotSet, None) => {
                "Your shell sets no BUDDY_HOME, so the default data directory is right.".into()
            }
            (Self::NotSet, Some(home)) => format!(
                "Your shell sets no BUDDY_HOME, but the settings of the pet name {}. If that is wrong, remove buddy_home there.",
                home.display()
            ),
            (Self::Relative(home), _) => format!(
                "Your shell sets BUDDY_HOME to {home}, which means another folder in each place. Set it to an absolute path."
            ),
            (Self::Unknown, _) => format!(
                "{} did not say whether it sets BUDDY_HOME. If you know that it does, set buddy_home in the settings yourself.",
                shell.display()
            ),
        };
        text::clean(&answer, text::LONGEST_LINE * 2)
    }
}

/// Asks the shell as terminals start it: interactive, since many set their variables in `.zshrc`, which a login shell
/// alone does not read. With and without login, since bash reads `.bashrc` only without. The first that finds one
/// counts, and "not set" only if both said so. If one did not answer, for example because `.zshrc` starts something
/// else, a login shell is asked too, whose "not set" proves nothing.
pub fn ask(shell: &OsStr) -> Found {
    let mut all_said_no = true;
    for options in [&["-l", "-i", "-c"][..], &["-i", "-c"]] {
        match run(shell, options) {
            Found::NotSet => {}
            Found::Unknown => all_said_no = false,
            found => return found,
        }
    }
    if all_said_no {
        return Found::NotSet;
    }
    match run(shell, &["-l", "-c"]) {
        Found::NotSet => Found::Unknown,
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

#[cfg(all(test, unix))]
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

    #[test]
    fn the_user_hears_what_the_shell_said_and_what_to_do() {
        let settings = Path::new("/data/old");
        let answer = |found: Found, setting| found.answer(OsStr::new("/bin/zsh"), setting);
        let set = "Your shell sets BUDDY_HOME to /data/buddy. The pet reads it now.";
        let relative = "Your shell sets BUDDY_HOME to data, which means another folder in each place. Set it to an absolute path.";
        let unknown = "/bin/zsh did not say whether it sets BUDDY_HOME. If you know that it does, set buddy_home in the settings yourself.";
        // Only without one in the shell do the settings matter.
        for setting in [None, Some(settings)] {
            assert_eq!(answer(Found::Set("/data/buddy".into()), setting), set);
            assert_eq!(answer(Found::Relative("data".into()), setting), relative);
            assert_eq!(answer(Found::Unknown, setting), unknown);
        }
        assert_eq!(
            answer(Found::NotSet, None),
            "Your shell sets no BUDDY_HOME, so the default data directory is right."
        );
        assert_eq!(
            answer(Found::NotSet, Some(settings)),
            "Your shell sets no BUDDY_HOME, but the settings of the pet name /data/old. If that is wrong, remove buddy_home there."
        );
        // What the shell says is shown as text, and not without end.
        let strange = answer(
            Found::Relative(format!("a\u{1b}[2J{}", "x".repeat(900))),
            None,
        );
        assert!(strange.starts_with("Your shell sets BUDDY_HOME to a[2Jx"));
        assert_eq!(strange.chars().count(), 400);
    }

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
        // The options before `-c`, and what the shell is asked to run.
        let start = r#"options=
while [ "$1" != -c ]; do options="$options$1"; shift; done
unset BUDDY_HOME
"#;
        for (name, script, found) in [
            // Reads `.zshrc` whenever it is interactive.
            (
                "zsh",
                "case $options in *-i*) BUDDY_HOME=/from/rc ;; esac",
                Found::Set("/from/rc".into()),
            ),
            // Reads `.bashrc` only without login.
            (
                "bash",
                "[ $options = -i ] && BUDDY_HOME=/from/bashrc",
                Found::Set("/from/bashrc".into()),
            ),
            ("none", ":", Found::NotSet),
            // Interactive, it becomes something else. That it is not set for a login shell proves nothing then.
            (
                "other",
                "case $options in *-i*) exit 1 ;; esac",
                Found::Unknown,
            ),
            (
                "login",
                "case $options in *-i*) exit 1 ;; esac; BUDDY_HOME=/from/profile",
                Found::Set("/from/profile".into()),
            ),
        ] {
            let script = format!(
                "{start}{script}\n[ -n \"$BUDDY_HOME\" ] && export BUDDY_HOME\necho noise\neval \"$2\""
            );
            assert_eq!(stand_in(name, &script), found, "{name}");
        }
        assert_eq!(ask(OsStr::new("/no/such/shell")), Found::Unknown);
    }
}
