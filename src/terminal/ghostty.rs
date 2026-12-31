//! Goes to a tab or split of Ghostty on Linux, where Hyprland shows its windows.
//!
//! Ghostty has no command for this. Since 1.4, it gives each shell the ID of its surface, and presents a surface when
//! it is asked over D-Bus, which selects the tab and the split. Its window then asks the compositor for attention, and
//! only that tells which one it was. Hyprland says so on its event socket, whether or not it lets the window come to
//! the front by itself. A bell in another window asks for attention too, so one word is not enough. Ghostty is asked again
//! until its window has the focus and none asks for attention any more. No window is ever chosen by its title or its order.

use std::cell::Cell;
use std::env;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::base::program::find;

use super::command::{PATIENCE, run};
use super::pane::{Pane, ghostty_id};

const SURFACE: &str = "GHOSTTY_SURFACE_ID";
/// The name of Ghostty's process.
const NAME: &str = "ghostty";
/// Processes between a hook and its shell. There are a handful, and a table that changes must not go round for ever.
const DEEPEST: usize = 64;
/// How long Hyprland may take to name the window. Usually some milliseconds.
const ATTENTION: Duration = Duration::from_secs(2);
/// The same if Ghostty has the focus. A window that has it does not ask for attention, so most likely nothing comes.
const NO_ATTENTION: Duration = Duration::from_millis(700);
/// The least and the most of that once Hyprland has named a window, and it is known how long it takes.
const NO_MORE: (Duration, Duration) = (Duration::from_millis(200), NO_ATTENTION);
/// How long a word may still take once Ghostty has answered.
const LATE: Duration = Duration::from_millis(100);
/// How often Ghostty is asked. Two or three times are usual, and more only if other windows ask for attention meanwhile.
const MOST: usize = 7;
/// How long one answer of Hyprland may take.
const ANSWER: Duration = Duration::from_secs(1);
/// How often a wait looks whether it was cancelled.
const LOOK: Duration = Duration::from_millis(50);
/// More than Hyprland ever says about its windows.
const LONGEST: usize = 4 * 1024 * 1024;

/// Where everything is that is not Buddy's. The tests put their own there.
struct System {
    proc: PathBuf,
    /// Holds a folder with two sockets for each running Hyprland.
    hypr: PathBuf,
    busctl: PathBuf,
}

/// The surface this process runs in, if its terminal is Ghostty itself and the variables of this process say so.
pub(super) fn own() -> Option<Pane> {
    let is_ghostty = env::var("TERM_PROGRAM").is_ok_and(|program| program == NAME);
    // cmux says that it is Ghostty too. What it knows is read before this is asked.
    if !is_ghostty || env::var_os("CMUX_SURFACE_ID").is_some() {
        return None;
    }
    let surface = env::var(SURFACE).ok()?;
    let parent = rustix::process::getppid()?.as_raw_nonzero().get();
    own_in(Path::new("/proc"), parent, surface)
}

/// Another terminal that was started from Ghostty may pass on its variables. So the first process above with a
/// terminal of its own has to be a child of Ghostty and to have the same ID.
fn own_in(proc: &Path, mut pid: i32, surface: String) -> Option<Pane> {
    ghostty_id(&surface)?;
    for _ in 0..DEEPEST {
        let process = Process::read(proc, pid)?;
        if process.session == pid && process.terminal != 0 {
            host(proc, pid, &surface)?;
            return Some(Pane::Ghostty {
                surface,
                shell: pid,
            });
        }
        pid = process.parent;
    }
    None
}

/// The Ghostty that shows this surface, if the shell that it started there still runs. A process that got the number
/// of an ended shell has another parent or another surface.
fn host(proc: &Path, shell: i32, surface: &str) -> Option<i32> {
    let parent = Process::read(proc, shell)?.parent;
    let is_ghostty = Process::read(proc, parent)?.name == NAME;
    let environ = fs::read(proc.join(format!("{shell}/environ"))).ok()?;
    let mut values = environ
        .split(|&byte| byte == 0)
        .filter_map(|entry| entry.strip_prefix(SURFACE.as_bytes())?.strip_prefix(b"="));
    let is_same = values.next() == Some(surface.as_bytes()) && values.next().is_none();
    (is_ghostty && is_same).then_some(parent)
}

struct Process {
    name: String,
    parent: i32,
    session: i32,
    /// Zero without one.
    terminal: i32,
}

impl Process {
    fn read(proc: &Path, pid: i32) -> Option<Self> {
        let text = fs::read(proc.join(format!("{pid}/stat"))).ok()?;
        let text = String::from_utf8_lossy(&text);
        // The name may hold spaces and parentheses itself. No field after it does.
        let (start, rest) = text.rsplit_once(')')?;
        let (_, name) = start.split_once('(')?;
        let mut fields = rest.split_whitespace().skip(1);
        let mut number = || fields.next()?.parse().ok();
        let (parent, _group, session, terminal) = (number()?, number()?, number()?, number()?);
        Some(Self {
            name: name.into(),
            parent,
            session,
            terminal,
        })
    }
}

