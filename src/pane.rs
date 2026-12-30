//! The terminal pane a session lives in, and how to bring it to the front.
//!
//! A pane is only ever read from the environment of this device's own processes or from its own record,
//! never from an event.

use std::env;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::base::names::{has_id, is_id};
use crate::base::program::find_among;
use crate::cmux::Cmux;
use crate::rex::Rex;
use crate::tab;

/// How long a terminal's commands may take together before they are given up.
pub const PATIENCE: Duration = Duration::from_secs(5);
/// Stands for a variable that is set to something that is not text.
const NOT_TEXT: &str = "\0";
/// Longest server address or socket path worth keeping.
const LONGEST: usize = 1024;
/// Where package managers put `tmux`, for a process whose `PATH` lacks them, such as an app that was started from
/// the Finder or the Dock. Homebrew on Apple silicon and on Intel, MacPorts, then the usual places elsewhere.
const TMUX_PLACES: [&str; 5] = [
    "/opt/homebrew/bin/tmux",
    "/usr/local/bin/tmux",
    "/opt/local/bin/tmux",
    "/usr/bin/tmux",
    "/home/linuxbrew/.linuxbrew/bin/tmux",
];
/// Every variable that decides about a pane. Nothing else is taken from the environment of another process.
#[cfg(unix)]
pub const VARIABLES: [&str; 7] = [
    "TERM_PROGRAM",
    "TMUX_PANE",
    "TMUX",
    "REX_BLOCK",
    "REX_SERVER",
    "CMUX_SURFACE_ID",
    "CMUX_SOCKET_PATH",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "terminal", rename_all = "snake_case")]
pub enum Pane {
    Rex {
        block: String,
        server: Option<String>,
    },
    Tmux {
        pane: String,
        socket: String,
    },
    Cmux {
        surface: String,
        socket: Option<String>,
    },
    /// Ghostty itself, only on Linux.
    Ghostty {
        surface: String,
        /// The process that Ghostty started in this surface.
        shell: i32,
    },
    /// A tab of Windows Terminal or a console window of its own, only on Windows.
    Console {
        /// The highest process that runs in it, usually a shell.
        process: u32,
        /// When that one was started, or another process may have its number.
        born: u64,
    },
    /// A tab of Terminal, only on macOS.
    AppleTerminal {
        /// Its device, such as `/dev/ttys001`.
        device: String,
        /// The highest process in the tab, usually `login`.
        process: i32,
        /// When that one was started, because a new tab can get the device of one that was closed.
        born: String,
        /// The process of Terminal.
        app: i32,
    },
    /// A session of iTerm2, which is a tab or a split of one. Only on macOS.
    Iterm2 {
        /// What iTerm2 calls it.
        place: String,
        /// These as for Terminal. iTerm2 does not say when a session is gone.
        process: i32,
        born: String,
        app: i32,
    },
    /// Only the app, for a terminal that Buddy knows nothing else about. Only on macOS.
    App {
        /// Its bundle ID.
        id: String,
        /// What the user calls it.
        name: String,
    },
}

type Vars<'a> = &'a dyn Fn(&str) -> Option<String>;

/// How a terminal shows in the environment.
struct Terminal {
    /// What it sets `TERM_PROGRAM` to. Programs started from a terminal inherit its variables, also
    /// other terminals and editors, but each sets this one anew. So it names the innermost.
    program: &'static str,
    /// The variable without which there is no pane.
    marker: &'static str,
    read: fn(Vars) -> Option<Pane>,
}

/// Without `TERM_PROGRAM`, the first one whose marker is set counts. tmux usually runs inside another
/// terminal. A Rex server keeps the variables of the terminal it was started from, also those of cmux.
const TERMINALS: [Terminal; 3] = [
    Terminal {
        program: "tmux",
        marker: "TMUX_PANE",
        read: read_tmux,
    },
    Terminal {
        program: "rex",
        marker: "REX_BLOCK",
        read: read_rex,
    },
    // It draws with Ghostty and says so. Ghostty itself has another ID, and `ghostty::own` reads that.
    Terminal {
        program: "ghostty",
        marker: "CMUX_SURFACE_ID",
        read: read_cmux,
    },
];

