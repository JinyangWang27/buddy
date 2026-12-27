//! Goes to a tab or split of Ghostty on Linux, where Hyprland shows its windows.
//!
//! Ghostty has no command for this. Since 1.4, it gives each shell the ID of its surface, and presents a surface when
//! it is asked over D-Bus, which selects the tab and the split. It then asks the compositor for attention, and only
//! that tells which of its windows it was. Hyprland says so on its event socket, whether or not it lets the window
//! come to the front by itself. No window is ever chosen by its title or its order.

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

use crate::pane::{PATIENCE, Pane, run};
use crate::program::find;

const SURFACE: &str = "GHOSTTY_SURFACE_ID";
/// The name of Ghostty's process.
const NAME: &str = "ghostty";
/// Processes between a hook and its shell. There are a handful, and a table that changes must not go round for ever.
const DEEPEST: usize = 64;
/// How long Hyprland may take to name the window. Usually some milliseconds.
const ATTENTION: Duration = Duration::from_secs(2);
/// The same if Ghostty has the focus already. Its window is then most likely the wanted one, which has no need to
/// ask for attention, and nothing comes.
const NO_ATTENTION: Duration = Duration::from_millis(700);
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
pub fn own() -> Option<Pane> {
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
    id_of(&surface)?;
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

/// The number that Ghostty wrote as `0x` and 16 digits.
pub fn id_of(surface: &str) -> Option<u64> {
    let digits = surface.strip_prefix("0x")?;
    let is_hex = digits.len() == 16 && digits.bytes().all(|b| b.is_ascii_hexdigit());
    let id = is_hex.then(|| u64::from_str_radix(digits, 16).ok())??;
    (id != 0).then_some(id)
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
pub fn focus(surface: &str, shell: i32, cancelled: &AtomicBool) -> Option<()> {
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
    let id = id_of(surface)?;
    let ghostty = host(&system.proc, shell, surface)?;
    let (hyprland, windows) = hyprland_with(&system.hypr, ghostty, deadline, cancelled)?;
    // The ID of the application, unless it is shown in some other way than Ghostty's own.
    let class = windows.first()?.class.clone();
    let has_focus = hyprland
        .active_window()
        .is_some_and(|active| windows.iter().any(|w| w.address == active));

    // Listened to before Ghostty is asked, so that nothing is missed.
    let mut events = hyprland.events()?;
    let bus = Bus {
        busctl: &system.busctl,
        deadline,
        cancelled,
    };
    if !bus.present(ghostty, &class, id) {
        return None;
    }
    let patience = if has_focus { NO_ATTENTION } else { ATTENTION };
    let until = deadline.min(Instant::now() + patience);
    let urgent = events.find(until, cancelled, |line| {
        let address = address_of(line.strip_prefix("urgent>>")?)?;
        windows
            .iter()
            .any(|w| w.address == address)
            .then_some(address)
    });
    match urgent {
        Some(address) => hyprland.focus(address),
        // The window that has the focus does not ask for attention. The surface is there, since its shell runs, and it
        // was selected in its window just now.
        None => has_focus.then_some(()),
    }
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

    /// Asks the bus itself.
    fn ask(&self, method: &str, arguments: &[&str]) -> Option<String> {
        const BUS: &str = "org.freedesktop.DBus";
        self.call(&[&[BUS, "/org/freedesktop/DBus", BUS, method], arguments].concat())
    }

    /// Whether this Ghostty was asked to show the surface. It gives the same answer for one that it does not have.
    fn present(&self, ghostty: i32, class: &str, id: u64) -> bool {
        let Some(path) = object_path(class) else {
            return false;
        };
        let is_its_own = |name: &str| {
            let owner = self.ask("GetConnectionUnixProcessID", &["s", name]);
            owner.is_some_and(|owner| owner.trim_end() == format!("u {ghostty}"))
        };
        let show = |name: &str| {
            let action = [name, &path, "org.gtk.Actions", "Activate", "sava{sv}"];
            let surface = ["present-surface", "1", "t", &id.to_string(), "0"];
            self.call(&[&action[..], &surface].concat()).is_some()
        };
        if is_its_own(class) {
            return show(class);
        }
        // Only one Ghostty can have that name. Another answers at its nameless connections, and those without this
        // action refuse.
        let names = self.ask("ListNames", &[]).unwrap_or_default();
        names
            .split('"')
            .filter(|name| name.starts_with(':'))
            .any(|name| is_its_own(name) && show(name))
    }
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
        let mut socket = UnixStream::connect(self.folder.join(".socket.sock")).ok()?;
        socket.write_all(text.as_bytes()).ok()?;
        let mut answer = Vec::new();
        while let Some(part) = read(&mut socket, self.deadline, self.cancelled) {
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

    /// `None` also if no window has the focus.
    fn active_window(&self) -> Option<u64> {
        #[derive(Deserialize)]
        struct Active {
            address: String,
        }
        address_of(&self.ask::<Active>("j/activewindow")?.address)
    }

    fn events(&self) -> Option<Events> {
        let socket = UnixStream::connect(self.folder.join(".socket2.sock")).ok()?;
        Some(Events {
            socket,
            text: Vec::new(),
        })
    }

    /// Hyprland may have done it already, if it lets windows that ask for attention come to the front. Otherwise it is
    /// told to, in the language of its configuration: Lua since 0.55, or the older one.
    fn focus(&self, address: u64) -> Option<()> {
        let is_done = || self.active_window() == Some(address);
        let tell = |command: String| self.request(&command).is_some() && is_done();
        let is_in_front = is_done()
            || tell(format!(
                "dispatch hl.dsp.focus({{ window = \"address:0x{address:x}\" }})"
            ))
            || tell(format!("dispatch focuswindow address:0x{address:x}"));
        is_in_front.then_some(())
    }
}

/// What Hyprland tells as it happens, a line for each event.
struct Events {
    socket: UnixStream,
    text: Vec<u8>,
}

impl Events {
    /// The first line that means something, unless none comes in time.
    fn find<T>(
        &mut self,
        until: Instant,
        cancelled: &AtomicBool,
        meaning: impl Fn(&str) -> Option<T>,
    ) -> Option<T> {
        loop {
            while let Some(end) = self.text.iter().position(|&byte| byte == b'\n') {
                let line: Vec<u8> = self.text.drain(..=end).collect();
                if let Some(found) = meaning(&String::from_utf8_lossy(&line)) {
                    return Some(found);
                }
            }
            let part = read(&mut self.socket, until, cancelled)?;
            if part.is_empty() || self.text.len() > LONGEST {
                return None;
            }
            self.text.extend(part);
        }
    }
}

/// What comes next. Nothing at the end, and `None` if that takes too long, was cancelled or fails.
fn read(socket: &mut UnixStream, until: Instant, cancelled: &AtomicBool) -> Option<Vec<u8>> {
    let mut part = vec![0; 16 * 1024];
    loop {
        let left = until.checked_duration_since(Instant::now())?;
        if left.is_zero() || cancelled.load(Ordering::Relaxed) {
            return None;
        }
        socket.set_read_timeout(Some(left.min(LOOK))).ok()?;
        match socket.read(&mut part) {
            Ok(length) => {
                part.truncate(length);
                return Some(part);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests;
