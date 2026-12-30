//! `buddy open`, which does what Enter does, without the view.

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, thread};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use serde_json::{Value, json};
use tempfile::tempdir;

use super::desk::{
    BLOCK, Desk, NOISE, OWN, SURFACE, answer, cmux_pane, report, rex_pane, tmux_pane,
};
use super::rex_home::{REX_IN_HOME, move_rex_home};
use crate::terminal::{LIMIT, wait};

const ELSEWHERE: &str = "00000000-0000-4000-8000-00000000000b";
/// Sessions and events with IDs like real ones.
const HERE: &str = "00000000-0000-4000-8000-0000000000e1";
const NEXT: &str = "00000000-0000-4000-8000-0000000000e2";
const LAST: &str = "00000000-0000-4000-8000-0000000000e3";

#[test]
fn open_does_what_enter_does_and_says_so() {
    for (panes, terminal, calls) in [
        (rex_pane(BLOCK), "rex", 3),
        (tmux_pane("%12"), "tmux", 1),
        (cmux_pane(SURFACE, r#""/tmp/cmux.sock""#), "cmux", 1),
    ] {
        let desk = Desk::new(OWN, &panes);
        desk.stub("cmux", NOISE);
        desk.stub("rex", &answer());
        desk.stub("tmux", NOISE);
        desk.note(OWN, LAST, "s2", "web", "finished", 3600);
        // The one that waits comes first, although the other is older.
        let lines = json!([
            "claude · buddy · laptop — waiting for you · 2m ago",
            "buddy · laptop — waiting for you · 2m ago",
            "buddy — waiting for you · 2m ago",
            "buddy — waiting for you",
        ]);
        // Its ID is not a UUID, so it is not passed on.
        let expected = json!({
            "v": 1, "type": "opened", "lines": lines, "jump": "done", "terminal": terminal,
        });
        assert_eq!(desk.answer(&[]), expected);
        assert_eq!(desk.calls().len(), calls);
        assert_eq!(desk.opened(), 1);

        let second = desk.answer(&[]);
        assert_eq!(second["type"], "opened");
        assert_eq!(second["id"], LAST);
        assert_eq!(second["lines"][3], "web — finished");
        assert_eq!(second["jump"], "unknown");
        assert_eq!(second["terminal"], Value::Null);
        assert_eq!(desk.opened(), 2);

        // No bottle is left, but one still waits. That records nothing.
        let third = desk.answer(&[]);
        assert_eq!(third["type"], "waiting");
        assert_eq!(third["lines"], lines);
        assert_eq!(third["jump"], "done");
        assert_eq!(desk.calls().len(), 2 * calls);
        assert_eq!(desk.opened(), 2);
    }
}

#[test]
fn events_of_this_device_show_its_current_name_and_others_the_one_they_carry() {
    let desk = Desk::new(OWN, "[]");
    desk.note(ELSEWHERE, NEXT, "s2", "web", "finished", 60);
    let name = |name: &str| fs::write(desk.path("home/device-name"), name).unwrap();
    name("desk");
    let theirs = "claude · web · laptop — finished · 1m ago";
    assert_eq!(
        report(&desk.path("home")),
        format!("claude · buddy · desk — waiting for you · 2m ago\n{theirs}\n")
    );
    let ours = |name: &str| format!("buddy · {name} — waiting for you · 2m ago");

    // The view is open while the name changes.
    let mut view = desk.watch();
    name("m1");
    view.press(b"\r");
    // Short enough for the version with the name to fit into the 40 columns of the pane.
    assert!(view.shows(&ours("m1")));
    view.quit();
    name("m2");
    // One after the other: the other device's bottle, then the session that still waits here.
    let answer = desk.answer(&[]);
    assert_eq!(answer["type"], "opened");
    assert_eq!(answer["lines"][0], theirs);
    assert_eq!(desk.answer(&[])["lines"][1], ours("m2"));

    // The log keeps what was written.
    let log = fs::read_to_string(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
    assert!(log.lines().next().unwrap().contains("old-host"));
}

#[test]
fn an_opened_event_carries_the_name_of_this_device() {
    for (name, label) in [(None, "device-0000"), (Some("desk"), "desk")] {
        let desk = Desk::new("other", "[]");
        let file = desk.path("home/device-name");
        match name {
            Some(name) => fs::write(file, name).unwrap(),
            None => fs::remove_file(file).unwrap(),
        }
        assert_eq!(desk.answer(&[])["type"], "opened");
        let log = fs::read_to_string(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
        let event: Value = serde_json::from_str(&log).unwrap();
        assert_eq!(event["kind"], "opened");
        assert_eq!(event["device_label"], label);
    }
}

#[test]
fn open_says_the_jump_failed_when_rex_names_no_session_to_select() {
    let desk = Desk::new(OWN, &rex_pane(BLOCK));
    desk.stub(
        "rex",
        "case \"$*\" in *inspect*) echo '{\"session_id\":\"--help\"}';; esac",
    );
    let answer = desk.answer(&[]);
    assert_eq!(answer["type"], "opened");
    assert_eq!(answer["jump"], "failed");
    // The focus within the session and the question, but nothing made from the answer.
    assert_eq!(desk.calls().len(), 2);
}

#[test]
fn open_finds_rex_where_it_keeps_its_command() {
    let desk = Desk::new(OWN, &rex_pane(BLOCK));
    desk.stub("rex", &answer());
    move_rex_home(&desk.path("bin/rex"), &desk.path("home"));
    let found = desk.answer(&[]);
    assert_eq!(found["jump"], "done");
    assert_eq!(found["terminal"], "rex");
    assert_eq!(desk.calls().len(), 3);

    // Without it, only the file that cannot be started is left, then nothing. The session still waits.
    fs::remove_file(desk.path("home").join(REX_IN_HOME)).unwrap();
    for _ in 0..2 {
        let missing = desk.answer(&[]);
        assert_eq!(missing["jump"], "failed");
        assert_eq!(missing["terminal"], "rex");
        let _ = fs::remove_file(desk.path("bin/rex"));
    }
    assert_eq!(desk.calls().len(), 3);
}

#[test]
fn open_only_tells_the_text_without_a_pane_of_this_device() {
    for (device, panes, jump) in [
        (ELSEWHERE, rex_pane(BLOCK), "elsewhere"),
        (OWN, "[]".into(), "unknown"),
        (OWN, rex_pane("--help"), "unknown"),
        (OWN, tmux_pane("%1;kill-server"), "unknown"),
        (OWN, cmux_pane("surface:4", "null"), "unknown"),
        (OWN, cmux_pane(SURFACE, r#""127.0.0.1:4000""#), "unknown"),
    ] {
        let desk = Desk::new(device, &panes);
        desk.stub("cmux", NOISE);
        desk.stub("rex", &answer());
        desk.stub("tmux", NOISE);
        let answer = desk.answer(&[]);
        assert_eq!(answer["type"], "opened", "{panes}");
        assert_eq!(answer["jump"], jump, "{panes}");
        assert!(desk.calls().is_empty(), "{panes}");
        assert_eq!(desk.opened(), 1);
    }
}

#[test]
fn open_stays_when_the_bottle_is_from_the_session_it_was_called_from() {
    for (device, jump) in [
        (OWN, "here"),
        // Another device's log may name any session.
        (ELSEWHERE, "elsewhere"),
    ] {
        let desk = Desk::new(OWN, &tmux_pane("%12").replace("s1", HERE));
        desk.stub("tmux", NOISE);
        fs::remove_file(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
        desk.note(device, NEXT, HERE, "web", "needs_you", 5);
        let answer = desk.answer(&["--from", HERE]);
        assert_eq!(answer["type"], "opened");
        assert_eq!(answer["jump"], jump);
        assert!(desk.calls().is_empty());
        assert_eq!(desk.opened(), 1);
    }
}

#[test]
fn open_leaves_out_the_finished_bottle_of_the_session_it_was_called_from() {
    let desk = Desk::new(OWN, "[]");
    fs::remove_file(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
    // The user has just read the latest one.
    desk.note(OWN, HERE, HERE, "here", "finished", 5);
    desk.note(OWN, NEXT, "s2", "web", "finished", 60);
    let from = ["--from", HERE];
    assert_eq!(desk.answer(&from)["id"], NEXT);
    assert_eq!(desk.answer(&from)["type"], "nothing");
    // The bottle of a copy on another device is news.
    desk.note(ELSEWHERE, LAST, HERE, "copy", "finished", 90);
    assert_eq!(desk.answer(&from)["id"], LAST);
    // For everyone else, it is one like any other.
    assert_eq!(desk.answer(&[])["id"], HERE);
}

/// Two devices with waiting and finished sessions. Files are read by name, and `one` can be either.
fn mixed(one: &str, other: &str) -> Desk {
    let desk = Desk::new(OWN, "[]");
    fs::remove_file(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
    for (device, project, kind, minutes) in [
        (one, "f-old", "finished", 600),
        (one, "f-new", "finished", 1),
        (one, "w-short", "needs_you", 2),
        (other, "f-mid", "finished", 30),
        (other, "w-long", "needs_you", 20),
        (other, "f-next", "finished", 3),
    ] {
        desk.note(device, project, project, project, kind, minutes * 60 + 5);
    }
    desk
}

const MIXED: [&str; 6] = ["w-long", "w-short", "f-new", "f-next", "f-mid", "f-old"];

#[test]
fn every_way_to_open_takes_the_longest_wait_and_then_the_latest_finish() {
    for (one, other) in [(OWN, ELSEWHERE), (ELSEWHERE, OWN)] {
        let desk = mixed(one, other);
        let listed = report(&desk.path("home"));
        let projects = listed.lines().map(|line| line.split(" · ").nth(1).unwrap());
        assert_eq!(projects.collect::<Vec<_>>(), MIXED);
        // The two that wait, then the two latest that finished, and so on.
        for project in MIXED {
            let answer = desk.answer(&[]);
            assert_eq!(answer["type"], "opened", "{project}");
            let line = answer["lines"][3].as_str().unwrap();
            assert!(line.starts_with(&format!("{project} —")), "{line}");
        }
        // Then the longest wait again.
        let answer = desk.answer(&[]);
        assert_eq!(answer["type"], "waiting");
        assert!(answer["lines"][3].as_str().unwrap().starts_with("w-long"));

        let desk = mixed(one, other);
        let mut view = desk.watch();
        for count in 1..=MIXED.len() {
            view.press(b"\r");
            let deadline = Instant::now() + LIMIT;
            while desk.opened() < count && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
        }
        view.quit();
        let log = fs::read_to_string(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
        let events = log
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        // The IDs are the names of the projects.
        let opened: Vec<Value> = events
            .filter(|event| event["kind"] == "opened")
            .map(|event| event["bottle"].clone())
            .collect();
        assert_eq!(opened, MIXED);
    }
}

#[test]
fn open_goes_to_the_codex_session_even_if_it_has_the_id_of_the_calling_one() {
    let pane = tmux_pane("%12").replace("s1", HERE);
    for (panes, jump, calls) in [
        (pane.replace("claude", "codex"), "done", 1),
        // This pane belongs to the Claude Code session with the same ID.
        (pane, "unknown", 0),
    ] {
        let desk = Desk::new(OWN, &panes);
        desk.stub("tmux", NOISE);
        let log = desk.path(&format!("home/events/{OWN}.jsonl"));
        fs::remove_file(&log).unwrap();
        desk.note(OWN, NEXT, HERE, "web", "needs_you", 5);
        let line = fs::read_to_string(&log).unwrap();
        fs::write(&log, line.replace("claude", "codex")).unwrap();
        let answer = desk.answer(&["--from", HERE]);
        let text = "codex · web · laptop — waiting for you · just now";
        assert_eq!(answer["lines"][0], text);
        assert_eq!(answer["jump"], jump);
        assert_eq!(desk.calls().len(), calls);
    }
}

#[test]
fn open_moves_on_through_the_sessions_that_still_wait() {
    let desk = Desk::new(OWN, "[]");
    fs::remove_file(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
    for (id, session, project, ago) in [
        (HERE, HERE, "first", 300),
        (NEXT, NEXT, "second", 200),
        (LAST, LAST, "third", 100),
    ] {
        desk.note(OWN, id, session, project, "needs_you", ago);
    }
    let shown = |args: &[&str]| {
        let answer = desk.answer(args);
        let kind = answer["type"].as_str().unwrap().to_string();
        (kind, answer["id"].as_str().unwrap().to_string())
    };
    for id in [HERE, NEXT, LAST] {
        // An open bottle comes first, whatever was shown before.
        assert_eq!(shown(&["--after", HERE]), ("opened".into(), id.into()));
    }
    for (args, id) in [
        (&[][..], HERE),
        (&["--after", HERE], NEXT),
        (&["--after", NEXT], LAST),
        (&["--after", LAST], HERE),
        // Not known here, so it starts again.
        (&["--after", OWN], HERE),
        // The user sits in front of the first one.
        (&["--from", HERE], NEXT),
        (&["--from", HERE, "--after", NEXT], LAST),
        // What was shown last waits no longer, so only where the user sits counts.
        (&["--from", HERE, "--after", OWN], NEXT),
    ] {
        assert_eq!(shown(args), ("waiting".into(), id.into()), "{args:?}");
    }
    assert_eq!(desk.opened(), 3);
}

#[test]
fn open_takes_the_chosen_one_and_never_another_in_its_place() {
    let desk = Desk::new(OWN, "[]");
    fs::remove_file(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
    desk.note(OWN, HERE, HERE, "first", "needs_you", 300);
    desk.note(OWN, NEXT, NEXT, "second", "needs_you", 200);
    desk.note(OWN, LAST, LAST, "third", "finished", 100);
    let shown = |id: &str| {
        let answer = desk.answer(&["--id", id]);
        let kind = answer["type"].as_str().unwrap().to_string();
        assert!(kind == "nothing" || answer["id"] == id, "{answer}");
        kind
    };
    assert_eq!(shown(NEXT), "opened");
    // It still waits. A finished one is gone once its bottle is opened.
    assert_eq!(shown(NEXT), "waiting");
    assert_eq!(shown(LAST), "opened");
    assert_eq!(shown(LAST), "nothing");
    assert_eq!(shown(OWN), "nothing");
    assert_eq!(desk.opened(), 2);
    // The one that nobody chose still has its bottle.
    assert_eq!(desk.answer(&[])["id"], HERE);
    let both = desk.open(&["--id", HERE, "--after", NEXT]).output();
    assert_eq!(both.unwrap().status.code(), Some(2));
}

#[test]
fn all_finished_bottles_open_at_once_and_those_that_wait_stay() {
    let all = |opened: usize, waiting: usize| json!({ "v": 1, "type": "opened_finished", "opened": opened, "waiting": waiting });
    let bottles = |desk: &Desk| {
        let log = fs::read_to_string(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
        let events = log
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap());
        let opened = events.filter(|event| event["kind"] == "opened");
        opened
            .map(|event| {
                // The IDs of these bottles are the names of their sessions.
                assert_eq!(event["session"], event["bottle"]);
                assert_eq!(event["device"], OWN);
                assert_eq!(event["device_label"], "laptop");
                event["bottle"].clone()
            })
            .collect::<Vec<_>>()
    };
    let waiting = |desk: &Desk| {
        let listed = report(&desk.path("home"));
        let projects = listed.lines().map(|line| line.split(" · ").nth(1).unwrap());
        assert_eq!(projects.collect::<Vec<_>>(), MIXED[..2]);
    };
    for (one, other) in [(OWN, ELSEWHERE), (ELSEWHERE, OWN)] {
        let desk = mixed(one, other);
        assert_eq!(desk.answer(&["--finished"]), all(4, 2));
        assert_eq!(bottles(&desk), MIXED[2..]);
        waiting(&desk);
        // Nothing is left to open, so nothing is written.
        assert_eq!(desk.answer(&["--finished"]), all(0, 2));
        assert_eq!(desk.opened(), 4);

        let desk = mixed(one, other);
        let mut view = desk.watch();
        view.press(b"A");
        assert!(view.shows("opened 4 bottles · 2 still waiting"));
        waiting(&desk);
        view.quit();
        let mut view = desk.watch();
        view.press(b"A");
        assert!(view.shows("nothing finished"));
        view.quit();
        assert_eq!(bottles(&desk), MIXED[2..]);
    }
}

#[test]
fn the_answer_says_what_the_opening_earned_and_nothing_if_it_did_not() {
    let level = |desk: &Desk| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .args(["level", "--json"])
            .env("BUDDY_HOME", desk.path("home"));
        let answer: Value = serde_json::from_slice(&command.output().unwrap().stdout).unwrap();
        answer["xp"].as_u64().unwrap()
    };
    // Every answer says by how much the total grew.
    let earned = |desk: &Desk, args: &[&str]| {
        let before = level(desk);
        let answer = desk.answer(args);
        let xp = answer.get("xp").map_or(0, |xp| xp.as_u64().unwrap());
        assert_eq!(level(desk) - before, xp, "{answer}");
        assert_eq!(answer.get("xp").is_some(), xp > 0, "{answer}");
        xp
    };
    let desk = Desk::new(OWN, "[]");
    for (session, seconds) in [("long", 20), ("other", 20), ("more", 20), ("short", 2)] {
        let begin = format!("{session}-begin");
        desk.note(OWN, &begin, session, session, "working", 30);
        desk.note(OWN, session, session, session, "finished", 30 - seconds);
    }
    // One that waits earns only once it is answered.
    assert_eq!(earned(&desk, &[]), 0);
    // The latest is `long`, `other` or `more`, which all took long enough.
    assert_eq!(earned(&desk, &[]), 5);
    // Two of the three that are left count.
    assert_eq!(earned(&desk, &["--finished"]), 10);
    assert_eq!(earned(&desk, &["--finished"]), 0);
    assert_eq!(earned(&desk, &[]), 0);
}

#[test]
fn opening_all_goes_nowhere_and_leaves_the_calling_session_alone() {
    let desk = Desk::new(OWN, &tmux_pane("%12").replace("s1", HERE));
    desk.stub("tmux", NOISE);
    desk.note(OWN, NEXT, HERE, "web", "finished", 5);
    desk.note(OWN, LAST, LAST, "api", "finished", 5);
    assert_eq!(desk.answer(&["--finished", "--from", HERE])["opened"], 1);
    assert_eq!(desk.answer(&["--finished"])["opened"], 1);
    assert_eq!(desk.calls(), [""; 0]);
    for other in [&["--raise"][..], &["--id", HERE], &["--after", HERE]] {
        let output = desk.open(&[&["--finished"], other].concat()).output();
        assert_eq!(output.unwrap().status.code(), Some(2), "{other:?}");
    }
}

#[test]
fn open_with_nothing_to_open_leaves_no_trace() {
    let home = tempdir().unwrap();
    let desk = Desk { dir: home };
    let calm = json!({ "v": 1, "type": "nothing", "working": 0 });
    assert_eq!(desk.answer(&["--from", HERE]), calm);
    let none = json!({ "v": 1, "type": "opened_finished", "opened": 0, "waiting": 0 });
    assert_eq!(desk.answer(&["--finished"]), none);
    assert_eq!(fs::read_dir(desk.dir.path()).unwrap().count(), 0);

    fs::create_dir_all(desk.path("home/events")).unwrap();
    desk.note(ELSEWHERE, NEXT, "s", "web", "working", 5);
    assert_eq!(desk.answer(&[])["working"], 1);
    assert_eq!(fs::read_dir(desk.path("home")).unwrap().count(), 1);
}

#[test]
fn open_takes_nothing_but_ids() {
    let desk = Desk::new(OWN, "[]");
    for option in ["--from", "--after", "--id"] {
        for id in ["", "s1", "../../etc", "$(reboot)", &format!("{HERE}0")] {
            let output = desk.open(&[&format!("{option}={id}")]).output().unwrap();
            assert_eq!(output.status.code(), Some(2), "{option} {id}");
            assert!(output.stdout.is_empty());
        }
    }
    assert_eq!(desk.opened(), 0);
}

#[test]
fn open_that_cannot_write_fails_without_a_jump() {
    let desk = Desk::new(OWN, &tmux_pane("%12"));
    desk.stub("tmux", NOISE);
    let log = desk.path(&format!("home/events/{OWN}.jsonl"));
    fs::rename(&log, desk.path("home/events/older.jsonl")).unwrap();
    fs::create_dir(&log).unwrap();
    let output = desk.open(&[]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).starts_with("buddy open: "));
    assert!(desk.calls().is_empty());
}

#[test]
fn open_ends_by_itself_when_the_terminal_fails_or_hangs() {
    let (fails, hangs) = ("echo GARBAGE; exit 1", "exec /bin/sleep 30");
    let cmux = cmux_pane(SURFACE, "null");
    // Never without a stub for cmux, because the one inside a real app would run.
    for (terminal, panes, body) in [
        ("rex", rex_pane(BLOCK), None),
        ("rex", rex_pane(BLOCK), Some(fails)),
        ("rex", rex_pane(BLOCK), Some(hangs)),
        ("cmux", cmux.clone(), Some(fails)),
        ("cmux", cmux, Some(hangs)),
    ] {
        let desk = Desk::new(OWN, &panes);
        if let Some(body) = body {
            desk.stub(terminal, body);
        }
        let start = Instant::now();
        let answer = desk.answer(&[]);
        assert_eq!(answer["type"], "opened", "{terminal} {body:?}");
        assert_eq!(answer["jump"], "failed", "{terminal} {body:?}");
        assert_eq!(answer["terminal"], terminal, "{body:?}");
        let took = start.elapsed();
        assert!(took < Duration::from_secs(8), "{terminal} {body:?}");
        assert_eq!(desk.calls().len(), usize::from(body.is_some()));
        assert_eq!(desk.opened(), 1);
    }
}

/// Never with `--raise`, which would bring the real app to the front.
#[test]
fn open_names_the_terminal_of_a_tab_or_a_surface_that_is_gone() {
    for (terminal, fields) in [
        // No process has such a number.
        (
            "ghostty",
            r#""surface":"0x00000000000000ab","shell":2147483647"#,
        ),
        (
            "apple_terminal",
            r#""device":"/dev/ttys003","process":420,"born":"Tue Dec 29 18:01:02 2026","app":400"#,
        ),
        (
            "iterm2",
            r#""place":"w0t1p0:00000000-0000-4000-8000-0000000000AB","process":420,"born":"Tue Dec 29 18:01:02 2026","app":400"#,
        ),
    ] {
        let pane =
            format!(r#"[{{"host":"claude","session":"s1","terminal":"{terminal}",{fields}}}]"#);
        let desk = Desk::new(OWN, &pane);
        // It lists nothing, so the app is never asked for the tab.
        desk.stub("ps", "exit 0");
        let answer = desk.answer(&[]);
        assert_eq!(answer["type"], "opened", "{terminal}");
        assert_eq!(answer["jump"], "failed", "{terminal}");
        assert_eq!(answer["terminal"], terminal);
        assert_eq!(answer["raised"], Value::Null, "{terminal}");
        let asks = cfg!(target_os = "macos") && terminal != "ghostty";
        assert_eq!(desk.calls().len(), usize::from(asks), "{terminal}");
    }
}

#[test]
fn stopping_open_stops_a_command_that_hangs() {
    for signal in [Signal::TERM, Signal::INT, Signal::HUP] {
        let desk = Desk::new(OWN, &tmux_pane("%12"));
        let pid = desk.path("pid");
        let note = format!("echo $$ >'{0}.new'; /bin/mv '{0}.new' '{0}'", pid.display());
        desk.stub("tmux", &format!("{note}; exec /bin/sleep 30"));
        let mut child = desk.open(&[]).stdout(Stdio::null()).spawn().unwrap();
        let deadline = Instant::now() + LIMIT;
        while !pid.exists() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        let command: i32 = fs::read_to_string(pid).unwrap().trim().parse().unwrap();
        let asked = Instant::now();
        kill_process(Pid::from_child(&child), signal).unwrap();
        wait(&mut child);
        assert!(asked.elapsed() < Duration::from_secs(2), "{signal:?}");
        let gone = test_kill_process(Pid::from_raw(command).unwrap()).is_err();
        assert!(gone, "{signal:?}: still running");
    }
}

#[test]
fn opening_from_several_sessions_at_once_loses_nothing() {
    let desk = Desk::new(OWN, "[]");
    let children: Vec<Child> = (0..8)
        .map(|_| desk.open(&[]).stdout(Stdio::piped()).spawn().unwrap())
        .collect();
    for child in children {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
        // Whoever comes too late to open it still gets the same session.
        assert_eq!(answer["lines"][3], "buddy — waiting for you");
    }
    let log = fs::read_to_string(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
    let kinds: Vec<Value> = log
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["kind"].clone())
        .collect();
    assert_eq!(kinds[0], "needs_you");
    assert!(kinds.len() > 1 && kinds[1..].iter().all(|kind| kind == "opened"));
    assert_eq!(
        report(&desk.path("home")),
        "Levey is enjoying the sunshine on the beach.\n"
    );
}

#[test]
fn open_raises_the_terminal_only_when_asked_and_only_with_a_pane() {
    let desk = Desk::new(OWN, &tmux_pane("%12"));
    desk.stub("tmux", NOISE);
    desk.note(OWN, LAST, "s2", "web", "finished", 3600);
    // Without `--raise`, the answer is as it was.
    assert_eq!(desk.answer(&[])["raised"], Value::Null);
    // tmux runs inside a terminal that is not known, so nothing comes to the front.
    let raised = desk.answer(&["--raise"]);
    assert_eq!(raised["id"], LAST);
    assert_eq!(raised["jump"], "unknown");
    assert_eq!(raised["raised"], Value::Null);
    let raised = desk.answer(&["--raise"]);
    assert_eq!(raised["type"], "waiting");
    assert_eq!(raised["jump"], "done");
    assert_eq!(raised["raised"], false);
}

#[test]
fn open_names_the_app_of_a_session_whose_pane_it_cannot_find() {
    let app = |id: &str| {
        format!(
            r#"[{{"host":"claude","session":"s1","terminal":"app","id":"{id}","name":"Example"}}]"#
        )
    };
    // No such app runs, so none comes to the front, and none is started.
    let desk = Desk::new(OWN, &app("org.example.nobody"));
    let answer = desk.answer(&["--raise"]);
    assert_eq!(answer["type"], "opened");
    assert_eq!(answer["jump"], "unknown");
    assert_eq!(answer["terminal"], Value::Null);
    assert_eq!(answer["raised"], false);
    assert_eq!(answer["app"], "Example");
    let answer = desk.answer(&[]);
    assert_eq!(answer["raised"], Value::Null);
    assert_eq!(answer["app"], "Example");
    // A record that Buddy did not write like this names nothing.
    let desk = Desk::new(OWN, &app("--help"));
    let answer = desk.answer(&["--raise"]);
    assert_eq!(answer["jump"], "unknown");
    assert_eq!(answer["raised"], Value::Null);
    assert_eq!(answer["app"], Value::Null);
}

// On a Mac, the test would bring a Rex that runs to the front.
#[cfg(not(target_os = "macos"))]
#[test]
fn open_raises_no_app_off_macos() {
    for failing in [false, true] {
        let desk = Desk::new(OWN, &rex_pane(BLOCK));
        let rex = if failing { "exit 1".into() } else { answer() };
        desk.stub("rex", &rex);
        let answer = desk.answer(&["--raise"]);
        let jump = if failing { "failed" } else { "done" };
        assert_eq!(answer["jump"], jump);
        assert_eq!(answer["raised"], false);
    }
}
