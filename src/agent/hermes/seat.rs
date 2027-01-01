//! Finds where the user has a session of Hermes before them: in which folder, and in which terminal.
//!
//! Hermes 1.1 runs the turns of all sessions in one background process, its gateway, and the hooks too. What a hook gets
//! there is of no use for this: the payload has the folder of the gateway, and the variables are those of the terminal
//! that happened to start it. But Hermes notes which session a terminal shows. Its usual interface does that in a file
//! per terminal, for `hermes --continue`. The one of `hermes --tui` does it in a file that one of its variables names.
//!
//! So this goes over the programs of Hermes that have a terminal, and asks for each which session it shows. That names
//! the session and not only its folder, so several sessions in one folder are no problem. But a note can outlive what it
//! tells, if the session was opened elsewhere since. So the record calls the pane inferred.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::super::Report;
use super::super::processes::{self, Column, MOST, PATIENCE, Variables};
use crate::base::home::folder_in;
use crate::store::KnownPane;
use crate::terminal::VARIABLES;

/// Hermes sets this to 1 in its gateway, and so in the hooks that this runs.
const GATEWAY: &str = "_HERMES_GATEWAY";
/// The folder of Hermes' settings. It sets this for every hook.
const HOME: &str = "HERMES_HOME";
/// Where the usual interface notes the session of each terminal.
const NOTES: &str = "terminal-sessions";
/// The variables of the other interface: the file with the ID of the session it shows, and the folder it was started in.
const SHOWN: &str = "HERMES_TUI_ACTIVE_SESSION_FILE";
const FOLDER: &str = "HERMES_CWD";
/// What makes `hermes` ask once and end. It notes no session, and that says nothing about the others.
const ONCE: [&str; 2] = ["-z", "--oneshot"];

/// How long the search at a prompt may take. It comes before the event, and the one for the pane comes after that.
const PATIENCE_AT_PROMPT: Duration = Duration::from_millis(350);
/// For the test that adds up the waits of a hook.
#[cfg(test)]
pub const LONGEST_AT_PROMPT: Duration = PATIENCE_AT_PROMPT.saturating_add(processes::LAST_MOMENT);

/// What is known about the terminal of a session.
#[derive(Debug, PartialEq)]
pub enum Seat {
    /// It is in this folder.
    In(PathBuf),
    /// No terminal shows it, so nobody waits for it: a script asked.
    Nowhere,
    /// It may have one or not.
    Unclear,
}

/// Whether the gateway of Hermes runs this hook, and not the program in the terminal of the session.
pub fn is_apart() -> bool {
    env::var_os(GATEWAY).is_some_and(|value| value == "1")
}

/// Where a session is that the gateway runs for a terminal. Only for a prompt: what comes after it is about a session
/// that is on record.
pub fn of(session: &str) -> Seat {
    let session = session.to_string();
    let found = processes::search(PATIENCE_AT_PROMPT, move |deadline| {
        let notes = notes(&folder_in(HOME)?);
        // The note alone is enough for the folder.
        if let Some(note) = notes.iter().find(|note| note.session == session) {
            return Some(Seat::In(note.folder.clone()));
        }
        Some(match search(&session, &notes, deadline)? {
            Found::Here(screen) => screen.folder.map_or(Seat::Unclear, Seat::In),
            Found::Nowhere => Seat::Nowhere,
            Found::Unclear => Seat::Unclear,
        })
    });
    found.unwrap_or(Seat::Unclear)
}

/// The pane of this session. `own` is what the variables of the hook name.
pub fn find(own: Option<KnownPane>, report: &Report) -> Option<KnownPane> {
    if !is_apart() {
        return own;
    }
    let session = report.session.clone();
    processes::search(PATIENCE, move |deadline| {
        let notes = notes(&folder_in(HOME)?);
        match search(&session, &notes, deadline)? {
            Found::Here(screen) => processes::pane(&screen.variables).map(KnownPane::inferred),
            Found::Nowhere | Found::Unclear => None,
        }
    })
}

