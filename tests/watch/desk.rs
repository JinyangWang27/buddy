//! What several topics use: `buddy watch` in a terminal, logs and pets for it, and a desk with stand-ins
//! for the commands that jump to a session.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, thread};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use crate::executable::write_script;
use crate::sheet::{png, sheet_size};
use crate::terminal::{LIMIT, read_in_background, read_to_end, spawn, spawn_sized, wait, wait_for};

/// Hatches a Buddy on another device, at a time that makes later ones count for nothing.
pub fn hatch(home: &Path, name: &str, species: &str) {
    let events = home.join("events");
    fs::create_dir_all(&events).unwrap();
    let event = json!({
        "v": 1, "id": name, "device": "elsewhere", "device_label": "desk", "at": 1,
        "host": "", "session": "", "project": "", "kind": "hatched",
        "buddy": OWN, "name": name, "species": species,
    });
    fs::write(events.join("elsewhere.jsonl"), format!("{event}\n")).unwrap();
}

/// A sheet with one frame in each row, or two in the idle one. Each is a block in the `color` of its row.
pub fn block_sheet(tint: u8) -> Vec<u8> {
    let (width, height) = sheet_size(9);
    let pixel = |i: u32| {
        let (x, y) = (i % width, i / width);
        let (row, column) = ((y / 208) as u8, x / 192);
        let is_drawn = (50..150).contains(&(x % 192)) && (60..180).contains(&(y % 208));
        if !is_drawn || column > u32::from(row == 0) {
            return [0; 4];
        }
        let [r, g, b] = color(row, column as u8, tint);
        [r, g, b, 255]
    };
    let pixels: Vec<u8> = (0..width * height).flat_map(pixel).collect();
    png(&pixels, (width, height))
}

pub fn color(row: u8, column: u8, tint: u8) -> [u8; 3] {
    [255, row * 20 + column * 10, tint]
}

/// How the terminal is told a color, in a quiet pane or on the full beach.
pub fn code([r, g, b]: [u8; 3], is_quiet: bool) -> Vec<u8> {
    let [r, g, b] = [r, g, b].map(f32::from);
    let average = (r + g + b) / 3.0;
    let shown = |v: f32| match is_quiet {
        true => ((v + (average - v) * 0.08) * 0.92) as u8,
        false => v as u8,
    };
    format!("2;{};{};{}", shown(r), shown(g), shown(b)).into_bytes()
}

/// `buddy watch` in a terminal of this size that belongs to no terminal program.
pub fn watch_sized(home: &Path, args: &[&str], size: (u16, u16)) -> (Child, File, File) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .arg("watch")
        .args(args)
        .env("BUDDY_HOME", home)
        .env("BUDDY_TIME", "12:00")
        .env("HOME", home)
        .env("PATH", home.join("no-commands"));
    for name in ["TERM_PROGRAM", "REX_BLOCK", "TMUX_PANE", "CMUX_SURFACE_ID"] {
        command.env_remove(name);
    }
    spawn_sized(command, false, size)
}

/// Everything the view writes in its first moment and after `q`.
pub fn all_output(home: &Path, args: &[&str], size: (u16, u16)) -> String {
    let (mut child, tty, mut master) = watch_sized(home, args, size);
    let output = read_in_background(master.try_clone().unwrap());
    let mut seen = Vec::new();
    let deadline = Instant::now() + LIMIT;
    // The cursor is hidden after the first frame.
    while seen.len() <= 1000 || !seen.ends_with(b"\x1b[?25l") {
        let left = deadline.saturating_duration_since(Instant::now());
        let byte = output.recv_timeout(left);
        seen.push(byte.unwrap_or_else(|_| panic!("{args:?}: never drew a frame")));
    }
    master.write_all(b"q").unwrap();
    assert!(wait(&mut child).success(), "{args:?}");
    seen.extend(read_to_end(&output, tty));
    String::from_utf8_lossy(&seen).into_owned()
}

