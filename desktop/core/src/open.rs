//! A click on the pet: `buddy open --raise`, as Enter in `buddy watch`, and what to show of its answer.
//!
//! A second click within a minute passes the `id` of the last answer with `--after`, so that it moves on to the next
//! session that waits, as in the mod. The pet never passes `--from`, because it belongs to no session.

use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::process::{self, Finished};
use crate::text;

/// How long `buddy open --raise` may take: five seconds for the terminal's commands and five for bringing its app
/// to the front, and some to spare. The mod waits ten seconds, without `--raise`.
pub const PATIENCE: Duration = Duration::from_secs(15);
/// How long the last answer counts for `--after`.
pub const AGAIN: Duration = Duration::from_secs(60);
/// Two clicks closer than this are one, so that a double click opens one bottle. `tests/contract/shared.json` holds it for
/// the mod too.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(500);
/// The exit code of a wrong option. A `buddy` from before `--raise` answers with it.
const USAGE: i32 = 2;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Answer {
    Opened(Shown),
    Waiting(Shown),
    Nothing {
        #[serde(default)]
        working: u64,
    },
    /// Only to `--finished`.
    OpenedFinished {
        opened: u64,
        waiting: u64,
        #[serde(default)]
        xp: u64,
    },
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Shown {
    pub id: Option<String>,
    pub lines: Vec<String>,
    /// The notes that show with it, the oldest first.
    #[serde(default)]
    pub notes: Vec<String>,
    pub jump: String,
    pub terminal: Option<String>,
    #[serde(default)]
    pub inferred: bool,
    /// Whether the terminal came to the front, which it may although the jump failed.
    #[serde(default)]
    pub raised: bool,
    /// The app the session runs in, if `buddy` cannot find its pane there.
    #[serde(default)]
    pub app: Option<String>,
    /// What the opening earned. An older `buddy` does not say it.
    #[serde(default)]
    pub xp: u64,
}

#[derive(Deserialize)]
struct Versioned {
    v: u64,
}

/// Reads one answer of version 1.
pub fn parse(answer: &[u8]) -> Option<Answer> {
    let versioned: Versioned = serde_json::from_slice(answer).ok()?;
    if versioned.v != 1 {
        return None;
    }
    serde_json::from_slice(answer).ok()
}

impl Answer {
    /// Whether the user looks at the terminal now, and either at the right place or in an app where Buddy never knows it.
    /// After a jump that failed, the terminal may be in front too, but at another place, and the user has to hear why.
    pub fn brought_the_terminal(&self) -> bool {
        match self {
            Self::Opened(shown) | Self::Waiting(shown) => {
                shown.jump == "done" || (shown.jump == "unknown" && shown.raised)
            }
            Self::Nothing { .. } | Self::OpenedFinished { .. } => false,
        }
    }
}

/// What the bubble shows after a click.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Outcome {
    /// The text of the bottle from complete to shortest. Empty if there was none.
    pub lines: Vec<String>,
    /// What the user noted for this session, the oldest first. Only the bubble shows it.
    pub notes: Vec<String>,
    /// A line about the jump or about what to do, if any.
    pub note: Option<String>,
    /// The XP that rises from the pet, if any.
    pub xp: u64,
    /// The user looks at the terminal by now. While the pet is hidden, no window then comes in front of it with the note.
    #[serde(skip)]
    pub is_there: bool,
}

impl Outcome {
    pub fn note(note: &str) -> Self {
        Self {
            note: Some(note.into()),
            ..Self::default()
        }
    }
}

