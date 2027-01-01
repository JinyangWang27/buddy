//! Finds where the user has a session of Hermes before them: in which folder, and in which terminal.
//!
//! Hermes 1.1 runs the turns of all sessions in one background process, its gateway, and the hooks too. What a hook gets
//! there is of no use for this: the payload has the folder of the gateway, and the variables are those of the terminal
//! that happened to start it. But Hermes notes which session a terminal shows. Its usual interface does that in a file
//! per terminal, for `hermes --continue`. The one of `hermes --tui` does it in a file that one of its variables names.
//!
//! So this goes over the programs of Hermes that have a terminal, and asks for each which session it shows. That names
//! the session and not only its folder, so several sessions in one folder are no problem. But Hermes does not note each
//! change: after `/resume` and `/branch`, the note still names the session before. So a session that no terminal shows is
//! nothing special, and the record calls every pane inferred.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Deserialize;

use super::super::Report;
use super::super::processes::{self, MOST, PATIENCE, Variables, is_terminal};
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
/// Set if it runs in a web page. Its variables are those of the gateway then.
const IN_BROWSER: &str = "HERMES_TUI_DASHBOARD";
/// How much older than its program a note may seem, because `ps` counts whole seconds.
const BLUR: f64 = 2.0;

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
    /// A script asked once, and nobody waits for it.
    Nowhere,
    /// Nobody can tell.
    Unclear,
}

/// Whether the gateway of Hermes runs this hook, and not the program in the terminal of the session.
pub fn is_apart() -> bool {
    env::var_os(GATEWAY).is_some_and(|value| value == "1")
}

/// Where a session is that the gateway runs for a terminal. Only for a prompt: what comes after it is about a session
/// that is on record. `is_new` is whether it is the first one of the session.
pub fn of(session: &str, is_new: bool) -> Seat {
    let session = session.to_string();
    let found = processes::search(PATIENCE_AT_PROMPT, move |deadline| {
        let notes = notes(&folder_in(HOME)?);
        // The folder of a session stays the same, however old the note is.
        if let Some(note) = notes.iter().find(|note| note.session == session) {
            return Some(Seat::In(note.folder.clone()));
        }
        Some(search(&session, &notes, deadline)?.seat(is_new))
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
        let screen = search(&session, &notes, deadline)?.only_one()?;
        processes::pane(&screen.variables).map(KnownPane::inferred)
    })
}

/// What the usual interface noted about a terminal.
struct Note {
    /// As `name_of` has it.
    terminal: String,
    session: String,
    folder: PathBuf,
    /// When it was written, in seconds since 1970.
    at: f64,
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
    let mut notes: Vec<Note> = files
        .filter_map(|file| {
            let file = file.ok()?;
            let terminal = file.file_name().into_string().ok()?;
            let note: File = serde_json::from_slice(&fs::read(file.path()).ok()?).ok()?;
            Some(Note {
                terminal,
                session: note.session_id,
                folder: note.cwd,
                at: note.ts,
            })
        })
        .collect();
    notes.sort_by(|one, other| other.at.total_cmp(&one.at));
    notes
}

/// What Hermes calls the file about this terminal, from how `ps` calls it: `tty-dev-pts-3` for `pts/3`.
fn name_of(terminal: &str) -> String {
    format!("tty-dev-{}", terminal.replace('/', "-"))
}

/// A program of Hermes: one of the interfaces, or something else that it does.
struct Program<'a> {
    pid: i32,
    terminal: &'a str,
    /// For how long it runs, in seconds.
    age: f64,
    asks_once: bool,
}

impl<'a> Program<'a> {
    /// From a line of `ps` with `etime` and `args`.
    fn read(process: &processes::Process<'a>) -> Option<Self> {
        let (age, arguments) = process.more.split_once(' ')?;
        let words: Vec<&str> = arguments.split_whitespace().collect();
        let name = |word: &str| word.rsplit('/').next().unwrap_or_default().to_lowercase();
        // `hermes` itself, or Python or Node with a file of it. What follows can be a prompt.
        let is_hermes = |word: &&str| {
            ["hermes", "hermes_cli.main"].contains(&&*name(word))
                || word.ends_with("ui-tui/dist/entry.js")
                // As packages have it.
                || word.contains("hermes") && word.ends_with("/entry.js")
        };
        let at = words.iter().take(8).position(is_hermes)?;
        let (before, after) = (&words[..at], &words[at + 1..]);
        let runs_files = |word: &&str| {
            let name = name(word);
            name.starts_with("python") || name.starts_with("node")
        };
        if at > 0 && !before.iter().any(runs_files) {
            return None;
        }
        // Other words can come before these, but no prompt.
        let mut options = after
            .iter()
            .take_while(|word| !word.starts_with("-q") && !word.starts_with("--query"));
        let asks_once = options.any(|word| word.starts_with("-z") || word.starts_with("--oneshot"));
        Some(Self {
            pid: process.pid,
            terminal: process.terminal,
            age: seconds(age)?,
            asks_once,
        })
    }
}

