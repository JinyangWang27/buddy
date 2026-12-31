//! The file that notes are added to, and which one it is on this device. Also what is kept of the notes that belong to a
//! session.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{self, Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::base::files::{create_private_dir, dead_link, for_user_only, read_plain_if_any};
use crate::events::{MOST_NOTES, SessionNote, keep};

use super::{Store, entries, take_away};

/// Longest file with the choice in bytes, far more than any path needs.
const LONGEST_CHOICE: u64 = 16 * 1024;
/// How much of the end of the file is read, to find the last heading.
const TAIL: u64 = 64 * 1024;
/// Longest name of the file in characters.
const LONGEST_NAME: usize = 64;
/// Longest file with the notes of sessions, far more than all that are kept need.
const LONGEST_KEPT: u64 = 1024 * 1024;
/// How long a note for a session waits for another one.
const PATIENCE: Duration = Duration::from_secs(1);
/// The folder and the file if none is chosen.
const FOLDER: &str = "notes";
const NAME: &str = "Buddy.md";

/// What `buddy notes` chose for this device. What is not chosen is `None`.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
// What this version does not know could be about the place, and a note in the wrong one would be missed.
#[serde(deny_unknown_fields)]
pub struct NotesChoice {
    /// A full path.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

impl NotesChoice {
    pub fn file_name(&self) -> &str {
        self.file.as_deref().unwrap_or(NAME)
    }

    fn is_valid(&self) -> bool {
        let is_full = |folder: &PathBuf| folder.is_absolute();
        self.folder.as_ref().is_none_or(is_full)
            && (self.file.as_deref()).is_none_or(|name| parse_file_name(name).is_ok())
    }
}

/// The name of a file for notes, or what is wrong with it.
pub fn parse_file_name(name: &str) -> Result<String, &'static str> {
    if name.chars().count() > LONGEST_NAME {
        return Err("expected at most 64 characters");
    }
    if !name.ends_with(".md") || name.starts_with('.') {
        return Err("expected a name that ends in .md and does not begin with a dot");
    }
    if name.contains(|c: char| c == '/' || c == '\\' || c.is_control()) {
        return Err("slashes, backslashes and control characters are not allowed");
    }
    Ok(name.into())
}

impl Store {
    fn notes_choice_file(&self) -> PathBuf {
        self.home.join("notes.json")
    }

    /// What `choose_notes` kept. Fails if nobody can know what was chosen.
    pub fn notes_choice(&self) -> io::Result<NotesChoice> {
        let unused = |why: &str| io::Error::other(format!("notes.json not used: {why}"));
        let file = read_plain_if_any(&self.notes_choice_file(), LONGEST_CHOICE)
            .map_err(|e| unused(&e.to_string()))?;
        let Some(file) = file else {
            return Ok(NotesChoice::default());
        };
        serde_json::from_slice(&file)
            .ok()
            .filter(NotesChoice::is_valid)
            .ok_or_else(|| unused("it is damaged, or a newer version of Buddy wrote it"))
    }

    /// Remembers where notes go on this device. It stays outside `events/`.
    pub fn choose_notes(&self, choice: &NotesChoice) -> io::Result<()> {
        self.replace_unlocked(&self.notes_choice_file(), &serde_json::to_vec(choice)?)
            .map_err(not_replaced)
    }

    pub fn forget_notes_choice(&self) -> io::Result<()> {
        take_away(&self.notes_choice_file()).map_err(not_replaced)
    }

    /// Where notes go with this choice, as a full path. Whether anything is there does not matter.
    pub fn notes_path(&self, choice: &NotesChoice) -> io::Result<PathBuf> {
        let folder = match &choice.folder {
            Some(folder) => folder.clone(),
            None => self.absolute_home()?.join(FOLDER),
        };
        Ok(folder.join(choice.file_name()))
    }

    /// The full path of a folder that may be chosen for notes, or why it may not. Links in it stay as they are.
    pub fn notes_folder(&self, folder: &Path) -> io::Result<PathBuf> {
        let refused = |why: &str| io::Error::other(format!("the folder {folder:?} {why}"));
        let real = fs::canonicalize(folder).map_err(|e| match e.kind() {
            ErrorKind::NotFound => refused("is not there"),
            _ => refused(&format!("cannot be used: {e}")),
        })?;
        if !real.is_dir() {
            return Err(refused("is no folder"));
        }
        if self.is_in_logs(&real)? || self.is_in_home(&real)? {
            return Err(refused("leads into the data directory"));
        }
        let full = path::absolute(folder)?;
        if full.to_str().is_none() {
            return Err(refused("has a path that is not valid UTF-8"));
        }
        Ok(full)
    }

