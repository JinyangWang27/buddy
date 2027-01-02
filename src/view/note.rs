//! The commands `buddy note`, which adds a note to a Markdown file, and `buddy notes`, which says and sets where that is,
//! and for which folders and sessions one can be taken.
//! With `--session`, a note is also kept for that session, so that it comes back with its bottles. Nothing here writes
//! an event or asks for a sync.

mod entry;
mod folders;
mod sessions;

use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

use clap::Args;

use crate::agent::Agent;
use crate::base::stdio::say;
use crate::base::text::clean;
use crate::base::time;
use crate::events::{Notes, SessionNote};
use crate::store::{NotesChoice, Store, parse_file_name};

use super::local_time::moment;

/// Longest text of a note in bytes, as it was given.
const LONGEST: usize = 8192;
/// A session of which neither the folder nor the name is known.
const NAMELESS: &str = "this session";

/// Adds one note. It can be for a folder, or for the Claude Code session with this ID, and is kept for that. `words` are
/// those of the command line.
pub fn take(words: &[OsString], session: Option<&str>, folder: Option<&Path>) -> io::Result<()> {
    let text = entry::plain(&given(words)?);
    if text.is_empty() {
        return Err(nothing());
    }
    let store = Store::open().map_err(|e| not_noted(&e, &text))?;
    let folder = folder.map(|folder| folders::called(&store, folder));
    let folder = folder.transpose().map_err(|e| not_noted(&e, &text))?;
    let place = session.and_then(|session| place(&store, session));
    let now = time::now();
    let origin = (folder.as_ref().map(|folder| format!("for {folder}")))
        .or_else(|| place.as_ref().map(|place| format!("from {place}")));
    let file = write(&store, &text, origin.as_deref(), now).map_err(|e| not_noted(&e, &text))?;
    let kept = session.map(|session| {
        let note = SessionNote::new(Agent::WITH_MOD.name(), session, now, &text);
        store.keep_session_note(note, now)
    });
    let end = match kept {
        Some(Ok(())) => format!(
            " It comes back with the next bottle of {}.",
            place.as_deref().unwrap_or(NAMELESS)
        ),
        // The note is in the file all the same, so this is no failure.
        Some(Err(e)) => {
            let why = "it does not come back with its session";
            let _ = writeln!(io::stderr(), "buddy note: {why}: {e}");
            String::new()
        }
        None => folder.map_or_else(String::new, |folder| {
            format!(" It is for the folder {folder}.")
        }),
    };
    say(&format!("Noted in {file}.{end}"))
}

fn not_noted(e: &io::Error, text: &str) -> io::Error {
    let what = match e.kind() {
        // The disk is full.
        ErrorKind::WriteZero => "That part is in the file",
        _ => "Nothing was noted",
    };
    io::Error::other(format!("{e}. {what}. The text was:\n{text}"))
}

/// Ends all notes of the Claude Code session with this ID. The Markdown file stays as it is.
pub fn end_all(session: &str) -> io::Result<()> {
    let store = Store::open()?;
    let host = Agent::WITH_MOD.name();
    let notes = store.take_session_notes(host, session)?;
    let mut reader = store.reader();
    reader.poll();
    // Without an ID, this device has no event that could have ended one.
    let device = store.known_device().unwrap_or_default();
    let notes = Notes::fold(notes, reader.logs(), &device);
    let count = notes.of(host, session, time::now()).count();
    let place = place(&store, session);
    let name = place.as_deref().unwrap_or(NAMELESS);
    say(&match count {
        0 if place.is_none() => "This session has no notes.".into(),
        0 => format!("{name} has no notes."),
        1 => format!("1 note of {name} is done. It stays in your file."),
        _ => format!("{count} notes of {name} are done. They stay in your file."),
    })
}

fn nothing() -> io::Error {
    io::Error::other("there is nothing to note")
}

/// The text from the command line, else from stdin. A lone `-` stands for stdin, as in many programs.
fn given(words: &[OsString]) -> io::Result<String> {
    let (text, length) = if words.is_empty() || words == ["-"] {
        let stdin = io::stdin();
        // It would seem to hang.
        if stdin.is_terminal() {
            return Err(nothing());
        }
        let mut text = Vec::new();
        stdin.take(LONGEST as u64 + 1).read_to_end(&mut text)?;
        // How much would follow is not known.
        let length = format!("at least {}", text.len());
        (text, length)
    } else {
        let text = words.join(OsStr::new(" ")).into_encoded_bytes();
        let length = text.len().to_string();
        (text, length)
    };
    if text.len() > LONGEST {
        return Err(io::Error::other(format!(
            "the note has {length} bytes, and at most {LONGEST} fit. Nothing was noted"
        )));
    }
    String::from_utf8(text)
        .map_err(|_| io::Error::other("the note is not valid UTF-8. Nothing was noted"))
}

