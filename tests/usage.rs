//! Runs the real binary to check `buddy usage`, which stands in the status line of Claude Code.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tempfile::tempdir;

fn run(home: &Path, args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

fn said(home: &Path, args: &[&str]) -> String {
    let output = run(home, args, b"");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// What Claude Code sends its status line, cut down.
fn input(session: &str, five: f64, week: f64) -> Vec<u8> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let window = |used: f64| json!({ "used_percentage": used, "resets_at": now.as_secs() + 3600 });
    let input = json!({
        "session_id": session, "cwd": "/home/pat/secret", "model": { "display_name": "Opus" },
        "rate_limits": { "five_hour": window(five), "seven_day": window(week) },
    });
    // Not as a serializer would write it, to see that every byte arrives.
    format!("{input:#}\n\n").into_bytes()
}

#[test]
fn everything_is_passed_on_and_only_the_limits_are_noted() {
    let home = tempdir().unwrap();
    let home = home.path();
    let none = "Claude Code has told nothing about its limits.";
    assert!(said(home, &["usage"]).starts_with(none));
    let status = || serde_json::from_str::<Value>(&said(home, &["status", "--json"])).unwrap();
    assert_eq!(status().get("usage"), None);

    // Whatever comes in. Nothing is noted, and nothing is created.
    for other in [&b""[..], b"no json \xff\n", b"{\"session_id\":\"s\"}"] {
        let output = run(home, &["usage", "--tee"], other);
        assert!(output.status.success() && output.stderr.is_empty());
        assert_eq!(output.stdout, other);
    }
    assert_eq!(fs::read_dir(home).unwrap().count(), 0);

    let first = input("one", 23.5, 41.0);
    let output = run(home, &["usage", "--tee"], &first);
    assert!(output.status.success() && output.stderr.is_empty());
    assert_eq!(output.stdout, first);
    let line = "Claude usage: 5 hours 24% · week 41% · just now";
    assert_eq!(said(home, &["usage"]), format!("{line}\n"));
    assert_eq!(status()["usage"], line);
    let note = fs::read_to_string(home.join("usage.json")).unwrap();
    assert!(!note.contains("secret") && !note.contains("Opus"), "{note}");

    // The first session only draws its line again.
    run(home, &["usage", "--tee"], &input("two", 30.0, 42.0));
    run(home, &["usage", "--tee"], &first);
    let line = "Claude usage: 5 hours 30% · week 42% · just now\n";
    assert_eq!(said(home, &["usage"]), line);

    // A damaged note is no fault for long.
    fs::write(home.join("usage.json"), "{").unwrap();
    assert!(said(home, &["usage"]).starts_with(none));
    run(home, &["usage", "--tee"], &first);
    assert!(said(home, &["usage"]).contains("24%"));
}

#[test]
fn the_status_line_gets_its_input_also_if_nothing_can_be_noted() {
    let home = tempdir().unwrap();
    // A file where the data directory should be.
    let file = home.path().join("file");
    fs::write(&file, "").unwrap();
    let sent = input("one", 1.0, 2.0);
    let output = run(&file, &["usage", "--tee"], &sent);
    assert_eq!(output.stdout, sent);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("buddy usage: "));
}