/// What the usual interface noted about a terminal.
struct Note {
    /// As `name_of` has it.
    terminal: String,
    session: String,
    folder: PathBuf,
}

/// All of them, the latest first. None if there are none, or if they cannot be read.
fn notes(home: &Path) -> Vec<Note> {
    #[derive(Deserialize)]
    struct File {
        session_id: String,
        cwd: PathBuf,
        ts: f64,
    }
    let Ok(files) = fs::read_dir(home.join(NOTES)) else {
        return Vec::new();
    };
    let mut notes: Vec<(f64, Note)> = files
        .filter_map(|file| {
            let file = file.ok()?;
            let terminal = file.file_name().into_string().ok()?;
            let File {
                session_id: session,
                cwd: folder,
                ts,
            } = serde_json::from_slice(&fs::read(file.path()).ok()?).ok()?;
            let note = Note {
                terminal,
                session,
                folder,
            };
            Some((ts, note))
        })
        .collect();
    notes.sort_by(|(one, _), (other, _)| other.total_cmp(one));
    notes.into_iter().map(|(_, note)| note).collect()
}

/// What Hermes calls the file about this terminal, from how `ps` calls it: `tty-dev-pts-3` for `pts/3`.
fn name_of(terminal: &str) -> String {
    format!("tty-dev-{}", terminal.replace('/', "-"))
}

/// A terminal with Hermes in it.
struct Screen {
    /// The ID of the session it shows, if Hermes tells.
    session: Option<String>,
    folder: Option<PathBuf>,
    /// Those of one of the programs there. All got them from the terminal.
    variables: Variables,
    /// Whether a program there only asks once.
    asks_once: bool,
}

enum Found {
    Here(Screen),
    Nowhere,
    Unclear,
}

/// Looks at every terminal with Hermes in it. `None` if the processes cannot be listed.
fn search(session: &str, notes: &[Note], deadline: Instant) -> Option<Found> {
    let table = processes::table(Column::Arguments, deadline)?;
    let wanted = [&VARIABLES[..], &[SHOWN, FOLDER]].concat();
    let variables = |pid| processes::variables(pid, &wanted, deadline);
    let screens = screens(&table, processes::user()?, notes, variables);
    Some(screens.map_or(Found::Unclear, |screens| choose(session, screens)))
}

/// `None` if there are too many, or if one of them cannot be looked at.
fn screens(
    table: &str,
    user: u32,
    notes: &[Note],
    variables: impl Fn(i32) -> Option<Variables>,
) -> Option<Vec<Screen>> {
    let programs: Vec<_> = processes::seated(table, user)
        .filter(|process| is_hermes(process.program))
        .collect();
    if programs.len() > MOST {
        return None;
    }
    let mut terminals: Vec<&str> = programs.iter().map(|program| program.terminal).collect();
    terminals.sort_unstable();
    terminals.dedup();
    let screen = |terminal: &str| {
        let there = || {
            programs
                .iter()
                .filter(|program| program.terminal == terminal)
        };
        let all: Vec<Variables> = there()
            .map(|program| variables(program.pid))
            .collect::<Option<_>>()?;
        // The other interface is a program of its own below `hermes`, which notes nothing about it. What a note says about
        // this terminal is from before.
        let other = all
            .iter()
            .find(|variables| value(variables, SHOWN).is_some());
        let note = notes.iter().find(|note| note.terminal == name_of(terminal));
        let (session, folder) = match (other, note) {
            (Some(variables), _) => (
                value(variables, SHOWN).and_then(|file| shown_in(Path::new(file))),
                value(variables, FOLDER).map(PathBuf::from),
            ),
            (None, Some(note)) => (Some(note.session.clone()), Some(note.folder.clone())),
            (None, None) => (None, None),
        };
        let asks_once = there().any(|program| {
            program
                .program
                .split_whitespace()
                .any(|word| ONCE.contains(&word))
        });
        Some(Screen {
            session,
            folder,
            variables: all.into_iter().next()?,
            asks_once,
        })
    };
    terminals.into_iter().map(screen).collect()
}

