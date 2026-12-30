//! `position.json`: the spot of the pet from one run to the next, apart from the settings, which the user edits.

use std::fs;
use std::io;
use std::path::Path;

use crate::file;
use crate::place::Spot;

/// The spot from the last run. A file that cannot be read counts as none: the pet then stands where it does at first.
pub fn load(file: &Path) -> Option<Spot> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// Keeps the spot. What was in the file does not matter, also if it could not be read.
pub fn save(file: &Path, spot: &Spot) -> io::Result<()> {
    file::replace(file, &serde_json::to_vec(spot)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot() -> Spot {
        Spot {
            screen: Some("Built-in".into()),
            screen_at: (0.0, -98.0),
            at: (700.5, 400.0),
        }
    }

    #[test]
    fn the_spot_is_one_line_of_json_and_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("folder/position.json");
        assert_eq!(load(&file), None);
        save(&file, &spot()).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            r#"{"screen":"Built-in","screen_at":[0.0,-98.0],"at":[700.5,400.0]}"#
        );
        assert_eq!(load(&file), Some(spot()));
        // Some systems give a screen no name. What only a newer app knows is ignored.
        let nameless = Spot {
            screen: None,
            ..spot()
        };
        save(&file, &nameless).unwrap();
        assert_eq!(load(&file), Some(nameless));
        fs::write(&file, r#"{"screen_at":[1,2],"at":[3,4],"later":5}"#).unwrap();
        assert_eq!(load(&file).unwrap().at, (3.0, 4.0));
    }

    #[test]
    fn a_broken_file_counts_as_none_and_the_next_drag_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("position.json");
        for broken in ["", "{", "null", r#"{"screen":"Built-in"}"#] {
            fs::write(&file, broken).unwrap();
            assert_eq!(load(&file), None, "{broken:?}");
            // Reading it changes nothing.
            assert_eq!(fs::read_to_string(&file).unwrap(), broken);
            save(&file, &spot()).unwrap();
            assert_eq!(load(&file), Some(spot()));
        }
    }

    /// Other than one to the settings.
    #[cfg(unix)]
    #[test]
    fn a_link_to_the_spot_becomes_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let (file, real) = (
            dir.path().join("position.json"),
            dir.path().join("dotfiles.json"),
        );
        fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();
        save(&file, &spot()).unwrap();
        assert!(!fs::symlink_metadata(&file).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "old");
    }
}
