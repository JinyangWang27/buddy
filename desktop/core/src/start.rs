//! What the arguments of a start say about who started the app, and whether the pet is new on this device.

use std::path::{Path, PathBuf};

/// The argument of a start at login, which is none by the user.
pub const AT_LOGIN: &str = "--at-login";
/// The argument that asks the app that is open for the next session.
pub const NEXT: &str = "--next";
/// The argument of the new app when an update starts it, and that of the old one if the new one did not run.
pub const UPDATED: &str = "--updated";
pub const NOT_UPDATED: &str = "--not-updated";

fn has(args: &[String], wanted: &str) -> bool {
    args.iter().any(|arg| arg == wanted)
}

fn is_at_login(args: &[String]) -> bool {
    has(args, AT_LOGIN)
}

/// What came of an update, by the arguments of this start. `None` if it is none by an update.
pub fn came_of(args: &[String]) -> Option<bool> {
    if has(args, UPDATED) {
        Some(true)
    } else {
        has(args, NOT_UPDATED).then_some(false)
    }
}

/// Whether the user opened the app, and not the login or an update.
pub fn is_by_user(args: &[String]) -> bool {
    !is_at_login(args) && came_of(args).is_none()
}

/// What a start wants from the app that is open already.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Second {
    /// To go to the next session, as the key does.
    Next,
    /// To see the pet.
    Pet,
    /// Nothing. Nobody asked for it.
    Nothing,
}

impl Second {
    pub fn of(args: &[String]) -> Self {
        if has(args, NEXT) {
            Self::Next
        } else if is_by_user(args) {
            Self::Pet
        } else {
            Self::Nothing
        }
    }
}

/// Where the web view of a Mac makes folders, for an app that goes by any of these names.
pub fn web_view_on_a_mac<'a>(
    home: &'a Path,
    names: [&'a str; 2],
) -> impl Iterator<Item = PathBuf> + 'a {
    ["Library/WebKit", "Library/Caches"]
        .into_iter()
        .flat_map(move |folder| names.map(|name| home.join(folder).join(name)))
}

/// Whether the pet has run on this device before. Whoever never changed a setting and never dragged it has none of its
/// files in `folder`, but what its web view made.
pub fn has_run(folder: &Path, web_view: &[PathBuf]) -> bool {
    let own = ["settings.json", "position.json"].map(|name| folder.join(name));
    own.iter().chain(web_view).any(|trace| trace.exists())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// As the system gives them, with the program first.
    fn args(rest: &[&str]) -> Vec<String> {
        let all = [&["buddy-desktop"], rest].concat();
        all.into_iter().map(Into::into).collect()
    }

    #[test]
    fn the_arguments_tell_who_started_the_app() {
        for (rest, at_login, update, by_user, second) in [
            (&[][..], false, None, true, Second::Pet),
            (&["--at-login"], true, None, false, Second::Nothing),
            (&["--updated"], false, Some(true), false, Second::Nothing),
            (
                &["--not-updated"],
                false,
                Some(false),
                false,
                Second::Nothing,
            ),
            // The key of a desktop may start the first one too. That counts as opened by the user.
            (&["--next"], false, None, true, Second::Next),
            // The key comes before whatever else is there.
            (&["--at-login", "--next"], true, None, false, Second::Next),
            (
                &["--updated", "--next"],
                false,
                Some(true),
                false,
                Second::Next,
            ),
            // The good news counts, in any order.
            (
                &["--not-updated", "--updated"],
                false,
                Some(true),
                false,
                Second::Nothing,
            ),
            // At any place, but only as a whole word. What is unknown changes nothing.
            (&["x", "--at-login"], true, None, false, Second::Nothing),
            (
                &["--at-login=1", "--Next", "updated"],
                false,
                None,
                true,
                Second::Pet,
            ),
        ] {
            let args = args(rest);
            assert_eq!(is_at_login(&args), at_login, "{rest:?}");
            assert_eq!(came_of(&args), update, "{rest:?}");
            assert_eq!(is_by_user(&args), by_user, "{rest:?}");
            assert_eq!(Second::of(&args), second, "{rest:?}");
        }
        assert!(is_by_user(&[]));
    }

    #[test]
    fn any_trace_tells_that_the_pet_has_run() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("settings");
        let web_view = [dir.path().join("web"), dir.path().join("cache")];
        assert!(!has_run(&folder, &web_view));
        // Its own folder alone is none.
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("settings.json.new"), "").unwrap();
        assert!(!has_run(&folder, &web_view));
        for file in ["settings.json", "position.json"] {
            let file = folder.join(file);
            // Whatever is in it.
            fs::write(&file, "").unwrap();
            assert!(has_run(&folder, &[]), "{file:?}");
            fs::remove_file(&file).unwrap();
        }
        fs::create_dir(&web_view[1]).unwrap();
        assert!(has_run(&folder, &web_view));
        assert!(!has_run(&folder, &[]));
    }

    #[test]
    fn a_web_view_on_a_mac_leaves_two_folders_for_each_name() {
        let folders: Vec<_> = web_view_on_a_mac(Path::new("/home"), ["app", "program"]).collect();
        let expected = [
            "/home/Library/WebKit/app",
            "/home/Library/WebKit/program",
            "/home/Library/Caches/app",
            "/home/Library/Caches/program",
        ];
        assert_eq!(folders, expected.map(PathBuf::from));
    }
}