/// What to tell about an answer. A jump that failed says what each terminal needs. Buddy never changes the settings
/// of a terminal itself, cmux's Automation mode included.
pub fn outcome(answer: &Answer) -> Outcome {
    let shown = match answer {
        Answer::Opened(shown) | Answer::Waiting(shown) => shown,
        Answer::Nothing { working: 0 } => return Outcome::note("Nobody waits for you"),
        Answer::Nothing { working } => {
            return Outcome::note(&format!("Nobody waits for you · {working} working"));
        }
        Answer::OpenedFinished { opened: 0, .. } => {
            return Outcome::note("No finished bottle is left");
        }
        Answer::OpenedFinished {
            opened,
            waiting,
            xp,
        } => {
            let opened = match opened {
                1 => "Opened 1 bottle".into(),
                _ => format!("Opened {opened} bottles"),
            };
            let text = match waiting {
                0 => opened,
                1 => format!("{opened} · 1 still waits"),
                _ => format!("{opened} · {waiting} still wait"),
            };
            return Outcome {
                lines: vec![text],
                xp: *xp,
                ..Outcome::default()
            };
        }
    };
    let note = match (shown.jump.as_str(), shown.terminal.as_deref()) {
        ("elsewhere", _) => Some("On another device".into()),
        ("unknown", _) => Some(match shown.app.as_deref().and_then(text::name) {
            Some(app) if shown.raised => format!(
                "{app} is in front now. Buddy cannot pick the tab there, so look for this session yourself."
            ),
            Some(app) => format!("It ran in {app}, which did not come to the front. Is it still open?"),
            None => "Buddy does not know its pane".into(),
        }),
        ("failed", Some("rex")) => {
            Some("Rex did not bring its pane to the front. Is Remote Control on in its settings? With several Rex apps, set rex_client in the settings.".into())
        }
        ("failed", Some("cmux")) => Some(
            "cmux refused the jump from outside its terminals. Its Automation mode in Settings > Automation allows it, also for every other program of this user, so that is your choice."
                .into(),
        ),
        ("failed", Some("tmux")) => {
            Some("tmux did not switch. Is it installed, and is a terminal attached to its server?".into())
        }
        ("failed", Some("ghostty")) => Some(
            "Ghostty did not bring its window to the front. The jump needs Hyprland, and the session's tab may be closed."
                .into(),
        ),
        ("failed", Some("console")) if shown.raised => Some(
            "This is its window, but Buddy cannot tell the tab. That happens if the tab has a name of its own, or if the session is in a split without the focus."
                .into(),
        ),
        ("failed", Some("console")) => Some(
            "Its window did not come to the front. The tab may be closed, or its terminal runs as administrator."
                .into(),
        ),
        ("failed", Some("apple_terminal")) if shown.raised => Some(
            "Terminal is in front now, but not the tab. macOS may not let Buddy choose it: allow Terminal for Buddy in System Settings > Privacy & Security > Automation, and click again. Or the tab is closed."
                .into(),
        ),
        ("failed", Some("iterm2")) if shown.raised => {
            Some("iTerm2 is in front now, but this session is not open there any more.".into())
        }
        ("failed", Some(terminal @ ("apple_terminal" | "iterm2"))) => {
            let app = if terminal == "iterm2" { "iTerm2" } else { "Terminal" };
            Some(format!("It ran in {app}, which did not come to the front. Is it still open?"))
        }
        ("failed", _) => Some("The jump failed".into()),
        ("done", _) if shown.inferred => Some("guessed pane".into()),
        _ => None,
    };
    Outcome {
        lines: shown
            .lines
            .iter()
            .map(|line| text::clean(line, text::LONGEST_LINE))
            .collect(),
        notes: shown
            .notes
            .iter()
            .map(|note| text::clean(note, text::LONGEST_LINE))
            .filter(|note| !note.is_empty())
            .collect(),
        note,
        xp: shown.xp,
        is_there: false,
    }
}

/// The clicks on the pet and the presses of its key, to tell the second of a double click.
#[derive(Debug, Default)]
pub struct Clicks {
    last: Option<Instant>,
}

impl Clicks {
    /// Takes a click. Whether it counts, and does not belong to the one before it or to the answer of that. The one before
    /// may have been the second of a double click itself, so of clicks in quick succession only the first counts.
    pub fn take(&mut self, now: Instant) -> bool {
        let last = self.last.replace(now);
        last.is_none_or(|last| now.duration_since(last) >= DOUBLE_CLICK)
    }

    /// The last click has its answer now. One right after it means the same bottle, because nobody has read that yet.
    pub fn answered(&mut self, now: Instant) {
        self.last = self.last.max(Some(now));
    }
}

/// Remembers the last answer for `--after`.
#[derive(Debug, Default)]
pub struct Opener {
    last: Option<(String, Instant)>,
}

impl Opener {
    /// The arguments of the next `buddy open`.
    pub fn args(&self, now: Instant, raise: bool) -> Vec<String> {
        let mut args = vec!["open".to_string()];
        if raise {
            args.push("--raise".into());
        }
        if let Some((id, at)) = &self.last
            && now.duration_since(*at) < AGAIN
        {
            args.push(format!("--after={id}"));
        }
        args
    }

    pub fn record(&mut self, answer: &Answer, now: Instant) {
        self.last = match answer {
            Answer::Opened(shown) | Answer::Waiting(shown) => shown.id.clone().map(|id| (id, now)),
            Answer::Nothing { .. } | Answer::OpenedFinished { .. } => None,
        };
    }