fn choose(session: &str, screens: Vec<Screen>) -> Found {
    // The user can tell the usual interface to note nothing.
    let is_silent = |screen: &Screen| screen.session.is_none() && !screen.asks_once;
    let is_unclear = screens.iter().any(is_silent);
    let here = screens
        .into_iter()
        .find(|screen| screen.session.as_deref() == Some(session));
    match here {
        Some(screen) => Found::Here(screen),
        None if is_unclear => Found::Unclear,
        None => Found::Nowhere,
    }
}

/// Whether this runs Hermes: `hermes`, or Python or Node with a file of it. What follows can be a prompt.
fn is_hermes(program: &str) -> bool {
    let mut words = program.split_whitespace().take(3);
    words.any(|word| word.contains("hermes"))
}

fn value<'a>(variables: &'a Variables, wanted: &str) -> Option<&'a str> {
    let (_, value) = variables.iter().find(|(name, _)| *name == wanted)?;
    Some(value)
}

/// The ID in the file of the other interface. It is empty until a session is open.
fn shown_in(file: &Path) -> Option<String> {
    #[derive(Deserialize)]
    struct File {
        session_id: String,
    }
    let file: File = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    Some(file.session_id)
}

#[cfg(test)]
mod tests {
    use tempfile::{TempDir, tempdir};

    use super::*;

    const USER: u32 = 501;

    /// What a hook finds on this device.
    struct Device {
        home: TempDir,
        table: String,
        variables: Vec<(i32, Option<Variables>)>,
    }

    impl Device {
        fn new() -> Self {
            let home = tempdir().unwrap();
            fs::create_dir(home.path().join(NOTES)).unwrap();
            Self {
                home,
                table: String::new(),
                variables: Vec::new(),
            }
        }

        fn note(&self, name: &str, session: &str, folder: &str, ts: f64) {
            let note = serde_json::json!({"session_id": session, "cwd": folder, "ts": ts});
            fs::write(self.home.path().join(NOTES).join(name), note.to_string()).unwrap();
        }

        /// Starts a program in tmux.
        fn start(&mut self, pid: i32, terminal: &str, program: &str) -> &mut Variables {
            self.table += &format!("{pid} 1 {terminal} {USER} {program}\n");
            let pane = vec![
                ("TMUX_PANE", format!("%{pid}")),
                ("TMUX", "/tmp/tmux,1,0".into()),
            ];
            self.variables.push((pid, Some(pane)));
            self.variables.last_mut().unwrap().1.as_mut().unwrap()
        }

        /// Starts the other interface, which shows this session.
        fn start_other(&mut self, pid: i32, terminal: &str, session: &str, folder: &str) {
            let file = self.home.path().join(format!("shown-{pid}"));
            fs::write(&file, format!("{{\"session_id\":\"{session}\"}}")).unwrap();
            self.start(pid, terminal, "/bin/python3 /bin/hermes --tui");
            let program = "/a/node --expose-gc /a/hermes-agent/ui-tui/dist/entry.js";
            let variables = self.start(pid + 1, terminal, program);
            variables.push((SHOWN, file.to_str().unwrap().into()));
            variables.push((FOLDER, folder.into()));
        }

