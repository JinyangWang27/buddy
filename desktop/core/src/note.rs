//! A note from the window of the pet, taken with `buddy note`, and what to tell of its answer.
//!
//! The text goes to stdin and never into the arguments, so that the list of processes does not show it and a `-` at its
//! start is no option. With a session that the user has chosen, the note also comes back with its next bottle. With a
//! folder, the entry names that.

pub mod folders;
pub mod sessions;

use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use crate::process::{self, Finished, PATIENCE, USAGE};
use crate::text;

const NAME: &str = "buddy note";
/// What stands before the text when `buddy note` gives it back. A path before it is in quotes, so it has no line break.
const GIVEN_BACK: &str = " The text was:\n";
/// Most characters of a reason, which can name a long path. The window has more room than a bubble.
const LONGEST_REASON: usize = 1000;
/// For when nobody knows.
const MAYBE: &str =
    "The note may be in your file or not, so look there before you save it once more.";

/// A note that is in the user's file.
#[derive(Clone, Debug, PartialEq)]
pub struct Noted {
    /// What `buddy note` said of it, on stderr too.
    pub told: String,
    /// It said something on stderr, which the user has to hear.
    pub has_warning: bool,
}

/// What the pet tells once `buddy note` has ended, if anything. `has_window` is whether the window for the note was open
/// until then. While the pet does not show, it would tell it in a window of its own, which has to be clicked away. So a
/// note that is simply in the file is not told then: that the window for it is gone says so. A reason shows in that
/// window, but not once the user has closed it.
pub fn telling(
    taken: &Result<Noted, String>,
    has_window: bool,
    is_pet_visible: bool,
) -> Option<&str> {
    match taken {
        Ok(noted) => (is_pet_visible || noted.has_warning).then_some(&noted.told),
        Err(why) => (!has_window).then_some(why),
    }
}

