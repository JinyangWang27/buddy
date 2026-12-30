//! The view itself: how it ends, what it says as text, the journal, the time of day, the boats, logs that cannot be
//! read, and the sync it starts.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, io, thread};

use rustix::process::{Pid, Signal, kill_process};
use rustix::termios::{LocalModes, tcgetattr};
use serde_json::json;
use tempfile::tempdir;

use super::desk::{
    Desk, OWN, TOLD, all_output, code, hatch, leave_bottles, report, spawn_watch, tmux_pane,
    watch_in_terminal,
};
use crate::terminal::{LIMIT, read_in_background, spawn_sized, wait, wait_for};

#[test]
fn signals_restore_the_terminal() {
    // The start of a key without its end keeps the input library from returning to the loop.
    for (signal, keys) in [
        (Signal::TERM, ""),
        (Signal::HUP, ""),
        (Signal::INT, ""),
        (Signal::TERM, "\x1b["),
        (Signal::HUP, "\x1b["),
        (Signal::INT, "\x1b["),
    ] {
        let home = tempdir().unwrap();
        let (mut child, tty, mut master) = watch_in_terminal(home.path());
        let output = read_in_background(master.try_clone().unwrap());
        let entered = wait_for(&output, b"\x1b[?1049h");
        if !keys.is_empty() {
            master.write_all(keys.as_bytes()).unwrap();
            // Time enough to read it.
            thread::sleep(Duration::from_millis(300));
        }
        kill_process(Pid::from_child(&child), signal).unwrap();
        let status = wait(&mut child);

        assert!(
            entered,
            "{signal:?} {keys:?}: never drew the full-screen view"
        );
        assert!(status.success(), "{signal:?} {keys:?}: {status}");
        assert!(
            wait_for(&output, b"\x1b[?1049l"),
            "{signal:?} {keys:?}: stayed in the full-screen view"
        );
        let modes = tcgetattr(&tty).unwrap().local_modes;
        assert!(
            modes.contains(LocalModes::ICANON | LocalModes::ECHO),
            "{signal:?} {keys:?}: stayed in raw mode"
        );
    }
}

#[test]
fn a_closed_terminal_ends_the_view() {
    // With a controlling terminal the system also sends SIGHUP.
    for (controlling, drawing) in [(false, false), (false, true), (true, false), (true, true)] {
        let home = tempdir().unwrap();
        let path = home.path().join("no-commands");
        let (mut child, _tty, master) = spawn_watch(home.path(), &path, controlling);
        let output = read_in_background(master.try_clone().unwrap());
        let entered = wait_for(&output, b"\x1b[?1049h");
        if !drawing {
            // Time enough to finish the first frame. Then the view waits for keys.
            thread::sleep(Duration::from_millis(100));
        }
        let closed = Instant::now();
        // The background reader lets go of its copy with the next frame.
        drop((master, output));
        let status = wait(&mut child);

        assert!(entered, "never drew the full-screen view");
        assert!(status.success(), "{controlling} {drawing}: {status}");
        let took = closed.elapsed();
        assert!(
            took < Duration::from_secs(2),
            "{controlling} {drawing}: {took:?}"
        );
    }
}

#[test]
fn text_fallback_lists_bottles_without_opening_them() {
    let home = tempdir().unwrap();
    let sunshine = "Levey is enjoying the sunshine on the beach.\n";
    assert_eq!(report(home.path()), sunshine);
    leave_bottles(home.path());
    let bottles = "claude · buddy · laptop — waiting for you · 2m ago\n\
                   claude · web · laptop — finished · 2m ago\n";
    assert_eq!(report(home.path()), bottles);
    assert_eq!(report(home.path()), bottles);
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
}

#[test]
fn text_fallback_names_the_hatched_buddy() {
    let home = tempdir().unwrap();
    hatch(home.path(), "Momo", "ember");
    let sunshine = "Momo is enjoying the sunshine on the beach.\n";
    assert_eq!(report(home.path()), sunshine);
    // An invalid one is none.
    hatch(home.path(), "a\u{1b}[2J", "ember");
    let sunshine = "Levey is enjoying the sunshine on the beach.\n";
    assert_eq!(report(home.path()), sunshine);
}

#[test]
fn the_size_decides_about_the_journal() {
    let home = tempdir().unwrap();
    let home = home.path();
    // A big day in the middle of the week, whichever day it is by the time the view looks.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let at = now.as_millis() as u64 - 4 * 24 * 60 * 60_000;
    let turn = |n| {
        json!({
            "v": 1, "id": format!("e{n}"), "device": "elsewhere", "device_label": "desk", "at": at,
            "host": "claude", "session": format!("s{n}"), "project": "p", "kind": "finished",
        })
    };
    let log: String = (0..100).map(|n| format!("{}\n", turn(n))).collect();
    fs::create_dir_all(home.join("events")).unwrap();
    fs::write(home.join("events/elsewhere.jsonl"), log).unwrap();
    // The orange of a starfish at noon, and as a quiet pane would soften the scenery.
    let starfish = ["2;236;112;40", "2;177;94;45"];
    for (size, is_shown) in [((80, 24), true), ((80, 23), false), ((80, 8), false)] {
        let seen = all_output(home, &[], size);
        let is_there = starfish.iter().any(|color| seen.contains(color));
        assert_eq!(is_there, is_shown, "{size:?}");
    }
}

