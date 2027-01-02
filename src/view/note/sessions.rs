//! The answer of `buddy notes --sessions`: the folders and the sessions to take a note for, for a list to choose from in
//! another program, such as the window of the desktop pet.

use std::io::{self, ErrorKind, Write};
use std::path::PathBuf;

use serde::Serialize;

use crate::agent::Agent;
use crate::base::files::real_paths;
use crate::base::names::is_id;
use crate::base::stdio::say;
use crate::base::text::cut;
use crate::base::time;
use crate::events::{NoteFolder, OwnDevice, SessionNow, State, called_folders, folder_of};
use crate::store::{self, Gap, Store};

use super::called;

/// Version of the answer. A reader refuses one it does not know.
const VERSION: u32 = 1;
/// As in the stream: a list to choose from is of no use if it is longer. With more, those that are idle the
/// longest are left out first.
const MOST_SESSIONS: usize = 20;
/// Longest folder and longest name in characters. A name has no more anyway.
const LONGEST_PART: usize = 32;
/// Fewest characters of an ID that tell two sessions apart.
const SHORTEST_ID: usize = 4;
/// A session whose event names no folder.
const NAMELESS: &str = "a session";

#[derive(Serialize)]
struct Answer {
    v: u32,
    sessions: Vec<Choice>,
    /// Those that the user added, in the order of their names. Missing if the list cannot be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    folders: Option<Vec<FolderChoice>>,
}

#[derive(Serialize)]
struct FolderChoice {
    /// What `buddy note --for` and `buddy notes --remove-folder` take.
    path: String,
    /// The last part of it, or more if two read alike.
    text: String,
}

#[derive(Serialize)]
struct Choice {
    /// What `buddy note --session` takes.
    id: String,
    /// The folder and the name that the user gave it.
    text: String,
    /// What it does and since when, as text.
    state: String,
    /// The path of the folder in the list that it belongs to, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
}

/// Reads the logs once and writes nothing but the answer. If the log of this device cannot be read, it fails, because a
/// list without sessions means that there are none. What else is missing is only told.
pub fn tell(store: &Store) -> io::Result<()> {
    let own = match store.read_device() {
        Ok(_) => store.own_device(),
        // This device has no session yet.
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => {
            let why = format!("cannot read the ID of this device: {e}");
            return Err(io::Error::new(e.kind(), why));
        }
    };
    let mut reader = store.reader();
    reader.poll();
    let gaps = reader.gaps();
    let is_own = |gap: &Gap| (own.iter()).any(|own| gap.is_of_whole_log(&own.id));
    if let Some(gap) = (gaps.iter()).find(|gap| gap.is_of_all_logs() || is_own(gap)) {
        return Err(io::Error::other(gap.to_string()));
    }
    store::tell_gaps("notes", gaps);
    let state = State::fold(reader.logs());
    let mut sessions = own.map(|own| choices(&own, &state, time::now()));
    let folders = store.note_folders();
    if let Err(e) = &folders {
        let _ = writeln!(io::stderr(), "buddy notes: {e}");
    }
    if let (Some(sessions), Ok(folders)) = (&mut sessions, &folders) {
        put_into(folders, sessions, store);
    }
    let choice = |(text, NoteFolder { path, .. })| FolderChoice { path, text };
    let folders = folders.map(|folders| called_folders(folders).into_iter().map(choice).collect());
    let answer = Answer {
        v: VERSION,
        sessions: sessions.unwrap_or_default(),
        folders: folders.ok(),
    };
    say(&serde_json::to_string(&answer)?)
}

/// Says of each session which folder it belongs to, by the directory it was started in.
fn put_into(folders: &[NoteFolder], sessions: &mut [Choice], store: &Store) {
    if folders.is_empty() {
        return;
    }
    // Without the record, every session is there without a folder.
    let started = store.session_folders().unwrap_or_default();
    let host = Agent::WITH_MOD.name();
    let place = |session: &String| {
        let mut own = started.iter().filter(|one| one.host == host);
        let started = own.find(|one| one.session == *session)?;
        Some(PathBuf::from(&started.folder))
    };
    let (mut known, mut directories) = (Vec::new(), Vec::new());
    for session in sessions {
        if let Some(directory) = place(&session.id) {
            known.push(session);
            directories.push(directory);
        }
    }
    for (session, directory) in known.into_iter().zip(real_paths(&directories)) {
        let folder = folder_of(folders, &directory);
        session.folder = folder.map(|folder| folder.path.clone());
    }
}

fn choices(own: &OwnDevice, state: &State, now: u64) -> Vec<Choice> {
    let sessions = state.sessions_now(now, &own.id, Agent::WITH_MOD.name());
    // `buddy note` would refuse another ID.
    let sessions = (sessions.iter()).filter(|session| is_id(&session.event.session));
    let choice = |session: &SessionNow| {
        let name = own.sessions.iter().find(|name| name.is_of(session.event));
        let parts = [Some(session.folder), name.map(|name| &*name.name)];
        let text = called(parts.map(|part| part.map(|part| cut(part, LONGEST_PART))));
        Choice {
            id: session.event.session.clone(),
            text: text.unwrap_or_else(|| NAMELESS.into()),
            state: session.doing(now),
            folder: None,
        }
    };
    let mut choices: Vec<Choice> = sessions.take(MOST_SESSIONS).map(choice).collect();
    tell_apart(&mut choices);
    choices
}

/// Adds the start of its ID to each session that reads like another one in every way, as two that began to work in one
/// folder in the same minute.
fn tell_apart(choices: &mut [Choice]) {
    let twins = |choice: &Choice| -> Vec<String> {
        let others = choices.iter().filter(|other| {
            other.id != choice.id && other.text == choice.text && other.state == choice.state
        });
        others.map(|other| other.id.clone()).collect()
    };
    let starts: Vec<Option<String>> = (choices.iter())
        .map(|choice| {
            let twins = twins(choice);
            let tells = |length: &usize| {
                let start = &choice.id[..*length];
                twins.iter().all(|twin| !twin.starts_with(start))
            };
            let length = (SHORTEST_ID..choice.id.len()).find(tells);
            (!twins.is_empty()).then(|| choice.id[..length.unwrap_or(choice.id.len())].into())
        })
        .collect();
    for (choice, start) in choices.iter_mut().zip(starts) {
        if let Some(start) = start {
            choice.text = format!("{} · {start}", choice.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sessions_that_read_alike_get_the_start_of_their_ids() {
        let choice = |id: &str, text: &str, state: &str| Choice {
            id: id.into(),
            text: text.into(),
            state: state.into(),
            folder: None,
        };
        let mut choices = [
            choice("12345678-a", "web", "working"),
            choice("12349678-b", "web", "working"),
            choice("99999999-c", "web", "working"),
            choice("88888888-d", "web", "working for 2m"),
            choice("77777777-e", "docs", "working"),
        ];
        tell_apart(&mut choices);
        let texts = choices.map(|choice| choice.text);
        assert_eq!(
            texts,
            ["web · 12345", "web · 12349", "web · 9999", "web", "docs"]
        );
    }
}
