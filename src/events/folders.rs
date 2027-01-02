//! The folders that a note can be for: what the user added to the list, and which session belongs to which of them.
//! `docs/notes.md` describes it.
//!
//! Nothing here looks at the disk. Whoever reads a path resolves its links first.

use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::Event;
use crate::base::text::{clean, cut};

/// Folders in the list of the user.
pub const MOST_FOLDERS: usize = 20;
/// Longest part of a path that shows, in characters, if no more is needed to tell two folders apart.
const LONGEST_PART: usize = 32;

/// Where a session of this device was started. It is never part of an event, because it is a whole path, and events
/// leave the device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionFolder {
    pub host: String,
    pub session: String,
    pub folder: String,
}

impl SessionFolder {
    pub fn is_of(&self, event: &Event) -> bool {
        self.host == event.host && self.session == event.session
    }
}

/// A folder that a note can be for.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteFolder {
    /// As the user gave it, and as it is known to everybody else.
    pub path: String,
    /// The same without links, which tells whether two paths lead to one folder, and what is inside.
    pub real: PathBuf,
}

impl NoteFolder {
    pub fn is_same(&self, other: &Self) -> bool {
        self.path == other.path || self.real == other.real
    }
}

/// What came of a folder that the user wants in the list.
#[derive(Debug, PartialEq)]
pub enum Added {
    New,
    /// It is there already, with this path.
    Known(String),
    /// There is no room for it.
    Full,
}

pub fn add_folder(folders: &mut Vec<NoteFolder>, new: NoteFolder) -> Added {
    if let Some(known) = folders.iter().find(|folder| folder.is_same(&new)) {
        return Added::Known(known.path.clone());
    }
    if folders.len() >= MOST_FOLDERS {
        return Added::Full;
    }
    folders.push(new);
    Added::New
}

/// Where a folder is in the list. The one with the very path goes before another path to it.
pub fn find_folder(folders: &[NoteFolder], sought: &NoteFolder) -> Option<usize> {
    let exact = folders.iter().position(|folder| folder.path == sought.path);
    exact.or_else(|| folders.iter().position(|folder| folder.is_same(sought)))
}

/// Takes one folder out of the list and returns it.
pub fn remove_folder(folders: &mut Vec<NoteFolder>, gone: &NoteFolder) -> Option<NoteFolder> {
    let place = find_folder(folders, gone)?;
    Some(folders.remove(place))
}

/// The folder that a directory without links belongs to: of those that it is or is in, the deepest.
pub fn folder_of<'a>(folders: &'a [NoteFolder], directory: &Path) -> Option<&'a NoteFolder> {
    let around = folders.iter().filter(|f| directory.starts_with(&f.real));
    around.max_by_key(|folder| folder.real.components().count())
}

/// What to call each folder, in the order in which they show. That is the last part of its path, and for those that
/// read alike as much of the parts before it as tells them apart.
pub fn called_folders(folders: Vec<NoteFolder>) -> Vec<(String, NoteFolder)> {
    let names: Vec<String> = (0..folders.len()).map(|i| name(i, &folders)).collect();
    let mut called: Vec<_> = names.into_iter().zip(folders).collect();
    called.sort_by_cached_key(|(name, folder)| {
        (name.to_lowercase(), name.clone(), folder.path.clone())
    });
    called
}

fn name(own: usize, folders: &[NoteFolder]) -> String {
    let most = Path::new(&folders[own].path).components().count();
    let cut = (1..most).map(|parts| (parts, LONGEST_PART));
    let mut names = cut.chain((1..=most).map(|parts| (parts, usize::MAX)));
    let tells = names.find_map(|(parts, longest)| {
        let name = end(&folders[own].path, parts, longest);
        let mut others = folders.iter().enumerate().filter(|(i, _)| *i != own);
        let is_alone = others.all(|(_, other)| end(&other.path, parts, longest) != name);
        is_alone.then_some(name)
    });
    // Only what cannot be shown differs.
    tells.unwrap_or_else(|| clean(&folders[own].path))
}

