//! The one way in which the pet writes a file of its own: whole or not at all.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::path::Path;

/// Replaces the file, or makes it with its folders, through a file beside it, so that a crash leaves the old one.
///
/// Whoever could read the old one can read the new one, and nobody else, not even while it is written. A link is
/// replaced by a file with the permissions of the one it led to. Whoever wants the link to stay names that one. On
/// Windows, the folder decides who may read a file, and nothing has to be kept.
pub fn replace(file: &Path, content: &[u8]) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let old = fs::metadata(file).ok().map(|old| old.permissions());
    let new = file.with_extension("json.new");
    // One that a crash left there may be open to others.
    let _ = fs::remove_file(&new);
    create(&new, old)?.write_all(content)?;
    fs::rename(new, file)
}

/// Creates the file with these permissions, or with those of any new file.
#[cfg(unix)]
fn create(new: &Path, like: Option<Permissions>) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    let Some(like) = like else {
        return options.open(new);
    };
    // Closed to others from its first moment on. The umask of the app may take more than the old file lacks, so the
    // rest is given afterwards.
    let file = options.mode(0o600).open(new)?;
    file.set_permissions(like)?;
    Ok(file)
}

#[cfg(not(unix))]
fn create(new: &Path, _like: Option<Permissions>) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(new)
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
    fn the_new_file_has_the_permissions_of_the_one_before() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode() & 0o7777;
        let set = |file: &Path, mode| {
            fs::set_permissions(file, Permissions::from_mode(mode)).unwrap();
        };
        let (file, other) = (dir.path().join("spot.json"), dir.path().join("other"));
        fs::write(&other, "").unwrap();
        // The first one is like any other new file.
        replace(&file, b"old").unwrap();
        assert_eq!(mode(&file), mode(&other));
        // Closed, open wider than the umask lets a new one be, and one that not even its owner may write.
        for wanted in [0o600, 0o640, 0o666, 0o400] {
            set(&file, wanted);
            // What a crash left there decides nothing.
            let left = dir.path().join("spot.json.new");
            fs::write(&left, "left").unwrap();
            set(&left, 0o644);
            replace(&file, b"new").unwrap();
            assert_eq!(mode(&file), wanted, "{wanted:o}");
            assert_eq!(fs::read_to_string(&file).unwrap(), "new");
            assert!(!left.exists());
        }
    }
}
