//! The folders that the user may take a note for, and the one in which each session was started. Both are whole paths, so
//! they stay on this device, outside `events/`.

use std::io::{self, ErrorKind};
use std::path::{self, Component, Path, PathBuf};
use std::slice;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::base::files::{read_plain_if_any, real_path, real_paths};
use crate::events::{Added, Event, NoteFolder, SessionFolder, add_folder, remove_folder};

use super::{LONGEST_SESSION, Store};

/// Sessions whose folder is remembered. The one that was heard of first goes first. It comes back with its next event.
const FOLDERS: usize = 200;
/// Longest path in bytes. macOS has no longer ones, and with it, both files stay below their limits even if JSON needs six
/// bytes for each.
const LONGEST_PATH: usize = 1024;
/// Longest file with the list of the user in bytes.
const LONGEST_LIST: u64 = 256 * 1024;
/// How long a change of the list waits for another one.
const PATIENCE: Duration = Duration::from_secs(1);

/// An entry of the list of the user.
#[derive(Serialize, Deserialize)]
// What this version does not know must not get lost when it writes the list anew.
#[serde(deny_unknown_fields)]
struct Listed {
    path: String,
}

/// A folder that the user names, as it is kept: a full path, without links and `..` only if it has such.
fn full(folder: &Path) -> io::Result<PathBuf> {
    let full: PathBuf = path::absolute(folder)?.components().collect();
    match full.components().any(|part| part == Component::ParentDir) {
        true => Ok(real_paths(slice::from_ref(&full)).pop().unwrap_or(full)),
        false => Ok(full),
    }
}

impl Store {
    fn note_folders_file(&self) -> PathBuf {
        self.home.join("note-folders.json")
    }

    /// The list of the user. Fails if nobody can know what is in it. Then it is not replaced either.
    pub fn note_folders(&self) -> io::Result<Vec<NoteFolder>> {
        let unused = |why: &str| io::Error::other(format!("note-folders.json not used: {why}"));
        let file = read_plain_if_any(&self.note_folders_file(), LONGEST_LIST)
            .map_err(|e| unused(&e.to_string()))?;
        let Some(file) = file else {
            return Ok(Vec::new());
        };
        let listed: Option<Vec<Listed>> = serde_json::from_slice(&file).ok();
        let listed = listed.filter(|all| all.iter().all(|one| Path::new(&one.path).is_absolute()));
        let listed =
            listed.ok_or_else(|| unused("it is damaged, or a newer version of Buddy wrote it"))?;
        let paths: Vec<PathBuf> = listed.iter().map(|one| PathBuf::from(&one.path)).collect();
        let folder = |(Listed { path }, real)| NoteFolder { path, real };
        Ok(listed
            .into_iter()
            .zip(real_paths(&paths))
            .map(folder)
            .collect())
    }

    /// A folder that a note can be for, or why it cannot. It has to be there.
    pub fn note_folder(&self, folder: &Path) -> io::Result<NoteFolder> {
        let refused = |why: &str| io::Error::other(format!("the folder {folder:?} {why}"));
        let metadata = folder.metadata().map_err(|e| match e.kind() {
            ErrorKind::NotFound => refused("is not there"),
            _ => refused(&format!("cannot be used: {e}")),
        })?;
        if !metadata.is_dir() {
            return Err(refused("is no folder"));
        }
        let path = full(folder)?;
        let Some(text) = path.to_str() else {
            return Err(refused("has a path that is not valid UTF-8"));
        };
        if text.len() > LONGEST_PATH {
            let why = format!("has a path of more than {LONGEST_PATH} bytes");
            return Err(refused(&why));
        }
        Ok(NoteFolder {
            path: text.into(),
            real: real_path(&path),
        })
    }

    /// The same for one that may be gone. It is only to be looked for in the list. `None` if it cannot be there.
    pub fn sought_folder(folder: &Path) -> Option<NoteFolder> {
        let path = full(folder).ok()?;
        Some(NoteFolder {
            path: path.to_str()?.into(),
            real: real_paths(&[path]).pop()?,
        })
    }

    pub fn add_note_folder(&self, folder: NoteFolder) -> io::Result<Added> {
        self.prepare_home()?;
        self.change_note_folders(|folders| add_folder(folders, folder))
    }

    /// Takes a folder out of the list and returns it, or `None` if it is not there. Then nothing is written.
    pub fn remove_note_folder(&self, folder: &NoteFolder) -> io::Result<Option<NoteFolder>> {
        if !self.note_folders()?.iter().any(|f| f.is_same(folder)) {
            return Ok(None);
        }
        self.change_note_folders(|folders| remove_folder(folders, folder))
    }

    /// Holds the lock from reading the list until it is replaced, so that of two changes at once both count.
    fn change_note_folders<T>(
        &self,
        change: impl FnOnce(&mut Vec<NoteFolder>) -> T,
    ) -> io::Result<T> {
        let busy = "another `buddy notes` holds it";
        let _lock = self
            .lock("note-folders.lock", busy, PATIENCE)
            .map_err(|e| io::Error::other(format!("note-folders.lock not used: {e}")))?;
        let mut folders = self.note_folders()?;
        let before = folders.len();
        let changed = change(&mut folders);
        if folders.len() != before {
            let listed = folders
                .into_iter()
                .map(|NoteFolder { path, .. }| Listed { path });
            let listed = serde_json::to_vec(&listed.collect::<Vec<_>>())?;
            self.replace_private(&self.note_folders_file(), &listed)
                .map_err(|e| io::Error::other(format!("cannot replace note-folders.json: {e}")))?;
        }
        Ok(changed)
    }

