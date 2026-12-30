//! Runs the real binary to check that the strip is gone, also for those who had it on when they updated.
#![cfg(unix)]

mod executable;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::json;
use tempfile::{TempDir, tempdir};

use executable::write_script;

/// What an earlier version leaves in the data directory while strips are on.
const LEFT: [(&str, &str); 3] = [
    ("strip-on", ""),
    (
        "strips.json",
        r#"[{"window":"window:1","block":"block:1","state":"open"}]"#,
    ),
    ("strips.lock", ""),
];

fn updated() -> TempDir {
    let home = tempdir().unwrap();
    for (name, text) in LEFT {
        fs::write(home.path().join(name), text).unwrap();
    }
    home
}

fn is_untouched(home: &Path, name: &str) -> bool {
    let (_, text) = LEFT.iter().find(|(known, _)| *known == name).unwrap();
    fs::read_to_string(home.join(name)).is_ok_and(|found| found == *text)
}

/// It has to succeed without a complaint.
fn buddy(home: &Path, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command.args(args).env("BUDDY_HOME", home);
    said(&command.stdin(Stdio::null()).output().unwrap())
}

fn said(output: &Output) -> String {
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && errors.is_empty(), "{errors}");
    String::from_utf8(output.stdout.clone()).unwrap()
}

#[test]
fn whatever_the_strip_is_asked_it_says_that_it_is_gone_and_what_takes_its_place() {
    let dir = tempdir().unwrap();
    let nowhere = dir.path().join("home");
    let home = updated();
    // The last one is what the hooks of earlier versions ran.
    for args in [&[][..], &["on"], &["off"], &["status"], &["open"]] {
        let args = [&["strip"], args].concat();
        let said = buddy(&nowhere, &args);
        assert!(said.starts_with("The strip is gone"), "{args:?}: {said}");
        assert!(said.contains("/desktop/README.md\n") && said.contains("`buddy watch`"));
        assert!(!nowhere.exists(), "{args:?}");
        // Strips that are still open look at the switch, and only `off` is meant for them.
        if args != ["strip", "off"] {
            assert_eq!(buddy(home.path(), &args), said);
            assert!(is_untouched(home.path(), "strip-on"), "{args:?}");
        }
    }
    buddy(home.path(), &["strip", "off"]);
    assert!(!home.path().join("strip-on").exists());
}

#[test]
fn a_strip_that_an_earlier_version_starts_leaves_at_once() {
    let home = updated();
    assert_eq!(buddy(home.path(), &["watch", "--strip"]), "");
}

#[test]
fn hooks_open_nothing_though_strips_were_on() {
    let home = updated();
    let bin = tempdir().unwrap();
    let calls = bin.path().join("calls");
    let script = format!("#!/bin/sh\necho \"$0 $*\" >> '{}'\n", calls.display());
    for name in ["rex", "cmux"] {
        write_script(&bin.path().join(name), &script);
    }
    let id = "00000000-0000-4000-8000-000000000001";
    let block = format!("block:{id}");
    for variables in [
        &[("TERM_PROGRAM", "rex"), ("REX_BLOCK", &block)][..],
        &[
            ("TERM_PROGRAM", "ghostty"),
            ("CMUX_SURFACE_ID", id),
            ("CMUX_WORKSPACE_ID", id),
        ],
    ] {
        let mut hook = Command::new(env!("CARGO_BIN_EXE_buddy"))
            .args(["hook", "claude"])
            .env("BUDDY_HOME", home.path())
            .env("PATH", bin.path())
            .env_remove("TMUX_PANE")
            .envs(variables.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let payload = json!({"hook_event_name": "UserPromptSubmit", "session_id": id, "cwd": "/"});
        let mut stdin = hook.stdin.take().unwrap();
        stdin.write_all(payload.to_string().as_bytes()).unwrap();
        drop(stdin);
        assert_eq!(said(&hook.wait_with_output().unwrap()), "");
        let panes = fs::read_to_string(home.path().join("panes.json")).unwrap();
        assert!(panes.contains(id), "{panes}");
    }
    // Longer than a hook of an earlier version took to ask the terminal.
    thread::sleep(Duration::from_millis(500));
    assert!(!calls.exists());
    for (name, _) in LEFT {
        assert!(is_untouched(home.path(), name), "{name}");
    }
}