/// Writes the log of another device with a waiting and a finished session.
pub fn leave_bottles(home: &Path) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let at = now.as_millis() - 125_000;
    let line = |id: &str, project: &str, kind: &str| {
        format!(
            "{{\"v\":1,\"id\":\"{id}\",\"device\":\"other\",\"device_label\":\"laptop\",\"at\":{at},\
             \"host\":\"claude\",\"session\":\"{id}\",\"project\":\"{project}\",\"kind\":\"{kind}\"}}\n"
        )
    };
    let events = home.join("events");
    fs::create_dir(&events).unwrap();
    let log = line("done", "web", "finished") + &line("ask", "buddy", "needs_you");
    fs::write(events.join("other.jsonl"), log).unwrap();
}

pub fn report(home: &Path) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("watch")
        .env("BUDDY_HOME", home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", output.status);
    String::from_utf8(output.stdout).unwrap()
}

/// Starts `buddy watch` in a quiet pane. Returns it with both ends of its terminal.
pub fn watch_in_terminal(home: &Path) -> (Child, File, File) {
    // No jump may ever reach the terminal the tests run in.
    watch_with_path(home, &home.join("no-commands"))
}

/// The same, with the only directory in which it can find other programs.
pub fn watch_with_path(home: &Path, path: &Path) -> (Child, File, File) {
    spawn_watch(home, path, false)
}

/// The same, optionally with the terminal as its controlling terminal, as in a real pane.
pub fn spawn_watch(home: &Path, path: &Path, controlling: bool) -> (Child, File, File) {
    spawn_watch_with(home, path, &[], controlling)
}

pub fn spawn_watch_with(
    home: &Path,
    path: &Path,
    args: &[&str],
    controlling: bool,
) -> (Child, File, File) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .arg("watch")
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .env("PATH", path);
    spawn(command, controlling)
}

pub const OWN: &str = "00000000-0000-4000-8000-00000000000a";
pub const BLOCK: &str = "block:00000000-0000-7000-8000-000000000001";
pub const SESSION: &str = "session:00000000-0000-7000-8000-000000000002";
pub const SERVER: &str = "unix:///tmp/a%20b/rex.sock";
pub const TOLD: &str = "buddy — waiting for you · 2m ago";

/// A device with one waiting session, and stubs in place of the terminals' commands.
pub struct Desk {
    pub dir: TempDir,
}