/// How `ps` writes a time that passed: `[[days-]hours:]minutes:seconds`.
fn seconds(time: &str) -> Option<f64> {
    let (days, time) = time.split_once('-').unwrap_or(("0", time));
    let mut sum: u32 = days.parse().ok()?;
    let parts: Vec<&str> = time.split(':').collect();
    // Without hours, there are none.
    for (part, size) in ["0"; 3]
        .iter()
        .take(3 - parts.len().min(3))
        .chain(&parts)
        .zip([24, 60, 60])
    {
        sum = sum.checked_mul(size)?.checked_add(part.parse().ok()?)?;
    }
    Some(sum.into())
}

/// A terminal with Hermes in it.
struct Screen {
    /// The ID of the session it shows, if Hermes tells.
    session: Option<String>,
    folder: Option<PathBuf>,
    /// Whether the folder is only that of the start. A session from before that can have another one.
    is_of_start: bool,
    /// Those of a program there. All got them from the terminal. None if they are of no use.
    variables: Variables,
}

/// What the look at all of them found.
struct Found {
    /// The terminals that show the session.
    here: Vec<Screen>,
    /// Whether a script asks Hermes something right now, and every terminal shows another session.
    is_script: bool,
}

impl Found {
    fn seat(self, is_new: bool) -> Seat {
        let is_script = self.is_script && self.here.is_empty();
        match self.only_one() {
            Some(screen) if screen.is_of_start && !is_new => Seat::Unclear,
            Some(screen) => screen.folder.map_or(Seat::Unclear, Seat::In),
            // shortcut: so a session that Buddy does not know is lost after `/resume` or `/branch`, until the next prompt,
            // if a script asks at the same moment. Nothing in the payload tells the two apart.
            None if is_script => Seat::Nowhere,
            None => Seat::Unclear,
        }
    }

    fn only_one(mut self) -> Option<Screen> {
        let screen = self.here.pop()?;
        self.here.is_empty().then_some(screen)
    }
}

/// Looks at every terminal with Hermes in it. `None` if the processes cannot be listed.
fn search(session: &str, notes: &[Note], deadline: Instant) -> Option<Found> {
    let table = processes::table(&["etime", "args"], deadline)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let wanted = [&VARIABLES[..], &[SHOWN, FOLDER, IN_BROWSER]].concat();
    let variables = |pid| processes::variables(pid, &wanted, deadline);
    let user = processes::user()?;
    look(session, &table, user, now.as_secs_f64(), notes, variables)
}

/// `None` if there are too many.
fn look(
    session: &str,
    table: &str,
    user: u32,
    now: f64,
    notes: &[Note],
    variables: impl Fn(i32) -> Option<Variables>,
) -> Option<Found> {
    let programs: Vec<Program> = processes::of_user(table, user)
        .filter_map(|process| Program::read(&process))
        .collect();
    // A script may have no terminal, and needs none.
    let asks = programs.iter().any(|program| program.asks_once);
    let seated = || {
        let seated = |program: &&Program| is_terminal(program.terminal) && !program.asks_once;
        programs.iter().filter(seated)
    };
    if seated().count() > MOST {
        return None;
    }
    let mut terminals: Vec<&str> = seated().map(|program| program.terminal).collect();
    terminals.sort_unstable();
    terminals.dedup();
    let screens: Vec<Screen> = terminals
        .into_iter()
        .map(|terminal| {
            let there: Vec<&Program> = seated().filter(|p| p.terminal == terminal).collect();
            // A note from before all that runs there is about something else.
            let age = there.iter().map(|program| program.age).fold(0.0, f64::max);
            let note = notes
                .iter()
                .find(|note| note.terminal == name_of(terminal))
                .filter(|note| note.at + BLUR >= now - age);
            let all: Option<Vec<Variables>> = there.iter().map(|p| variables(p.pid)).collect();
            screen(all.unwrap_or_default(), note)
        })
        .collect();
    let is_clear = screens.iter().all(|screen| screen.session.is_some());
    let is_here = |screen: &Screen| screen.session.as_deref() == Some(session);
    Some(Found {
        here: screens.into_iter().filter(is_here).collect(),
        is_script: asks && is_clear,
    })
}