fn read_tmux(var: Vars) -> Option<Pane> {
    Some(Pane::Tmux {
        pane: var("TMUX_PANE")?,
        // The socket path is followed by two more fields and may contain commas itself.
        socket: var("TMUX")?.rsplitn(3, ',').last()?.to_string(),
    })
}

fn read_rex(var: Vars) -> Option<Pane> {
    Some(Pane::Rex {
        block: var("REX_BLOCK")?,
        server: var("REX_SERVER"),
    })
}

fn read_cmux(var: Vars) -> Option<Pane> {
    Some(Pane::Cmux {
        surface: var("CMUX_SURFACE_ID")?,
        socket: var("CMUX_SOCKET_PATH"),
    })
}

impl Pane {
    /// The pane this process runs in, if its terminal is known.
    pub fn from_env() -> Option<Self> {
        let known = Self::from_vars(|name| match env::var(name) {
            Ok(value) => Some(value),
            Err(env::VarError::NotPresent) => None,
            // Set, but to nothing Buddy can read. A control character never passes for a value.
            Err(env::VarError::NotUnicode(_)) => Some(NOT_TEXT.into()),
        });
        #[cfg(target_os = "linux")]
        let known = known.or_else(crate::ghostty::own);
        known
    }

    /// The pane these variables name, as they are set. `var` is only asked for those in `VARIABLES`.
    pub fn from_vars(var: impl Fn(&str) -> Option<String>) -> Option<Self> {
        // Set to nothing or to something unreadable is not the same as not set: it names no terminal
        // that Buddy knows, so nothing that was inherited counts.
        let program = var("TERM_PROGRAM");
        let var = |name: &str| var(name).filter(|value| !value.is_empty());
        // Compared as a whole and never kept, so its shape needs no other check.
        let is_innermost = |t: &&Terminal| program.as_deref().is_none_or(|name| name == t.program);
        TERMINALS
            .iter()
            .filter(is_innermost)
            .find(|terminal| var(terminal.marker).is_some())
            .and_then(|terminal| (terminal.read)(&var))
            .filter(Self::is_valid)
    }

    /// Whether every part has the expected shape. None of them can then pass for an option.
    pub fn is_valid(&self) -> bool {
        let plain = |text: &str| text.len() <= LONGEST && !text.contains(char::is_control);
        match self {
            Self::Rex { block, server } => {
                has_id(block, "block:")
                    && server.as_deref().is_none_or(|server| {
                        plain(server)
                            && server.split_once("://").is_some_and(|(scheme, _)| {
                                !scheme.is_empty()
                                    && scheme.bytes().all(|b| b.is_ascii_alphanumeric())
                            })
                    })
            }
            Self::Tmux { pane, socket } => {
                let number = pane.strip_prefix('%').unwrap_or_default();
                (1..=10).contains(&number.len())
                    && number.bytes().all(|b| b.is_ascii_digit())
                    && plain(socket)
                    && Path::new(socket).is_absolute()
            }
            // Over `cmux ssh` the socket is a network address. That surface is on another machine.
            Self::Cmux { surface, socket } => {
                is_id(surface)
                    && socket
                        .as_deref()
                        .is_none_or(|socket| plain(socket) && Path::new(socket).is_absolute())
            }
            Self::Ghostty { surface, shell } => {
                let digits = surface.strip_prefix("0x").unwrap_or_default();
                digits.len() == 16
                    && digits.bytes().all(|b| b.is_ascii_hexdigit())
                    && digits.bytes().any(|b| b != b'0')
                    && *shell > 1
            }
            Self::Console { process, born } => *process != 0 && *born != 0,
            Self::AppleTerminal {
                device,
                process,
                born,
                app,
            } => tab::is_device(device) && *process > 1 && tab::is_start(born) && *app > 1,
            Self::Iterm2 {
                place,
                process,
                born,
                app,
            } => tab::is_place(place) && *process > 1 && tab::is_start(born) && *app > 1,
            Self::App { id, name } => {
                let is_of_an_id = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
                id.len() <= LONGEST
                    && id.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && id.bytes().all(is_of_an_id)
                    && !name.is_empty()
                    && plain(name)
            }
        }
    }

