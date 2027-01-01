//! What `buddy status --json` says about the Buddy, for the menu: its name, which pet is drawn and the data
//! directory. The pet shows the data directory the CLI reports instead of working it out itself.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::form::Forms;
use crate::look::{Look, Looks};
use crate::text;

/// How soon the cursor may have `buddy status` asked again.
pub const SOON: Duration = Duration::from_secs(2);
/// How often it is asked anyway: nothing tells that the menu at the icon opens, in Linux not even the cursor, and the
/// line about the limits of Claude Code tells its age.
pub const ANYWAY: Duration = Duration::from_secs(60);

#[derive(Debug, Default, PartialEq)]
pub struct Status {
    pub name: Option<String>,
    pub species: Option<String>,
    /// The ID of the user's own pet that is drawn.
    pub drawn: Option<String>,
    /// Why a species is drawn although the data directory holds pets of the user's own.
    pub why_not: Option<String>,
    /// What the pet can look like. `None` from a CLI that does not report it yet, or in a way this app does not know.
    pub looks: Option<Looks>,
    /// Whether there are effects around the pet. `None` from a CLI that has no switch for them yet.
    pub effects: Option<bool>,
    /// The forms there are and which one was chosen. `None` from a CLI that lets nobody choose yet.
    pub forms: Option<Forms>,
    /// The line about the limits of Claude Code. `None` if the CLI knows nothing about them.
    pub usage: Option<String>,
    /// `None` from a CLI that does not report it yet.
    pub data_directory: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Answer {
    v: u64,
    buddy: Option<Identity>,
    own_pet: Option<OwnPet>,
    looks: Option<Value>,
    forms: Option<Value>,
    usage: Option<Value>,
    data_directory: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Identity {
    name: String,
    species: String,
}

#[derive(Deserialize)]
struct OwnPet {
    drawn: Option<String>,
    why_not: Option<String>,
}

/// Reads the answer. `None` if it is not one of version 1.
pub fn parse(answer: &[u8]) -> Option<Status> {
    let answer: Answer = serde_json::from_slice(answer).ok()?;
    if answer.v != 1 {
        return None;
    }
    let (name, species) = match answer.buddy {
        Some(buddy) => (
            text::name(&buddy.name),
            Some(text::clean(&buddy.species, text::LONGEST_NAME)),
        ),
        None => (None, None),
    };
    let (drawn, why_not) = match answer.own_pet {
        Some(pet) => (
            pet.drawn.map(|id| text::clean(&id, 64)),
            pet.why_not.map(|why| text::clean(&why, text::LONGEST_LINE)),
        ),
        None => (None, None),
    };
    Some(Status {
        name,
        species,
        drawn,
        why_not,
        looks: answer
            .looks
            .and_then(|looks| serde_json::from_value(looks).ok()),
        effects: (answer.forms.as_ref()).and_then(|forms| forms["effects"].as_bool()),
        forms: answer.forms.as_ref().and_then(Forms::read),
        usage: answer
            .usage
            .as_ref()
            .and_then(Value::as_str)
            .map(|usage| text::clean(usage, text::LONGEST_LINE)),
        data_directory: answer.data_directory,
    })
}

impl Status {
    /// One line for the menu about what is drawn.
    pub fn drawn_text(&self) -> String {
        // An older CLI only tells which species hatched. `buddy look` may have chosen another one.
        let species = match self.looks.as_ref().map(|looks| &looks.drawn) {
            Some(Look::Species { species }) => Some(text::clean(species, text::LONGEST_NAME)),
            _ => self.species.clone(),
        };
        match (&self.drawn, species) {
            (None, Some(species)) if self.species.is_none() => {
                format!("No Buddy hatched yet, drawn as the {species}")
            }
            (Some(id), _) => format!("Drawn as your own pet {id}"),
            (None, Some(species)) => format!("Drawn as the {species}"),
            (None, None) => "No Buddy hatched yet".into(),
        }
    }
}

/// Whether the data directory holds no event log at all. Then the hooks may write to another one, set by a
/// `BUDDY_HOME` that only the shell has.
pub fn has_no_logs(data_directory: &Path) -> bool {
    let Ok(entries) = fs::read_dir(data_directory.join("events")) else {
        return true;
    };
    !entries.flatten().any(|entry| {
        entry
            .path()
            .extension()
            .is_some_and(|extension| extension == "jsonl")
    })
}

/// A line beside the pet while the data directory holds no logs: no agent is connected, none has started since, or
/// the hooks write to another one. `can_ask_shell` tells whether the menu offers to read `BUDDY_HOME` from the shell.
pub fn hint(data_directory: &Path, can_ask_shell: bool) -> String {
    let advice = if can_ask_shell {
        "choose Read BUDDY_HOME from your shell in the menu"
    } else {
        "set buddy_home in the settings"
    };
    format!(
        "No Buddy data in {} yet. Run buddy connect claude (or the name of your agent), then start it \
         again. If your shell sets BUDDY_HOME, {advice}.",
        data_directory.display()
    )
}

/// When `buddy status` was last asked for the menu.
#[derive(Debug, Default)]
pub struct LastAsked(Option<Instant>);

impl LastAsked {
    /// Whether to ask at `now`, because the last time was at least that long ago. If so, this is the last time.
    pub fn is_due(&mut self, now: Instant, pause: Duration) -> bool {
        let is_due = self.0.is_none_or(|last| now.duration_since(last) >= pause);
        if is_due {
            self.0 = Some(now);
        }
        is_due
    }
}

/// The number of the question whose answer the menu shows. Questions are counted from 1.
#[derive(Debug, Default)]
pub struct Answered(u64);

impl Answered {
    /// Whether the answer to this question may show: not if that to a later one does already.
    pub fn take(&mut self, number: u64) -> bool {
        if number < self.0 {
            return false;
        }
        self.0 = number;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_answer_never_replaces_a_newer_one() {
        let mut answered = Answered::default();
        assert!(answered.take(1));
        // The third was faster than the second.
        assert!(answered.take(3));
        assert!(!answered.take(2));
        // Refused, it has not made room for others that are too late.
        assert!(!answered.take(2));
        assert!(!answered.take(1));
        // One question has one answer, but a second one would count.
        assert!(answered.take(3));
        assert!(answered.take(4));
        assert!(!answered.take(3));
    }

    #[test]
    fn it_is_asked_at_once_and_then_after_a_pause() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut asked = LastAsked::default();
        assert!(asked.is_due(at(0), SOON));
        assert!(!asked.is_due(at(0), SOON));
        assert!(!asked.is_due(at(1_999), SOON));
        // Being told no does not make the pause longer.
        assert!(asked.is_due(at(2_000), SOON));
        // Both pauses count from the same time.
        assert!(!asked.is_due(at(61_999), ANYWAY));
        assert!(asked.is_due(at(62_000), ANYWAY));
        assert!(!asked.is_due(at(63_999), SOON));
        // Another thread may have read the clock before the last one did.
        assert!(!asked.is_due(at(0), SOON));
        assert!(asked.is_due(at(64_000), SOON));
    }

    #[test]
    fn the_hint_names_the_directory_and_what_to_do() {
        let begin = "No Buddy data in /data/buddy yet. Run buddy connect claude (or the name of your agent), then \
                     start it again. If your shell sets BUDDY_HOME, ";
        for (can_ask_shell, advice) in [
            (true, "choose Read BUDDY_HOME from your shell in the menu."),
            (false, "set buddy_home in the settings."),
        ] {
            assert_eq!(
                hint(Path::new("/data/buddy"), can_ask_shell),
                format!("{begin}{advice}")
            );
        }
    }

    #[test]
    fn the_answer_gives_the_name_the_pet_and_the_data_directory() {
        let answer = br#"{"v":1,"buddy":{"id":"x","name":"Levey\u001b","species":"sprout","hatched_at":1,"hatched_on":"desk"},"level":2,"xp":30,"own_pet":{"drawn":null,"why_not":"choose one"},"data_directory":"/Users/pat/Library/Application Support/buddy"}"#;
        let status = parse(answer).unwrap();
        assert_eq!(status.name.as_deref(), Some("Levey"));
        assert_eq!(status.drawn_text(), "Drawn as the sprout");
        assert_eq!(status.why_not.as_deref(), Some("choose one"));
        assert_eq!(
            status.data_directory.as_deref(),
            Some(Path::new("/Users/pat/Library/Application Support/buddy"))
        );
        assert_eq!(status.effects, None);
        let effects = |forms: &str| {
            let answer = format!(r#"{{"v":1,"buddy":null,"forms":{forms}}}"#);
            parse(answer.as_bytes()).unwrap().effects
        };
        assert_eq!(effects(r#"{"all":[],"effects":false}"#), Some(false));
        assert_eq!(effects(r#"{"effects":true}"#), Some(true));
        // One that this app cannot read costs nothing but the switch.
        assert_eq!(effects(r#"{"effects":"dim"}"#), None);
        assert_eq!(effects("[]"), None);
        // An older CLI says nothing about the data directory.
        let older = parse(br#"{"v":1,"buddy":null,"level":1,"xp":0}"#).unwrap();
        assert_eq!(older, Status::default());
        assert_eq!(older.drawn_text(), "No Buddy hatched yet");
        assert_eq!(parse(br#"{"v":2,"buddy":null}"#), None);
        assert_eq!(parse(b"nonsense"), None);
    }

    #[test]
    fn what_is_drawn_is_what_buddy_look_chose_and_not_what_hatched() {
        let answer = |buddy: &str, drawn: &str| {
            let looks = format!(r#"{{"drawn":{drawn},"species":["sprout","dragon"],"pets":[]}}"#);
            let answer = format!(r#"{{"v":1,"buddy":{buddy},"looks":{looks}}}"#);
            parse(answer.as_bytes()).unwrap()
        };
        let levey = r#"{"name":"Levey","species":"sprout"}"#;
        let dragon = r#"{"kind":"species","species":"dragon"}"#;
        assert_eq!(answer(levey, dragon).drawn_text(), "Drawn as the dragon");
        assert_eq!(
            answer("null", dragon).drawn_text(),
            "No Buddy hatched yet, drawn as the dragon"
        );
        // A kind of look that only a newer CLI knows costs nothing but the choice.
        let newer = answer(levey, r#"{"kind":"hat"}"#);
        assert_eq!(newer.looks, None);
        assert_eq!(newer.drawn_text(), "Drawn as the sprout");
    }

    #[test]
    fn a_data_directory_without_logs_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        assert!(has_no_logs(dir.path()));
        fs::create_dir(dir.path().join("events")).unwrap();
        fs::write(dir.path().join("events/notes.txt"), "").unwrap();
        assert!(has_no_logs(dir.path()));
        fs::write(dir.path().join("events/device.jsonl"), "").unwrap();
        assert!(!has_no_logs(dir.path()));
    }
}
