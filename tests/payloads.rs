//! Plays what the hooks of the real agent programs got to the real binary. `payloads/README.md` says how that was
//! recorded.
// `buddy connect` has no entries for some of them on Windows.
#![cfg(unix)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;
use tempfile::tempdir;

fn buddy(home: &Path, args: &[&str], input: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    // Those of the terminal that runs the tests are none of its business.
    for name in ["TERM_PROGRAM", "TMUX_PANE", "REX_BLOCK", "CMUX_SURFACE_ID"] {
        command.env_remove(name);
    }
    let mut child = command
        .args(args)
        .env("BUDDY_HOME", home.join("data"))
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    output
}

/// The payloads of a recording in their order, each with the name of its event.
fn recorded(agent: &str) -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/payloads")
        .join(agent);
    let mut files: Vec<(u32, String, PathBuf)> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let (number, event) = stem.split_once('-').unwrap();
            (number.parse().unwrap(), event.into(), path)
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|(_, event, path)| (event, fs::read_to_string(path).unwrap()))
        .collect()
}

/// Whether an agent with these settings runs a hook for this payload.
fn is_asked_for(settings: &Value, event: &str, payload: &Value) -> bool {
    let groups = settings["hooks"][event].as_array();
    groups.into_iter().flatten().any(|group| {
        // Every matcher of Buddy is a list of plain words, one of them with the marks for a whole word.
        group["matcher"].as_str().is_none_or(|matcher| {
            let about = [&payload["notification_type"], &payload["tool_name"]];
            let words = matcher
                .trim_start_matches('^')
                .trim_end_matches('$')
                .split('|');
            words
                .into_iter()
                .any(|word| about.iter().any(|about| *about == word))
        })
    })
}

/// Connects the agent and plays its recording. Returns each event that was recorded in the log, with its kind.
fn play(agent: &str) -> Vec<(String, String)> {
    let home = tempdir().unwrap();
    let file = home.path().join("settings.json");
    let args = ["connect", agent, "--yes", "--file", file.to_str().unwrap()];
    let said = String::from_utf8(buddy(home.path(), &args, "").stdout).unwrap();
    let settings: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let log = || {
        let events = home.path().join("data/events");
        let files = fs::read_dir(events).into_iter().flatten();
        files
            .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
            .collect::<String>()
    };
    let mut told = Vec::new();
    for (event, payload) in recorded(agent) {
        let parsed: Value = serde_json::from_str(&payload).unwrap();
        if !is_asked_for(&settings, &event, &parsed) {
            continue;
        }
        let before = log().lines().count();
        let output = buddy(home.path(), &["hook", agent], &payload);
        assert!(output.stdout.is_empty(), "{agent} {event}: {output:?}");
        for line in log().lines().skip(before) {
            let line: Value = serde_json::from_str(line).unwrap();
            assert_eq!(line["host"], agent);
            assert_eq!(line["project"], "web");
            assert_eq!(line["session"].as_str().unwrap().len(), 36);
            told.push((event.clone(), line["kind"].as_str().unwrap().into()));
        }
    }
    // The prompt, the command, the reply and the path.
    for private in ["touch", "Make a file", "Done.", "/home/you"] {
        assert!(!log().contains(private), "{agent}: {private}");
    }
    let waits = told.iter().any(|(_, kind)| kind == "needs_you");
    assert_eq!(
        !waits,
        said.contains("does not say when it waits"),
        "{agent}: {said}"
    );
    told
}

#[test]
fn a_real_session_of_claude_code_is_told_from_start_to_end() {
    let expected = [
        ("UserPromptSubmit", "working"),
        ("Notification", "needs_you"),
        ("PostToolUse", "working"),
        ("Stop", "finished"),
        ("SessionEnd", "ended"),
    ];
    assert_eq!(
        play("claude"),
        expected.map(|(event, kind)| (event.into(), kind.into()))
    );
}

#[test]
fn a_real_session_of_codex_is_told_from_start_to_end() {
    let expected = [
        ("UserPromptSubmit", "working"),
        ("PermissionRequest", "needs_you"),
        ("PostToolUse", "working"),
        ("Stop", "finished"),
        ("SessionEnd", "ended"),
    ];
    assert_eq!(
        play("codex"),
        expected.map(|(event, kind)| (event.into(), kind.into()))
    );
}