/// Brings the surface to the front. `None` if it is gone, or if Hyprland did not say which window shows it.
pub(super) fn focus(surface: &str, shell: i32, cancelled: &AtomicBool) -> Option<()> {
    let runtime = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    let system = System {
        proc: "/proc".into(),
        hypr: runtime.is_absolute().then(|| runtime.join("hypr"))?,
        busctl: find("busctl", Some("/usr/bin/busctl".into())),
    };
    let deadline = Instant::now() + PATIENCE;
    focus_in(&system, surface, shell, deadline, cancelled)
}

fn focus_in(
    system: &System,
    surface: &str,
    shell: i32,
    deadline: Instant,
    cancelled: &AtomicBool,
) -> Option<()> {
    let id = ghostty_id(surface)?;
    let ghostty = host(&system.proc, shell, surface)?;
    let (hyprland, windows) = hyprland_with(&system.hypr, ghostty, deadline, cancelled)?;
    let bus = Bus {
        busctl: &system.busctl,
        deadline,
        cancelled,
    };
    let door = bus.door(ghostty, &windows.first()?.class)?;
    let is_its_own = |address: u64| windows.iter().any(|window| window.address == address);
    // Listened to before Ghostty is asked, so that nothing is missed.
    let mut events = hyprland.events()?;
    // The window with the focus when the round began, and when another one of this Ghostty first got it since then.
    // Hyprland says the same line for a window that keeps the focus and changes its title.
    let (held, moved) = (Cell::new(None), Cell::new(None));
    let mut wait = |until: Instant| {
        events.find(deadline.min(until), cancelled, |line| {
            let focused = line.strip_prefix("activewindowv2>>").and_then(address_of);
            if focused.is_some_and(is_its_own) && focused != held.get() {
                moved.set(moved.get().or_else(|| Some(Instant::now())));
            }
            address_of(line.strip_prefix("urgent>>")?).filter(|address| is_its_own(*address))
        })
    };

    // The window that Hyprland named last, and how long that took.
    let mut last: Option<(u64, Duration)> = None;
    // The only window that can show the surface: it had the focus while Ghostty was asked, and none was named.
    let mut only: Option<u64> = None;
    for _ in 0..MOST {
        moved.set(None);
        let active = hyprland
            .active_window()
            .map(|(address, _)| address)
            .filter(|address| is_its_own(*address));
        held.set(active);
        // What came before has nothing to do with the answer.
        while let Wait::Found(_) = wait(Instant::now()) {}
        let start = Instant::now();
        bus.show(&door, id)?;
        let settled = Instant::now() + LATE;
        let patience = match (last, active) {
            (Some((_, took)), _) => (took * 4).clamp(NO_MORE.0, NO_MORE.1),
            (None, Some(_)) => NO_ATTENTION,
            (None, None) => ATTENTION,
        };
        // At least until then, so that the time of a move is known.
        let mut word = wait((start + patience).max(settled));
        if matches!(word, Wait::TimedOut) {
            // It has done all that it was asked before this once it answers.
            bus.greet(&door)?;
            word = wait(Instant::now() + LATE);
        }
        match word {
            // Named twice in a row, so it was hardly a bell, and it stayed behind. Whether it is the right one shows
            // when Ghostty is asked once more.
            Wait::Found(address)
                if last.is_some_and(|(before, _)| before == address) && active != Some(address) =>
            {
                hyprland.focus(address)?;
            }
            Wait::Found(address) => last = Some((address, start.elapsed())),
            // Only the window with the focus does not ask for attention. The surface is there, since its shell runs.
            // One that is hidden behind a zoomed split is the exception: Ghostty finds no window for it and does
            // nothing. If the same window of Ghostty has the focus all the time, nothing tells that from here.
            Wait::TimedOut => {
                let (now, _) = hyprland.active_window()?;
                if active == Some(now) {
                    let is_hidden = only.is_some_and(|only| only != now);
                    return if is_hidden { None } else { hyprland.focus(now) };
                }
                if !is_its_own(now) {
                    return None;
                }
                // It got the focus only after this round began. If that was well after Ghostty had answered, another
                // window would have asked for attention by then. So the surface is in the one that had the focus
                // before, if it shows at all.
                if moved.get().is_some_and(|at| at >= settled) {
                    only = Some(active?);
                }
                // Otherwise its word may be among those thrown away. Whether it is the right one shows when Ghostty is
                // asked once more. No window was named, so none is in a row.
                last = None;
            }
            Wait::Over => return None,
        }
    }
    None
}

