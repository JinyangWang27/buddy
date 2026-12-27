//! What `buddy status --json` says about the Buddy, for the menu: its name, which pet is drawn and the data
//! directory. The pet shows the data directory the CLI reports instead of working it out itself.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::look::{Look, Looks};
use crate::text;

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

#[cfg(test)]
mod tests {
    use super::*;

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
