//! The commands `buddy note`, which adds a note to a Markdown file, and `buddy notes`, which says and sets where that is.
//! Nothing here writes an event or asks for a sync.

mod entry;

use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind, IsTerminal, Read};
use std::path::PathBuf;

use clap::Args;

use crate::agent::Agent;
use crate::base::stdio::say;
use crate::base::text::clean;
use crate::base::time;
use crate::store::{NotesChoice, Store, parse_file_name};

use super::local_time::moment;

/// Longest text of a note in bytes, as it was given.
const LONGEST: usize = 8192;

/// Adds one note, for the Claude Code session with this ID if there is one. `words` are those of the command line.
pub fn take(words: &[OsString], session: Option<&str>) -> io::Result<()> {
    let text = entry::plain(&given(words)?);
    if text.is_empty() {
        return Err(nothing());
    }
    let (file, place) = write(&text, session).map_err(|e| {
        let what = match e.kind() {
            // The disk is full.
            ErrorKind::WriteZero => "That part is in the file",
            _ => "Nothing was noted",
        };
        io::Error::other(format!("{e}. {what}. The text was:\n{text}"))
    })?;
    let session = session.map(|_| place.as_deref().unwrap_or("this session"));
    let end = session.map(|name| format!(" for {name}"));
    say(&format!("Noted in {file}{}.", end.unwrap_or_default()))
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

/// Returns the name of the file, and what the session is called if anything is known of it.
fn write(text: &str, session: Option<&str>) -> io::Result<(String, Option<String>)> {
    let store = Store::open()?;
    let choice = store.notes_choice().map_err(choose_again)?;
    let place = session.and_then(|session| place(&store, session));
    let now = moment(time::now());
    store.add_note(&choice, |end| {
        entry::entry(text, place.as_deref(), now, end)
    })?;
    Ok((clean(choice.file_name()), place))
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
    let parts = [folder, known.map(|known| known.name)];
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
}

/// Says where notes go, after it has set that if the user wants another place.
pub fn settle(request: Request) -> io::Result<()> {
    let store = Store::open()?;
    let Request {
        folder,
        file,
        reset,
    } = request;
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