    /// Opens the session that the user chose from a list, and never another one if it is gone. Only a `buddy` that
    /// knows `--id` gives a list.
    pub fn open_this(
        &mut self,
        id: &str,
        buddy: &Path,
        env: &[(OsString, OsString)],
    ) -> io::Result<Outcome> {
        let mut command = Command::new(buddy);
        command
            .args(["open", "--raise", &format!("--id={id}")])
            .envs(env.iter().cloned());
        let answer = self.take(&process::run(command, PATIENCE)?)?;
        Ok(match answer {
            // It may also wait for something else now, which is another event.
            Answer::Nothing { .. } => Outcome::note("That session has gone on"),
            answer => Outcome {
                is_there: answer.brought_the_terminal(),
                ..outcome(&answer)
            },
        })
    }

    /// Opens every finished bottle and goes nowhere.
    pub fn open_finished(
        &mut self,
        buddy: &Path,
        env: &[(OsString, OsString)],
    ) -> io::Result<Outcome> {
        let mut command = Command::new(buddy);
        command
            .args(["open", "--finished"])
            .envs(env.iter().cloned());
        let finished = process::run(command, PATIENCE)?;
        if is_usage_error(&finished) {
            return Ok(Outcome::note(
                "This buddy cannot open all bottles at once yet. Update it",
            ));
        }
        self.take(&finished).map(|answer| outcome(&answer))
    }

    /// Runs `buddy open` once. A `buddy` that does not know `--raise` is asked again without it, which only means
    /// that the terminal may stay behind.
    pub fn open(&mut self, buddy: &Path, env: &[(OsString, OsString)]) -> io::Result<Answer> {
        let run = |raise| {
            let mut command = Command::new(buddy);
            command
                .args(self.args(Instant::now(), raise))
                .envs(env.iter().cloned());
            process::run(command, PATIENCE)
        };
        let mut finished = run(true)?;
        if is_usage_error(&finished) {
            finished = run(false)?;
        }
        self.take(&finished)
    }

    /// Reads the answer and remembers it.
    fn take(&mut self, finished: &Finished) -> io::Result<Answer> {
        let answer = parse(&finished.stdout).ok_or_else(|| {
            let code = finished
                .code
                .map_or("a signal".into(), |code| format!("exit code {code}"));
            io::Error::other(format!("buddy open gave no answer ({code})"))
        })?;
        self.record(&answer, Instant::now());
        Ok(answer)
    }
}