impl Desk {
    /// `device` is where the session runs. The device under test is always `OWN`.
    pub fn new(device: &str, panes: &str) -> Self {
        let desk = Self {
            dir: tempdir().unwrap(),
        };
        for dir in ["home/events", "bin"] {
            fs::create_dir_all(desk.path(dir)).unwrap();
        }
        fs::write(desk.path("home/device-id"), OWN).unwrap();
        fs::write(desk.path("home/device-name"), "laptop").unwrap();
        fs::write(desk.path("home/panes.json"), panes).unwrap();
        desk.ask(device, "s1", "buddy", 125);
        desk
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn ask(&self, device: &str, session: &str, project: &str, seconds: u128) {
        let id = format!("{device}-{session}");
        self.note(device, &id, session, project, "needs_you", seconds);
    }

    pub fn note(
        &self,
        device: &str,
        id: &str,
        session: &str,
        project: &str,
        kind: &str,
        ago: u128,
    ) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let at = now.as_millis() - ago * 1000;
        // This device was called something else when it wrote its events, which nobody may see.
        let label = if device == OWN { "old-host" } else { "laptop" };
        let line = format!(
            "{{\"v\":1,\"id\":\"{id}\",\"device\":\"{device}\",\
             \"device_label\":\"{label}\",\"at\":{at},\"host\":\"claude\",\
             \"session\":\"{session}\",\"project\":\"{project}\",\"kind\":\"{kind}\"}}\n"
        );
        let log = self.path(&format!("home/events/{device}.jsonl"));
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log)
            .unwrap();
        log.write_all(line.as_bytes()).unwrap();
    }

    /// `buddy open`, able to find only the stubs.
    pub fn open(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .arg("open")
            .args(args)
            .env("BUDDY_HOME", self.path("home"))
            .env("HOME", self.path("home"))
            .env("PATH", self.path("bin"))
            .stdin(Stdio::null());
        command
    }

    /// Runs it and returns its answer, which has to be one line.
    pub fn answer(&self, args: &[&str]) -> Value {
        let output = self.open(args).output().unwrap();
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(output.status.success(), "{args:?}: {}", output.status);
        assert!(output.stderr.is_empty(), "{args:?}");
        assert_eq!(text.lines().count(), 1, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    /// Notes its arguments on one line, separated by `|`, then goes on with `body`.
    pub fn stub(&self, name: &str, body: &str) {
        let calls = self.path("calls");
        let script = format!(
            "#!/bin/sh\nline={name}\nfor arg; do line=\"$line|$arg\"; done\n\
             echo \"$line\" >>'{}'\necho GARBAGE >&2\n{body}\n",
            calls.display()
        );
        let path = self.path(&format!("bin/{name}"));
        write_script(&path, &script);
    }

    pub fn calls(&self) -> Vec<String> {
        let calls = fs::read_to_string(self.path("calls")).unwrap_or_default();
        calls.lines().map(String::from).collect()
    }

    pub fn wait_for_calls(&self, count: usize) -> Vec<String> {
        let deadline = Instant::now() + LIMIT;
        while self.calls().len() < count && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        self.calls()
    }

    pub fn opened(&self) -> usize {
        let log = self.path(&format!("home/events/{OWN}.jsonl"));
        let log = fs::read_to_string(log).unwrap_or_default();
        log.matches(r#""kind":"opened""#).count()
    }

    pub fn watch(&self) -> View {
        let (child, tty, keys) = watch_with_path(&self.path("home"), &self.path("bin"));
        let output = read_in_background(keys.try_clone().unwrap());
        assert!(wait_for(&output, b"\x1b[?1049h"), "never drew the view");
        View {
            child,
            tty,
            keys,
            output,
        }
    }
}

pub struct View {
    pub child: Child,
    pub tty: File,
    pub keys: File,
    pub output: Receiver<u8>,
}

impl View {
    pub fn press(&mut self, key: &[u8]) {
        self.keys.write_all(key).unwrap();
    }

    pub fn shows(&self, text: &str) -> bool {
        wait_for(&self.output, text.as_bytes())
    }

    /// Leaves and returns everything drawn since the last text that was waited for.
    pub fn quit(mut self) -> String {
        self.press(b"q");
        let status = wait(&mut self.child);
        assert!(status.success(), "{status}");
        String::from_utf8_lossy(&read_to_end(&self.output, self.tty)).into_owned()
    }
}

pub fn rex_pane(block: &str) -> String {
    format!(
        r#"[{{"host":"claude","session":"s1","terminal":"rex","block":"{block}","server":"{SERVER}"}}]"#
    )
}

pub fn tmux_pane(pane: &str) -> String {
    format!(
        r#"[{{"host":"claude","session":"s1","terminal":"tmux","pane":"{pane}","socket":"/tmp/t/default"}}]"#
    )
}

pub const SURFACE: &str = "00000000-0000-4000-8000-0000000000AB";

pub fn cmux_pane(surface: &str, socket: &str) -> String {
    format!(
        r#"[{{"host":"claude","session":"s1","terminal":"cmux","surface":"{surface}","socket":{socket}}}]"#
    )
}

pub const NOISE: &str = "echo GARBAGE";

/// Tells which session holds the block, as Rex does.
pub fn answer() -> String {
    format!("case \"$*\" in *inspect*) echo '{{\"session_id\":\"{SESSION}\"}}';; *) {NOISE};; esac")
}