    /// Adds a note to the end of the file, in one write. `entry` gets what the file ends with, from the start of a line
    /// if there is one, and returns what to add. The error is `WriteZero` if only a part of it was written.
    pub fn add_note(
        &self,
        choice: &NotesChoice,
        entry: impl FnOnce(&[u8]) -> String,
    ) -> io::Result<()> {
        let path = self.notes_path(choice)?;
        self.add_to(&path, choice.folder.is_none(), entry)
            .map_err(|e| io::Error::new(e.kind(), format!("cannot write {path:?}: {e}")))
    }

    fn add_to(
        &self,
        path: &Path,
        is_default_folder: bool,
        entry: impl FnOnce(&[u8]) -> String,
    ) -> io::Result<()> {
        // A folder that the user chose is never created, because its disk may only be away.
        if is_default_folder {
            self.prepare_home()?;
            create_private_dir(&self.home.join(FOLDER))?;
        }
        let mut file = open_plain(&self.real_file(path)?)?;
        let entry = entry(&end_of(&mut file)?);
        // One write in append mode keeps two notes at once whole.
        if file.write(entry.as_bytes())? != entry.len() {
            let text = "there was room for only a part of the note";
            return Err(io::Error::new(ErrorKind::WriteZero, text));
        }
        Ok(())
    }

    fn session_notes_file(&self) -> PathBuf {
        self.home.join("session-notes.json")
    }

    /// What is kept of the notes of sessions, the latest last. A file that cannot be read counts as empty. Views ask
    /// again and again, so nothing here can block.
    pub fn session_notes(&self) -> Vec<SessionNote> {
        self.read_session_notes().unwrap_or_default()
    }

    /// The same, but fails if the file is longer than any that Buddy writes, or something else than a plain file. Then
    /// it is somebody else's, and must not be replaced. What is damaged counts as empty here too.
    /// Of more notes than Buddy keeps, only the latest count, or the line of a stream could get too long for its readers.
    fn read_session_notes(&self) -> io::Result<Vec<SessionNote>> {
        let file = read_plain_if_any(&self.session_notes_file(), LONGEST_KEPT)
            .map_err(|e| io::Error::other(format!("session-notes.json not used: {e}")))?;
        let mut notes: Vec<SessionNote> = entries(&file.unwrap_or_default());
        notes.drain(..notes.len().saturating_sub(MOST_NOTES));
        Ok(notes)
    }

    /// Keeps a note for its session. It stays outside `events/`. `now` is for those that are too old.
    pub fn keep_session_note(&self, note: SessionNote, now: u64) -> io::Result<()> {
        self.prepare_home()?;
        self.change_session_notes(|notes| keep(notes, note, now))
    }

    /// Takes out all notes of a session and returns them.
    pub fn take_session_notes(&self, host: &str, session: &str) -> io::Result<Vec<SessionNote>> {
        // Without any, nothing is written, not even a lock.
        if !(self.read_session_notes()?.iter()).any(|note| note.is_of(host, session)) {
            return Ok(Vec::new());
        }
        self.change_session_notes(|notes| {
            notes
                .extract_if(.., |note| note.is_of(host, session))
                .collect()
        })
    }

    /// Holds the lock from reading the file until it is replaced, so that two notes at once are both kept.
    fn change_session_notes<T>(
        &self,
        change: impl FnOnce(&mut Vec<SessionNote>) -> T,
    ) -> io::Result<T> {
        let busy = "another `buddy note` holds it";
        let _lock = self
            .lock("session-notes.lock", busy, PATIENCE)
            .map_err(|e| io::Error::other(format!("session-notes.lock not used: {e}")))?;
        let mut notes = self.read_session_notes()?;
        let changed = change(&mut notes);
        self.replace_private(&self.session_notes_file(), &serde_json::to_vec(&notes)?)
            .map_err(|e| io::Error::other(format!("cannot replace session-notes.json: {e}")))?;
        Ok(changed)
    }