/// What a terminal shows, by the variables of the programs there and the note about it. There are no variables if those of
/// one program cannot be read, and it may be the one that matters.
fn screen(mut all: Vec<Variables>, note: Option<&Note>) -> Screen {
    // The other interface is a program of its own below `hermes`, which notes nothing about it. What a note says about this
    // terminal is from before.
    let other = all
        .iter()
        .position(|variables| value(variables, SHOWN).is_some());
    let Some(other) = other else {
        let variables = all.pop();
        let note = note.filter(|_| variables.is_some());
        return Screen {
            session: note.map(|note| note.session.clone()),
            folder: note.map(|note| note.folder.clone()),
            is_of_start: false,
            variables: variables.unwrap_or_default(),
        };
    };
    let mut variables = all.swap_remove(other);
    let session = value(&variables, SHOWN).and_then(|file| shown_in(Path::new(file)));
    let folder = value(&variables, FOLDER).map(PathBuf::from);
    if value(&variables, IN_BROWSER).is_some() {
        variables.clear();
    }
    Screen {
        session,
        folder,
        is_of_start: true,
        variables,
    }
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
    const NOW: f64 = 1_800_000_000.0;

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

        /// Hermes notes the session of a terminal, so many seconds ago.
        fn note(&self, name: &str, session: &str, folder: &str, ago: f64) {
            let note = serde_json::json!({"session_id": session, "cwd": folder, "ts": NOW - ago});
            fs::write(self.home.path().join(NOTES).join(name), note.to_string()).unwrap();
        }

        /// Starts a program in tmux, a minute ago.
        fn start(&mut self, pid: i32, terminal: &str, program: &str) -> &mut Variables {
            self.table += &format!("{pid} 1 {terminal} {USER}    01:00 {program}\n");
            let pane = vec![
                ("TMUX_PANE", format!("%{pid}")),
                ("TMUX", "/tmp/tmux,1,0".into()),
            ];
            self.variables.push((pid, Some(pane)));
            self.variables.last_mut().unwrap().1.as_mut().unwrap()
        }

        /// Starts the other interface, which shows this session.
        fn start_other(
            &mut self,
            pid: i32,
            terminal: &str,
            session: &str,
            folder: &str,
        ) -> &mut Variables {
            let file = self.home.path().join(format!("shown-{pid}"));
            fs::write(&file, format!("{{\"session_id\":\"{session}\"}}")).unwrap();
            self.start(pid, terminal, "/bin/python3 /bin/hermes --tui");
            let program = "/a/node --expose-gc /a/hermes-agent/ui-tui/dist/entry.js";
            let variables = self.start(pid + 1, terminal, program);
            variables.push((SHOWN, file.to_str().unwrap().into()));
            variables.push((FOLDER, folder.into()));
            variables
        }

        fn look(&self, session: &str) -> Option<Found> {
            let variables = |pid| {
                let (_, found) = self.variables.iter().find(|(known, _)| *known == pid)?;
                found.clone()
            };
            let notes = notes(self.home.path());
            look(session, &self.table, USER, NOW, &notes, variables)
        }

        #[track_caller]
        fn assert(&self, session: &str, seat: Seat, pane: Option<&str>) {
            let found = self.look(session).map(|found| found.seat(true));
            assert_eq!(found.unwrap_or(Seat::Unclear), seat, "{session}");
            let screen = self.look(session).and_then(Found::only_one);
            let found =
                screen.and_then(|screen| value(&screen.variables, "TMUX_PANE").map(String::from));
            assert_eq!(found.as_deref(), pane, "{session}");
        }
    }

    fn at(folder: &str) -> Seat {
        Seat::In(folder.into())
    }

    #[test]
    fn each_terminal_is_that_of_the_session_it_shows() {
        let mut device = Device::new();
        device.note("tty-dev-pts-1", "one", "/web", 59.0);
        device.note("tty-dev-pts-12", "two", "/web", 1.0);
        device.start(10, "pts/1", "/v/bin/python3 /v/bin/hermes");
        device.start(20, "pts/12", "hermes chat -q say -z");
        device.start_other(30, "ttys003", "three", "/a b");
        // The gateway.
        device.start(50, "?", "/v/bin/python3 -m hermes_cli.main gateway run");
        device.assert("one", at("/web"), Some("%10"));
        device.assert("two", at("/web"), Some("%20"));
        device.assert("three", at("/a b"), Some("%31"));
        // `/resume` and `/branch` leave the note as it was.
        device.assert("four", Seat::Unclear, None);
    }

    #[test]
    fn a_note_counts_only_for_hermes_and_if_it_is_from_its_time() {
        let mut device = Device::new();
        // Hermes is gone, and other programs have its name somewhere.
        device.note("tty-dev-pts-1", "one", "/web", 5.0);
        device.assert("one", Seat::Unclear, None);
        for (pid, program) in [
            (10, "tail -f /home/you/.hermes/config.yaml"),
            (11, "vim /home/you/hermes/seat.rs"),
            (12, "vim hermes"),
            (13, "/bin/python3 -m http.server"),
            (14, "/bin/python3 /bin/hermes -z hello"),
        ] {
            device.start(pid, "pts/1", program);
        }
        device.assert("one", Seat::Nowhere, None);
        // The same session in another terminal, where it goes on.
        device.note("tty-dev-pts-2", "one", "/web", 4.0);
        device.start(20, "pts/2", "hermes");
        device.assert("one", at("/web"), Some("%20"));
        // A note from before this program.
        device.note("tty-dev-pts-3", "three", "/web", 63.0);
        device.start(30, "pts/3", "hermes");
        device.assert("three", Seat::Unclear, None);
        // The other interface writes none.
        device.start_other(40, "pts/4", "four", "/api");
        device.note("tty-dev-pts-4", "five", "/web", 5.0);
        device.assert("five", Seat::Unclear, None);
        device.assert("four", at("/api"), Some("%41"));
    }

    #[test]
    fn a_session_in_two_terminals_has_no_pane() {
        let mut device = Device::new();
        for number in 1..=2 {
            device.note(&format!("tty-dev-pts-{number}"), "one", "/web", 5.0);
            device.start(number, &format!("pts/{number}"), "hermes");
        }
        device.assert("one", Seat::Unclear, None);
    }

    #[test]
    fn nobody_sits_there_only_if_a_script_asks() {
        for (program, is_script) in [
            ("/bin/python3 /bin/hermes -z hello", true),
            ("/bin/python3 /bin/hermes -m mine --oneshot=hello", true),
            (
                "/a b/Python.app/Contents/MacOS/Python -I /a b/hermes -zhello",
                true,
            ),
            ("hermes chat --oneshot -q hello", true),
            ("hermes chat -q say -z", false),
            ("hermes chat --query=say -z", false),
            ("hermes", false),
            ("grep -z hermes", false),
        ] {
            let mut device = Device::new();
            device.start(10, "?", program);
            let seat = if is_script {
                Seat::Nowhere
            } else {
                Seat::Unclear
            };
            device.assert("one", seat, None);
            // The session may be that of a terminal that tells none.
            device.start(20, "pts/1", "hermes");
            device.assert("one", Seat::Unclear, None);
        }
    }

    #[test]
    fn what_the_variables_of_the_other_interface_say_is_not_always_about_its_terminal() {
        let mut device = Device::new();
        // The folder is that of the start, so it counts only for a session that begins here.
        device.start_other(10, "pts/1", "one", "/home/you");
        device.assert("one", at("/home/you"), Some("%11"));
        let resumed = device.look("one").unwrap().seat(false);
        assert_eq!(resumed, Seat::Unclear);
        // In a web page, the gateway started it.
        let in_browser = device.start_other(20, "pts/2", "two", "/web");
        in_browser.push((IN_BROWSER, "1".into()));
        device.assert("two", at("/web"), None);
        // It has not opened a session yet.
        device.start_other(30, "pts/3", "", "/web");
        fs::write(device.home.path().join("shown-30"), "").unwrap();
        device.assert("three", Seat::Unclear, None);
    }

    #[test]
    fn the_other_interface_is_known_wherever_it_is_installed() {
        for file in [
            "/src/mine/ui-tui/dist/entry.js",
            "/lib/hermes_cli/tui_dist/entry.js",
            "/nix/lib/hermes-tui/dist/entry.js",
        ] {
            let mut device = Device::new();
            device.start_other(10, "pts/1", "one", "/web");
            let usual = "/a/hermes-agent/ui-tui/dist/entry.js";
            device.table = device.table.replace(usual, file);
            device.assert("one", at("/web"), Some("%11"));
        }
    }

    #[test]
    fn what_cannot_be_looked_at_leaves_it_unclear() {
        let mut device = Device::new();
        for number in 1..=8 {
            device.note(
                &format!("tty-dev-pts-{number}"),
                &format!("s{number}"),
                "/web",
                5.0,
            );
            device.start(number, &format!("pts/{number}"), "hermes");
        }
        device.start(20, "?", "hermes -z hello");
        device.variables[0].1 = None;
        device.assert("s1", Seat::Unclear, None);
        device.assert("s2", at("/web"), Some("%2"));
        device.start(9, "pts/9", "hermes");
        device.assert("s2", Seat::Unclear, None);
    }

    #[test]
    fn the_time_since_a_start_is_read_as_ps_writes_it() {
        for (text, expected) in [
            ("00:05", Some(5.0)),
            ("59:59", Some(3599.0)),
            ("02:00:01", Some(7201.0)),
            ("3-00:01:00", Some(259_260.0)),
            ("5", Some(5.0)),
            ("", None),
            ("a:b", None),
            ("999999999-00:00:00", None),
        ] {
            assert_eq!(seconds(text), expected, "{text}");
        }
    }

    #[test]
    fn the_latest_note_comes_first_and_an_unreadable_one_is_none() {
        let device = Device::new();
        device.note("tty-dev-pts-1", "one", "/old", 9.0);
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
