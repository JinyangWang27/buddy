//! Files that are read or replaced as a whole.

use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

/// Who may read a file once it is replaced.
pub enum Access<'a> {
    /// Whoever may read any new file.
    Usual,
    /// Only the user.
    Private,
    /// As these say. Until all of it is written, only the user.
    Like(&'a Permissions),
}

/// What was not there is `None`.
pub fn read_if_any(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// What was gone already is no failure.
pub fn remove_if_any(removed: io::Result<()>) -> io::Result<()> {
    removed.or_else(|e| match e.kind() {
        ErrorKind::NotFound => Ok(()),
        _ => Err(e),
    })
}

/// Replaces a file, or creates it. Readers see the old content or the new one, never a part. All of it goes to
/// `draft` first, which has to be in the same folder and is gone afterwards, also after a failure. No other
/// process may use the same draft meanwhile. `is_flushed` is for what must be whole even after a power cut.
pub fn replace_file(
    path: &Path,
    draft: &Path,
    content: &[u8],
    access: &Access,
    is_flushed: bool,
) -> io::Result<()> {
    let write = || {
        let mut options = OpenOptions::new();
        options.write(true);
        if matches!(access, Access::Usual) {
            options.create(true).truncate(true);
        } else {
            // One left by a run that was cut short might have other permissions.
            remove_if_any(fs::remove_file(draft))?;
            options.create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        }
        let mut file = options.open(draft)?;
        file.write_all(content)?;
        if let Access::Like(permissions) = access {
            file.set_permissions((*permissions).clone())?;
        }
        if is_flushed {
            file.sync_all()?;
        }
        drop(file);
        fs::rename(draft, path)
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(draft);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn a_file_is_replaced_or_stays_and_no_draft_is_left() {
        let dir = tempdir().unwrap();
        let (path, draft) = (dir.path().join("file"), dir.path().join("draft"));
        let is_alone = || fs::read_dir(dir.path()).unwrap().count() == 1;
        for access in [Access::Usual, Access::Private] {
            // Left by a run that was cut short.
            fs::write(&draft, "a longer text than the new one").unwrap();
            replace_file(&path, &draft, b"new", &access, false).unwrap();
            assert_eq!(read_if_any(&path).unwrap().unwrap(), b"new");
            assert!(is_alone());
            fs::remove_file(&path).unwrap();
            // Nothing can take the place of a folder that is not empty.
            fs::create_dir_all(path.join("inside")).unwrap();
            assert!(replace_file(&path, &draft, b"new", &access, true).is_err());
            assert!(is_alone());
            fs::remove_dir_all(&path).unwrap();
        }
        assert!(read_if_any(&path).unwrap().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_gets_the_permissions_that_were_asked_for() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempdir().unwrap();
        let (path, draft) = (dir.path().join("file"), dir.path().join("draft"));
        let wanted = Permissions::from_mode(0o640);
        for (access, mode) in [(Access::Private, 0o600), (Access::Like(&wanted), 0o640)] {
            fs::write(&draft, "").unwrap();
            fs::set_permissions(&draft, Permissions::from_mode(0o666)).unwrap();
            replace_file(&path, &draft, b"new", &access, false).unwrap();
            let permissions = fs::metadata(&path).unwrap().permissions();
            assert_eq!(permissions.mode() & 0o777, mode);
        }
    }
}