/// Whether a text has the shape of the IDs that `buddy note --session` takes. It comes from the page.
fn is_id(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, byte)| match i {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// What a note is for, as the user chose it.
#[derive(Clone, Copy, Debug, Default)]
pub enum Whom<'a> {
    /// Nothing but the file.
    #[default]
    General,
    /// The ID of a session, for which the note is kept too.
    Session(&'a str),
    /// The path of a folder.
    Folder(&'a str),
}

/// Adds a note to the user's file, for whatever it is for. Or says why it may not be in the file.
pub fn take(
    text: &str,
    whom: Whom,
    buddy: &Path,
    env: &[(OsString, OsString)],
) -> Result<Noted, String> {
    take_within(PATIENCE, text, whom, buddy, env)
}

fn take_within(
    patience: Duration,
    text: &str,
    whom: Whom,
    buddy: &Path,
    env: &[(OsString, OsString)],
) -> Result<Noted, String> {
    let option = match whom {
        Whom::General => None,
        Whom::Session(id) if !is_id(id) => {
            return Err("No session has such an ID. Nothing was noted.".into());
        }
        Whom::Session(id) => Some(format!("--session={id}")),
        Whom::Folder(path) => Some(format!("--for={path}")),
    };
    let mut command = Command::new(buddy);
    command.arg("note").envs(env.iter().cloned());
    command.args(option);
    outcome(process::run_fed(command, text, patience))
}

fn outcome(finished: io::Result<Finished>) -> Result<Noted, String> {
    let finished = finished.map_err(|e| match e.kind() {
        ErrorKind::TimedOut => format!("{NAME} took too long. {MAYBE}"),
        _ => format!("{NAME} did not start: {e}. Nothing was noted."),
    })?;
    let why = reason(&finished.stderr);
    match finished.code {
        // The note is in the file. What stderr says then is no failure, but the user has to hear it.
        Some(0) => {
            let said = String::from_utf8_lossy(&finished.stdout);
            let told = [said.trim(), &why].map(|line| text::clean(line, text::LONGEST_LINE));
            let told: Vec<_> = told.into_iter().filter(|line| !line.is_empty()).collect();
            Ok(Noted {
                told: if told.is_empty() {
                    "Noted.".into()
                } else {
                    told.join("\n")
                },
                has_warning: !why.is_empty(),
            })
        }
        Some(USAGE) => {
            Err("This buddy cannot take notes yet. Update it. Nothing was noted.".into())
        }
        // It says itself whether something is in the file.
        Some(1) if !why.is_empty() => Err(why),
        _ if why.is_empty() => Err(format!("{NAME} ended without a reason. {MAYBE}")),
        _ => Err(format!("{NAME} broke off: {why} {MAYBE}")),
    }
}

/// What it said on stderr, in one line, without its own name and without the text, which the window still has.
fn reason(stderr: &[u8]) -> String {
    let said = String::from_utf8_lossy(stderr);
    let why = said.split_once(GIVEN_BACK).map_or(&*said, |(why, _)| why);
    in_one_line(why, NAME)
}

/// What a command with this name said, without that name.
fn in_one_line(said: &str, name: &str) -> String {
    let said = said.trim().replace('\n', " ");
    let said = said.strip_prefix(&format!("{name}: ")).unwrap_or(&said);
    text::clean(said, LONGEST_REASON)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: &str = "00000000-0000-4000-8000-000000000001";

    fn ended(code: Option<i32>, stdout: &str, stderr: &str) -> Result<Noted, String> {
        outcome(Ok(Finished {
            code,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }))
    }

    #[test]
    fn what_buddy_says_of_a_note_is_told() {
        assert_eq!(
            ended(Some(0), "Noted in Buddy.md.\n", "").unwrap().told,
            "Noted in Buddy.md."
        );
        assert_eq!(ended(Some(0), "", "").unwrap().told, "Noted.");
        // It worked, and there is more to say.
        let why = "buddy note: the disk is nearly full\n";
        assert_eq!(
            ended(Some(0), "Noted in Buddy.md.\n", why).unwrap().told,
            "Noted in Buddy.md.\nthe disk is nearly full"
        );
    }

    #[test]
    fn a_pet_that_does_not_show_tells_only_what_the_user_would_miss() {
        let noted = ended(Some(0), "Noted in Buddy.md.\n", "");
        let warned = ended(Some(0), "Noted in Buddy.md.\n", "buddy note: no room\n");
        let failed = ended(Some(1), "", "buddy note: no folder\n");
        let both = Some("Noted in Buddy.md.\nno room");
        for has_window in [true, false] {
            assert_eq!(telling(&noted, has_window, false), None);
            assert_eq!(
                telling(&noted, has_window, true),
                Some("Noted in Buddy.md.")
            );
            for is_visible in [true, false] {
                assert_eq!(telling(&warned, has_window, is_visible), both);
                let why = (!has_window).then_some("no folder");
                assert_eq!(telling(&failed, has_window, is_visible), why);
            }
        }
    }

    #[test]
    fn a_failure_gives_the_reason_without_the_text() {
        let stderr = "buddy note: cannot write \"/vault/Chat.md\": the folder is not there. Nothing was noted. \
                      The text was:\nmine. The text was:\nmore\n";
        assert_eq!(
            ended(Some(1), "", stderr).unwrap_err(),
            "cannot write \"/vault/Chat.md\": the folder is not there. Nothing was noted."
        );
        let stderr = "buddy note: the note has at least 8193 bytes, and at most 8192 fit. Nothing was noted\n";
        assert_eq!(
            ended(Some(1), "", stderr).unwrap_err(),
            "the note has at least 8193 bytes, and at most 8192 fit. Nothing was noted"
        );
    }

    #[test]
    fn an_older_buddy_has_to_be_updated() {
        let stderr = "error: unrecognized subcommand 'note'\n\nUsage: buddy <COMMAND>\n";
        let why = ended(Some(2), "", stderr).unwrap_err();
        assert!(why.contains("Update it") && why.contains("Nothing was noted"));
        assert!(!why.contains("Usage"));
    }

    #[test]
    fn whoever_does_not_know_whether_it_was_noted_says_so() {
        let late = outcome(Err(ErrorKind::TimedOut.into())).unwrap_err();
        let crash = ended(Some(101), "", "thread 'main' panicked\n").unwrap_err();
        assert!(crash.contains("panicked"));
        for why in [
            late,
            crash,
            ended(Some(1), "", "").unwrap_err(),
            ended(None, "", "").unwrap_err(),
        ] {
            assert!(why.contains(MAYBE), "{why}");
        }
        let missing = outcome(Err(ErrorKind::NotFound.into())).unwrap_err();
        assert!(missing.contains("Nothing was noted") && !missing.contains(MAYBE));
    }

    /// Runs this script in place of `buddy`, in a folder where it may leave files.
    #[cfg(unix)]
    fn take_with(
        script: &str,
        text: &str,
        whom: Whom,
        patience: Duration,
    ) -> (Result<Noted, String>, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let buddy = folder.path().join("buddy");
        process::write_script(&buddy, &format!("#!/bin/sh\n{script}\n"));
        let env = [("FOLDER".into(), folder.path().into())];
        (take_within(patience, text, whom, &buddy, &env), folder)
    }

    #[cfg(unix)]
    #[test]
    fn the_text_goes_to_stdin_as_it_is_and_never_into_the_arguments() {
        let script = r#"echo "$*" > "$FOLDER/args"; cat > "$FOLDER/text"; echo Noted in Buddy.md."#;
        for text in [
            "check the lock file",
            "-x is \"broken\", 'really' $HOME `id` \\n",
            "two lines\n\n  - and a list\n",
            "检查锁文件 · é 🦀",
        ] {
            for (whom, args) in [
                (Whom::General, "note\n".into()),
                (
                    Whom::Session(SESSION),
                    format!("note --session={SESSION}\n"),
                ),
                (Whom::Folder("/a b/$x"), "note --for=/a b/$x\n".into()),
            ] {
                let (told, folder) = take_with(script, text, whom, PATIENCE);
                assert_eq!(told.unwrap().told, "Noted in Buddy.md.");
                let read = |name: &str| std::fs::read_to_string(folder.path().join(name)).unwrap();
                assert_eq!(read("text"), text);
                assert_eq!(read("args"), args);
            }
        }
    }

    #[test]
    fn only_an_id_reaches_the_arguments() {
        for strange in [
            "",
            "s1",
            "--done",
            &SESSION[1..],
            &SESSION.replace('-', "0"),
            &SESSION.replace('4', "g"),
            &format!("{SESSION} "),
        ] {
            // Not even started, or this would say so.
            let why = take(
                "a",
                Whom::Session(strange),
                Path::new("/no/such/buddy"),
                &[],
            )
            .unwrap_err();
            assert_eq!(why, "No session has such an ID. Nothing was noted.");
        }
        let why = take(
            "a",
            Whom::Session(SESSION),
            Path::new("/no/such/buddy"),
            &[],
        )
        .unwrap_err();
        assert!(why.contains("did not start"), "{why}");
    }

    #[cfg(unix)]
    #[test]
    fn a_buddy_that_fails_hangs_or_is_missing_gives_a_reason() {
        let text = "x".repeat(300_000);
        let fails = |script: &str, patience| {
            take_with(script, &text, Whom::General, patience)
                .0
                .unwrap_err()
        };
        // It reads nothing of the text, as an older one.
        assert!(fails("echo usage >&2; exit 2", PATIENCE).contains("Update it"));
        assert_eq!(
            fails("echo 'buddy note: no room' >&2; exit 1", PATIENCE),
            "no room"
        );
        assert!(fails("kill -9 $$", PATIENCE).contains(MAYBE));
        let hangs = fails("cat > /dev/null; sleep 10", Duration::from_millis(300));
        assert!(hangs.contains("took too long") && hangs.contains(MAYBE));
        let missing = take(&text, Whom::General, Path::new("/no/such/buddy"), &[]).unwrap_err();
        assert!(missing.contains("did not start"), "{missing}");
    }
}
