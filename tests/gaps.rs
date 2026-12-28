//! Runs the real binary to check what each command says when it cannot read part of the event logs.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
#[cfg(unix)]
use std::{
    fs::Permissions,
    io::{BufRead, BufReader},
    os::unix::fs::PermissionsExt,
};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

const OWN: &str = "00000000-0000-4000-8000-00000000000a";
const OTHER: &str = "00000000-0000-4000-8000-00000000000b";
const MOMO: &str = "00000000-0000-4000-8000-0000000000ff";

fn event(device: &str, id: &str, more: Value) -> String {
    let mut event = json!({
        "v": 1, "id": id, "device": device, "device_label": "laptop", "at": 1_800_000_000_000_u64,
        "host": "claude", "session": "s", "project": "web",
    });
    let more = more.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(more);
    format!("{event}\n")
}

fn hatched() -> String {
    let more = json!({"kind": "hatched", "buddy": MOMO, "name": "Momo", "species": "ember",
                      "host": "", "session": "", "project": ""});
    event(OTHER, "hatch", more)
}

fn finished(id: &str) -> String {
    event(OTHER, id, json!({"kind": "finished", "session": id}))
}

/// A data directory with these logs of the two devices.
fn home(own: &[u8], other: &[u8]) -> TempDir {
    let home = tempdir().unwrap();
    let events = home.path().join("events");
    fs::create_dir(&events).unwrap();
    fs::write(home.path().join("device-id"), OWN).unwrap();
    fs::write(events.join(format!("{OWN}.jsonl")), own).unwrap();
    fs::write(events.join(format!("{OTHER}.jsonl")), other).unwrap();
    home
}

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .env("PATH", home)
        .stdin(Stdio::null());
    command
}

/// The exit code, stdout and stderr.
fn run(home: &Path, args: &[&str]) -> (i32, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = command(home, args).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (status.code().unwrap(), text(stdout), text(stderr))
}

fn json_of(home: &Path, args: &[&str]) -> (i32, Value) {
    let (code, said, errors) = run(home, args);
    assert_eq!(errors, "", "{args:?}");
    (code, serde_json::from_str(&said).unwrap())
}

/// Checks every command that shows state, and that none of them hides these gaps. The names are those of the
/// files, in their order.
fn shows_gaps(home: &Path, names: &[&str], reason: &str) {
    let (code, said, errors) = run(home, &["status"]);
    assert_eq!(code, 1);
    assert!(!said.contains("Hatch one"), "{said}");
    assert_eq!(errors.lines().count(), names.len(), "{errors}");
    for (line, name) in errors.lines().zip(names) {
        assert!(line.starts_with("buddy status: incomplete, cannot read "));
        assert!(line.contains(name) && line.contains(reason), "{line}");
    }
    for (args, expected) in [(["status", "--json"], 1), (["level", "--json"], 0)] {
        let (code, answer) = json_of(home, &args);
        assert_eq!(code, expected);
        let gaps = answer["gaps"].as_array().unwrap();
        let logs: Vec<_> = gaps
            .iter()
            .map(|gap| gap["log"].as_str().unwrap())
            .collect();
        assert_eq!(logs, names);
        assert!(gaps[0]["reason"].as_str().unwrap().contains(reason));
    }
    for (name, stdout) in [("level", "Level "), ("open", "{\"v\":1,"), ("watch", "")] {
        let (code, said, errors) = run(home, &[name]);
        assert_eq!(code, 0, "{name}");
        assert!(
            said.starts_with(stdout) && !said.contains("cannot read"),
            "{said}"
        );
        assert_eq!(errors.lines().count(), 1, "{errors}");
        let start = format!("buddy {name}: part of the event logs cannot be read");
        assert!(
            errors.starts_with(&start) && errors.contains("`buddy status`"),
            "{errors}"
        );
    }
    let before = all(home);
    for args in [
        &["hatch", "Other"][..],
        &["rename", "Other"],
        &["species"],
        &["species", "dragon", "--yes"],
    ] {
        let (code, said, errors) = run(home, args);
        assert_eq!((code, said.as_str()), (1, ""), "{args:?}");
        assert_eq!(errors.lines().count(), 1, "{errors}");
        assert!(
            errors.contains("cannot read ") && errors.contains(names[0]),
            "{errors}"
        );
    }
    assert_eq!(all(home), before);
}

/// How long each log is, whoever may read it.
fn all(home: &Path) -> Vec<u64> {
    [OWN, OTHER]
        .map(|id| {
            home.join(format!("events/{id}.jsonl"))
                .metadata()
                .unwrap()
                .len()
        })
        .into()
}

fn shows_none(home: &Path) {
    let (code, said, errors) = run(home, &["status"]);
    assert_eq!((code, errors.as_str()), (0, ""), "{said}");
    for args in [["status", "--json"], ["level", "--json"]] {
        let (code, answer) = json_of(home, &args);
        assert_eq!((code, answer.get("gaps")), (0, None));
    }
    for name in ["level", "watch", "open"] {
        let (code, _, errors) = run(home, &[name]);
        assert_eq!((code, errors.as_str()), (0, ""), "{name}");
    }
}

#[cfg(unix)]
#[test]
fn logs_that_may_not_be_read_are_all_named_and_missed_by_every_command() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let home = home(b"", (hatched() + &finished("1")).as_bytes());
    let home = home.path();
    let names = [OWN, OTHER].map(|id| format!("{id}.jsonl"));
    let allow = |mode| {
        for name in &names {
            let path = home.join("events").join(name);
            fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
        }
    };
    shows_none(home);
    allow(0o000);
    shows_gaps(
        home,
        &names.each_ref().map(String::as_str),
        "Permission denied",
    );
    let (_, said, _) = run(home, &["status"]);
    assert!(said.starts_with("No Buddy in what could be read"), "{said}");

    // A hook has nobody to tell. It says why its event is missing where nobody looks, and never fails.
    let mut hook = command(home, &["hook", "claude"]);
    let mut child = hook
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let payload = br#"{"session_id":"s","hook_event_name":"Stop"}"#;
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), payload).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success() && output.stdout.is_empty());

    allow(0o644);
    shows_none(home);
    let (_, said, _) = run(home, &["status"]);
    assert!(said.starts_with("Momo the ember"), "{said}");
}