    pub fn terminal(&self) -> &'static str {
        match self {
            Self::Rex { .. } => "rex",
            Self::Tmux { .. } => "tmux",
            Self::Cmux { .. } => "cmux",
            Self::Ghostty { .. } => "ghostty",
            Self::Console { .. } => "console",
            Self::AppleTerminal { .. } => "apple_terminal",
            Self::Iterm2 { .. } => "iterm2",
            Self::App { .. } => "app",
        }
    }

    /// Runs the terminal's own commands for a few seconds at most. `None` means that one of them failed
    /// and the pane may not be in front.
    pub fn focus(&self, cancelled: &AtomicBool) -> Option<()> {
        match self {
            Self::Rex { .. } => Rex::of(self, cancelled)?.focus()?,
            Self::Cmux { .. } => Cmux::of(self, cancelled)?.focus()?,
            Self::Tmux { pane, socket } => {
                let mut command = Command::new(tmux());
                // Given a pane, this changes session, window and pane.
                command.args(["-S", socket, "switch-client", "-t", pane]);
                run(command, Instant::now() + PATIENCE, cancelled)?;
            }
            #[cfg(target_os = "linux")]
            Self::Ghostty { surface, shell } => {
                crate::ghostty::focus(surface, *shell, cancelled)?;
            }
            #[cfg(not(target_os = "linux"))]
            Self::Ghostty { .. } => return None,
            #[cfg(windows)]
            Self::Console { process, born } => crate::console::focus(*process, *born, cancelled)?,
            #[cfg(not(windows))]
            Self::Console { .. } => return None,
            #[cfg(target_os = "macos")]
            Self::AppleTerminal { .. } | Self::Iterm2 { .. } => {
                let deadline = Instant::now() + PATIENCE;
                tab::focus(self, |command| run(command, deadline, cancelled))?;
            }
            #[cfg(not(target_os = "macos"))]
            Self::AppleTerminal { .. } | Self::Iterm2 { .. } => return None,
            // Nothing in it can be chosen. `raise` brings the app itself to the front.
            Self::App { .. } => return None,
        }
        Some(())
    }
}

/// The `tmux` on the `PATH`, else the first one at a place where package managers put it.
fn tmux() -> PathBuf {
    find_among("tmux", TMUX_PLACES.map(Into::into))
}