        /// The folder and the pane, or why there are none.
        fn find(&self, session: &str) -> Result<(String, String), &'static str> {
            let variables = |pid| {
                let (_, found) = self.variables.iter().find(|(known, _)| *known == pid)?;
                found.clone()
            };
            let notes = notes(self.home.path());
            let found = match screens(&self.table, USER, &notes, variables) {
                Some(screens) => choose(session, screens),
                None => Found::Unclear,
            };
            match found {
                Found::Here(screen) => {
                    let pane = value(&screen.variables, "TMUX_PANE").unwrap().into();
                    Ok((screen.folder.unwrap().to_str().unwrap().into(), pane))
                }
                Found::Nowhere => Err("nowhere"),
                Found::Unclear => Err("unclear"),
            }
        }
    }

    fn at(folder: &str, pane: &str) -> Result<(String, String), &'static str> {
        Ok((folder.into(), pane.into()))
    }

    #[test]
    fn each_terminal_is_that_of_the_session_it_shows() {
        let mut device = Device::new();
        device.note("tty-dev-pts-1", "one", "/web", 1.0);
        device.note("tty-dev-pts-12", "two", "/web", 2.0);
        device.start(10, "pts/1", "/v/bin/python3 /v/bin/hermes");
        device.start(20, "pts/12", "hermes chat -q say -z");
        device.start_other(30, "ttys003", "three", "/a b");
        // Another terminal, another program, and the gateway.
        device.start(40, "pts/4", "vim one");
        device.start(50, "?", "/v/bin/python3 -m hermes_cli.main gateway run");
        assert_eq!(device.find("one"), at("/web", "%10"));
        assert_eq!(device.find("two"), at("/web", "%20"));
        assert_eq!(device.find("three"), at("/a b", "%30"));
        // Each of them shows another one.
        assert_eq!(device.find("four"), Err("nowhere"));
    }

    #[test]
    fn a_note_about_what_a_terminal_showed_before_does_not_count() {
        let mut device = Device::new();
        device.note("tty-dev-pts-1", "one", "/web", 1.0);
        // Hermes is gone from there.
        assert_eq!(device.find("one"), Err("nowhere"));
        device.start_other(30, "pts/1", "three", "/api");
        assert_eq!(device.find("one"), Err("nowhere"));
        assert_eq!(device.find("three"), at("/api", "%30"));
    }

    #[test]
    fn a_program_that_tells_no_session_leaves_it_unclear() {
        let mut device = Device::new();
        // A script in a terminal tells none, and that is no doubt.
        device.start(10, "pts/1", "/v/bin/python3 /v/bin/hermes -z hello");
        assert_eq!(device.find("one"), Err("nowhere"));
        // `session.terminal_continue` is off.
        device.start(20, "pts/2", "/v/bin/python3 /v/bin/hermes");
        assert_eq!(device.find("one"), Err("unclear"));
        // The other interface has not opened a session yet.
        let mut device = Device::new();
        device.start_other(30, "pts/1", "", "/web");
        fs::write(device.home.path().join("shown-30"), "").unwrap();
        assert_eq!(device.find("one"), Err("unclear"));
    }

    #[test]
    fn what_cannot_be_looked_at_leaves_it_unclear() {
        let mut device = Device::new();
        device.note("tty-dev-pts-1", "one", "/web", 1.0);
        device.start(10, "pts/1", "hermes");
        device.start(20, "pts/2", "hermes");
        device.variables[1].1 = None;
        assert_eq!(device.find("one"), Err("unclear"));
        let mut device = Device::new();
        device.note("tty-dev-pts-1", "one", "/web", 1.0);
        for pid in 1..=8 {
            device.start(pid, &format!("pts/{pid}"), "hermes");
        }
        assert_eq!(device.find("one"), at("/web", "%1"));
        device.start(9, "pts/9", "hermes");
        assert_eq!(device.find("one"), Err("unclear"));
    }

    #[test]
    fn the_latest_note_comes_first_and_an_unreadable_one_is_none() {
        let device = Device::new();
        device.note("tty-dev-pts-1", "one", "/old", 1.0);
        device.note("tty-dev-pts-2", "one", "/new", 2.5);
        fs::write(device.home.path().join(NOTES).join("tty-dev-pts-3"), "{").unwrap();
        fs::create_dir(device.home.path().join(NOTES).join("folder")).unwrap();
        let folders: Vec<_> = notes(device.home.path())
            .into_iter()
            .map(|note| note.folder)
            .collect();
        assert_eq!(folders, [Path::new("/new"), Path::new("/old")]);
        assert!(notes(&device.home.path().join("gone")).is_empty());
    }
}
