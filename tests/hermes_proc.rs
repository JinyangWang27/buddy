//! Finds the pane of a Hermes session among real processes, through `ps` and `/proc`. The choice between them is tested in
//! `src/agent/hermes/seat.rs`, and how macOS shows them in `tests/codex_pane.rs`.
#![cfg(target_os = "linux")]

mod terminal;

use std::fs::{self, File};
use std::io::Write;
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use terminal::{read_in_background, spawn, wait, wait_for};

fn block(number: u32) -> String {
    format!("block:00000000-0000-7000-8000-{number:012}")
}

/// A shell called `hermes` that waits in a terminal of its own.
struct Program {
    child: Child,
    terminal: (File, File),
}

impl Program {
    /// What Hermes calls the file about this terminal.
    fn name(&self) -> String {
        let name = rustix::termios::ttyname(self.terminal.0.as_fd(), Vec::new()).unwrap();
        let name = name.to_str().unwrap().trim_start_matches('/');
        format!("tty-{}", name.replace('/', "-"))
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = wait(&mut self.child);
    }
}

struct Device {
    dir: TempDir,
}

impl Device {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        fs::create_dir_all(dir.path().join("hermes/terminal-sessions")).unwrap();
        fs::create_dir(dir.path().join("bin")).unwrap();
        fs::write(dir.path().join("start"), "echo ready\nread line\n").unwrap();
        let device = Self { dir };
        // Written by another process, or Linux may refuse to start it while a test runs beside this one.
        let copy = Command::new("cp")
            .args(["-L", "/bin/sh"])
            .arg(device.path("bin/hermes"))
            .status();
        assert!(copy.unwrap().success());
        device
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn start(&self, number: u32, variables: &[(&str, &str)]) -> Program {
        let mut command = Command::new(self.path("bin/hermes"));
        command
            .arg(self.path("start"))
            .env_clear()
            .env("TERM_PROGRAM", "rex")
            .env("REX_BLOCK", block(number))
            .envs(variables.iter().copied());
        let (child, tty, master) = spawn(command, true);
        let output = read_in_background(master.try_clone().unwrap());
        let program = Program {
            child,
            terminal: (tty, master),
        };
        assert!(wait_for(&output, b"ready"));
        program
    }

    fn note(&self, program: &Program, session: &str, folder: &str) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let note = json!({"session_id": session, "cwd": folder, "ts": now.as_secs_f64()});
        let file = self.path("hermes/terminal-sessions").join(program.name());
        fs::write(file, note.to_string()).unwrap();
    }

    /// Runs the hook as the process does that runs all sessions. Returns the project and the record of the pane.
    fn prompt(&self, session: &str) -> (Value, Value) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_buddy"))
            .args(["hook", "hermes"])
            .env("_HERMES_GATEWAY", "1")
            .env("HERMES_HOME", self.path("hermes"))
            // Those of the terminal that happened to start it.
            .env("TERM_PROGRAM", "rex")
            .env("REX_BLOCK", block(9))
            .env("BUDDY_HOME", self.path(session))
            .env("HOME", self.path("home"))
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let input = json!({
            "hook_event_name": "pre_llm_call", "session_id": session, "cwd": "/opt/hermes-agent",
            "extra": {"turn_id": format!("{session}:{session}:1"), "platform": "cli", "is_first_turn": true},
        });
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.to_string().as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success() && output.stderr.is_empty());
        let Ok(mut logs) = fs::read_dir(self.path(session).join("events")) else {
            return (Value::Null, Value::Null);
        };
        let log = fs::read_to_string(logs.next().unwrap().unwrap().path()).unwrap();
        let event: Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
        let panes = fs::read(self.path(session).join("panes.json"));
        let panes = panes.map_or(json!([]), |text| serde_json::from_slice(&text).unwrap());
        (event["project"].clone(), panes)
    }
}

#[test]
fn each_session_gets_the_pane_of_the_terminal_that_shows_it() {
    let device = Device::new();
    let at = |project: &str, session: &str, number: u32| {
        let pane = json!([{
            "host": "hermes", "session": session,
            "terminal": "rex", "block": block(number), "server": null, "inferred": true,
        }]);
        (json!(project), pane)
    };
    // Two in the same folder.
    let one = device.start(1, &[]);
    device.note(&one, "one", "/a/web");
    let two = device.start(2, &[]);
    device.note(&two, "two", "/a/web");
    // The other interface tells it by its variables.
    let shown = device.path("shown");
    fs::write(&shown, r#"{"session_id":"three"}"#).unwrap();
    let variables = [
        ("HERMES_TUI_ACTIVE_SESSION_FILE", shown.to_str().unwrap()),
        ("HERMES_CWD", "/a/it's api"),
    ];
    let _three = device.start(3, &variables);
    assert_eq!(device.prompt("one"), at("web", "one", 1));
    assert_eq!(device.prompt("two"), at("web", "two", 2));
    assert_eq!(device.prompt("three"), at("it's api", "three", 3));
    // Its terminal is gone, and the note still tells the folder.
    drop(one);
    assert_eq!(device.prompt("one"), (json!("web"), json!([])));
}
