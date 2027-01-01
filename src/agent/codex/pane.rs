//! Finds the terminal pane of a Codex session.
//!
//! Interactive sessions usually share a background server, which also runs their hooks. Such a hook has
//! no variable, terminal or parent that leads to its session. What it does know is the session's working
//! directory. So the pane is that of the one Codex process with a terminal in this directory, if there
//! is exactly one. This is a guess, and the record says so.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::super::Report;
use super::super::processes::{self, Column, MOST, PATIENCE};
use crate::store::KnownPane;
use crate::terminal::VARIABLES;

/// The name of the program, and the command that makes it a server.
const PROGRAM: &str = "codex";
const SERVER: &str = "app-server";

/// The processes of this device at one moment, as far as a hook of Codex has to know them.
struct Processes {
    table: String,
    deadline: Instant,
}

impl Processes {
    fn look(deadline: Instant) -> Option<Self> {
        let table = processes::table(Column::Name, deadline)?;
        Some(Self { table, deadline })
    }

    /// Whether the process that started this hook is attached to a terminal. The hook itself never is,
    /// because Codex gives it a session of its own. `None` if that process is not in the table.
    fn host_has_terminal(&self) -> Option<bool> {
        terminal_of_parent(&self.table, processes::group()?).map(processes::is_terminal)
    }

    /// The pane of the one Codex process with a terminal in this directory. `None` if there are several,
    /// or if anything about them is in doubt.
    fn search(&self, folder: &Path) -> Option<KnownPane> {
        let candidates = candidates(&self.table, processes::user()?);
        if candidates.is_empty() || candidates.len() > MOST {
            return None;
        }
        let folder = resolve(folder)?;
        let folders = processes::folders(&candidates, self.deadline)?;
        let is_server = |pid| is_server(&processes::arguments(pid, self.deadline)?);
        let pid = only_one_in(&folder, &folders, self.deadline, resolve, is_server)?;
        let variables = processes::variables(pid, &VARIABLES, self.deadline)?;
        processes::pane(&variables).map(KnownPane::inferred)
    }
}

/// Where the session of this hook is. `own` is what the hook's variables name. A background server that
/// several terminals share keeps those of the terminal that happened to start it, so `own` only counts if
/// Codex itself has a terminal. If it has none, the session is looked for by its working directory.
pub fn find(own: Option<KnownPane>, report: &Report) -> Option<KnownPane> {
    let folder = report.folder.as_ref().map(PathBuf::from);
    processes::search(PATIENCE, move |deadline| {
        let processes = Processes::look(deadline)?;
        if processes.host_has_terminal()? {
            own
        } else {
            processes.search(&folder?)
        }
    })
}

/// The directory behind every link. A path that is not absolute would depend on where the hook runs.
fn resolve(folder: &Path) -> Option<PathBuf> {
    folder
        .is_absolute()
        .then(|| fs::canonicalize(folder).ok())?
}

/// The one process in this directory that is no server. One whose directory cannot be resolved could be
/// in the same, so then there is no answer.
fn only_one_in(
    folder: &Path,
    folders: &[(i32, PathBuf)],
    deadline: Instant,
    resolve: impl Fn(&Path) -> Option<PathBuf>,
    is_server: impl Fn(i32) -> Option<bool>,
) -> Option<i32> {
    let mut found = None;
    for (pid, its_folder) in folders {
        if Instant::now() >= deadline {
            return None;
        }
        if resolve(its_folder)? == folder && !is_server(*pid)? && found.replace(*pid).is_some() {
            return None;
        }
    }
    found
}

/// The terminal column of the parent of `leader`. Only the parent counts. A server without a terminal
/// may itself have been started by a program that has one.
fn terminal_of_parent(table: &str, leader: i32) -> Option<&str> {
    let find = |wanted: i32| {
        table.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            let pid: i32 = fields.next()?.parse().ok()?;
            let parent: i32 = fields.next()?.parse().ok()?;
            (pid == wanted).then(|| (parent, fields.next().unwrap_or_default()))
        })
    };
    let (parent, _) = find(leader)?;
    find(parent).map(|(_, terminal)| terminal)
}

/// This user's processes that run Codex in a terminal.
fn candidates(table: &str, user: u32) -> Vec<i32> {
    processes::seated(table, user)
        .filter(|process| process.program == PROGRAM)
        .map(|process| process.pid)
        .collect()
}

