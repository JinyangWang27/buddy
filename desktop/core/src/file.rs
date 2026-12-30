//! The one way in which the pet writes a file of its own: whole or not at all.

use std::fs;
use std::io;
use std::path::Path;

/// Replaces the file, or makes it with its folders, through a file beside it, so that a crash leaves the old one.
///
/// The new one is a file like any other new one: it has not the permissions of the one before, and takes the place of a
/// link. Whoever wants a link to stay names the file it leads to.
pub fn replace(file: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("json.new");
    fs::write(&new, content)?;
    fs::rename(new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_made_with_its_folders_and_replaced_whole() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a/b");
        let file = folder.join("spot.json");
        for content in ["a long first text", "short"] {
            replace(&file, content.as_bytes()).unwrap();
            assert_eq!(fs::read_to_string(&file).unwrap(), content);
            // Nothing is left beside it.
            assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        }
    }

    #[test]
    fn a_file_that_cannot_be_written_leaves_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("spot.json");
        fs::write(&file, "old").unwrap();
        // It is written beside the old one first, where a folder is in the way.
        fs::create_dir(dir.path().join("spot.json.new")).unwrap();
        assert!(replace(&file, b"new").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
    }

    #[cfg(unix)]
    #[test]
    fn the_new_file_has_the_permissions_of_any_new_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode();
        let (file, other) = (dir.path().join("spot.json"), dir.path().join("other"));
        fs::write(&other, "").unwrap();
        fs::write(&file, "old").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        replace(&file, b"new").unwrap();
        assert_eq!(mode(&file), mode(&other));
    }
}
