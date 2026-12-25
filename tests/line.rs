//! Runs the real binary to check `buddy line` on event logs written by hand.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;
use tempfile::{TempDir, tempdir};

const MINUTE: u64 = 60_000;

fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .arg("line")
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .env("PATH", home)
        .stdin(Stdio::null());
    command
}

/// The exit code, stdout and stderr.
fn run(home: &Path) -> (i32, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = command(home).output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (status.code().unwrap(), text(stdout), text(stderr))
}

/// Checks that it succeeds with this line and says nothing else.
fn prints(home: &Path, line: &str) {
    assert_eq!(run(home), (0, format!("{line}\n"), String::new()));
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_millis().try_into().unwrap()
}

/// One line of a log, written this many minutes ago. The ID is `session/kind`. `kind` is the name of a
/// kind, or `opened:` and the ID of a bottle.
fn event(device: &str, session: &str, kind: &str, minutes: u64) -> String {
    let mut event = json!({
        "v": 1, "id": format!("{session}/{kind}"), "device": device, "device_label": "laptop",
        "at": now() - minutes * MINUTE, "host": "claude", "session": session,
        "project": "\u{1b}[31mred", "kind": kind,
    });
    if let Some(bottle) = kind.strip_prefix("opened:") {
        event["kind"] = "opened".into();
        event["bottle"] = bottle.into();
    }
    format!("{event}\n")
}

/// A data directory with these files in `events/`.
fn home(logs: &[(&str, String)]) -> TempDir {
    let home = tempdir().unwrap();
    let events = home.path().join("events");
    fs::create_dir(&events).unwrap();
    for (name, log) in logs {
        fs::write(events.join(format!("{name}.jsonl")), log).unwrap();
    }
    home
}

/// The log of device `a` with one event of each session. Each is a minute old.
fn log(sessions: &[(&str, &str)]) -> String {
    let events = sessions.iter();
    events.map(|(s, kind)| event("a", s, kind, 1)).collect()
}

/// Every file and folder below `dir`, with what is in the files and when each was last changed.
fn contents(dir: &Path) -> BTreeMap<PathBuf, (SystemTime, Vec<u8>)> {
    let mut all = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let changed = fs::metadata(&folder).unwrap().modified().unwrap();
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let changed = fs::metadata(&path).unwrap().modified().unwrap();
                let bytes = fs::read(&path).unwrap();
                all.insert(path, (changed, bytes));
            }
        }
        all.insert(folder, (changed, Vec::new()));
    }
    all
}

#[test]
fn it_counts_sessions_that_wait_have_finished_and_work() {
    let all = log(&[
        ("1", "needs_you"),
        ("2", "needs_you"),
        ("3", "finished"),
        ("4", "working"),
        ("5", "working"),
        ("6", "working"),
        ("7", "ended"),
    ]);
    let home = home(&[("a", all)]);
    prints(home.path(), "2 waiting · 1 finished · 3 working");
}

#[test]
fn a_count_of_zero_is_left_out() {
    for (kind, line) in [
        ("needs_you", "1 waiting"),
        ("finished", "1 finished"),
        ("working", "1 working"),
        ("ended", "nothing waiting"),
    ] {
        prints(home(&[("a", log(&[("1", kind)]))]).path(), line);
    }
    prints(home(&[]).path(), "nothing waiting");
}

#[test]
fn a_session_waits_until_it_goes_on_but_an_opened_finish_is_gone() {
    let opened = log(&[
        ("1", "needs_you"),
        ("1", "opened:1/needs_you"),
        ("2", "finished"),
        ("2", "opened:2/finished"),
    ]);
    prints(home(&[("a", opened)]).path(), "1 waiting");
}

#[test]
fn sessions_expire_as_in_the_views() {
    for (kind, minutes, line) in [
        ("working", 9, "1 working"),
        ("working", 11, "nothing waiting"),
        ("needs_you", 11 * 60, "1 waiting"),
        ("needs_you", 13 * 60, "nothing waiting"),
        ("finished", 11 * 60, "1 finished"),
        ("finished", 13 * 60, "nothing waiting"),
    ] {
        let home = home(&[("a", event("a", "1", kind, minutes))]);
        prints(home.path(), line);
    }
}

#[test]
fn the_log_of_another_device_counts_too() {
    let logs = [
        ("a", log(&[("1", "working")])),
        ("b", event("b", "1", "needs_you", 1)),
    ];
    prints(home(&logs).path(), "1 waiting · 1 working");
}

#[test]
fn a_gap_is_told_in_the_line_and_nowhere_else() {
    let home = home(&[("a", "no JSON\n".into())]);
    prints(home.path(), "nothing waiting · some logs unread");
    let b = home.path().join("events/b.jsonl");
    fs::write(b, event("b", "1", "needs_you", 1)).unwrap();
    prints(home.path(), "1 waiting · some logs unread");
}

#[test]
fn a_data_directory_that_is_not_there_yet_is_quiet_and_stays_away() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("missing");
    prints(&home, "nothing waiting");
    assert!(!home.exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn nothing_is_written_and_no_sync_starts() {
    let home = home(&[("a", log(&[("1", "needs_you")]))]);
    // With a sync set up, a view would start one.
    let setup = json!({"transport": "git", "url": home.path().join("nowhere")});
    fs::write(home.path().join("sync.json"), setup.to_string()).unwrap();
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        // A writer would close it to others.
        fs::set_permissions(home.path(), fs::Permissions::from_mode(0o755)).unwrap();
        || fs::metadata(home.path()).unwrap().permissions().mode() & 0o777
    };
    let before = contents(home.path());
    prints(home.path(), "1 waiting");
    // A sync in the background would write its files only after the command has ended.
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        assert_eq!(contents(home.path()), before);
        thread::sleep(Duration::from_millis(20));
    }
    #[cfg(unix)]
    assert_eq!(mode(), 0o755);
}

/// An empty place always means a fault.
#[cfg(unix)]
#[test]
fn a_data_directory_that_cannot_be_read_is_a_fault() {
    use std::os::unix::fs::PermissionsExt;

    let fails = |home: &Path| {
        let (code, said, errors) = run(home);
        assert_eq!((code, said.as_str()), (1, ""));
        let start = "buddy line: cannot read the event logs: ";
        assert!(errors.starts_with(start), "{errors}");
        assert_eq!(errors.lines().count(), 1, "{errors}");
    };
    let closed = home(&[("a", log(&[("1", "needs_you")]))]);
    let mode = |mode| fs::set_permissions(closed.path(), fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    // Nothing is closed to root.
    let is_closed = fs::read_dir(closed.path()).is_err();
    if is_closed {
        fails(closed.path());
    }
    mode(0o700);
    prints(closed.path(), "1 waiting");
    let file = tempdir().unwrap();
    let file = file.path().join("file");
    fs::write(&file, "").unwrap();
    fails(&file);
}

#[test]
fn a_reader_that_left_is_no_error() {
    let home = home(&[]);
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let output = command(home.path()).stdout(writer).output().unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
}
