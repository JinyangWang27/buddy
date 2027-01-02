//! Files that are read or replaced as a whole.

use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// How long all folders of the user together may take to be looked up.
const LOOKUP: Duration = Duration::from_secs(1);

/// Who may read a file once it is replaced.
pub enum Access<'a> {
    /// Whoever may read any new file.
    Usual,
    /// Only the user.
    Private,
    /// As these say. Until all of it is written, only the user.
    Like(&'a Permissions),
}

/// The error for a path that is not there because a link on the way leads nowhere, for example to a disk that is
/// not connected. Then what the path should hold may well exist, and it is not simply missing.
pub fn dead_link(path: &Path) -> Option<io::Error> {
    // The first one that is there decides. All below it are missing with it.
    let is_missing = |e: &io::Error| e.kind() == ErrorKind::NotFound;
    let nearest = path
        .ancestors()
        .find(|path| !fs::symlink_metadata(path).is_err_and(|e| is_missing(&e)))?;
    let is_link = fs::symlink_metadata(nearest).is_ok_and(|metadata| metadata.is_symlink());
    (is_link && fs::metadata(nearest).is_err_and(|e| is_missing(&e))).then(|| {
        let text = "leads to something that is not there, such as a disk that is not connected";
        io::Error::other(format!("the link {nearest:?} {text}"))
    })
}

/// The path without any link in it, and on a disk that ignores case with the case of the disk. Of a path whose end is not
/// there, that goes for what is.
pub fn real_path(path: &Path) -> PathBuf {
    let real = path.ancestors().find_map(|known| {
        let real = fs::canonicalize(known).ok()?;
        Some(real.join(path.strip_prefix(known).ok()?))
    });
    // Without the slash that an empty end leaves.
    real.map_or_else(|| path.into(), |real| real.components().collect())
}

/// The same for several at once. One on a disk that does not answer in time stays as it is, and holds up no other.
pub fn real_paths(paths: &[PathBuf]) -> Vec<PathBuf> {
    real_within(paths, LOOKUP, real_path)
}

fn real_within(paths: &[PathBuf], limit: Duration, real: fn(&Path) -> PathBuf) -> Vec<PathBuf> {
    let (sender, receiver) = mpsc::channel();
    for (place, path) in paths.iter().cloned().enumerate() {
        let sender = sender.clone();
        // Nothing ends one that is stuck but the end of the program.
        let _ = thread::Builder::new().spawn(move || sender.send((place, real(&path))));
    }
    drop(sender);
    let end = Instant::now() + limit;
    let mut known = paths.to_vec();
    while let Ok((place, real)) =
        receiver.recv_timeout(end.saturating_duration_since(Instant::now()))
    {
        known[place] = real;
    }
    known
}

/// What was not there is `None`. Behind a dead link, nobody knows whether it is there.
///
/// This reads all of it, however large it is. So it is only for the logs, which have no limit on purpose, and for the
/// settings of an agent, which are the user's own. For every other file, one of the next three says how long it may be.
pub fn read_if_any(path: &Path) -> io::Result<Option<Vec<u8>>> {
    if_any(path, fs::read(path))
}

/// The same for at most `longest` bytes. If there are more, the error is of the kind `InvalidData`, and no more than
/// that was read. This follows a link and reads from whatever is there, so it can wait for the other end of a pipe.
pub fn read_up_to_if_any(path: &Path, longest: u64) -> io::Result<Option<Vec<u8>>> {
    let read = File::open(path).and_then(|file| read_up_to(file, longest));
    if_any(path, read)
}

/// The same for a file. Anything else is refused with that kind of error too, so this never waits. A link is followed.
pub fn read_short_if_any(path: &Path, longest: u64) -> io::Result<Option<Vec<u8>>> {
    if_any(path, read_short(path, longest, true))
}

/// The same without following a link, which is refused like anything else that is no file.
pub fn read_plain_if_any(path: &Path, longest: u64) -> io::Result<Option<Vec<u8>>> {
    if_any(path, read_short(path, longest, false))
}

fn read_short(path: &Path, longest: u64, follows: bool) -> io::Result<Vec<u8>> {
    let (metadata, what) = match follows {
        true => (fs::metadata(path), "it is no file"),
        false => (fs::symlink_metadata(path), "it is a link or no file"),
    };
    // Opening a pipe could block for ever.
    if !metadata?.is_file() {
        return Err(unfit(what));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        use rustix::fs::OFlags;
        let mut flags = OFlags::NONBLOCK;
        flags.set(OFlags::NOFOLLOW, !follows);
        options.custom_flags(flags.bits().cast_signed());
    }
    let file = options.open(path)?;
    // Something else may have taken its place meanwhile.
    if !file.metadata()?.is_file() {
        return Err(unfit(what));
    }
    read_up_to(file, longest)
}

fn read_up_to(file: File, longest: u64) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    file.take(longest + 1).read_to_end(&mut content)?;
    if content.len() as u64 > longest {
        return Err(unfit(&format!("it is longer than {longest} bytes")));
    }
    Ok(content)
}

/// What is there cannot be the file that was looked for, and reading it again will not help.
fn unfit(why: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, why)
}

