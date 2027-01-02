//! The folders that a note can be for: `buddy notes --add-folder` and `--remove-folder`, and which one `buddy note --for`
//! means. Where notes go is something else.

use std::io;
use std::path::Path;

use crate::base::stdio::say;
use crate::events::{Added, MOST_FOLDERS, NoteFolder, called_folders};
use crate::store::Store;

fn unchanged(e: &io::Error) -> io::Error {
    io::Error::other(format!("{e}. The list stays as it is"))
}

pub fn add(store: &Store, folder: &Path) -> io::Result<()> {
    let folder = store.note_folder(folder).map_err(|e| unchanged(&e))?;
    let path = folder.path.clone();
    say(
        &match store.add_note_folder(folder).map_err(|e| unchanged(&e))? {
            Added::New => {
                format!("Notes can be for {path:?} from now on. They still go to the same file.")
            }
            Added::Known(path) => format!("Notes can be for {path:?} already."),
            Added::Full => {
                let full = format!("there are {MOST_FOLDERS} folders in the list, and no more fit");
                return Err(unchanged(&io::Error::other(full)));
            }
        },
    )
}

/// The folder may be gone from the disk.
pub fn remove(store: &Store, folder: &Path) -> io::Result<()> {
    let gone = match Store::sought_folder(folder) {
        Some(sought) => store
            .remove_note_folder(&sought)
            .map_err(|e| unchanged(&e))?,
        None => None,
    };
    say(&match gone {
        Some(NoteFolder { path, .. }) => {
            format!("{path:?} is no longer in the list. No note and no file was deleted.")
        }
        None => format!("{folder:?} is not in the list."),
    })
}

/// What to call the folder that a note is for. It does not have to be in the list of the user, but then it has to be
/// there, or a misspelled one would go unnoticed. One in the list may be on a disk that is away.
pub fn called(store: &Store, folder: &Path) -> io::Result<String> {
    // A list that cannot be read costs the note nothing but the longer name.
    let mut folders = store.note_folders().unwrap_or_default();
    let sought = Store::sought_folder(folder);
    let listed = sought.and_then(|sought| folders.iter().position(|f| f.is_same(&sought)));
    let path = match listed {
        Some(place) => folders[place].path.clone(),
        None => {
            let folder = store.note_folder(folder)?;
            let path = folder.path.clone();
            folders.push(folder);
            path
        }
    };
    let mut called = called_folders(folders).into_iter();
    let own = called.find(|(_, folder)| folder.path == path);
    Ok(own.map_or(path, |(name, _)| name))
}
