//! Records the surface of a session among real processes, through `/proc`. The jump itself is tested in
//! `src/terminal/ghostty/tests.rs`, with stand-ins for Hyprland and the session bus.
#![cfg(target_os = "linux")]

mod terminal;

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};
use tempfile::tempdir;

use terminal::{spawn, wait};

const SURFACE: &str = "0x00005581e3a0c4d0";
const SESSION: &str = "00000000-0000-7000-8000-0000000000c1";

/// What a hook records in a shell that a program of this name started in a new terminal.
fn recorded(name: &str, inside: &str) -> Value {
    recorded_at("Stop", name, inside)
}

/// The same for a hook of this event.
fn recorded_at(event: &str, name: &str, inside: &str) -> Value {
    let dir = tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let program = path(name);
    // Written by another process, or Linux may refuse to start it while a test runs beside this one.
    let copy = Command::new("cp")
        .args(["-L", "/bin/sh"])
        .arg(&program)
        .status();
    assert!(copy.unwrap().success());
    let payload = json!({"session_id": SESSION, "cwd": "/", "hook_event_name": event});
    fs::write(path("payload"), payload.to_string()).unwrap();
    fs::write(path("shell"), format!("{inside}\nexit $?\n")).unwrap();
    // The shell has another process around the hook, as an agent is.
    fs::write(
        path("agent"),
        "\"$BUDDY\" hook claude <\"$DIR/payload\"\nexit $?\n",
    )
    .unwrap();

    let mut command = Command::new(&program);
    command
        .args(["-c", r#"setsid --ctty sh "$DIR/shell"; exit $?"#])
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", dir.path())
        .env("BUDDY", env!("CARGO_BIN_EXE_buddy"))
        .env("BUDDY_HOME", path("data"))
        .env("DIR", dir.path())
        .env("TERM_PROGRAM", "ghostty")
        .env("GHOSTTY_SURFACE_ID", SURFACE);
    let (mut child, _tty, _master) = spawn(command, false);
    assert!(wait(&mut child).success());
    read(&path("data/panes.json"))
}

fn read(path: &Path) -> Value {
    fs::read(path).map_or(json!([]), |text| serde_json::from_slice(&text).unwrap())
}

#[test]
fn a_session_in_ghostty_has_its_surface_on_record() {
    // A hook may get a session of its own, without a terminal.
    for inside in [r#"sh "$DIR/agent""#, r#"setsid --wait sh "$DIR/agent""#] {
        let mut panes = recorded("ghostty", inside);
        let shell = panes[0]["shell"].take();
        assert!(shell.as_i64().unwrap() > 1);
        let expected = json!([{
            "host": "claude", "session": SESSION, "terminal": "ghostty", "surface": SURFACE, "shell": null,
        }]);
        assert_eq!(panes, expected);
    }
}

/// Unlike those of macOS and Windows, this look starts nothing and waits for nothing.
#[test]
fn a_session_that_ends_in_ghostty_is_looked_for_all_the_same() {
    let panes = recorded_at("SessionEnd", "ghostty", r#"sh "$DIR/agent""#);
    assert_eq!(panes[0]["surface"], SURFACE);
}

#[test]
fn a_terminal_that_was_started_from_ghostty_has_none() {
    assert_eq!(recorded("foot", r#"sh "$DIR/agent""#), json!([]));
}