    fn session_folders_file(&self) -> PathBuf {
        self.home.join("session-folders.json")
    }

    /// Where the sessions of this device were started, as far as hooks told.
    pub fn session_folders(&self) -> io::Result<Vec<SessionFolder>> {
        self.kept_list(&self.session_folders_file())
    }

    /// Remembers where the session of this event was started. What is not certain counts only if nothing is known.
    /// Mostly, this only reads.
    pub fn record_session_folder(
        &self,
        event: &Event,
        folder: &str,
        is_certain: bool,
        patience: Duration,
    ) -> io::Result<()> {
        let is_fit = Path::new(folder).is_absolute()
            && folder.len() <= LONGEST_PATH
            && event.session.len() <= LONGEST_SESSION;
        let is_known = |folders: &[SessionFolder]| {
            let mut own = folders.iter().filter(|known| known.is_of(event));
            own.any(|known| !is_certain || known.folder == folder)
        };
        if !is_fit || is_known(&self.session_folders()?) {
            return Ok(());
        }
        // Held until the file is replaced, so that hooks of several sessions do not undo each other.
        let busy = "session-folders.lock is busy";
        let _lock = self.lock("session-folders.lock", busy, patience)?;
        let mut folders = self.session_folders()?;
        if is_known(&folders) {
            return Ok(());
        }
        folders.retain(|known| !known.is_of(event));
        folders.push(SessionFolder {
            host: event.host.clone(),
            session: event.session.clone(),
            folder: folder.into(),
        });
        folders.drain(..folders.len().saturating_sub(FOLDERS));
        self.replace_private(&self.session_folders_file(), &serde_json::to_vec(&folders)?)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::LONGEST_OWN;
    use super::super::tests::{PATIENCE, of, store};
    use super::*;

    /// Absolute on every system.
    fn path(name: &str) -> String {
        let root = if cfg!(windows) { "C:/" } else { "/" };
        format!("{root}{name}")
    }

    #[test]
    fn a_session_keeps_the_folder_it_was_started_in() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let record = |session: &str, folder: &str, is_certain| {
            let event = of("claude", session);
            store
                .record_session_folder(&event, folder, is_certain, PATIENCE)
                .unwrap();
        };
        let known = || {
            let folders = store.session_folders().unwrap().into_iter();
            folders.map(|f| (f.session, f.folder)).collect::<Vec<_>>()
        };
        let pair = |session: &str, name: &str| (session.to_string(), path(name));
        record("s", "relative", true);
        record("s", &path(&"x".repeat(LONGEST_PATH)), true);
        assert!(!store.session_folders_file().exists());
        // It was in the first one when it was first heard of, and has moved.
        record("s", &path("web"), false);
        record("s", &path("web/src"), false);
        assert_eq!(known(), [pair("s", "web")]);
        // The agent knows better, and a guess never does.
        record("s", &path("site"), true);
        record("s", &path("web"), false);
        assert_eq!(known(), [pair("s", "site")]);
        record("t", &path("web"), true);
        record("s", &path("docs"), true);
        assert_eq!(known(), [pair("t", "web"), pair("s", "docs")]);
    }

    #[test]
    fn a_folder_that_is_on_record_is_not_written_again() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let event = of("claude", "s");
        let record = || store.record_session_folder(&event, &path("web"), true, Duration::ZERO);
        record().unwrap();
        let lock = store.lock("session-folders.lock", "", PATIENCE).unwrap();
        // It does not even ask for the lock.
        record().unwrap();
        let other = of("claude", "t");
        let busy = store.record_session_folder(&other, &path("web"), true, Duration::ZERO);
        assert_eq!(busy.unwrap_err().kind(), ErrorKind::TimedOut);
        drop(lock);
    }

    #[test]
    fn a_full_record_of_the_longest_folders_can_still_be_read() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        // Each of these takes the most room in JSON.
        let start = path("");
        let folder = format!("{start}{}", "\u{1}".repeat(LONGEST_PATH - start.len()));
        let session = |n: usize| format!("{}{n:03}", "\u{1}".repeat(LONGEST_SESSION - 3));
        let many: Vec<SessionFolder> = (0..FOLDERS)
            .map(|n| SessionFolder {
                host: "claude".into(),
                session: session(n),
                folder: folder.clone(),
            })
            .collect();
        fs::write(
            store.session_folders_file(),
            serde_json::to_vec(&many).unwrap(),
        )
        .unwrap();
        let last = of("claude", &session(FOLDERS));
        store
            .record_session_folder(&last, &folder, true, PATIENCE)
            .unwrap();
        assert!(fs::metadata(store.session_folders_file()).unwrap().len() <= LONGEST_OWN);
        let known = store.session_folders().unwrap();
        assert_eq!(known.len(), FOLDERS);
        assert!(!known.iter().any(|f| f.session == session(0)));
        assert!(known.iter().any(|f| f.is_of(&last)));
    }
}