fn is_usage_error(finished: &Finished) -> bool {
    finished.code == Some(USAGE) && finished.stdout.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "00000000-0000-4000-8000-0000000000e1";

    fn answer(jump: &str, terminal: Option<&str>) -> Answer {
        Answer::Opened(Shown {
            id: Some(ID.into()),
            lines: vec![
                "claude · web — waiting for you".into(),
                "web — waiting".into(),
            ],
            notes: vec![],
            jump: jump.into(),
            terminal: terminal.map(Into::into),
            inferred: false,
            raised: false,
            app: None,
            xp: 0,
        })
    }

    #[test]
    fn answers_of_buddy_open_are_read() {
        let opened = r#"{"v":1,"type":"opened","id":"00000000-0000-4000-8000-0000000000e1","lines":["claude · web — waiting for you","web — waiting"],"jump":"done","terminal":"rex","raised":true}"#;
        let Some(Answer::Opened(shown)) = parse(opened.as_bytes()) else {
            panic!("{opened}");
        };
        assert!(shown.raised);
        let shown = Shown {
            raised: false,
            ..shown
        };
        assert_eq!(Answer::Opened(shown), answer("done", Some("rex")));
        let nothing = br#"{"v":1,"type":"nothing","working":2}"#;
        assert_eq!(parse(nothing), Some(Answer::Nothing { working: 2 }));
        assert_eq!(parse(br#"{"v":2,"type":"nothing","working":2}"#), None);
        assert_eq!(parse(br#"{"v":1,"type":"later"}"#), None);
    }

    #[test]
    fn a_failed_jump_says_what_the_terminal_needs() {
        let note = |jump, terminal| outcome(&answer(jump, terminal)).note;
        assert_eq!(note("done", Some("rex")), None);
        assert!(
            note("failed", Some("rex"))
                .unwrap()
                .contains("Remote Control")
        );
        assert!(
            note("failed", Some("cmux"))
                .unwrap()
                .contains("Automation mode")
        );
        assert!(note("failed", Some("tmux")).unwrap().contains("tmux"));
        assert!(
            note("failed", Some("ghostty"))
                .unwrap()
                .contains("Hyprland")
        );
        assert!(note("failed", Some("console")).unwrap().contains("closed"));
        let failed = r#"{"v":1,"type":"waiting","lines":[],"jump":"failed","terminal":"console","raised":true}"#;
        let only_the_window = outcome(&parse(failed.as_bytes()).unwrap());
        assert!(
            only_the_window
                .note
                .unwrap()
                .contains("cannot tell the tab")
        );
        // The app came to the front without the tab.
        let only_the_app = |terminal| {
            let answer = format!(
                r#"{{"v":1,"type":"waiting","lines":[],"jump":"failed","terminal":"{terminal}","raised":true}}"#
            );
            outcome(&parse(answer.as_bytes()).unwrap()).note.unwrap()
        };
        assert!(only_the_app("apple_terminal").contains("Privacy & Security > Automation"));
        assert!(only_the_app("iterm2").starts_with("iTerm2 is in front now, but"));
        assert!(
            note("failed", Some("apple_terminal"))
                .unwrap()
                .starts_with("It ran in Terminal,")
        );
        assert!(
            note("failed", Some("iterm2"))
                .unwrap()
                .starts_with("It ran in iTerm2,")
        );
        assert_eq!(
            note("elsewhere", None).as_deref(),
            Some("On another device")
        );
        assert_eq!(
            note("unknown", None).as_deref(),
            Some("Buddy does not know its pane")
        );
        assert_eq!(outcome(&answer("done", Some("rex"))).lines.len(), 2);
        // Only the app is known. The pet says so and claims no jump.
        let in_wave = |raised| {
            let answer = format!(
                r#"{{"v":1,"type":"waiting","lines":["web"],"jump":"unknown","raised":{raised},"app":"Wave\n"}}"#
            );
            outcome(&parse(answer.as_bytes()).unwrap()).note.unwrap()
        };
        assert!(in_wave(true).starts_with("Wave is in front now. Buddy cannot"));
        assert!(in_wave(false).starts_with("It ran in Wave, which did not"));
        let calm = outcome(&Answer::Nothing { working: 3 });
        assert_eq!(
            calm.note.as_deref(),
            Some("Nobody waits for you · 3 working")
        );
    }

    #[test]
    fn a_click_passes_the_notes_on_and_changes_nothing_else() {
        for kind in ["opened", "waiting"] {
            let outcome = |notes: &str| {
                let answer = format!(
                    r#"{{"v":1,"type":"{kind}","lines":["web · login","web"]{notes},"jump":"elsewhere","xp":5}}"#
                );
                outcome(&parse(answer.as_bytes()).unwrap())
            };
            let without = outcome("");
            assert!(without.notes.is_empty());
            let with = outcome(r#","notes":["check the lock\u001b file"," ","ask"]"#);
            assert_eq!(with.notes, ["check the lock file", "ask"]);
            let rest = Outcome {
                notes: vec![],
                ..with
            };
            assert_eq!(rest, without);
        }
    }

    #[test]
    fn the_terminal_came_after_a_jump_or_when_only_its_app_is_in_front() {
        assert!(answer("done", Some("tmux")).brought_the_terminal());
        assert!(!answer("failed", Some("rex")).brought_the_terminal());
        assert!(!answer("elsewhere", None).brought_the_terminal());
        assert!(!Answer::Nothing { working: 1 }.brought_the_terminal());
        let app =
            r#"{"v":1,"type":"waiting","lines":[],"jump":"unknown","raised":true,"app":"Wave"}"#;
        assert!(parse(app.as_bytes()).unwrap().brought_the_terminal());
        let refused = r#"{"v":1,"type":"waiting","lines":[],"jump":"failed","raised":true,"terminal":"cmux"}"#;
        assert!(!parse(refused.as_bytes()).unwrap().brought_the_terminal());
    }

    #[test]
    fn a_click_right_after_the_answer_means_the_same_bottle() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clicks = Clicks::default();
        assert!(clicks.take(at(0)));
        clicks.answered(at(2_000));
        assert!(!clicks.take(at(2_499)));
        // Another thread may have noted a later one meanwhile.
        clicks.answered(at(2_100));
        assert!(!clicks.take(at(2_998)));
        assert!(!clicks.take(at(2_900)));
        assert!(clicks.take(at(3_400)));
    }

    #[test]
    fn a_second_click_within_a_minute_moves_on() {
        let start = Instant::now();
        let mut opener = Opener::default();
        assert_eq!(opener.args(start, true), ["open", "--raise"]);
        opener.record(&answer("done", Some("rex")), start);
        let after = format!("--after={ID}");
        assert_eq!(
            opener.args(start + Duration::from_secs(59), true),
            ["open", "--raise", &after]
        );
        assert_eq!(opener.args(start + AGAIN, true), ["open", "--raise"]);
        assert_eq!(opener.args(start, false), ["open", &after]);
        opener.record(&Answer::Nothing { working: 0 }, start);
        assert_eq!(opener.args(start, true), ["open", "--raise"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_buddy_without_raise_is_asked_again_without_it() {
        let dir = tempfile::tempdir().unwrap();
        let buddy = dir.path().join("buddy");
        let calls = dir.path().join("calls");
        let script = format!(
            "#!/bin/sh\necho \"$*\" >>'{}'\ncase \"$*\" in *--raise*) exit 2;; esac\n\
             echo '{{\"v\":1,\"type\":\"nothing\",\"working\":0}}'\n",
            calls.display()
        );
        process::write_script(&buddy, &script);
        let answer = Opener::default().open(&buddy, &[]).unwrap();
        assert_eq!(answer, Answer::Nothing { working: 0 });
        assert_eq!(
            std::fs::read_to_string(calls).unwrap(),
            "open --raise\nopen\n"
        );
    }

    #[test]
    fn what_was_earned_is_passed_on_and_nothing_with_an_older_buddy() {
        let xp = |answer: &str| outcome(&parse(answer.as_bytes()).unwrap()).xp;
        for kind in [
            r#""opened","lines":["web"],"jump":"unknown""#,
            r#""opened_finished","opened":3,"waiting":0"#,
        ] {
            assert_eq!(xp(&format!(r#"{{"v":1,"type":{kind},"xp":15}}"#)), 15);
            assert_eq!(xp(&format!(r#"{{"v":1,"type":{kind}}}"#)), 0);
        }
    }

    #[test]
    fn opening_all_says_how_many_and_who_still_waits() {
        let none = Answer::OpenedFinished {
            opened: 0,
            waiting: 1,
            xp: 0,
        };
        let none = outcome(&none).note;
        assert_eq!(none.as_deref(), Some("No finished bottle is left"));
        for (opened, waiting, text) in [
            (1, 0, "Opened 1 bottle"),
            (1, 1, "Opened 1 bottle · 1 still waits"),
            (7, 2, "Opened 7 bottles · 2 still wait"),
        ] {
            let answer = format!(
                r#"{{"v":1,"type":"opened_finished","opened":{opened},"waiting":{waiting}}}"#
            );
            let outcome = outcome(&parse(answer.as_bytes()).unwrap());
            // No note, so that no window tells it while the pet is hidden. The item in the menu turns gray.
            assert_eq!((outcome.lines, outcome.note), (vec![text.into()], None));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_buddy_that_cannot_open_all_is_told_and_opens_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let buddy = dir.path().join("buddy");
        let calls = dir.path().join("calls");
        let script = format!("#!/bin/sh\necho \"$*\" >>'{}'\nexit 2\n", calls.display());
        process::write_script(&buddy, &script);
        let outcome = Opener::default().open_finished(&buddy, &[]).unwrap();
        assert!(outcome.note.unwrap().contains("Update it"));
        assert_eq!(std::fs::read_to_string(calls).unwrap(), "open --finished\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_chosen_session_that_is_gone_opens_no_other() {
        let dir = tempfile::tempdir().unwrap();
        let buddy = dir.path().join("buddy");
        let script = r#"#!/bin/sh
case "$*" in
"open --raise --id=here") echo '{"v":1,"type":"waiting","id":"here","lines":["web"],"jump":"done","terminal":"rex"}' ;;
"open --raise --id=gone") echo '{"v":1,"type":"nothing","working":2}' ;;
*) exit 2 ;;
esac
"#;
        process::write_script(&buddy, script);
        let mut opener = Opener::default();
        let outcome = opener.open_this("here", &buddy, &[]).unwrap();
        assert!(outcome.is_there);
        assert_eq!((outcome.lines, outcome.note), (vec!["web".into()], None));
        // A click on the pet then moves on from there.
        let args = opener.args(Instant::now(), true);
        assert_eq!(args, ["open", "--raise", "--after=here"]);
        let outcome = opener.open_this("gone", &buddy, &[]).unwrap();
        assert_eq!(outcome.note.as_deref(), Some("That session has gone on"));
    }
}