/// Adds the text to the file and returns the name of that.
fn write(store: &Store, text: &str, origin: Option<&str>, now: u64) -> io::Result<String> {
    let choice = store.notes_choice().map_err(choose_again)?;
    let now = moment(now);
    store.add_note(&choice, |end| entry::entry(text, origin, now, end))?;
    Ok(clean(choice.file_name()))
}

/// The folder of a Claude Code session of this device and the name that the user gave it, as in the text of its bottle.
/// Before its first prompt, nothing is known of it.
fn place(store: &Store, session: &str) -> Option<String> {
    let host = Agent::WITH_MOD.name();
    let device = store.own_device()?;
    let event = store.last_state_ever(&device.id, host, session);
    let folder = event.map(|event| event.project);
    let mut names = device.sessions.into_iter();
    let known = names.find(|known| known.host == host && known.session == session);
    called([folder, known.map(|known| known.name)])
}

/// What to call a session with this folder and this name, as far as they are known.
fn called(parts: [Option<String>; 2]) -> Option<String> {
    let parts: Vec<String> = (parts.iter().flatten())
        .filter(|part| !part.is_empty())
        .map(|part| clean(part))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

// No doc comment for the command, because `main` has it.
#[derive(Args)]
pub struct Request {
    /// Add notes to a file in this folder, which has to be there and outside Buddy's data directory.
    #[arg(long, value_name = "PATH")]
    folder: Option<PathBuf>,
    /// Add notes to the file with this name, which ends in `.md`. Without it, `Buddy.md`.
    #[arg(long, value_name = "NAME", value_parser = parse_file_name)]
    file: Option<String>,
    /// Forget the folder and the name, as before the first choice.
    #[arg(long, conflicts_with_all = ["folder", "file"])]
    reset: bool,
    /// Add a folder to the list of those that a note can be for, as with `buddy note --for`. It changes nothing about
    /// where notes go, as `--folder` does. The desktop pet shows the list with the sessions in each folder.
    #[arg(long, value_name = "PATH", conflicts_with_all = ["folder", "file", "reset"])]
    add_folder: Option<PathBuf>,
    /// Take a folder out of that list again. No note and no file is deleted.
    #[arg(long, value_name = "PATH", conflicts_with_all = ["folder", "file", "reset", "add_folder"])]
    remove_folder: Option<PathBuf>,
    /// Print the folders in that list and the Claude Code sessions of this device that a note can be taken for, as JSON
    /// for other programs.
    #[arg(long, conflicts_with_all = ["folder", "file", "reset", "add_folder", "remove_folder"])]
    sessions: bool,
}

/// Says where notes go, after it has set that if the user wants another place, or for what one can be taken.
pub fn settle(request: Request) -> io::Result<()> {
    let store = Store::open()?;
    let Request {
        folder,
        file,
        reset,
        add_folder,
        remove_folder,
        sessions,
    } = request;
    if let Some(folder) = add_folder {
        return folders::add(&store, &folder);
    }
    if let Some(folder) = remove_folder {
        return folders::remove(&store, &folder);
    }
    if sessions {
        return sessions::tell(&store);
    }
    let choice = if reset {
        store.forget_notes_choice()?;
        NotesChoice::default()
    } else if folder.is_some() || file.is_some() {
        let folder = folder.map(|folder| store.notes_folder(&folder)).transpose();
        let folder =
            folder.map_err(|e| io::Error::other(format!("{e}. Notes go where they went")))?;
        // What cannot be read is replaced as a whole.
        let before = store.notes_choice().unwrap_or_default();
        let choice = NotesChoice {
            folder: folder.or(before.folder),
            file: file.or(before.file),
        };
        store.choose_notes(&choice)?;
        choice
    } else {
        let choice = store.notes_choice().map_err(choose_again)?;
        let end = match choice.folder {
            Some(_) => "",
            None => " No folder is chosen on this device.",
        };
        return say(&format!(
            "Notes go to {:?}.{end}",
            store.notes_path(&choice)?
        ));
    };
    say(&format!(
        "Notes go to {:?} from now on. Earlier notes stay where they are.",
        store.notes_path(&choice)?
    ))
}

fn choose_again(e: io::Error) -> io::Error {
    io::Error::other(format!(
        "{e}. Choose again with `buddy notes --folder PATH`, or forget it with `buddy notes --reset`"
    ))
}