    /// The file without any link in its path, whether or not it is there yet. Refuses one that lies in the data
    /// directory, unless that is in the default folder: the folder or the file may have become a link to what syncs.
    fn real_file(&self, path: &Path) -> io::Result<PathBuf> {
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(io::Error::other("it is no plain file"));
        };
        let folder = fs::canonicalize(folder).map_err(|e| match e.kind() {
            ErrorKind::NotFound => io::Error::other("the folder is not there"),
            _ => e,
        })?;
        let file = folder.join(name);
        let file = match real(&file)? {
            Some(file) => file,
            None => match dead_link(&file) {
                Some(e) => return Err(e),
                None => file,
            },
        };
        let is_own = || {
            let home = real(&self.home)?;
            // Without following it, because `notes` itself may have become such a link.
            Ok::<_, io::Error>(home.is_some_and(|home| file.starts_with(home.join(FOLDER))))
        };
        if self.is_in_logs(&file)? || (self.is_in_home(&file)? && !is_own()?) {
            return Err(io::Error::other("it leads into the data directory"));
        }
        Ok(file)
    }

    /// Whether a path without links is in the data directory.
    fn is_in_home(&self, path: &Path) -> io::Result<bool> {
        Ok(real(&self.home)?.is_some_and(|home| path.starts_with(home)))
    }

    /// The same for the folder of the logs, which can be a link to somewhere else.
    fn is_in_logs(&self, path: &Path) -> io::Result<bool> {
        Ok(real(&self.events())?.is_some_and(|events| path.starts_with(events)))
    }
}

/// Most likely there is a folder with that name, which the system calls only a directory.
fn not_replaced(e: io::Error) -> io::Error {
    io::Error::other(format!("cannot replace notes.json: {e}"))
}

/// The path without any link in it, or `None` if nothing is there.
fn real(path: &Path) -> io::Result<Option<PathBuf>> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(Some(path)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Opens a file to add to it, or creates it for the user only. One that is there keeps its permissions.
fn open_plain(path: &Path) -> io::Result<File> {
    let no_file = || io::Error::other("it is no plain file");
    // Opening a pipe could block for ever.
    if fs::metadata(path).is_ok_and(|metadata| !metadata.is_file()) {
        return Err(no_file());
    }
    let mut options = OpenOptions::new();
    for_user_only(options.read(true).append(true).create(true));
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        use rustix::fs::OFlags;
        // Something else may take its place meanwhile.
        let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
        options.custom_flags(flags.bits().cast_signed());
    }
    let file = options.open(path)?;
    if !file.metadata()?.is_file() {
        return Err(no_file());
    }
    Ok(file)
}

/// The last lines of a file. The first of them is whole, unless it alone is longer than what is read.
fn end_of(file: &mut File) -> io::Result<Vec<u8>> {
    // One byte more tells whether a line starts right at the limit.
    let start = file.metadata()?.len().saturating_sub(TAIL + 1);
    file.seek(SeekFrom::Start(start))?;
    let mut end = Vec::new();
    file.read_to_end(&mut end)?;
    if start > 0
        && let Some(i) = end.iter().position(|&b| b == b'\n')
    {
        end.drain(..=i);
    }
    Ok(end)
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn the_name_of_the_file_is_taken_or_refused() {
        let long = |length: usize| "x".repeat(length - 3) + ".md";
        for name in ["Chat.md", "two words.md", "a.b.md", "日記.md", &long(64)] {
            assert_eq!(parse_file_name(name), Ok(name.into()));
        }
        for name in [
            "",
            "Chat",
            "Chat.txt",
            ".md",
            ".Chat.md",
            "a/b.md",
            "../b.md",
            "a\\b.md",
            "a\nb.md",
            "a\u{1b}.md",
            &long(65),
        ] {
            assert!(parse_file_name(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn the_end_of_a_file_begins_with_a_whole_line() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("a.md");
        let limit = usize::try_from(TAIL).unwrap();
        let read = |content: &str| {
            fs::write(&path, content).unwrap();
            String::from_utf8(end_of(&mut File::open(&path).unwrap()).unwrap()).unwrap()
        };
        assert_eq!(read(""), "");
        assert_eq!(read("a\nb"), "a\nb");
        // All of it fits, or the last line does exactly, or misses it by a byte.
        let line = "x".repeat(limit);
        assert_eq!(read(&line), line);
        assert_eq!(read(&format!("first\n{line}")), line);
        assert_eq!(read(&format!("first\n{line}y\nlast")), "last");
        // A line that is too long has no start, but still no end either.
        assert_eq!(read(&format!("first\n{line}yy")).len(), limit + 1);
        assert_eq!(read(&format!("first\n{line}yy\n")), "");
    }
}