/// The session bus, through the command of systemd.
struct Bus<'a> {
    busctl: &'a Path,
    deadline: Instant,
    cancelled: &'a AtomicBool,
}

impl Bus<'_> {
    fn call(&self, arguments: &[&str]) -> Option<String> {
        let mut command = Command::new(self.busctl);
        command
            .args(["--user", "--timeout=2", "call"])
            .args(arguments);
        let answer = run(command, self.deadline, self.cancelled)?;
        String::from_utf8(answer).ok()
    }

    /// Whether a name on the bus belongs to this process.
    fn is_of(&self, name: &str, pid: i32) -> bool {
        const BUS: &str = "org.freedesktop.DBus";
        const OBJECT: &str = "/org/freedesktop/DBus";
        let owner = self.call(&[BUS, OBJECT, BUS, "GetConnectionUnixProcessID", "s", name]);
        owner.is_some_and(|owner| owner.trim_end() == format!("u {pid}"))
    }

    /// Where this Ghostty answers. The class of its windows is the ID of the application.
    fn door(&self, ghostty: i32, class: &str) -> Option<Door> {
        let path = object_path(class)?;
        if self.is_of(class, ghostty) {
            let name = class.into();
            return Some(Door { name, path });
        }
        // Only one Ghostty can have that name, and one that was started with a command has none. Another answers at one
        // of its nameless connections.
        let mut command = Command::new(self.busctl);
        command.args(["--user", "--timeout=2", "--no-pager", "--no-legend"]);
        command.args(["--unique", "list"]);
        let table = run(command, self.deadline, self.cancelled)?;
        let table = String::from_utf8_lossy(&table);
        table.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            let name = fields.next().filter(|name| name.starts_with(':'))?;
            let is_its_own = match fields.next()? {
                // It could not tell. The bus itself usually can.
                "-" => self.is_of(name, ghostty),
                pid => pid.parse() == Ok(ghostty),
            };
            let door = Door {
                name: name.into(),
                path: path.clone(),
            };
            (is_its_own && self.greet(&door).is_some()).then_some(door)
        })
    }

    /// Asks Ghostty to show the surface. The answer is the same if it has no such surface.
    fn show(&self, door: &Door, id: u64) -> Option<()> {
        let action = [&door.name, &door.path, "org.gtk.Actions", "Activate"];
        let surface = [
            "sava{sv}",
            "present-surface",
            "1",
            "t",
            &id.to_string(),
            "0",
        ];
        self.call(&[&action[..], &surface].concat()).map(drop)
    }

    /// Asks for something that changes nothing. Fails at a connection without these actions.
    fn greet(&self, door: &Door) -> Option<()> {
        let action = ["org.gtk.Actions", "Describe", "s", "present-surface"];
        self.call(&[&[&*door.name, &door.path], &action[..]].concat())
            .map(drop)
    }
}

/// A connection to the bus, and the object there that has the actions of the application.
struct Door {
    name: String,
    path: String,
}

/// Where a GTK application answers, by its ID, which is also the class of its windows. `None` if that is no ID.
fn object_path(class: &str) -> Option<String> {
    let is_part = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    };
    let is_id = class.len() <= 255 && class.contains('.') && class.split('.').all(is_part);
    is_id.then(|| format!("/{}", class.replace('.', "/").replace('-', "_")))
}

/// Hyprland writes addresses with and without `0x`.
fn address_of(text: &str) -> Option<u64> {
    let digits = text.trim_end();
    u64::from_str_radix(digits.strip_prefix("0x").unwrap_or(digits), 16).ok()
}

#[derive(Deserialize)]
struct Client {
    address: String,
    pid: i32,
    class: String,
}

struct Window {
    address: u64,
    class: String,
}

struct Hyprland<'a> {
    folder: PathBuf,
    deadline: Instant,
    cancelled: &'a AtomicBool,
}

/// The running Hyprland that shows windows of this process, and those windows. The folder of one that crashed stays
/// behind, and Buddy may have been started before the one that runs now. So all are asked.
fn hyprland_with<'a>(
    hypr: &Path,
    pid: i32,
    deadline: Instant,
    cancelled: &'a AtomicBool,
) -> Option<(Hyprland<'a>, Vec<Window>)> {
    fs::read_dir(hypr).ok()?.flatten().find_map(|entry| {
        let hyprland = Hyprland {
            folder: entry.path(),
            deadline,
            cancelled,
        };
        let clients: Vec<Client> = hyprland.ask("j/clients")?;
        let windows: Vec<Window> = clients
            .into_iter()
            .filter(|client| client.pid == pid)
            .filter_map(|client| {
                Some(Window {
                    address: address_of(&client.address)?,
                    class: client.class,
                })
            })
            .collect();
        (!windows.is_empty()).then_some((hyprland, windows))
    })
}