#[test]
fn the_beach_has_the_time_of_day_of_this_device_and_noon_without_a_zone() {
    let home = tempdir().unwrap();
    let home = home.path();
    // Where the color of the first pixel is that of the sky at the top.
    let (noon, night) = ("2;96;182;236", "2;20;27;66");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    // A zone in which it is between midnight and one o'clock now.
    let hour = now.as_secs() / 3600 % 24;
    let midnight = format!("XXX{hour}");
    for (time, zone, sky) in [
        (Some("12:00"), midnight.as_str(), noon),
        (Some("23:00"), "UTC0", night),
        (None, midnight.as_str(), night),
        (Some("late"), midnight.as_str(), night),
        (None, "Nowhere/At-all", noon),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .arg("watch")
            .env("BUDDY_HOME", home)
            .env("HOME", home)
            .env("PATH", home.join("no-commands"))
            .env("TZ", zone)
            .env_remove("BUDDY_TIME");
        for name in ["TERM_PROGRAM", "REX_BLOCK", "TMUX_PANE", "CMUX_SURFACE_ID"] {
            command.env_remove(name);
        }
        if let Some(time) = time {
            command.env("BUDDY_TIME", time);
        }
        let (mut child, _tty, mut master) = spawn_sized(command, false, (80, 24));
        let output = read_in_background(master.try_clone().unwrap());
        assert!(wait_for(&output, sky.as_bytes()), "{time:?} {zone}");
        master.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
    }
}

#[test]
fn a_session_that_works_has_a_boat_until_it_finishes() {
    let hull = String::from_utf8(code([120, 72, 52], true)).unwrap();
    let home = tempdir().unwrap();
    let home = home.path();
    fs::create_dir_all(home.join("events")).unwrap();
    let log = |kind: &str| {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let event = json!({
            "v": 1, "id": kind, "device": "elsewhere", "device_label": "desk", "at": at.as_millis() as u64,
            "host": "codex", "session": "s", "project": "p", "kind": kind,
        });
        fs::write(home.join("events/elsewhere.jsonl"), format!("{event}\n")).unwrap();
    };
    let shows_hull = |home: &Path| all_output(home, &[], (80, 8)).contains(&hull);
    log("working");
    assert!(shows_hull(home));
    log("finished");
    assert!(!shows_hull(home));
}

#[test]
fn a_log_that_cannot_be_read_is_told_after_enter_and_after_leaving() {
    let desk = Desk::new(OWN, "[]");
    let log = desk.path("home/events/other.jsonl");
    fs::remove_file(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
    fs::write(&log, "garbage\n").unwrap();
    let mut view = desk.watch();
    view.press(b"\r");
    assert!(view.shows("some logs"));
    let end = view.quit();
    assert!(end.contains("buddy watch: part of the event logs"), "{end}");
}

#[test]
fn text_fallback_accepts_a_closed_pipe() {
    let home = tempdir().unwrap();
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("watch")
        .env("BUDDY_HOME", home.path())
        .stdin(Stdio::null())
        .stdout(writer)
        .status()
        .unwrap();
    assert!(status.success(), "{status}");
}

#[test]
fn a_sync_that_starts_by_itself_has_no_terminal() {
    let desk = Desk::new(OWN, &tmux_pane("%12"));
    // Both are started by the same view. Only what syncs must be unable to ask the user something.
    for name in ["tmux", "git"] {
        let seen = desk.path(name);
        let look = "if (: </dev/tty) 2>/dev/null; then echo terminal; else echo none; fi";
        desk.stub(name, &format!("{look} >>'{}'", seen.display()));
    }
    let setup = r#"{"transport":"git","url":"/nowhere/remote.git"}"#;
    fs::write(desk.path("home/sync.json"), setup).unwrap();
    let (home, bin) = (desk.path("home"), desk.path("bin"));
    let (mut child, _tty, mut keys) = spawn_watch(&home, &bin, true);
    let output = read_in_background(keys.try_clone().unwrap());
    assert!(wait_for(&output, b"\x1b[?1049h"), "never drew the view");
    keys.write_all(b"\r").unwrap();
    assert!(wait_for(&output, TOLD.as_bytes()));
    let seen = |name: &str| fs::read_to_string(desk.path(name)).unwrap_or_default();
    let deadline = Instant::now() + LIMIT;
    while (seen("tmux").is_empty() || !desk.calls().iter().any(|call| call.contains("|push|")))
        && Instant::now() < deadline
    {
        thread::sleep(Duration::from_millis(20));
    }
    keys.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
    // Ends what still waits.
    fs::remove_file(desk.path("home/sync.json")).unwrap();
    let lock = File::open(desk.path("home/sync-background.lock")).unwrap();
    while lock.try_lock().is_err() && Instant::now() < deadline + LIMIT {
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(seen("tmux"), "terminal\n");
    let git = seen("git");
    assert!(git.contains("none") && !git.contains("terminal"), "{git}");
}