fn if_any(path: &Path, read: io::Result<Vec<u8>>) -> io::Result<Option<Vec<u8>>> {
    match read {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == ErrorKind::NotFound => dead_link(path).map_or(Ok(None), Err),
        Err(e) => Err(e),
    }
}

/// The content of a file, or in a few words why there is none. Links are followed.
pub fn read_file(path: &Path, longest: u64) -> Result<Vec<u8>, String> {
    // Opening anything else than a file could block.
    if !fs::metadata(path).map_err(explain)?.is_file() {
        return Err("is not a file".into());
    }
    let mut content = Vec::new();
    let file = File::open(path).map_err(explain)?;
    file.take(longest + 1)
        .read_to_end(&mut content)
        .map_err(explain)?;
    if content.len() as u64 > longest {
        return Err("is too large".into());
    }
    Ok(content)
}

/// The same for a file in a folder that nobody vouches for. The name may come from that folder, so wherever it leads
/// must be inside.
pub fn read_inside(folder: &Path, name: &str, longest: u64) -> Result<Vec<u8>, String> {
    let folder = fs::canonicalize(folder).map_err(explain)?;
    let path = fs::canonicalize(folder.join(name)).map_err(explain)?;
    if !path.starts_with(&folder) {
        return Err("is outside its folder".into());
    }
    read_file(&path, longest)
}

fn explain(e: io::Error) -> &'static str {
    match e.kind() {
        ErrorKind::NotFound => "is missing",
        _ => "cannot be read",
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
/// Never creates what a dead link leads to: once the disk is back, that would be hidden below it.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let created = builder.recursive(true).create(path);
    // The system only says that the file exists.
    created.map_err(|e| dead_link(path).unwrap_or(e))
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
    fn a_folder_on_a_disk_that_does_not_answer_holds_up_no_other() {
        let real = |path: &Path| {
            if path.ends_with("stuck") {
                thread::sleep(Duration::from_secs(20));
            }
            path.join("real")
        };
        let paths = ["a", "stuck", "b"].map(PathBuf::from);
        let start = Instant::now();
        let known = real_within(&paths, Duration::from_secs(2), real);
        assert!(start.elapsed() < Duration::from_secs(10));
        let expected = ["a/real", "stuck", "b/real"].map(PathBuf::from);
        assert_eq!(known, expected);
    }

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

    #[test]
    fn a_file_that_is_too_long_or_none_at_all_is_told_from_one_that_cannot_be_read() {
        let dir = tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        fs::write(path("file"), "1234").unwrap();
        fs::create_dir(path("folder")).unwrap();
        for read in [read_up_to_if_any, read_short_if_any, read_plain_if_any] {
            assert_eq!(read(&path("file"), 4).unwrap().unwrap(), b"1234");
            assert!(read(&path("missing"), 4).unwrap().is_none());
            let error = read(&path("file"), 3).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidData);
            assert_eq!(error.to_string(), "it is longer than 3 bytes");
        }
        for read in [read_short_if_any, read_plain_if_any] {
            let error = read(&path("folder"), 4).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidData);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_followed_only_where_that_is_meant_and_a_pipe_never_blocks() {
        use std::os::unix::fs::symlink;
        use std::process::Command;

        let dir = tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        fs::write(path("file"), "1234").unwrap();
        symlink(path("file"), path("link")).unwrap();
        symlink(path("missing"), path("dead")).unwrap();
        let made = Command::new("mkfifo").arg(path("pipe")).status();
        assert!(made.unwrap().success());
        assert_eq!(
            read_short_if_any(&path("link"), 4).unwrap().unwrap(),
            b"1234"
        );
        assert!(read_short_if_any(&path("dead"), 4).is_err());
        for refused in [
            read_short_if_any(&path("pipe"), 4),
            read_plain_if_any(&path("pipe"), 4),
            read_plain_if_any(&path("link"), 4),
            read_plain_if_any(&path("dead"), 4),
        ] {
            assert_eq!(refused.unwrap_err().kind(), ErrorKind::InvalidData);
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_a_link_that_leads_nowhere_is_dead() {
        use std::os::unix::fs::symlink;

        let dir = tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        fs::create_dir(path("there")).unwrap();
        symlink(path("there"), path("good")).unwrap();
        symlink(path("missing"), path("dead")).unwrap();
        symlink(path("dead"), path("chain")).unwrap();
        for name in [
            "there",
            "good",
            "missing",
            "missing/a",
            "there/a",
            "good/a/b",
        ] {
            assert!(dead_link(&path(name)).is_none(), "{name}");
            if name != "there" && name != "good" {
                assert!(read_if_any(&path(name)).unwrap().is_none());
            }
        }
        for (name, link) in [("dead", "dead"), ("dead/a/b", "dead"), ("chain/a", "chain")] {
            let text = format!("the link {:?} leads to", path(link));
            for error in [
                dead_link(&path(name)).unwrap(),
                read_if_any(&path(name)).unwrap_err(),
                private_dir(&path(name)).unwrap_err(),
            ] {
                assert!(error.to_string().starts_with(&text), "{error}");
            }
        }
        assert!(!path("missing").exists());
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