/// Whether these arguments, the program first, start the server. `None` if that cannot be told: the
/// word is somewhere else, where it may follow an option or be part of a prompt, or other words follow
/// it. On macOS the arguments arrive as single words, so a prompt can begin with it too.
fn is_server(arguments: &[String]) -> Option<bool> {
    match arguments.iter().skip(1).position(|word| word == SERVER) {
        None => Some(false),
        Some(0) => match arguments.get(2) {
            Some(next) if !next.starts_with('-') => None,
            _ => Some(true),
        },
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::super::super::processes::is_terminal;
    use super::*;

    #[test]
    fn only_the_parent_of_the_hook_decides_whether_there_is_a_terminal() {
        // A hook at 30, its host at 20 and the terminal program that started the host at 10.
        let table = |host: &str| format!("  1 0 ??\n 10 1 ttys001\n 20 10 {host}\n 30 20 ??\n");
        let has_terminal = |table: &str| terminal_of_parent(table, 30).map(is_terminal);
        for terminal in ["ttys002", "pts/3"] {
            let table = table(terminal);
            assert_eq!(has_terminal(&table), Some(true), "{terminal}");
        }
        for none in ["??", "?", "-", ""] {
            assert_eq!(has_terminal(&table(none)), Some(false), "{none}");
        }
        for broken in ["", "garbage", "30", "30 20 ttys002", "30 x ttys002"] {
            assert_eq!(has_terminal(broken), None, "{broken}");
        }
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(60)
    }

    #[test]
    fn a_folder_that_cannot_be_resolved_leaves_no_answer() {
        let here = Path::new("/here");
        let resolve = |path: &Path| match path.to_str()? {
            "/link" => Some("/here".into()),
            "/gone" => None,
            _ => Some(path.into()),
        };
        // Process 9 is the server, and nothing is known about 8.
        let is_server = |pid| (pid != 8).then_some(pid == 9);
        for (folders, expected) in [
            (&[(1, "/link"), (2, "/there")][..], Some(1)),
            (&[(1, "/here"), (9, "/here"), (8, "/there")], Some(1)),
            (&[(1, "/here"), (2, "/gone")], None),
            (&[(2, "/gone"), (1, "/here")], None),
            (&[(1, "/here"), (8, "/here")], None),
            (&[(1, "/here"), (2, "/link")], None),
            (&[(2, "/there")], None),
        ] {
            let folders: Vec<(i32, PathBuf)> = folders
                .iter()
                .map(|(pid, path)| (*pid, path.into()))
                .collect();
            let found = only_one_in(here, &folders, soon(), resolve, is_server);
            assert_eq!(found, expected, "{folders:?}");
            let late = only_one_in(here, &folders, Instant::now(), resolve, is_server);
            assert_eq!(late, None, "{folders:?}");
        }
    }

    #[test]
    fn only_an_absolute_path_that_exists_is_resolved() {
        let dir = tempfile::tempdir().unwrap();
        assert!(resolve(dir.path()).is_some());
        assert_eq!(resolve(&dir.path().join("gone")), None);
        assert_eq!(resolve(Path::new(".")), None);
    }

    #[test]
    fn a_file_system_that_hangs_does_not_hold_up_the_hook() {
        let start = Instant::now();
        let (_release, stuck) = mpsc::channel::<()>();
        let found = processes::search(Duration::from_millis(50), move |_| {
            let folders = [(1, PathBuf::from("/dead")), (2, "/here".into())];
            // Returns only once the test is over.
            let resolve = |path: &Path| {
                let _ = stuck.recv();
                Some(path.into())
            };
            only_one_in(Path::new("/here"), &folders, soon(), resolve, |_| {
                Some(false)
            })
        });
        assert_eq!(found, None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn candidates_are_this_users_codex_processes_with_a_terminal() {
        let table = "\
            10 1 ttys001 501 codex\n\
            11 1 pts/3 501 codex\n\
            12 1 ?? 501 codex\n\
            13 1 ttys001 502 codex\n\
            14 1 ttys001 501 node\n\
            15 1 ttys001 501 codex helper\n\
            16 1 ttys001 501 codex-tui\n\
            x 1 ttys001 501 codex\n\
            0 1 ttys001 501 codex\n\
            -1 1 ttys001 501 codex\n\
            17 1 ttys001 x codex\n\
            codex\n\n";
        assert_eq!(candidates(table, 501), [10, 11]);
    }

    #[test]
    fn the_server_is_told_by_its_first_argument() {
        for (line, expected) in [
            ("codex", Some(false)),
            ("codex resume --last", Some(false)),
            ("/opt/bin/codex app-server --listen unix://", Some(true)),
            ("codex app-server", Some(true)),
            ("codex app-server documentation needs an update", None),
            ("codex -c a=b app-server", None),
            ("codex explain the app-server please", None),
        ] {
            let words: Vec<String> = line.split(' ').map(Into::into).collect();
            assert_eq!(is_server(&words), expected, "{line}");
        }
        // On Linux, each argument arrives as it was given.
        for (words, expected) in [
            (&["codex", "say app-server"][..], Some(false)),
            (&["codex", "app-server docs need an update"], Some(false)),
            (&["codex", "app-server", ""], None),
        ] {
            let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
            assert_eq!(is_server(&words), expected, "{words:?}");
        }
    }
}