/// The last parts of a path, as they show. All of them are the path.
fn end(path: &str, parts: usize, longest: usize) -> String {
    let path = Path::new(path);
    let count = path.components().count();
    if parts >= count {
        let whole: PathBuf = path.components().collect();
        return clean(&whole.to_string_lossy());
    }
    let shown: Vec<String> = (path.components().skip(count - parts))
        .map(|part| cut(&clean(&part.as_os_str().to_string_lossy()), longest))
        .collect();
    shown.join(MAIN_SEPARATOR_STR)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str) -> NoteFolder {
        NoteFolder {
            path: path.into(),
            real: path.into(),
        }
    }

    fn names(paths: &[&str]) -> Vec<(String, String)> {
        let called = called_folders(paths.iter().map(|path| folder(path)).collect());
        let pair = |(name, folder): (String, NoteFolder)| {
            (name.replace(MAIN_SEPARATOR_STR, "/"), folder.path)
        };
        called.into_iter().map(pair).collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        let own = |(name, path): &(&str, &str)| (name.to_string(), path.to_string());
        expected.iter().map(own).collect()
    }

    #[test]
    fn a_session_belongs_to_the_deepest_folder_around_its_own() {
        let folders = ["/a", "/a/web/app", "/a/web", "/b/web"].map(folder);
        for (directory, expected) in [
            ("/a/web", Some("/a/web")),
            ("/a/web/", Some("/a/web")),
            ("/a/web/src/deep", Some("/a/web")),
            ("/a/web/app", Some("/a/web/app")),
            ("/a/web/app/src", Some("/a/web/app")),
            // Only whole parts of a path count.
            ("/a/web-old", Some("/a")),
            ("/a/web/application", Some("/a/web")),
            ("/b", None),
            ("/b/website", None),
            ("/", None),
        ] {
            let found = folder_of(&folders, Path::new(directory));
            assert_eq!(found.map(|f| &*f.path), expected, "{directory}");
        }
        assert_eq!(folder_of(&[], Path::new("/a")), None);
        let root = [folder("/")];
        assert_eq!(folder_of(&root, Path::new("/a")), Some(&root[0]));
    }

    #[test]
    fn links_count_for_what_is_inside() {
        let link = NoteFolder {
            path: "/home/web".into(),
            real: "/disk/web".into(),
        };
        let folders = [link];
        assert!(folder_of(&folders, Path::new("/disk/web/src")).is_some());
        assert!(folder_of(&folders, Path::new("/home/web/src")).is_none());
    }

    #[test]
    fn folders_that_read_alike_show_what_tells_them_apart() {
        for (paths, expected) in [
            (&["/a/web"][..], &[("web", "/a/web")][..]),
            (
                &["/work/web", "/home/web", "/home/docs"],
                &[
                    ("docs", "/home/docs"),
                    ("home/web", "/home/web"),
                    ("work/web", "/work/web"),
                ],
            ),
            // Each as far as it needs.
            (
                &["/x/a/web", "/y/a/web", "/y/b/web"],
                &[
                    ("b/web", "/y/b/web"),
                    ("x/a/web", "/x/a/web"),
                    ("y/a/web", "/y/a/web"),
                ],
            ),
            // One is the end of the other.
            (
                &["/web", "/a/web"],
                &[("/web", "/web"), ("a/web", "/a/web")],
            ),
            (&["/"], &[("/", "/")]),
            // The order is that of the names, whatever their case.
            (
                &["/b/Web", "/a/zoo", "/c/app"],
                &[("app", "/c/app"), ("Web", "/b/Web"), ("zoo", "/a/zoo")],
            ),
            // What cannot be shown is not, and two that then read alike are told apart too.
            (
                &["/a/w\u{1b}b", "/b/w\u{202e}b"],
                &[("a/w?b", "/a/w\u{1b}b"), ("b/w?b", "/b/w\u{202e}b")],
            ),
        ] {
            assert_eq!(names(paths), pairs(expected), "{paths:?}");
        }
    }

    #[test]
    fn a_long_name_is_cut_unless_that_hides_the_difference() {
        let long = "x".repeat(40);
        let cut = format!("{}…", "x".repeat(31));
        let (one, two) = (format!("/a/{long}1"), format!("/a/{long}2"));
        assert_eq!(names(&[&one]), pairs(&[(&cut, &one)]));
        let whole = [format!("{long}1"), format!("{long}2")];
        assert_eq!(
            names(&[&one, &two]),
            pairs(&[(&whole[0], &one), (&whole[1], &two)])
        );
    }

    #[test]
    fn a_folder_is_in_the_list_once_and_twenty_fit() {
        let mut folders = Vec::new();
        assert_eq!(add_folder(&mut folders, folder("/a")), Added::New);
        assert_eq!(
            add_folder(&mut folders, folder("/a")),
            Added::Known("/a".into())
        );
        let link = NoteFolder {
            path: "/link".into(),
            real: "/a".into(),
        };
        assert_eq!(
            add_folder(&mut folders, link.clone()),
            Added::Known("/a".into())
        );
        for i in 1..MOST_FOLDERS {
            assert_eq!(
                add_folder(&mut folders, folder(&format!("/{i}"))),
                Added::New
            );
        }
        assert_eq!(add_folder(&mut folders, folder("/more")), Added::Full);
        // One that is there is still no failure.
        assert_eq!(
            add_folder(&mut folders, folder("/a")),
            Added::Known("/a".into())
        );
        assert_eq!(folders.len(), MOST_FOLDERS);

        // By another path to it, or by its own, also if that leads elsewhere by now.
        assert_eq!(remove_folder(&mut folders, &link), Some(folder("/a")));
        assert_eq!(remove_folder(&mut folders, &link), None);
        let moved = NoteFolder {
            path: "/2".into(),
            real: "/1".into(),
        };
        assert_eq!(remove_folder(&mut folders, &moved), Some(folder("/2")));
    }
}