/// Returns what a successful command printed. Nothing it prints reaches this terminal.
pub fn run(mut command: Command, deadline: Instant, cancelled: &AtomicBool) -> Option<Vec<u8>> {
    // Also not after the deadline: a command that is started may act before it can be stopped.
    if cancelled.load(Ordering::Relaxed) || Instant::now() >= deadline {
        return None;
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take();
    // Read along, a full pipe would stop the command.
    let reader = thread::Builder::new().spawn(move || {
        let mut output = Vec::new();
        let _ = stdout?.take(1024 * 1024).read_to_end(&mut output);
        Some(output)
    });
    // Without a thread to spare there is no answer, which must not end the caller.
    let Ok(reader) = reader else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => return None,
            // Something the command started may still hold the pipe, so do not wait for its end.
            Ok(Some(_)) if reader.is_finished() => return reader.join().ok().flatten(),
            Ok(_) if Instant::now() < deadline && !cancelled.load(Ordering::Relaxed) => {
                thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Focuses panes in the background, so the view never waits. The latest jump replaces earlier ones.
/// Dropping it stops the command that still runs.
#[derive(Default)]
pub struct Jumper {
    cancelled: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Jumper {
    pub fn jump(&mut self, pane: Pane) {
        self.cancel();
        self.cancelled = Arc::default();
        let cancelled = Arc::clone(&self.cancelled);
        let earlier = self.worker.take();
        let worker = thread::Builder::new().spawn(move || {
            // Its command is gone before the next one starts, and joining the last covers all.
            let _ = earlier.map(JoinHandle::join);
            pane.focus(&cancelled);
        });
        self.worker = worker.ok();
    }

    /// Gives up the jump that still runs, if any.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// Gives up the jump and returns once its command is gone.
    pub fn stop(&mut self) {
        self.cancel();
        // The command is killed within moments, or soon ends by itself, but only if this process waits for it.
        let _ = self.worker.take().map(JoinHandle::join);
    }
}

impl Drop for Jumper {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tmux_is_looked_for_only_at_absolute_places_of_tmux_itself() {
        for place in TMUX_PLACES {
            let place = Path::new(place);
            assert!(place.has_root(), "{place:?}");
            assert_eq!(place.file_name().unwrap(), "tmux", "{place:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_started_once_the_deadline_has_passed() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("ran");
        let touch = || {
            let mut command = Command::new("/usr/bin/touch");
            command.arg(&mark);
            command
        };
        let never = AtomicBool::new(false);
        let now = Instant::now();
        assert_eq!(run(touch(), now, &never), None);
        assert!(!mark.exists());
        // The same command runs while there is time.
        assert!(run(touch(), now + Duration::from_secs(10), &never).is_some());
        assert!(mark.exists());
    }

    const BLOCK: &str = "block:00000000-0000-7000-8000-000000000001";
    /// In capitals, as cmux writes them.
    const SURFACE: &str = "00000000-0000-4000-8000-0000000000AB";

    fn pane(vars: &[(&str, &str)]) -> Option<Pane> {
        Pane::from_vars(|name| {
            let (_, value) = vars.iter().find(|(known, _)| *known == name)?;
            Some(value.to_string())
        })
    }

    // tmux and cmux are found by a Unix socket, whose path is not absolute on Windows.
    #[cfg(unix)]
    #[test]
    fn known_terminals_are_recognized_and_tmux_wins_inside_another() {
        let server = "unix:///tmp/a%20b/rex.sock";
        let rex = Pane::Rex {
            block: BLOCK.into(),
            server: Some(server.into()),
        };
        let vars = [("REX_BLOCK", BLOCK), ("REX_SERVER", server)];
        assert_eq!(pane(&vars), Some(rex));
        let tmux = Pane::Tmux {
            pane: "%12".into(),
            socket: "/tmp/a,b/default".into(),
        };
        let [block, server] = vars;
        let inside = [
            block,
            server,
            ("TMUX_PANE", "%12"),
            ("TMUX", "/tmp/a,b/default,77,0"),
        ];
        assert_eq!(pane(&inside), Some(tmux));
        assert_eq!(pane(&[]), None);
    }

    // tmux and cmux are found by a Unix socket, whose path is not absolute on Windows.
    #[cfg(unix)]
    #[test]
    fn cmux_is_recognized_unless_another_terminal_runs_inside() {
        let socket = "/tmp/a b/cmux.sock";
        let vars = [("CMUX_SURFACE_ID", SURFACE), ("CMUX_SOCKET_PATH", socket)];
        let cmux = |socket: Option<&str>| Pane::Cmux {
            surface: SURFACE.into(),
            socket: socket.map(Into::into),
        };
        assert_eq!(pane(&vars), Some(cmux(Some(socket))));
        assert_eq!(pane(&vars[..1]), Some(cmux(None)));
        assert_eq!(pane(&vars[1..]), None);
        for (inner, terminal) in [
            (
                [("TMUX_PANE", "%12"), ("TMUX", "/tmp/default,77,0")],
                Some("tmux"),
            ),
            (
                [("REX_BLOCK", BLOCK), ("REX_SERVER", "unix:///tmp/rex.sock")],
                Some("rex"),
            ),
            // Inside another terminal that cannot be found again. The one around it would be wrong.
            ([("TMUX_PANE", "12"), ("TMUX", "/tmp/default,77,0")], None),
            (
                [
                    ("REX_BLOCK", "left"),
                    ("REX_SERVER", "unix:///tmp/rex.sock"),
                ],
                None,
            ),
        ] {
            let found = pane(&[inner, vars].concat());
            assert_eq!(found.as_ref().map(Pane::terminal), terminal, "{inner:?}");
        }
    }

    // tmux and cmux are found by a Unix socket, whose path is not absolute on Windows.
    #[cfg(unix)]
    #[test]
    fn only_the_innermost_terminal_counts() {
        let tmux = [("TMUX_PANE", "%12"), ("TMUX", "/tmp/default,77,0")];
        let rex = [("REX_BLOCK", BLOCK), ("REX_SERVER", "unix:///tmp/rex.sock")];
        let cmux = [
            ("CMUX_SURFACE_ID", SURFACE),
            ("CMUX_SOCKET_PATH", "/tmp/cmux.sock"),
        ];
        let long = "rex".repeat(LONGEST);
        for (program, vars, terminal) in [
            ("tmux", tmux.to_vec(), Some("tmux")),
            ("rex", rex.to_vec(), Some("rex")),
            ("ghostty", cmux.to_vec(), Some("cmux")),
            // Measured in cmux, started from a Rex pane.
            ("ghostty", [rex, cmux].concat(), Some("cmux")),
            ("rex", [rex, cmux].concat(), Some("rex")),
            ("tmux", [tmux, rex].concat(), Some("tmux")),
            ("tmux", [tmux, cmux].concat(), Some("tmux")),
            // A terminal started from tmux, or a tmux before 3.2.
            ("rex", [tmux, rex].concat(), Some("rex")),
            ("ghostty", [tmux, rex, cmux].concat(), Some("cmux")),
            // The innermost one names no pane, and the others are not where the user looks.
            ("tmux", [rex, cmux].concat(), None),
            (
                "tmux",
                [("TMUX_PANE", "12"), tmux[1], rex[0]].to_vec(),
                None,
            ),
            ("rex", [tmux, cmux].concat(), None),
            ("ghostty", [tmux, rex].concat(), None),
            // Editors and other terminals, or nothing that has a pane.
            ("vscode", rex.to_vec(), None),
            ("zed", [rex, cmux].concat(), None),
            ("Apple_Terminal", tmux.to_vec(), None),
            ("iTerm.app", cmux.to_vec(), None),
            ("Rex", rex.to_vec(), None),
            ("rex ", rex.to_vec(), None),
            ("rex\n", rex.to_vec(), None),
            (&long, rex.to_vec(), None),
            // Set, but to nothing or to something that is not text.
            ("", rex.to_vec(), None),
            ("", [tmux, rex, cmux].concat(), None),
            (NOT_TEXT, cmux.to_vec(), None),
        ] {
            let found = pane(&[&[("TERM_PROGRAM", program)], &vars[..]].concat());
            let found = found.as_ref().map(Pane::terminal);
            assert_eq!(found, terminal, "{program} {vars:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_hangs_is_given_up() {
        let start = Instant::now();
        let deadline = start + Duration::from_millis(50);
        let mut command = Command::new("/bin/sleep");
        command.arg("10");
        assert_eq!(run(command, deadline, &AtomicBool::new(false)), None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_leaves_its_output_open_is_given_up() {
        let start = Instant::now();
        let deadline = start + Duration::from_millis(50);
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "/bin/sleep 10 &"]);
        assert_eq!(run(command, deadline, &AtomicBool::new(false)), None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_console_is_known_by_a_process_and_its_start() {
        let read = |process: u32, born: u64| {
            let record = format!(r#"{{"terminal":"console","process":{process},"born":{born}}}"#);
            let pane: Pane = serde_json::from_str(&record).unwrap();
            assert_eq!(serde_json::to_string(&pane).unwrap(), record);
            pane
        };
        // A start of today does not fit into a number with a fraction, as other readers of JSON have.
        let pane = read(4242, 134_113_860_000_000_001);
        assert!(pane.is_valid());
        assert_eq!(pane.terminal(), "console");
        assert!(!read(0, 1).is_valid() && !read(1, 0).is_valid());
    }

    #[test]
    fn an_app_is_only_named_by_what_cannot_be_an_option_or_a_path() {
        let read = |id: &str, name: &str| {
            let record = serde_json::json!({"terminal": "app", "id": id, "name": name});
            serde_json::from_value::<Pane>(record).unwrap()
        };
        let wave = read("dev.commandline.waveterm", "Wave");
        assert!(wave.is_valid());
        assert_eq!(wave.terminal(), "app");
        assert_eq!(wave.focus(&AtomicBool::new(false)), None);
        assert!(read("org.example.My-App_2", "Terminal für alle").is_valid());
        let endless = "a".repeat(LONGEST + 1);
        for id in [
            "", "-b", ".app", "/bin/sh", "a b", "a\n", "ä.b", "a=b", &endless,
        ] {
            assert!(!read(id, "Wave").is_valid(), "{id}");
        }
        for name in ["", "a\nb", "\u{1b}[31m", &endless] {
            assert!(!read("dev.commandline.waveterm", name).is_valid(), "{name}");
        }
    }

    /// These texts are in the `panes.json` of every user. A record that was written by one version has to be read by the
    /// next, so they are written out here and not made from the names in the code.
    #[test]
    fn the_record_of_every_terminal_stays_as_it_is() {
        let born = "Tue Dec 29 18:01:02 2026";
        for (pane, record) in [
            (
                Pane::Rex {
                    block: BLOCK.into(),
                    server: Some("unix:///tmp/rex.sock".into()),
                },
                r#"{"terminal":"rex","block":"block:00000000-0000-7000-8000-000000000001","server":"unix:///tmp/rex.sock"}"#,
            ),
            (
                Pane::Rex {
                    block: BLOCK.into(),
                    server: None,
                },
                r#"{"terminal":"rex","block":"block:00000000-0000-7000-8000-000000000001","server":null}"#,
            ),
            (
                Pane::Tmux {
                    pane: "%12".into(),
                    socket: "/tmp/tmux/default".into(),
                },
                r#"{"terminal":"tmux","pane":"%12","socket":"/tmp/tmux/default"}"#,
            ),
            (
                Pane::Cmux {
                    surface: SURFACE.into(),
                    socket: Some("/tmp/cmux.sock".into()),
                },
                r#"{"terminal":"cmux","surface":"00000000-0000-4000-8000-0000000000AB","socket":"/tmp/cmux.sock"}"#,
            ),
            (
                Pane::Cmux {
                    surface: SURFACE.into(),
                    socket: None,
                },
                r#"{"terminal":"cmux","surface":"00000000-0000-4000-8000-0000000000AB","socket":null}"#,
            ),
            (
                Pane::Ghostty {
                    surface: "0x00000000000000ab".into(),
                    shell: 420,
                },
                r#"{"terminal":"ghostty","surface":"0x00000000000000ab","shell":420}"#,
            ),
            (
                Pane::Console {
                    process: 4242,
                    born: 134_113_860_000_000_001,
                },
                r#"{"terminal":"console","process":4242,"born":134113860000000001}"#,
            ),
            (
                Pane::AppleTerminal {
                    device: "/dev/ttys003".into(),
                    process: 420,
                    born: born.into(),
                    app: 400,
                },
                r#"{"terminal":"apple_terminal","device":"/dev/ttys003","process":420,"born":"Tue Dec 29 18:01:02 2026","app":400}"#,
            ),
            (
                Pane::Iterm2 {
                    place: format!("w0t1p0:{SURFACE}"),
                    process: 420,
                    born: born.into(),
                    app: 400,
                },
                r#"{"terminal":"iterm2","place":"w0t1p0:00000000-0000-4000-8000-0000000000AB","process":420,"born":"Tue Dec 29 18:01:02 2026","app":400}"#,
            ),
            (
                Pane::App {
                    id: "org.example.wave".into(),
                    name: "Wave".into(),
                },
                r#"{"terminal":"app","id":"org.example.wave","name":"Wave"}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&pane).unwrap(), record);
            assert_eq!(serde_json::from_str::<Pane>(record).unwrap(), pane);
        }
    }

    /// The search for Codex takes only `VARIABLES` from the environment of another process, so one that is missing there
    /// would only be missed by that search.
    ///
    /// This asks with every set of these variables, for every terminal in `TERMINALS`. It cannot see a variable that is
    /// read only after another value than the ones here, nor one that is read past `from_vars`, as `tab::of` and
    /// `ghostty::own` do for terminals in which that search finds no pane.
    #[cfg(unix)]
    #[test]
    fn a_pane_is_read_from_the_listed_variables_and_no_others() {
        use std::cell::RefCell;
        use std::collections::BTreeSet;

        let known = [
            ("TMUX_PANE", "%12"),
            ("TMUX", "/tmp/default,77,0"),
            ("REX_BLOCK", BLOCK),
            ("REX_SERVER", "unix:///tmp/rex.sock"),
            ("CMUX_SURFACE_ID", SURFACE),
            ("CMUX_SOCKET_PATH", "/tmp/cmux.sock"),
        ];
        let programs = TERMINALS.map(|terminal| Some(terminal.program));
        let asked = RefCell::new(BTreeSet::new());
        for program in [&programs[..], &[None, Some(""), Some("other")]].concat() {
            for set in 0..1 << known.len() {
                // Another variable may only be read once one that is not listed has a value.
                for unlisted in [None, Some("1")] {
                    Pane::from_vars(|name| {
                        asked.borrow_mut().insert(name.to_string());
                        let at = known.iter().position(|(known, _)| *known == name);
                        let value = match at {
                            _ if name == "TERM_PROGRAM" => program,
                            Some(at) => (set & (1 << at) != 0).then_some(known[at].1),
                            None => unlisted,
                        };
                        value.map(Into::into)
                    });
                }
            }
        }
        let listed = VARIABLES.map(String::from);
        assert_eq!(asked.into_inner(), BTreeSet::from(listed));
    }

    #[test]
    fn malformed_values_are_refused() {
        let short = &BLOCK[..BLOCK.len() - 1];
        let long = format!("{BLOCK}0");
        let id = &BLOCK["block:".len()..];
        for block in ["block:", "--help", "left", short, &long, id] {
            assert_eq!(pane(&[("REX_BLOCK", block)]), None, "{block}");
        }
        let endless = format!("unix:///{}", "a".repeat(LONGEST));
        for server in [
            "--help",
            "--a://b",
            "://b",
            "studio",
            "unix:///a\nb",
            &endless,
        ] {
            let vars = [("REX_BLOCK", BLOCK), ("REX_SERVER", server)];
            assert_eq!(pane(&vars), None, "{server}");
        }
        for id in ["%", "12", "%1;x", "%-1", "%12345678901", "-t"] {
            let vars = [("TMUX_PANE", id), ("TMUX", "/tmp/default,1,0")];
            assert_eq!(pane(&vars), None, "{id}");
        }
        for tmux in ["default,1,0", ",1,0", "-S,1,0", "/tmp/a\x1b,1,0"] {
            let vars = [("TMUX_PANE", "%1"), ("TMUX", tmux)];
            assert_eq!(pane(&vars), None, "{tmux}");
        }
        assert_eq!(pane(&[("TMUX_PANE", "%1")]), None);
        let (short, long) = (&SURFACE[1..], format!("{SURFACE}0"));
        for surface in ["surface:4", "4", "--help", "a\nb", short, &long] {
            assert_eq!(pane(&[("CMUX_SURFACE_ID", surface)]), None, "{surface}");
        }
        let endless = format!("/{}", "a".repeat(LONGEST));
        for socket in [
            "--help",
            "cmux.sock",
            "127.0.0.1:4000",
            "/tmp/a\x1b",
            &endless,
        ] {
            let vars = [("CMUX_SURFACE_ID", SURFACE), ("CMUX_SOCKET_PATH", socket)];
            assert_eq!(pane(&vars), None, "{socket}");
        }
    }
}