#[test]
fn a_log_that_holds_something_else_is_as_bad_as_none() {
    let utf16 = |text: &str| {
        text.encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>()
    };
    let name = format!("{OTHER}.jsonl");
    for (log, reason) in [
        (utf16(&hatched()), "damaged"),
        (vec![0; 4096], "line 1 is damaged"),
        (b"never a line break".to_vec(), "line 1 is damaged"),
        (
            b"{\"v\":1;\n[]\n".to_vec(),
            "2 lines are damaged, the first is line 1",
        ),
    ] {
        shows_gaps(home(b"", &log).path(), &[&name], reason);
    }
}

#[test]
fn one_damaged_line_is_named_and_costs_only_itself() {
    let log = hatched() + &finished("1") + "{\"v\":1,\"id\":to}\n" + &finished("2");
    let home = home(b"", log.as_bytes());
    let home = home.path();
    let name = format!("{OTHER}.jsonl");
    shows_gaps(home, &[&name], "line 3 is damaged");
    let (_, status) = json_of(home, &["status", "--json"]);
    assert_eq!(status["buddy"]["name"], "Momo");
    assert_eq!(status["gaps"][0]["damaged_lines"], 1);
    let (_, level) = json_of(home, &["level", "--json"]);
    // Both were read. They earn nothing, because the log has no beginning of their turns.
    assert_eq!(level["not_counted"]["turns_without_start"], 2);
    // Taking the line out is enough.
    let path = home.join("events").join(name);
    fs::write(path, log.replace("{\"v\":1,\"id\":to}\n", "")).unwrap();
    shows_none(home);
}

#[test]
fn what_a_newer_buddy_wrote_and_an_unfinished_line_are_no_gaps() {
    let newer = event(OTHER, "3", json!({"kind": "danced", "partner": "crab"}))
        + &event(OTHER, "4", json!({"v": 2, "kind": {"new": "shape"}}))
        + "\n\r\n"
        + "{\"v\":1,\"id\":\"on its wa";
    let home = home(b"", (hatched() + &newer).as_bytes());
    shows_none(home.path());
    let (code, _, errors) = run(home.path(), &["rename", "Kiki"]);
    assert_eq!((code, errors.as_str()), (0, ""));
}

/// What a crash in the middle of a write leaves in the log of this device, and a write that only lacks its
/// line break. No command may complain, neither before nor after another event closes that line.
#[test]
fn a_write_that_was_interrupted_stays_silent_when_others_follow() {
    let whole = event(
        OWN,
        "whole",
        json!({"kind": "finished", "session": "whole"}),
    );
    let whole = whole.trim_end();
    let events = [
        &["hatch", "Kiki"][..],
        &["hook", "claude"],
        &["rename", "Coco"],
    ];
    for fragment in ["{", "{\"v\":1,", &whole[..whole.len() - 1], whole] {
        for first in 0..events.len() {
            let good = event(OWN, "good", json!({"kind": "finished", "session": "good"}));
            // Without a hatch among the events, there has to be a Buddy already.
            let other = if first > 0 { hatched() } else { String::new() };
            let home = home((good + fragment).as_bytes(), other.as_bytes());
            let home = home.path();
            shows_none(home);
            for args in &events[first..] {
                let mut child = command(home, args)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                let payload = br#"{"session_id":"new","hook_event_name":"Stop"}"#;
                // Only the hook reads it.
                let _ = std::io::Write::write_all(&mut child.stdin.take().unwrap(), payload);
                let output = child.wait_with_output().unwrap();
                assert!(output.status.success(), "{fragment} {args:?} {output:?}");
                assert!(output.stderr.is_empty(), "{fragment} {args:?} {output:?}");
                shows_none(home);
            }
            let (_, status) = json_of(home, &["status", "--json"]);
            assert_eq!(status["buddy"]["name"], "Coco");
            // Only the event that was whole counts, once its line is closed.
            let turns = if first == 2 { 1 } else { 2 } + u64::from(fragment == whole);
            let (_, level) = json_of(home, &["level", "--json"]);
            let ends = &level["not_counted"]["turns_without_start"];
            assert_eq!(ends, turns, "{fragment} {first}");
        }
    }
}

#[cfg(unix)]
#[test]
fn a_stream_says_that_something_is_missing_for_as_long_as_it_is() {
    let home = home(b"", hatched().replacen('{', "x", 1).as_bytes());
    let mut child = command(home.path(), &["frames"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let (send, states) = std::sync::mpsc::channel();
    // Ends with the stream.
    std::thread::spawn(move || {
        while let Some(Ok(line)) = lines.next() {
            let message: Value = serde_json::from_str(&line).unwrap();
            if message["type"] == "state" {
                let _ = send.send(message);
            }
        }
    });
    let state = || {
        let limit = std::time::Duration::from_secs(20);
        states.recv_timeout(limit).expect("a new state")
    };
    assert_eq!(state()["incomplete"], true);
    // Repaired in place, and as long as before.
    fs::write(home.path().join(format!("events/{OTHER}.jsonl")), hatched()).unwrap();
    assert_eq!(state().get("incomplete"), None);
    child.kill().unwrap();
    assert_eq!(child.wait_with_output().unwrap().stderr, b"");
}
