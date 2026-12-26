//! Which git repository a folder belongs to, and what identifies it on this device. Read from its files, so that no
//! setting of the repository and no variable can start anything or point elsewhere.

use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

/// Bytes of the small files in which git keeps a path.
const LONGEST: u64 = 16 * 1024;

#[derive(Debug, PartialEq)]
pub struct Repository {
    /// The canonical path of the work tree.
    pub root: PathBuf,
    /// The canonical path of the common git directory. All worktrees of a repository share it, and no other
    /// repository has it.
    pub common: PathBuf,
    /// All folders whose content can come with the repository: its git directory and all of its work trees.
    places: Vec<PathBuf>,
}

impl Repository {
    /// The repository of this folder: the nearest one above it, or at it. The error says why there is none that
    /// can be trusted to be what it says.
    pub fn of(folder: &Path) -> Result<Self, String> {
        let folder = fs::canonicalize(folder)
            .map_err(|e| format!("the working directory cannot be read: {e}"))?;
        let entry = |root: &&Path| fs::symlink_metadata(root.join(".git")).is_ok();
        let root = folder
            .ancestors()
            .find(entry)
            .ok_or("this is not in a git repository, and recipes belong to one")?;
        let git = root.join(".git");
        let kind = fs::symlink_metadata(&git).map_err(|e| e.to_string())?;
        let common = if kind.is_dir() {
            // With such a file, git would take another repository for this one.
            if !git.join("HEAD").is_file() || git.join("commondir").exists() {
                return Err("the `.git` here is not that of a usual repository".into());
            }
            git
        } else if kind.is_file() {
            linked(root, &git)?
        } else {
            return Err(
                "the `.git` here is a link, so it can be that of another repository".into(),
            );
        };
        let mut places = vec![root.to_owned(), common.clone()];
        if let Some(main) = common.parent().filter(|_| common.ends_with(".git")) {
            places.push(main.into());
        }
        places.extend(worktrees(&common)?);
        Ok(Self {
            root: root.into(),
            common,
            places,
        })
    }

    /// Whether this canonical path is in the git directory or in any work tree of the repository.
    pub fn holds(&self, path: &Path) -> bool {
        self.places.iter().any(|place| path.starts_with(place))
    }
}

/// The folders of all linked worktrees that the repository lists. If they cannot be told, nobody knows what is
/// outside.
fn worktrees(common: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match fs::read_dir(common.join("worktrees")) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(format!(
                "the worktrees of this repository cannot be read: {e}"
            ));
        }
    };
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?.path();
        // Git ignores an entry without this file too.
        if let Some(git) = path_in(&entry.join("gitdir"), "") {
            let git = entry.join(git);
            let folder = git.parent().unwrap_or(&git);
            // One that is gone holds nothing.
            folders.extend(fs::canonicalize(folder).ok());
        }
    }
    Ok(folders)
}

/// The common git directory of a linked worktree, if the repository itself lists the worktree. A `.git` file is
/// easily made and can come with a folder from elsewhere, so what it says is not enough.
fn linked(root: &Path, git: &Path) -> Result<PathBuf, String> {
    const UNLISTED: &str = "the `.git` file here names a repository that does not list this folder as one of its \
                            worktrees";
    let own = path_in(git, "gitdir: ")
        .and_then(|path| fs::canonicalize(root.join(path)).ok())
        .ok_or("the `.git` file here leads to no repository")?;
    let common = path_in(&own.join("commondir"), "")
        .and_then(|path| fs::canonicalize(own.join(path)).ok())
        .ok_or(
            "this is a submodule or has its git directory elsewhere, and recipes do not work there yet",
        )?;
    let listed =
        path_in(&own.join("gitdir"), "").and_then(|path| fs::canonicalize(own.join(path)).ok());
    let is_listed = own.parent() == Some(&common.join("worktrees"))
        && common.join("HEAD").is_file()
        && listed.as_deref() == Some(git);
    is_listed.then_some(common).ok_or_else(|| UNLISTED.into())
}

/// The path that is all a file holds behind `start`.
fn path_in(file: &Path, start: &str) -> Option<PathBuf> {
    // Opening anything else than a file could block.
    if !file.is_file() {
        return None;
    }
    let mut text = String::new();
    let file = File::open(file).ok()?;
    file.take(LONGEST).read_to_string(&mut text).ok()?;
    let path = text.strip_prefix(start)?.trim_end_matches(['\n', '\r']);
    (!path.is_empty()).then(|| path.into())
}