impl Hyprland<'_> {
    fn request(&self, text: &str) -> Option<Vec<u8>> {
        // Also not after the deadline: what it was told cannot be taken back.
        if self.cancelled.load(Ordering::Relaxed) || Instant::now() >= self.deadline {
            return None;
        }
        let until = self.deadline.min(Instant::now() + ANSWER);
        let mut socket = UnixStream::connect(self.folder.join(".socket.sock")).ok()?;
        socket.set_write_timeout(Some(ANSWER)).ok()?;
        socket.write_all(text.as_bytes()).ok()?;
        let mut answer = Vec::new();
        while let Wait::Found(part) = read(&mut socket, until, self.cancelled) {
            // It closes the socket after the answer.
            if part.is_empty() {
                return Some(answer);
            }
            answer.extend(part);
            if answer.len() > LONGEST {
                break;
            }
        }
        None
    }

    fn ask<T: DeserializeOwned>(&self, text: &str) -> Option<T> {
        serde_json::from_slice(&self.request(text)?).ok()
    }

    /// The window that has the focus, and whether its workspace shows. After a monitor was unplugged, that can be one
    /// that does not.
    fn active_window(&self) -> Option<(u64, bool)> {
        #[derive(Deserialize)]
        struct Workspace {
            id: i64,
        }
        #[derive(Deserialize)]
        struct Active {
            address: String,
            workspace: Workspace,
        }
        let active: Active = self.ask("j/activewindow")?;
        // A special workspace shows above the others and has a negative number.
        let is_shown = active.workspace.id < 0
            || self.ask::<Workspace>("j/activeworkspace")?.id == active.workspace.id;
        Some((address_of(&active.address)?, is_shown))
    }

    fn events(&self) -> Option<Events> {
        let socket = UnixStream::connect(self.folder.join(".socket2.sock")).ok()?;
        Some(Events {
            socket,
            text: Vec::new(),
        })
    }

    /// Hyprland may have done it already, if it lets windows that ask for attention come to the front, and the window may
    /// have been there before. Otherwise it is told to, in the language of its configuration: Lua since 0.55, or the older one.
    fn focus(&self, address: u64) -> Option<()> {
        let is_done = || self.active_window() == Some((address, true));
        let tell = |command: String| self.request(&command).is_some() && is_done();
        let is_in_front = is_done()
            || tell(format!(
                "dispatch hl.dsp.focus({{ window = \"address:0x{address:x}\" }})"
            ))
            || tell(format!("dispatch focuswindow address:0x{address:x}"));
        is_in_front.then_some(())
    }
}

/// How a wait ended.
enum Wait<T> {
    Found(T),
    TimedOut,
    /// It was cancelled, or nothing can come any more.
    Over,
}

/// What Hyprland tells as it happens, a line for each event.
struct Events {
    socket: UnixStream,
    text: Vec<u8>,
}

impl Events {
    /// The first line that means something. Looks at least at what is there already.
    fn find<T>(
        &mut self,
        until: Instant,
        cancelled: &AtomicBool,
        meaning: impl Fn(&str) -> Option<T>,
    ) -> Wait<T> {
        loop {
            while let Some(end) = self.text.iter().position(|&byte| byte == b'\n') {
                let line: Vec<u8> = self.text.drain(..=end).collect();
                if let Some(found) = meaning(&String::from_utf8_lossy(&line)) {
                    return Wait::Found(found);
                }
            }
            match read(&mut self.socket, until, cancelled) {
                Wait::Found(part) if part.is_empty() || self.text.len() > LONGEST => {
                    return Wait::Over;
                }
                Wait::Found(part) => self.text.extend(part),
                Wait::TimedOut => return Wait::TimedOut,
                Wait::Over => return Wait::Over,
            }
        }
    }
}

/// What comes next, or nothing at the end. Looks at least once.
fn read(socket: &mut UnixStream, until: Instant, cancelled: &AtomicBool) -> Wait<Vec<u8>> {
    let mut part = vec![0; 16 * 1024];
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Wait::Over;
        }
        let left = until.saturating_duration_since(Instant::now());
        // Zero would mean without a limit.
        let look = left.clamp(Duration::from_millis(1), LOOK);
        if socket.set_read_timeout(Some(look)).is_err() {
            return Wait::Over;
        }
        match socket.read(&mut part) {
            Ok(length) => {
                part.truncate(length);
                return Wait::Found(part);
            }
            Err(e) => match e.kind() {
                ErrorKind::WouldBlock | ErrorKind::TimedOut if Instant::now() >= until => {
                    return Wait::TimedOut;
                }
                ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted => {}
                _ => return Wait::Over,
            },
        }
    }
}

#[cfg(test)]
mod tests;
