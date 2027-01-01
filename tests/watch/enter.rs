//! Enter in the view: it opens the bottle and goes to the session.

use std::io::{Read, Write};
use std::process::Command;
use std::time::{Duration, Instant};
use std::{fs, thread};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use rustix::termios::{LocalModes, tcgetattr};
use tempfile::tempdir;

use super::desk::{
    BLOCK, Desk, NOISE, OWN, SERVER, SESSION, SURFACE, TOLD, answer, cmux_pane, leave_bottles,
    report, rex_pane, tmux_pane, watch_in_terminal,
};
use crate::terminal::{LIMIT, read_in_background, spawn_sized, wait, wait_for};

#[test]
fn enter_opens_the_most_urgent_bottle() {
    let home = tempdir().unwrap();
    leave_bottles(home.path());
    let (mut child, _tty, mut master) = watch_in_terminal(home.path());
    let output = read_in_background(master.try_clone().unwrap());
    let entered = wait_for(&output, b"\x1b[?1049h");
    master.write_all(b"\r").unwrap();
    let told = wait_for(&output, "buddy — waiting for you · 2m ago".as_bytes());
    master.write_all(b"q").unwrap();
    let status = wait(&mut child);

    assert!(entered, "never drew the full-screen view");
    assert!(told, "never showed the text of the bottle");
    assert!(status.success(), "{status}");
    let device = fs::read_to_string(home.path().join("device-id")).unwrap();
    let log = home.path().join(format!("events/{device}.jsonl"));
    let log = fs::read_to_string(log).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains(r#""kind":"opened","bottle":"ask""#), "{log}");
    assert_eq!(
        report(home.path()),
        "claude · web · laptop — finished · 2m ago\n"
    );
}

#[test]
fn enter_goes_to_the_rex_pane_of_a_local_session() {
    let desk = Desk::new(OWN, &rex_pane(BLOCK));
    desk.stub("rex", &answer());
    let mut view = desk.watch();
    view.press(b"\r");
    assert!(view.shows(TOLD));
    let calls = desk.wait_for_calls(3);
    view.quit();
    let rex = format!("rex|-S|{SERVER}|--autostart=false");
    assert_eq!(
        calls,
        [
            format!("{rex}|focus|-s|{BLOCK}|{BLOCK}"),
            format!("{rex}|session|inspect|{BLOCK}|--json"),
            format!("{rex}|do|session.select|session_id={SESSION}"),
        ]
    );
    assert_eq!(desk.opened(), 1);
}

#[test]
fn a_guessed_pane_is_told_where_there_is_room_and_costs_nothing_of_the_text() {
    let whole = "claude · buddy · laptop — waiting for you · 2m ago";
    let guessed = " · guessed pane";
    let certain = tmux_pane("%12");
    let inferred = certain.replace("}]", r#","inferred":true}]"#);
    for (panes, columns, text) in [
        (&inferred, 80, format!(" {whole}{guessed} ")),
        // One column less than that takes, and as much as the text alone takes.
        (&inferred, 66, format!(" {whole} ")),
        (&inferred, 52, format!(" {whole} ")),
        // The next version has room for both again.
        (&inferred, 40, format!(" {TOLD} ")),
        (&certain, 80, format!(" {whole} ")),
    ] {
        let desk = Desk::new(OWN, panes);
        desk.stub("tmux", NOISE);
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .arg("watch")
            .env("BUDDY_HOME", desk.path("home"))
            .env("HOME", desk.path("home"))
            .env("PATH", desk.path("bin"));
        let (mut child, _tty, mut keys) = spawn_sized(command, false, (columns, 10));
        let output = read_in_background(keys.try_clone().unwrap());
        assert!(wait_for(&output, b"\x1b[?1049h"));
        keys.write_all(b"\r").unwrap();
        assert!(wait_for(&output, text.as_bytes()), "{columns}: {text}");
        assert_eq!(desk.wait_for_calls(1).len(), 1);
        keys.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
    }
}

#[test]
fn enter_goes_to_the_tmux_pane_of_a_local_session() {
    let desk = Desk::new(OWN, &tmux_pane("%12"));
    desk.stub("tmux", NOISE);
    let mut view = desk.watch();
    view.press(b"\r");
    assert!(view.shows(TOLD));
    let calls = desk.wait_for_calls(1);
    view.quit();
    assert_eq!(calls, ["tmux|-S|/tmp/t/default|switch-client|-t|%12"]);
    assert_eq!(desk.opened(), 1);
}

#[test]
fn enter_goes_to_the_cmux_surface_of_a_local_session() {
    let focus = format!("focus-panel|--panel|{SURFACE}");
    for (socket, call) in [
        (
            r#""/tmp/a b/cmux.sock""#,
            format!("cmux|--socket|/tmp/a b/cmux.sock|{focus}"),
        ),
        // Then cmux looks for its socket itself.
        ("null", format!("cmux|{focus}")),
    ] {
        let desk = Desk::new(OWN, &cmux_pane(SURFACE, socket));
        desk.stub("cmux", NOISE);
        let mut view = desk.watch();
        view.press(b"\r");
        assert!(view.shows(TOLD));
        let calls = desk.wait_for_calls(1);
        view.quit();
        assert_eq!(calls, [call]);
        assert_eq!(desk.opened(), 1);
    }
}

#[test]
fn enter_only_shows_the_text_without_a_pane_of_this_device() {
    let other = "00000000-0000-4000-8000-00000000000b";
    for (device, panes) in [
        // The same host and session ID as a local session, but another device wrote it.
        (other, rex_pane(BLOCK)),
        (OWN, "[]".into()),
        (OWN, rex_pane("--help")),
        (OWN, tmux_pane("%1;kill-server")),
        (OWN, cmux_pane("surface:4", "null")),
        (OWN, cmux_pane("--help", "null")),
        (OWN, cmux_pane(SURFACE, r#""--password""#)),
    ] {
        let desk = Desk::new(device, &panes);
        desk.stub("cmux", NOISE);
        desk.stub("rex", &answer());
        desk.stub("tmux", NOISE);
        let mut view = desk.watch();
        view.press(b"\r");
        assert!(view.shows(TOLD), "{panes}");
        // Time enough for a jump that should not happen.
        thread::sleep(Duration::from_millis(300));
        view.quit();
        assert!(desk.calls().is_empty(), "{device} {panes}");
        assert_eq!(desk.opened(), 1);
    }
}

#[test]
fn a_missing_failing_or_slow_command_does_not_disturb_the_view() {
    for body in [
        None,
        Some("echo GARBAGE; exit 1"),
        Some("echo GARBAGE; exec /bin/sleep 10"),
    ] {
        let desk = Desk::new(OWN, &rex_pane(BLOCK));
        if let Some(body) = body {
            desk.stub("rex", body);
        }
        let mut view = desk.watch();
        view.press(b"\r");
        assert!(view.shows(TOLD), "{body:?}");
        let expected = usize::from(body.is_some());
        assert_eq!(desk.wait_for_calls(expected).len(), expected);
        // It still draws and answers to keys.
        let pressed = Instant::now();
        view.press(b"\r");
        assert!(view.shows("\x1b["), "{body:?}");
        let rest = view.quit();
        assert!(pressed.elapsed() < Duration::from_secs(3), "{body:?}");
        assert!(!rest.contains("GARBAGE"), "{body:?}");
        assert_eq!(desk.opened(), 1);
    }
}

#[test]
fn a_session_that_still_waits_can_be_reached_again() {
    let desk = Desk::new(OWN, &tmux_pane("%12"));
    desk.stub("tmux", NOISE);
    let mut view = desk.watch();
    let call = "tmux|-S|/tmp/t/default|switch-client|-t|%12";
    for times in 1..=2 {
        view.press(b"\r");
        assert_eq!(desk.wait_for_calls(times), vec![call; times]);
    }
    assert!(!view.quit().contains("nothing waiting"));
    assert_eq!(desk.opened(), 1);
}

#[test]
fn enter_moves_on_to_the_next_session_that_still_waits() {
    let one = tmux_pane("%12");
    let two = one.replace("s1", "s2").replace("%12", "%13");
    let both = format!("{},{}", one.trim_end_matches(']'), &two[1..]);
    let desk = Desk::new(OWN, &both);
    desk.ask(OWN, "s2", "buddy", 65);
    desk.stub("tmux", NOISE);
    let mut view = desk.watch();
    for times in 1..=4 {
        view.press(b"\r");
        assert_eq!(desk.wait_for_calls(times).len(), times);
    }
    view.quit();
    let panes: Vec<String> = desk
        .calls()
        .iter()
        .map(|c| c[c.len() - 3..].into())
        .collect();
    assert_eq!(panes, ["%12", "%13", "%12", "%13"]);
    assert_eq!(desk.opened(), 2);
}

#[test]
fn a_bottle_that_cannot_be_opened_does_not_move_the_focus() {
    let desk = Desk::new(OWN, &tmux_pane("%12"));
    desk.stub("tmux", NOISE);
    // The session is known from another file, and a directory blocks the log to write to.
    let log = desk.path(&format!("home/events/{OWN}.jsonl"));
    fs::rename(&log, desk.path("home/events/older.jsonl")).unwrap();
    fs::create_dir(&log).unwrap();
    let mut view = desk.watch();
    view.press(b"\r");
    assert!(view.shows("could not open the bottle"));
    // Time enough for a jump that should not happen.
    thread::sleep(Duration::from_millis(300));
    view.quit();
    assert!(desk.calls().is_empty());
}

#[test]
fn a_new_selection_without_a_pane_stops_the_jump_before_it() {
    for next in ["web — waiting for you · 1m ago", "nothing waiting"] {
        let desk = Desk::new(OWN, &rex_pane(BLOCK));
        if next == "nothing waiting" {
            let log = desk.path(&format!("home/events/{OWN}.jsonl"));
            let finished = fs::read_to_string(&log).unwrap();
            fs::write(&log, finished.replace("needs_you", "finished")).unwrap();
        } else {
            desk.ask("00000000-0000-4000-8000-00000000000b", "s2", "web", 65);
        }
        // The first command only ends once the test allows it.
        let gate = desk.path("bin/gate");
        let hold = format!(
            "while [ ! -e '{}' ]; do /bin/sleep 0.02; done",
            gate.display()
        );
        desk.stub("rex", &format!("{hold}\n{}", answer()));
        let mut view = desk.watch();
        view.press(b"\r");
        assert_eq!(desk.wait_for_calls(1).len(), 1, "{next}");
        // Any other key puts the text away.
        view.press(b"x\r");
        assert!(view.shows(next), "{next}");
        fs::write(gate, "").unwrap();
        // Time enough for the commands that should not follow.
        thread::sleep(Duration::from_millis(300));
        view.quit();
        assert_eq!(desk.calls().len(), 1, "{next}");
    }
}

/// Nobody can take the picture away there, but the keys and the focus are the user's again.
#[test]
fn a_frozen_terminal_costs_neither_the_keys_nor_the_end_of_a_jump() {
    let desk = Desk::new(OWN, &tmux_pane("%12"));
    let pid = desk.path("pid");
    let note = format!("echo $$ >'{0}.new'; /bin/mv '{0}.new' '{0}'", pid.display());
    desk.stub("tmux", &format!("{note}; exec /bin/sleep 10"));
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .arg("watch")
        .env("BUDDY_HOME", desk.path("home"))
        .env("HOME", desk.path("home"))
        .env("PATH", desk.path("bin"));
    // A large beach fills what the terminal holds within a moment, and nobody reads it.
    let (mut child, tty, mut master) = spawn_sized(command, false, (200, 60));
    let is_raw = || {
        let modes = tcgetattr(&tty).unwrap().local_modes;
        !modes.contains(LocalModes::ICANON | LocalModes::ECHO)
    };
    let wait_until = |is_so: &dyn Fn() -> bool| {
        let deadline = Instant::now() + LIMIT;
        while !is_so() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(5));
        }
    };
    wait_until(&is_raw);
    let mut chunk = [0; 4096];
    let mut seen = 0;
    master.write_all(b"\r").unwrap();
    while !pid.exists() {
        seen += master.read(&mut chunk).unwrap();
        assert!(seen < 100_000_000);
    }
    let command: i32 = fs::read_to_string(pid).unwrap().trim().parse().unwrap();
    thread::sleep(Duration::from_millis(500));
    kill_process(Pid::from_child(&child), Signal::TERM).unwrap();
    assert!(wait(&mut child).success());
    assert!(!is_raw());
    assert!(test_kill_process(Pid::from_raw(command).unwrap()).is_err());
}

#[test]
fn leaving_the_view_stops_a_command_that_hangs() {
    for (keys, signal) in [
        ("q", None),
        ("", Some(Signal::TERM)),
        ("", Some(Signal::HUP)),
        // The loop is stuck in the input library, as in `signals_restore_the_terminal`.
        ("\x1b[", Some(Signal::TERM)),
        // Neither: the terminal closes.
        ("", None),
    ] {
        let desk = Desk::new(OWN, &tmux_pane("%12"));
        let pid = desk.path("pid");
        // The number only counts once it is complete, so the file appears with it.
        let note = format!("echo $$ >'{0}.new'; /bin/mv '{0}.new' '{0}'", pid.display());
        desk.stub("tmux", &format!("{note}; exec /bin/sleep 10"));
        let mut view = desk.watch();
        view.press(b"\r");
        let deadline = Instant::now() + LIMIT;
        while !pid.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        let command: i32 = fs::read_to_string(pid).unwrap().trim().parse().unwrap();
        view.press(keys.as_bytes());
        if !keys.is_empty() && signal.is_some() {
            // Time enough to read it.
            thread::sleep(Duration::from_millis(300));
        }
        let left = Instant::now();
        let mut open = Some((view.keys, view.output));
        match signal {
            Some(signal) => kill_process(Pid::from_child(&view.child), signal).unwrap(),
            None if keys.is_empty() => open = None,
            None => {}
        }
        let status = wait(&mut view.child);
        drop(open);
        assert!(status.success(), "{keys:?} {signal:?}: {status}");
        let took = left.elapsed();
        assert!(took < Duration::from_secs(3), "{keys:?} {signal:?}");
        // The view has waited for the command, so nothing is left of it, not even a zombie.
        let gone = test_kill_process(Pid::from_raw(command).unwrap()).is_err();
        assert!(gone, "{keys:?} {signal:?}: still running");
    }
}
