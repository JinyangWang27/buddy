//! Files that are read or replaced as a whole.

use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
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

/// Files that are created with these options are for the user only. On Windows, the folder decides.
pub fn for_user_only(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    options
}

/// Creates a file for the user only, or empties the one that is there.
pub fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    let file = for_user_only(&mut options).open(path)?;
    close_to_others(&file);
    Ok(file)
}

/// Creates a folder for the user only, with those above it that are missing. One that is there stays as it is.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(path)
}

/// Takes the permissions of everyone but the user from a file or folder that an earlier version created. Never
/// gives any. If that fails, whatever is about to be written is worth more.
pub fn close_to_others(file: &File) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        if let Ok(mode) = file
            .metadata()
            .map(|metadata| metadata.permissions().mode())
            && mode & 0o077 != 0
        {
            let _ = file.set_permissions(Permissions::from_mode(mode & 0o7700));
        }
    }
    #[cfg(not(unix))]
    let _ = file;
}

/// Like `create_private_dir`, but also closes the folder to others if it was there. A link is left alone:
/// the folder it leads to is somewhere else and may be shared on purpose.
pub fn private_dir(path: &Path) -> io::Result<()> {
    create_private_dir(path)?;
    // Opening a folder is no use on Windows, where nothing is to be done either.
    #[cfg(unix)]
    if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
        && let Ok(folder) = File::open(path)
    {
        close_to_others(&folder);
    }
    Ok(())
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
            for_user_only(options.create_new(true));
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
    fn a_folder_behind_a_link_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempdir().unwrap();
        let (shared, link) = (dir.path().join("shared"), dir.path().join("link"));
        fs::create_dir(&shared).unwrap();
        fs::set_permissions(&shared, Permissions::from_mode(0o755)).unwrap();
        std::os::unix::fs::symlink(&shared, &link).unwrap();
        private_dir(&link).unwrap();
        let mode = fs::metadata(&shared).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        // The folder itself, without a link, is closed.
        private_dir(&shared).unwrap();
        let mode = fs::metadata(&shared).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn what_is_open_to_others_is_closed_and_nothing_is_opened() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempdir().unwrap();
        let path = dir.path().join("a/b");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let set = |path: &Path, mode| {
            fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
        };
        create_private_dir(&path).unwrap();
        assert_eq!([mode(&path), mode(path.parent().unwrap())], [0o700; 2]);
        for (before, after) in [(0o755, 0o700), (0o770, 0o700), (0o500, 0o500)] {
            set(&path, before);
            create_private_dir(&path).unwrap();
            assert_eq!(mode(&path), before);
            private_dir(&path).unwrap();
            assert_eq!(mode(&path), after);
        }
        let file = dir.path().join("file");
        create_private(&file).unwrap();
        assert_eq!(mode(&file), 0o600);
        for (before, after) in [(0o644, 0o600), (0o200, 0o200)] {
            set(&file, before);
            create_private(&file).unwrap();
            assert_eq!(mode(&file), after);
        }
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
