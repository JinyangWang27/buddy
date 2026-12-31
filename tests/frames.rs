//! Runs the real binary to check the stream of `buddy frames`.
#![cfg(unix)]

mod earned;
mod sheet;

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::{Engine, engine::general_purpose::STANDARD};
use image_webp::{ColorType, WebPEncoder};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use earned::earn_level;
use sheet::{install, png, sheet_size};

/// When to give up. Nothing should come near it, but a machine that is busy enough can take seconds to start a program.
const LIMIT: Duration = Duration::from_secs(30);
const SPECIES: [&str; 6] = ["glint", "sprout", "ripple", "ember", "pebble", "dragon"];
/// The first row and column of the raised arm of an infant. While it is awake, nothing else of it is drawn there, see
/// docs/evolution.md.
const ARM: (usize, usize) = (6, 14);

/// A pipe only closes once no process holds a copy of its end, so none may inherit it, not even one
/// that another test starts between its creation and the flag that keeps it private.
fn alone() -> MutexGuard<'static, ()> {
    static SPAWNING: Mutex<()> = Mutex::new(());
    SPAWNING.lock().unwrap_or_else(PoisonError::into_inner)
}

fn frames(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .arg("frames")
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .stdin(Stdio::null());
    command
}

/// A running stream whose messages are read along.
struct Stream {
    child: Child,
    messages: Receiver<Value>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Stream {
    fn start(home: &Path, args: &[&str]) -> Self {
        let mut child = {
            let _alone = alone();
            let mut command = frames(home, args);
            command.stdout(Stdio::piped()).spawn().unwrap()
        };
        let messages = read_in_background(child.stdout.take().unwrap());
        Self { child, messages }
    }

    fn next(&self) -> Value {
        self.messages.recv_timeout(LIMIT).expect("no message")
    }

    /// The next message for which `wanted` holds.
    fn wait_for(&self, what: &str, mut wanted: impl FnMut(&Value) -> bool) -> Value {
        let deadline = Instant::now() + LIMIT;
        while Instant::now() < deadline {
            let message = self.next();
            if wanted(&message) {
                return message;
            }
        }
        panic!("never saw {what}");
    }

    fn level(&self) -> Value {
        self.wait_for("a level", |m| m["type"] == "level")
    }

    fn state(&self) -> Value {
        self.wait_for("a state", |m| m["type"] == "state")
    }
}

fn read_in_background(stdout: ChildStdout) -> Receiver<Value> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let message = serde_json::from_str(&line).expect("a line is not JSON");
            if sender.send(message).is_err() {
                return;
            }
        }
    });
    receiver
}

/// The pixels of a frame as rows of red, green, blue and alpha.
fn decode(frame: &Value) -> Vec<Vec<[u8; 4]>> {
    assert_eq!((&frame["v"], &frame["type"]), (&json!(1), &json!("frame")));
    let size = |key: &str| frame[key].as_u64().unwrap() as usize;
    let bytes = STANDARD.decode(frame["pixels"].as_str().unwrap()).unwrap();
    assert_eq!(bytes.len(), size("width") * size("height") * 4);
    let pixels = bytes.as_chunks::<4>().0;
    pixels.chunks(size("width")).map(<[_]>::to_vec).collect()
}

fn is_waving(message: &Value) -> bool {
    message["type"] == "frame"
        && decode(message)[ARM.0..]
            .iter()
            .any(|row| row[ARM.1..].iter().any(|pixel| pixel[3] > 0))
}

fn is_calm(message: &Value) -> bool {
    message["type"] == "frame" && !is_waving(message)
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_millis() as u64
}

/// Adds an event to the log of a device.
fn record(home: &Path, device: &str, session: &str, kind: &str, at: u64) {
    let id = format!("{device}-{session}-{kind}");
    record_as(
        home,
        device,
        session,
        &json!({"id": id, "kind": kind, "at": at}),
    );
}

/// The same with an ID of its own and what else the kind needs.
fn record_as(home: &Path, device: &str, session: &str, what: &Value) {
    let events = home.join("events");
    fs::create_dir_all(&events).unwrap();
    let mut event = json!({
        "v": 1, "device": device, "device_label": format!("{device}-label"), "host": "claude",
        "session": session, "project": "web",
    });
    let what = what.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(what);
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(events.join(format!("{device}.jsonl")))
        .unwrap();
    log.write_all(format!("{event}\n").as_bytes()).unwrap();
}

/// Adds a turn that was long enough to earn something.
fn turn(home: &Path, device: &str, session: &str) {
    record(home, device, session, "working", now() - 20_000);
    record(home, device, session, "finished", now());
}

/// Waits for the end of a child, which would otherwise run on, and checks that it was a successful one.
fn ends(child: &mut Child, what: &str) {
    let asked = Instant::now();
    let status: ExitStatus = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if asked.elapsed() > LIMIT {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{what}: still running");
        }
        thread::sleep(Duration::from_millis(5));
    };
    assert!(status.success(), "{what}: {status}");
}

/// A limit that the readers of the stream have.
fn shared(name: &str) -> usize {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/contract/shared.json");
    let shared: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    shared[name].as_u64().unwrap() as usize
}

#[test]
fn every_species_starts_with_a_frame_on_an_empty_background() {
    let home = tempdir().unwrap();
    let mut seen = HashSet::new();
    for species in SPECIES {
        let stream = Stream::start(home.path(), &["--species", species]);
        let first = stream.next();
        let picture = decode(&first);
        assert_eq!((picture.len(), picture[0].len()), (16, 20), "{species}");
        let pixels: Vec<[u8; 4]> = picture.concat();
        let empty = pixels.iter().filter(|p| **p == [0; 4]).count();
        let solid = pixels.iter().filter(|p| p[3] == 255).count();
        assert_eq!(empty + solid, pixels.len(), "{species}");
        // Awake, an infant fills at least 55, see docs/evolution.md.
        assert!(empty > 100 && solid >= 55, "{species}: {empty} {solid}");
        assert_eq!(picture[0][0], [0; 4], "{species}");
        assert!(is_calm(&first), "{species}");
        assert!(seen.insert(pixels), "{species} looks like another");
        let next = stream.wait_for("another frame", |m| m["type"] == "frame");
        assert_ne!(first["pixels"], next["pixels"], "{species} repeats");
    }
    let default = Stream::start(home.path(), &[]).next();
    assert!(!seen.insert(decode(&default).concat()));
    // Reading writes nothing.
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
}

/// How many pixels of a picture are filled.
/// By how many pixels a moving picture may differ from the pet at rest. A breath, a gust or a splash
/// takes up to 16, and two looks of a species are more than 50 apart.
const MOVES: usize = 20;

fn filled(message: &Value) -> usize {
    let pixels = STANDARD.decode(message["pixels"].as_str().unwrap());
    let pixels = pixels.unwrap();
    pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count()
}

/// The desktop pet and the mod draw what the stream sends, and the icon of the desktop pet is its `still`.
#[test]
fn a_species_has_the_look_of_the_form_that_the_buddy_has() {
    // The level, the form that the Buddy has evolved to, and which look that gives.
    const FORMS: [(u64, &str, usize); 11] = [
        (1, "hatchling", 0),
        // A level alone changes no look.
        (10, "hatchling", 0),
        (30, "hatchling", 0),
        (100, "hatchling", 0),
        (30, "evolved", 1),
        (30, "awakened", 1),
        (30, "ascended", 2),
        (100, "legendary", 2),
        // A form is never above the level.
        (29, "legendary", 1),
        (10, "legendary", 1),
        (9, "legendary", 0),
    ];
    let home = tempdir().unwrap();
    for species in SPECIES {
        // The Buddy of these logs is a sprout, so that one needs no choice.
        let choice = ["--species", species];
        let args = if species == "sprout" {
            &[][..]
        } else {
            &choice
        };
        let mut looks: [Option<Value>; 3] = Default::default();
        for (level, form, look) in FORMS {
            earn_level(home.path(), level, form);
            let stream = Stream::start(home.path(), args);
            let first = stream.next();
            let still = stream.wait_for("the pet at rest", |m| m["type"] == "still");
            let place = format!("{species} at {level}, {form}");
            // No other look is shown first. Only the wind and the breath can make a difference.
            assert!(filled(&first).abs_diff(filled(&still)) <= 24, "{place}");
            // A reader from before finds nothing new in either.
            for picture in [&first, &still] {
                let fields: Vec<_> = picture.as_object().unwrap().keys().collect();
                assert_eq!(
                    fields,
                    ["v", "type", "width", "height", "pixels"],
                    "{place}"
                );
                let size = [&picture["width"], &picture["height"]];
                assert_eq!(size, [&json!(20), &json!(16)], "{place}");
            }
            assert_eq!(looks[look].get_or_insert(still.clone()), &still, "{place}");
        }
        let sizes = looks.map(|look| filled(&look.unwrap()));
        assert!(sizes.is_sorted_by(|a, b| a < b), "{species}: {sizes:?}");
    }
}

#[test]
fn a_running_stream_sends_the_new_look_right_before_the_burst_and_then_the_icon() {
    let home = tempdir().unwrap();
    earn_level(home.path(), 9, "hatchling");
    let stream = Stream::start(home.path(), &["--species=ripple"]);
    let infant = filled(&stream.wait_for("the pet at rest", |m| m["type"] == "still"));

    let is_like = |picture: &Value, size: usize| filled(picture).abs_diff(size) <= MOVES;
    let mut all = Vec::new();
    let mut until = |what: &str, wanted: &dyn Fn(&Value) -> bool| {
        all.clear();
        stream.wait_for(what, |m| {
            all.push(m.clone());
            wanted(m)
        });
        all.clone()
    };
    let kinds = |messages: &[Value], kind: &str| -> Vec<Value> {
        let found = messages.iter().filter(|m| m["type"] == kind);
        found.cloned().collect()
    };

    // The level alone: the same pet goes on, and the icon stays.
    earn_level(home.path(), 30, "hatchling");
    let messages = until("the level", &|m| m["rose"] == json!(true));
    assert_eq!(messages.last().unwrap()["can_evolve"], json!(true));
    assert_eq!(kinds(&messages, "still"), [Value::Null; 0]);
    let frames = kinds(&messages, "frame");
    assert!(frames.iter().all(|frame| is_like(frame, infant)));

    let mut before = infant;
    for (milestone, is_new) in [
        ("Evolution", true),
        ("Awakening", false),
        ("First Ascension", true),
    ] {
        evolve(home.path());
        let messages = until(milestone, &|m| m["burst"] == json!(true));
        assert_eq!(messages.last().unwrap()["milestone"], milestone);
        assert_eq!(kinds(&messages, "still"), [Value::Null; 0], "{milestone}");
        if !is_new {
            let frames = kinds(&messages, "frame");
            assert!(frames.iter().all(|frame| is_like(frame, before)));
            continue;
        }
        // The new look is the last thing before the burst, so that no reader begins it around the old one.
        let [.., last, _] = &messages[..] else {
            panic!("{milestone}: no frame before the burst");
        };
        assert_eq!(last["type"], "frame", "{milestone}");
        let messages = until("the icon", &|m| m["type"] == "still");
        // In the same moment, so with no other picture in between.
        assert_eq!(messages.len(), 1, "{milestone}");
        let now = filled(&messages[0]);
        assert!(now > before + 24, "{milestone}: {before} {now}");
        assert!(is_like(last, now), "{milestone}");
        before = now;
    }
}

#[test]
fn a_chosen_form_gives_a_species_its_look_and_an_evolution_leaves_it() {
    for args in [&[][..], &["--species=ripple"]] {
        let [infant, evolved, ascended] = ["hatchling", "awakened", "ascended"].map(|form| {
            let home = tempdir().unwrap();
            earn_level(home.path(), 30, form);
            Stream::start(home.path(), args).wait_for("the pet at rest", |m| m["type"] == "still")
        });
        let home = tempdir().unwrap();
        let home = home.path();
        earn_level(home, 30, "awakened");
        let stream = Stream::start(home, args);
        let is_still = |m: &Value| m["type"] == "still";
        assert_eq!(stream.wait_for("the pet at rest", is_still), evolved);
        let is_like = |frame: &Value, still: &Value| filled(frame).abs_diff(filled(still)) <= MOVES;

        // The frame, the form and the icon come in the same moment, and no other icon before them.
        let follows = |title: &str, look: &Value| {
            let mut all = Vec::new();
            stream.wait_for(title, |m| {
                all.push(m.clone());
                is_still(m)
            });
            let [.., frame, form, still] = &all[..] else {
                panic!("{args:?}, {title}: {all:?}");
            };
            let kinds = [&frame["type"], &form["type"], &form["title"]];
            assert_eq!(kinds, ["frame", "form", title], "{args:?}");
            assert_eq!(still, look, "{args:?}, {title}");
            assert!(is_like(frame, look), "{args:?}, {title}");
        };
        look(home, "--form=hatchling");
        follows("Hatchling", &infant);

        // The burst plays around the chosen form. A new icon would be found by the next step.
        evolve(home);
        let mut frames = Vec::new();
        let burst = stream.wait_for("the burst", |m| {
            assert_ne!(m["type"], "still", "{args:?}");
            frames.extend((m["type"] == "frame").then(|| m.clone()));
            m["burst"] == json!(true)
        });
        assert_eq!(burst["milestone"], "First Ascension");
        assert_eq!(burst["title"], "Hatchling");
        assert!(frames.iter().all(|frame| is_like(frame, &infant)));
        look(home, "--form=latest");
        follows("Ascended", &ascended);

        // By hand, a form that the Buddy has not evolved to is drawn too, and an unknown one is no choice.
        earn_level(home, 9, "ascended");
        follows("Hatchling", &infant);
        let write = |form: &str| {
            fs::write(home.join("form.json"), format!(r#"{{"form":"{form}"}}"#)).unwrap();
        };
        write("legendary");
        follows("Legendary", &ascended);
        write("cosmic");
        follows("Hatchling", &infant);
        // It is there from the start for a stream that begins later.
        write("legendary");
        let later = Stream::start(home, args);
        assert!(is_like(&later.next(), &ascended), "{args:?}");
        assert_eq!(later.wait_for("the pet at rest", is_still), ascended);
    }
}

#[test]
fn the_stream_follows_the_logs_of_every_device() {
    let home = tempdir().unwrap();
    let home = home.path();
    let stream = Stream::start(home, &[]);
    let nothing =
        json!({"v": 1, "type": "state", "waiting": 0, "finished": 0, "working": 0, "bottles": []});
    assert_eq!(stream.state(), nothing);

    record(home, "own", "s1", "working", now());
    let state = stream.state();
    assert_eq!(
        (&state["waiting"], &state["working"]),
        (&json!(0), &json!(1))
    );

    let done = now() - 125_000;
    record(home, "own", "s1", "finished", done);
    assert_eq!(stream.state()["bottles"][0]["urgent"], false);

    // The log of another device appears.
    let asked = now() - 65_000;
    record(home, "other", "s2", "needs_you", asked);
    let bottle = |urgent, at: u64, device: &str, news: &str| {
        let lines = [
            format!("claude · web · {device} — {news}"),
            format!("web · {device} — {news}"),
            format!("web — {news}"),
            format!("web — {}", news.split(" · ").next().unwrap()),
        ];
        json!({"urgent": urgent, "here": false, "at": at, "lines": lines})
    };
    let expected = json!({
        "v": 1, "type": "state", "waiting": 1, "finished": 1, "working": 0,
        "bottles": [
            bottle(true, asked, "other-label", "waiting for you · 1m ago"),
            bottle(false, done, "own-label", "finished · 2m ago"),
        ],
    });
    assert_eq!(stream.state(), expected);
    stream.wait_for("the waving pose", is_waving);

    record(home, "other", "s2", "working", now());
    let state = stream.state();
    assert_eq!(
        (&state["waiting"], &state["working"]),
        (&json!(0), &json!(1))
    );
    assert_eq!(state["bottles"].as_array().unwrap().len(), 1);
    stream.wait_for("the calm pose", is_calm);
}

#[test]
fn renaming_this_device_changes_its_bottles_in_a_running_stream() {
    const DEVICE: &str = "00000000-0000-4000-8000-0000000000dd";
    let home = tempdir().unwrap();
    let home = home.path();
    fs::write(home.join("device-id"), DEVICE).unwrap();
    record(home, DEVICE, "s1", "needs_you", now());
    record(home, "other", "s2", "finished", now());
    let stream = Stream::start(home, &[]);
    let expect = |own: &str| {
        let state = stream.state();
        let here = |i: usize| state["bottles"][i]["here"].as_bool().unwrap();
        assert_eq!((here(0), here(1)), (true, false));
        let text = |i: usize| {
            state["bottles"][i]["lines"][1]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert_eq!(text(0), format!("web · {own} — waiting for you · just now"));
        assert_eq!(text(1), "web · other-label — finished · just now");
    };
    expect("device-0000");
    for name in ["desk", "studio"] {
        fs::write(home.join("device-name.new"), name).unwrap();
        fs::rename(home.join("device-name.new"), home.join("device-name")).unwrap();
        expect(name);
    }
}

#[test]
fn a_stream_that_starts_while_a_session_waits_waves_at_once() {
    let home = tempdir().unwrap();
    record(home.path(), "own", "s", "needs_you", now());
    assert!(is_waving(&Stream::start(home.path(), &[]).next()));
}

#[test]
fn a_state_lists_the_longest_wait_and_then_the_latest_finish() {
    for (one, other) in [("a", "b"), ("b", "a")] {
        let home = tempdir().unwrap();
        let start = now();
        for (device, session, kind, minutes) in [
            (one, "s1", "finished", 600),
            (one, "s2", "finished", 1),
            (one, "s3", "needs_you", 2),
            (other, "s4", "finished", 30),
            (other, "s5", "needs_you", 20),
        ] {
            let at = start - minutes * 60_000;
            record(home.path(), device, session, kind, at);
        }
        let state = Stream::start(home.path(), &[]).state();
        let bottles = state["bottles"].as_array().unwrap();
        let ages = bottles
            .iter()
            .map(|bottle| (start - bottle["at"].as_u64().unwrap()) / 60_000);
        assert_eq!(ages.collect::<Vec<_>>(), [20, 2, 1, 30, 600]);
    }
}

#[test]
fn the_sessions_to_go_to_are_listed_also_after_a_wait_was_opened() {
    let home = tempdir().unwrap();
    let at = now();
    for session in 0..25 {
        let ago = session * 60_000;
        record(
            home.path(),
            "own",
            &format!("f{session}"),
            "finished",
            at - ago,
        );
    }
    let id = "00000000-0000-4000-8000-0000000000e1";
    let note = |id: &str, session: &str, kind: Value| {
        let mut event = json!({
            "v": 1, "id": id, "device": "own", "device_label": "own-label", "at": at,
            "host": "claude", "session": session, "project": "web",
        });
        let fields = event.as_object_mut().unwrap();
        fields.extend(kind.as_object().unwrap().clone());
        let log = home.path().join("events/own.jsonl");
        let mut log = OpenOptions::new().append(true).open(log).unwrap();
        log.write_all(format!("{event}\n").as_bytes()).unwrap();
    };
    note(id, "n", json!({ "kind": "needs_you" }));
    let stream = Stream::start(home.path(), &[]);
    let list = stream.wait_for("the sessions", |m| m["type"] == "sessions");
    assert_eq!(list["sessions"].as_array().unwrap().len(), 20);
    assert_eq!(list["rest"], 6);
    let first = "claude · web · own-label — waiting for you · just now";
    assert_eq!(list["sessions"][0]["line"], first);
    assert_eq!(list["sessions"][0]["id"], id);
    let bottles = &stream.state()["bottles"];
    assert_eq!(bottles[0]["id"], id);
    assert_eq!(bottles[1].get("id"), None);
    // An ID of another shape than Buddy's own cannot be chosen.
    assert_eq!(list["sessions"][1].get("id"), None);
    // Its bottle is opened, and it still waits. The next one leaves the list with its bottle.
    note("o1", "n", json!({ "kind": "opened", "bottle": id }));
    note(
        "o2",
        "f0",
        json!({ "kind": "opened", "bottle": "own-f0-finished" }),
    );
    let list = stream.wait_for("one less", |m| m["type"] == "sessions" && m["rest"] == 5);
    assert_eq!(list["sessions"][0]["id"], id);
    let second = "claude · web · own-label — finished · 1m ago";
    assert_eq!(list["sessions"][1]["line"], second);
}

#[test]
fn a_session_of_this_device_that_gets_a_name_shows_it_in_a_running_stream() {
    let home = tempdir().unwrap();
    let own = "00000000-0000-4000-8000-00000000000a";
    fs::write(home.path().join("device-id"), own).unwrap();
    fs::write(home.path().join("device-name"), "desk").unwrap();
    for device in [own, "other"] {
        record(home.path(), device, "s", "needs_you", now());
    }
    let stream = Stream::start(home.path(), &[]);
    let list = stream.wait_for("the sessions", |m| m["type"] == "sessions");
    assert!(!list.to_string().contains("login"));
    let names = json!([{"host": "claude", "session": "s", "name": "login"}]);
    fs::write(home.path().join("session-names.json"), names.to_string()).unwrap();
    // The other device has a session with the same ID, and its name is not known here.
    let list = stream.wait_for("the name", |m| m["type"] == "sessions");
    let mut lines: Vec<_> = list["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["line"])
        .collect();
    lines.sort_by_key(|line| line.to_string());
    assert_eq!(
        lines,
        [
            "claude · web · login · desk — waiting for you · just now",
            "claude · web · other-label — waiting for you · just now",
        ]
    );
    let state = stream.wait_for("the bottles", |m| m["type"] == "state");
    let bottles = state["bottles"].to_string();
    assert!(
        bottles.contains("\"web · login — waiting for you\""),
        "{bottles}"
    );
}

#[test]
fn a_state_carries_the_two_hundred_most_urgent_bottles() {
    let home = tempdir().unwrap();
    let at = now();
    for session in 0..210 {
        record(home.path(), "own", &format!("f{session}"), "finished", at);
    }
    for session in 0..3 {
        record(home.path(), "own", &format!("n{session}"), "needs_you", at);
    }
    let state = Stream::start(home.path(), &[]).state();
    let bottles = state["bottles"].as_array().unwrap();
    assert_eq!(bottles.len(), shared("most_bottles"));
    assert_eq!(
        bottles
            .iter()
            .filter(|bottle| bottle["urgent"] == true)
            .count(),
        3
    );
    // The counts are of all.
    assert_eq!(
        (&state["waiting"], &state["finished"]),
        (&json!(3), &json!(210))
    );
}

#[test]
fn the_level_is_sent_at_the_start_and_when_xp_changes_and_a_rise_once() {
    let home = tempdir().unwrap();
    let home = home.path();
    for session in 0..9 {
        turn(home, "own", &format!("s{session}"));
    }
    let message = |level: u64, xp: u64, level_xp: u64, next_level_xp: u64, rose: bool| {
        json!({
            "v": 1, "type": "level", "level": level, "xp": xp, "level_xp": level_xp,
            "next_level_xp": next_level_xp, "rose": rose,
        })
    };
    let stream = Stream::start(home, &[]);
    assert_eq!(stream.level(), message(1, 90, 0, 100, false));
    turn(home, "own", "s9");
    assert_eq!(stream.level(), message(2, 100, 100, 300, true));

    // An event without XP changes the state alone, also a turn that `buddy level` lists as too short. A
    // session that waits is told as ever.
    record(home, "own", "quick", "working", now());
    record(home, "own", "quick", "finished", now());
    record(home, "own", "ask", "needs_you", now());
    let next = stream.wait_for("news", |m| {
        // The list to choose from comes with each state, and says nothing about the level.
        m["type"] != "frame" && m["type"] != "sessions" && m["bottles"][0]["urgent"] != false
    });
    assert_eq!(
        (&next["type"], &next["waiting"]),
        (&json!("state"), &json!(1))
    );
    record(home, "own", "ask", "working", now());
    assert_eq!(stream.level(), message(2, 115, 100, 300, false));

    // The log of another device arrives as a whole and skips a level.
    let events = home.join("events");
    let elsewhere = tempdir().unwrap();
    for session in 0..50 {
        turn(elsewhere.path(), "other", &format!("s{session}"));
    }
    fs::copy(
        elsewhere.path().join("events/other.jsonl"),
        events.join(".other.new"),
    )
    .unwrap();
    fs::rename(events.join(".other.new"), events.join("other.jsonl")).unwrap();
    assert_eq!(stream.level(), message(4, 615, 600, 1000, true));

    // For a new stream, that is where it starts.
    let later = Stream::start(home, &[]);
    assert_eq!(later.level(), message(4, 615, 600, 1000, false));
}

#[test]
fn only_a_rise_that_crosses_a_milestone_names_it() {
    let home = tempdir().unwrap();
    let home = home.path();
    let events = home.join("events");
    let elsewhere = tempdir().unwrap();
    let today = now();
    // Logs of other devices, which arrive as a whole. No more than 300 turns of a device count on a day.
    let arrive = |device: &str, turns: u64| {
        for n in 0..turns {
            let (session, at) = (format!("s{n}"), today - n / 290 * 86_400_000);
            record(elsewhere.path(), device, &session, "working", at - 20_000);
            record(elsewhere.path(), device, &session, "finished", at);
        }
        let (draft, log) = (
            events.join(format!(".{device}.new")),
            events.join(format!("{device}.jsonl")),
        );
        let from = elsewhere.path().join(format!("events/{device}.jsonl"));
        fs::copy(from, &draft).unwrap();
        fs::rename(draft, log).unwrap();
    };
    let told = |stream: &Stream| {
        let message = stream.level();
        let milestone = message.get("milestone").cloned();
        // It is a name or left out.
        assert_ne!(milestone, Some(Value::Null));
        // Without a Buddy, nobody can evolve.
        assert_eq!(message.get("can_evolve"), None);
        (
            message["level"].as_u64().unwrap(),
            message["rose"] == true,
            milestone.map(|name| name.as_str().unwrap().to_owned()),
        )
    };
    fs::create_dir(&events).unwrap();
    arrive("a", 90);
    let stream = Stream::start(home, &[]);
    assert_eq!(told(&stream), (4, false, None));
    // Levels 5 and 10 at once.
    arrive("b", 580);
    assert_eq!(told(&stream), (12, true, Some("Evolution".into())));

    // More in the same level, and then a level without a milestone.
    turn(home, "own", "s0");
    assert_eq!(told(&stream), (12, false, None));
    arrive("c", 110);
    assert_eq!(told(&stream), (13, true, None));

    // What was lost and comes back is no news.
    let log = events.join("b.jsonl");
    let kept = elsewhere.path().join("kept");
    fs::rename(&log, &kept).unwrap();
    assert_eq!(told(&stream), (6, false, None));
    fs::rename(&kept, &log).unwrap();
    assert_eq!(told(&stream), (13, false, None));

    // For a new stream, that is where it starts.
    assert_eq!(told(&Stream::start(home, &[])), (13, false, None));
}

/// Puts a log of another device with that many turns into the data directory as a whole. No more than 300 turns of a
/// device count on a day.
fn arrive(home: &Path, device: &str, turns: u64) {
    arrive_after(home, device, turns, 20_000);
}

/// The same with a last turn that ended that many milliseconds ago.
fn arrive_after(home: &Path, device: &str, turns: u64, ago: u64) {
    let elsewhere = tempdir().unwrap();
    for n in 0..turns {
        let (session, at) = (format!("s{n}"), now() - ago - n / 290 * 86_400_000);
        record(elsewhere.path(), device, &session, "working", at - 20_000);
        record(elsewhere.path(), device, &session, "finished", at);
    }
    let events = home.join("events");
    fs::create_dir_all(&events).unwrap();
    let draft = events.join(format!(".{device}.new"));
    let from = elsewhere.path().join(format!("events/{device}.jsonl"));
    fs::copy(from, &draft).unwrap();
    fs::rename(draft, events.join(format!("{device}.jsonl"))).unwrap();
}

/// The `form` message of a species with this color, which is that of its glow too, and one color.
fn form(key: &str, title: &str, strengths: [u8; 3], light: &str, color: &str) -> Value {
    let [glow, aura, particles] = strengths;
    json!({
        "v": 1, "type": "form", "key": key, "title": title, "glow": glow, "aura": aura,
        "particles": particles, "rim": light, "halo": light, "colors": [color, color],
    })
}

/// Adds fields to a message.
fn with(mut message: Value, more: Value) -> Value {
    let more = more.as_object().unwrap().clone();
    message.as_object_mut().unwrap().extend(more);
    message
}

fn step(key: &str, title: &str, milestone: &str) -> Value {
    json!({"key": key, "title": title, "milestone": milestone})
}

fn evolve(home: &Path) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .arg("evolve")
        .env("BUDDY_HOME", home)
        .env("HOME", home);
    let output = {
        let _alone = alone();
        command.stdin(Stdio::null()).output().unwrap()
    };
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
}

#[test]
fn the_form_is_sent_before_the_first_state_and_then_only_when_it_changes() {
    const JADE: [&str; 2] = ["#daf0e7", "#46b084"];
    const FLAME: [&str; 2] = ["#ffe4d4", "#ff7624"];
    let home = tempdir().unwrap();
    let home = home.path();
    let evolved =
        |[light, color]: [&str; 2], glow| form("evolved", "Evolved", [glow, 0, 0], light, color);
    look(home, "--species=dragon");
    hatch(home, "other", 5, "Momo", "ember");
    let stream = Stream::start(home, &[]);
    let is_form = |m: &Value| m["type"] == "form";
    let mut start = Vec::new();
    while start.last().is_none_or(|m: &Value| m["type"] != "state") {
        start.push(stream.next());
    }
    let first: Vec<_> = start.iter().filter(|m| is_form(m)).collect();
    let hatchling = form("hatchling", "Hatchling", [0; 3], JADE[0], JADE[1]);
    assert_eq!(first, [&hatchling]);

    // Growth has no form, and neither work nor a session that waits changes one.
    arrive(home, "a", 100);
    assert_eq!(stream.level()["milestone"], "Growth");
    record(home, "own", "s", "needs_you", now());
    stream.wait_for("the session", |m| m["waiting"] == 1);
    // A level changes nothing but what is ready, and that comes before it.
    arrive(home, "b", 400);
    let next = |stream: &Stream| {
        stream.wait_for("a form or a level", |m| is_form(m) || m["type"] == "level")
    };
    let ready = [step("evolved", "Evolved", "Evolution")];
    assert_eq!(next(&stream), with(hatchling, json!({"ready": ready})));
    assert_eq!(next(&stream)["milestone"], "Evolution");
    // The user does. The session still waits.
    evolve(home);
    let moment = json!({"milestone": "Evolution", "burst": true});
    assert_eq!(next(&stream), with(evolved(JADE, 1), moment));

    // The switch and another pet do, also in a stream with a species of its own.
    let own = Stream::start(home, &["--species=ember"]);
    assert_eq!(own.wait_for("a form", is_form), evolved(FLAME, 1));
    look(home, "--effects=off");
    assert_eq!(stream.wait_for("a form", is_form), evolved(JADE, 0));
    assert_eq!(own.wait_for("a form", is_form), evolved(FLAME, 0));
    look(home, "--effects=on");
    assert_eq!(stream.wait_for("a form", is_form), evolved(JADE, 1));
    look(home, "--species=ember");
    assert_eq!(stream.wait_for("a form", is_form), evolved(FLAME, 1));
    // The most common strong hue of a pet of the user's own.
    let mut blue = draw_sheet(&[1; 9]);
    for pixel in blue.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] > 0) {
        pixel[..3].copy_from_slice(&[40, 90, 220]);
    }
    install(home, "mine", "sheet.png", &png(&blue, sheet_size(9)));
    look(home, "--pet=mine");
    let mine = stream.wait_for("a form", is_form);
    assert_eq!(mine["colors"], json!(["#386df6", "#386df6"]));

    // Nothing else sends one.
    record(home, "own", "s", "finished", now() + 1);
    stream.wait_for("a state", |m| m["waiting"] == 0);
    thread::sleep(Duration::from_secs(1));
    assert!(!stream.messages.try_iter().any(|m| is_form(&m)));
}

/// This device in the tests of evolutions.
const HERE: &str = "00000000-0000-4000-8000-00000000000a";
/// The totals at which levels 9, 10, 20 and 30 start.
const LEVEL_9: u64 = 3600;
const LEVEL_10: u64 = 4500;
const LEVEL_20: u64 = 19_000;
const LEVEL_30: u64 = 43_500;

/// Puts a log into the data directory as a whole, as a sync does.
fn put_log(home: &Path, device: &str, log: &str) {
    let events = home.join("events");
    fs::create_dir_all(&events).unwrap();
    let draft = events.join(format!(".{device}.new"));
    fs::write(&draft, log).unwrap();
    fs::rename(draft, events.join(format!("{device}.jsonl"))).unwrap();
}

/// Gives the logs this much XP, a multiple of 25, with work from long ago, so that the Buddy naps.
fn earn(home: &Path, xp: u64) {
    let line = |id: String, kind: &str, at: u64| {
        let event = json!({
            "v": 1, "id": id, "device": "work", "device_label": "work", "at": at, "host": "claude",
            "session": "s", "project": "web", "kind": kind,
        });
        format!("{event}\n")
    };
    let turn = |n: u64| {
        let at = 19_000 * 86_400_000 + n / 100 * 86_400_000 + n % 100 * 60_000;
        line(format!("{n}-asks"), "needs_you", at)
            + &line(format!("{n}-ends"), "finished", at + 20_000)
    };
    put_log(home, "work", &(0..xp / 25).map(turn).collect::<String>());
}

/// The event of an evolution of the Buddy from `hatch`, with an ID of its own.
fn evolved(device: &str, form: &str, at: u64) -> String {
    let event = json!({
        "v": 1, "id": format!("{device}-{form}-{at}"), "device": device, "device_label": "desk", "at": at,
        "host": "", "session": "", "project": "", "kind": "evolved",
        "buddy": "00000000-0000-4000-8000-00000000000b", "form": form,
    });
    format!("{event}\n")
}

/// Adds lines to the log of this device in one write.
fn write_here(home: &Path, lines: &str) {
    fs::write(home.join("device-id"), HERE).unwrap();
    let log = home.join(format!("events/{HERE}.jsonl"));
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .unwrap();
    log.write_all(lines.as_bytes()).unwrap();
}

/// A Buddy that hatched on another device.
fn with_buddy(xp: u64) -> TempDir {
    let home = tempdir().unwrap();
    hatch(home.path(), "other", 5, "Momo", "ember");
    earn(home.path(), xp);
    home
}

impl Stream {
    /// The next form: its key, what is ready, and what it says of a moment.
    fn form(&self) -> (String, Vec<String>, Option<String>, bool) {
        let message = self.wait_for("a form", |m| m["type"] == "form");
        let text = |value: &Value| value.as_str().unwrap().to_owned();
        let ready = message
            .get("ready")
            .map(|ready| ready.as_array().unwrap().clone());
        // Left out if there is none, and so is all of the moment.
        assert_ne!(ready, Some(Vec::new()));
        let burst = message.get("burst");
        assert!(burst.is_none_or(|burst| *burst == true && message.get("milestone").is_some()));
        let ready = ready.unwrap_or_default();
        (
            text(&message["key"]),
            ready.iter().map(|step| text(&step["key"])).collect(),
            message.get("milestone").map(text),
            burst.is_some(),
        )
    }

    /// Checks that no form comes for a while.
    fn has_no_form(&self) {
        thread::sleep(Duration::from_secs(1));
        assert!(!self.messages.try_iter().any(|m| m["type"] == "form"));
    }
}

fn told(
    key: &str,
    ready: &[&str],
    milestone: Option<&str>,
    burst: bool,
) -> (String, Vec<String>, Option<String>, bool) {
    let ready = ready.iter().map(|key| (*key).into()).collect();
    (key.into(), ready, milestone.map(Into::into), burst)
}

#[test]
fn a_level_brings_no_form_and_no_burst_and_says_what_can_evolve() {
    let home = with_buddy(900);
    let home = home.path();
    let stream = Stream::start(home, &[]);
    let rise = |xp: u64| {
        earn(home, xp);
        let level = stream.level();
        assert_eq!(level.get("burst"), None);
        let can_evolve = level.get("can_evolve").cloned();
        assert!(can_evolve.is_none() || can_evolve == Some(json!(true)));
        (level["milestone"].clone(), can_evolve.is_some())
    };
    assert_eq!(stream.form(), told("hatchling", &[], None, false));
    assert_eq!(stream.level().get("can_evolve"), None);
    assert_eq!(rise(1000), (json!("Growth"), false));
    earn(home, LEVEL_10);
    assert_eq!(stream.form(), told("hatchling", &["evolved"], None, false));
    let level = stream.level();
    assert_eq!(
        (&level["milestone"], &level["can_evolve"]),
        (&json!("Evolution"), &json!(true))
    );
    // More in the same level.
    assert_eq!(rise(LEVEL_10 + 25), (Value::Null, false));

    // Another device had evolved it before its work arrived. That shows nothing above the level.
    put_log(home, "far", &evolved("far", "awakened", now()));
    assert_eq!(stream.form(), told("evolved", &[], None, false));
    earn(home, LEVEL_20);
    assert_eq!(stream.form(), told("awakened", &[], None, false));
    let level = stream.level();
    assert_eq!(
        (&level["milestone"], level.get("can_evolve")),
        (&json!("Awakening"), None)
    );
}

#[test]
fn an_evolution_on_this_device_has_its_moment_also_in_a_nap_and_while_a_session_waits() {
    let home = with_buddy(LEVEL_30);
    let home = home.path();
    let stream = Stream::start(home, &[]);
    let all = ["evolved", "awakened", "ascended"];
    assert_eq!(stream.form(), told("hatchling", &all, None, false));
    assert_eq!(stream.state()["napping"], true);
    evolve(home);
    assert_eq!(
        stream.form(),
        told("evolved", &all[1..], Some("Evolution"), true)
    );
    // Its event wakes the Buddy like any other.
    assert_eq!(stream.state().get("napping"), None);

    record(home, "own", "ask", "needs_you", now());
    stream.wait_for("the session", |m| m["waiting"] == 1);
    evolve(home);
    assert_eq!(
        stream.form(),
        told("awakened", &all[2..], Some("Awakening"), true)
    );

    // With the effects off, there is the name alone.
    look(home, "--effects=off");
    assert_eq!(stream.form(), told("awakened", &all[2..], None, false));
    evolve(home);
    assert_eq!(
        stream.form(),
        told("ascended", &[], Some("First Ascension"), false)
    );
    // Nothing takes the moment back.
    stream.has_no_form();

    // For a new stream, that is where it starts.
    let later = Stream::start(home, &[]);
    assert_eq!(later.form(), told("ascended", &[], None, false));
    later.has_no_form();
}

#[test]
fn a_chosen_form_is_drawn_in_every_stream_and_an_evolution_has_its_moment_around_it() {
    let home = with_buddy(LEVEL_30);
    let home = home.path();
    evolve(home);
    install(
        home,
        "mine",
        "sheet.png",
        &png(&draw_sheet(&[1; 9]), sheet_size(9)),
    );
    look(home, "--species=dragon");
    // The last two were asked for a look of their own.
    let streams =
        [&[][..], &["--species=sprout"], &["--pet=mine"]].map(|args| Stream::start(home, args));
    let all = ["awakened", "ascended"];
    let see = |expected: (String, Vec<String>, Option<String>, bool)| {
        for stream in &streams {
            assert_eq!(stream.form(), expected);
        }
    };
    see(told("evolved", &all, None, false));
    look(home, "--form=hatchling");
    let asked = Instant::now();
    see(told("hatchling", &all, None, false));
    // It should be about half a second, and the rest is for a busy machine.
    assert!(asked.elapsed() < Duration::from_secs(2));
    // For a new stream, it is the first one.
    let first = Stream::start(home, &[]).wait_for("a form", |m| m["type"] == "form");
    assert_eq!(
        (&first["title"], &first["glow"]),
        (&json!("Hatchling"), &json!(0))
    );

    // The form that is drawn stays, and what is ready follows the one that the Buddy has.
    evolve(home);
    see(told("hatchling", &all[1..], Some("Awakening"), true));
    look(home, "--form=awakened");
    see(told("awakened", &all[1..], None, false));
    // It stays below its level too.
    earn(home, LEVEL_10);
    see(told("awakened", &[], None, false));
    look(home, "--form=latest");
    see(told("evolved", &[], None, false));
}

#[test]
fn several_evolutions_between_two_looks_are_one_moment_with_the_last() {
    let home = with_buddy(LEVEL_30);
    let home = home.path();
    let stream = Stream::start(home, &[]);
    stream.form();
    let lines = evolved(HERE, "evolved", now()) + &evolved(HERE, "awakened", now());
    write_here(home, &lines);
    assert_eq!(
        stream.form(),
        told("awakened", &["ascended"], Some("Awakening"), true)
    );
    stream.has_no_form();
}

#[test]
fn an_evolution_that_comes_by_sync_or_comes_back_has_no_moment() {
    let home = with_buddy(LEVEL_30);
    let home = home.path();
    let stream = Stream::start(home, &[]);
    stream.form();
    // The user evolves the Buddy in another data directory with the same logs, and that log arrives.
    let far = with_buddy(LEVEL_30);
    evolve(far.path());
    let id = fs::read_to_string(far.path().join("device-id")).unwrap();
    let log = format!("events/{}.jsonl", id.trim());
    let log = fs::read_to_string(far.path().join(log)).unwrap();
    put_log(home, id.trim(), &log);
    let ready = ["awakened", "ascended"];
    assert_eq!(stream.form(), told("evolved", &ready, None, false));

    // One from here, which goes with the level and comes back with it.
    evolve(home);
    assert_eq!(
        stream.form(),
        told("awakened", &ready[1..], Some("Awakening"), true)
    );
    earn(home, LEVEL_9);
    assert_eq!(stream.form(), told("hatchling", &[], None, false));
    earn(home, LEVEL_30);
    assert_eq!(stream.form(), told("awakened", &ready[1..], None, false));
}

#[test]
fn an_old_evolution_of_this_device_that_is_restored_has_no_moment() {
    let home = with_buddy(LEVEL_10);
    let home = home.path();
    let stream = Stream::start(home, &[]);
    stream.form();
    write_here(home, &evolved(HERE, "evolved", now() - 3_600_000));
    assert_eq!(stream.form(), told("evolved", &[], None, false));
}

#[test]
fn another_buddy_starts_without_a_moment_and_then_has_its_own() {
    let home = with_buddy(LEVEL_20);
    let home = home.path();
    // It has evolved less far than the one that is there first.
    const OLDER: &str = "00000000-0000-4000-8000-00000000000c";
    let stream = Stream::start(home, &[]);
    stream.form();
    evolve(home);
    stream.form();
    evolve(home);
    let awakened = told("awakened", &[], Some("Awakening"), true);
    assert_eq!(stream.form(), awakened);
    let hatched = json!({
        "v": 1, "id": "older", "device": "old", "device_label": "old", "at": 1, "host": "", "session": "",
        "project": "", "kind": "hatched", "buddy": OLDER, "name": "Old", "species": "ember",
    });
    let theirs = evolved("old", "evolved", now()).replace("00000000000b", "00000000000c");
    put_log(home, "old", &format!("{hatched}\n{theirs}"));
    let theirs = told("evolved", &["awakened"], None, false);
    assert_eq!(stream.form(), theirs);
    evolve(home);
    assert_eq!(stream.form(), awakened);
}

#[test]
fn what_ends_a_wait_or_a_nap_and_crosses_a_milestone_is_told_before_the_level() {
    let start = |ago: u64, kind: Option<&str>| {
        let home = tempdir().unwrap();
        // One turn less than level 5 takes.
        arrive_after(home.path(), "a", 99, ago);
        if let Some(kind) = kind {
            record(home.path(), "own", "ask", kind, now() - 60_000);
        }
        let stream = Stream::start(home.path(), &[]);
        assert_eq!(stream.level()["level"], 4);
        let state = stream.state();
        (home, stream, state)
    };
    // The last state before the level.
    let state_at_level = |stream: &Stream| {
        let mut state = None;
        loop {
            let message =
                stream.wait_for("a level", |m| m["type"] == "state" || m["type"] == "level");
            if message["type"] == "level" {
                assert_eq!(message["milestone"], "Growth", "{message}");
                return state.expect("the state came after the level");
            }
            state = Some(message);
        }
    };

    let (home, stream, state) = start(20_000, Some("needs_you"));
    assert_eq!(state["waiting"], 1);
    record(home.path(), "own", "ask", "working", now());
    assert_eq!(state_at_level(&stream)["waiting"], 0);

    let (home, stream, state) = start(11 * 60_000, None);
    assert_eq!(state["napping"], true);
    // A turn arrives as a whole, and wakes it.
    arrive(home.path(), "b", 1);
    assert_eq!(state_at_level(&stream).get("napping"), None);
}

/// Puts the log of a device with this hatch into the data directory, as a sync does.
fn hatch(home: &Path, device: &str, at: u64, name: &str, species: &str) {
    let events = home.join("events");
    fs::create_dir_all(&events).unwrap();
    let event = json!({
        "v": 1, "id": name, "device": device, "device_label": "desk", "at": at,
        "host": "", "session": "", "project": "", "kind": "hatched",
        "buddy": "00000000-0000-4000-8000-00000000000b", "name": name, "species": species,
    });
    let draft = events.join(format!(".{device}.new"));
    fs::write(&draft, format!("{event}\n")).unwrap();
    fs::rename(draft, events.join(format!("{device}.jsonl"))).unwrap();
}

/// Which species a frame shows, by the color of its body.
fn species_in(frame: &Value) -> &'static str {
    let pixels = decode(frame).concat();
    let skins = [
        ("sprout", [142, 208, 128, 255]),
        ("ember", [240, 132, 78, 255]),
        ("pebble", [178, 134, 100, 255]),
    ];
    let shown = skins.iter().find(|(_, skin)| pixels.contains(skin));
    shown.expect("no known species").0
}

fn named(name: Value) -> Value {
    json!({"v": 1, "type": "buddy", "name": name})
}

#[test]
fn the_hatched_buddy_gives_its_name_and_the_species_unless_one_was_asked_for() {
    let home = tempdir().unwrap();
    let home = home.path();
    hatch(home, "other", 5, "Momo", "ember");
    for (args, species) in [
        (&[][..], "ember"),
        (&["--species", "pebble"], "pebble"),
        // Also when it is the one that is shown before any hatch.
        (&["--species", "sprout"], "sprout"),
    ] {
        let stream = Stream::start(home, args);
        assert_eq!(species_in(&stream.next()), species);
        assert_eq!(stream.next(), named(json!("Momo")));
        assert_eq!(stream.next()["type"], "form");
        assert_eq!(stream.next()["type"], "level");
        assert_eq!(stream.next()["type"], "desktop");
        assert_eq!(species_in(&at_rest(&stream)), species);
        assert_eq!(stream.next()["type"], "sessions");
        assert_eq!(stream.next()["type"], "state");
    }
}

#[test]
fn the_switch_of_the_desktop_pet_comes_before_the_state_and_changes_a_running_stream() {
    let home = tempdir().unwrap();
    let home = home.path();
    let switch = |on: bool| json!({"v": 1, "type": "desktop", "on": on});
    let is_drawn = |m: &Value| m["type"] == "state";
    let is_switch = |m: &Value| m["type"] == "desktop";
    let turn = |way: &str| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .args(["desktop", way])
            .envs([("BUDDY_HOME", home), ("HOME", home)]);
        let output = {
            let _alone = alone();
            command.output().unwrap()
        };
        assert!(output.status.success(), "{way}");
    };
    // What comes before a reader draws.
    let before = |stream: &Stream| {
        let is_news = |m: &Value| is_switch(m) || is_drawn(m);
        stream.wait_for("the switch or a state", is_news)
    };
    let stream = Stream::start(home, &[]);
    assert_eq!(before(&stream), switch(true));
    stream.state();
    let asked = Instant::now();
    turn("off");
    assert_eq!(stream.wait_for("the switch", is_switch), switch(false));
    // A quarter of a second, and more on a busy machine.
    let took = asked.elapsed();
    assert!(took < Duration::from_secs(4), "{took:?}");
    // All the rest goes on, so that the pet is up to date when it comes back.
    record(home, "own", "s", "needs_you", now());
    assert_eq!(stream.state()["waiting"], 1);
    stream.wait_for("the waving pose", is_waving);
    assert_eq!(before(&Stream::start(home, &[])), switch(false));
    turn("on");
    assert_eq!(stream.wait_for("the switch", is_switch), switch(true));
}

/// The logs are on a disk that goes away and comes back.
#[test]
fn a_gap_that_comes_while_a_stream_runs_is_told_and_takes_nothing_away() {
    let dir = tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let home = path("home");
    record(&home, "own", "a", "needs_you", now());
    record(&home, "own", "b", "finished", now());
    record(&home, "own", "c", "working", now());
    fs::rename(home.join("events"), path("disk")).unwrap();
    symlink(path("disk"), home.join("events")).unwrap();
    let stream = Stream::start(&home, &[]);
    let before = stream.state();
    let counts = |state: &Value| ["waiting", "finished", "working"].map(|key| state[key].clone());
    assert_eq!(counts(&before), [1, 1, 1]);
    assert_eq!(before.get("incomplete"), None);

    fs::rename(path("disk"), path("away")).unwrap();
    let mut during = stream.state();
    assert_eq!(during["incomplete"], true);
    // Apart from that, and from how long ago something was, it is the same.
    let bottles = |state: &Value| state["bottles"].as_array().unwrap().len();
    assert_eq!((counts(&during), bottles(&during)), (counts(&before), 2));
    fs::rename(path("away"), path("disk")).unwrap();
    while during["incomplete"] == true {
        during = stream.state();
    }
    assert_eq!((counts(&during), bottles(&during)), (counts(&before), 2));
}

#[test]
fn a_gap_at_the_start_of_a_stream_makes_no_level_rise_when_it_closes() {
    let dir = tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let home = path("home");
    for session in 0..10 {
        turn(&home, "own", &format!("s{session}"));
    }
    fs::rename(home.join("events"), path("away")).unwrap();
    symlink(path("disk"), home.join("events")).unwrap();
    let stream = Stream::start(&home, &[]);
    let told = |stream: &Stream| {
        let message = stream.level();
        (message["level"].clone(), message["rose"].clone())
    };
    // Nothing is known yet.
    assert_eq!(told(&stream), (json!(1), json!(false)));
    assert_eq!(stream.state()["incomplete"], true);
    fs::rename(path("away"), path("disk")).unwrap();
    assert_eq!(told(&stream), (json!(2), json!(false)));
    // From there on, a new level is one as always.
    arrive(&home, "other", 20);
    assert_eq!(told(&stream), (json!(3), json!(true)));
}

/// Turns the pet off and makes the data directory unreadable while a stream runs. `hide` does that, and `back`
/// takes it back.
fn stays_off(home: &Path, hide: impl Fn(), back: impl Fn()) {
    record(home, "own", "s", "working", now());
    fs::write(home.join("desktop-off"), "").unwrap();
    let is_switch = |m: &Value| m["type"] == "desktop";
    let switch = |stream: &Stream| stream.wait_for("the switch", is_switch)["on"].clone();
    let news = |stream: &Stream| {
        let is_news = |m: &Value| m["type"] == "state" || is_switch(m);
        stream.wait_for("news", is_news)
    };
    let stream = Stream::start(home, &[]);
    assert_eq!(switch(&stream), false);
    assert_eq!(stream.state()["working"], 1);

    hide();
    // Time enough for several looks.
    thread::sleep(Duration::from_secs(1));
    // One that starts now cannot know, and says something once it does.
    let late = Stream::start(home, &[]);
    assert_eq!(switch(&late), Value::Null);
    assert_eq!(news(&late)["type"], "state");
    back();
    assert_eq!(switch(&late), false);

    // The first one has said nothing about it all the while.
    assert!(!stream.messages.try_iter().any(|m| is_switch(&m)));
    fs::remove_file(home.join("desktop-off")).unwrap();
    assert_eq!(switch(&stream), true);
    assert_eq!(switch(&late), true);
}

#[test]
fn a_desktop_pet_that_is_off_does_not_come_back_when_a_linked_disk_goes_away() {
    let dir = tempdir().unwrap();
    let (disk, away) = (dir.path().join("disk"), dir.path().join("away"));
    let home = dir.path().join("home");
    fs::create_dir(&disk).unwrap();
    symlink(&disk, &home).unwrap();
    stays_off(
        &home,
        || fs::rename(&disk, &away).unwrap(),
        || fs::rename(&away, &disk).unwrap(),
    );
}

#[test]
fn a_desktop_pet_that_is_off_does_not_come_back_when_the_data_directory_goes_away() {
    let dir = tempdir().unwrap();
    let (disk, away) = (dir.path().join("disk"), dir.path().join("away"));
    let home = disk.join("buddy");
    fs::create_dir_all(&home).unwrap();
    stays_off(
        &home,
        || fs::rename(&disk, &away).unwrap(),
        || fs::rename(&away, &disk).unwrap(),
    );
}

#[test]
fn a_desktop_pet_that_is_off_does_not_come_back_when_the_data_directory_may_not_be_read() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    fs::create_dir(&home).unwrap();
    let allow = |mode| fs::set_permissions(&home, Permissions::from_mode(mode)).unwrap();
    stays_off(&home, || allow(0o000), || allow(0o700));
}

#[test]
fn before_there_is_a_data_directory_the_stream_does_not_know_the_switch() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let stream = Stream::start(&home, &[]);
    let switch = || stream.wait_for("the switch", |m| m["type"] == "desktop")["on"].clone();
    assert_eq!(switch(), Value::Null);
    record(&home, "own", "s", "working", now());
    assert_eq!(switch(), true);
}

#[test]
fn a_name_reaches_the_stream_without_direction_characters() {
    let home = tempdir().unwrap();
    hatch(home.path(), "other", 5, "Mo\u{202e}mo", "ember");
    let stream = Stream::start(home.path(), &[]);
    stream.next();
    assert_eq!(stream.next(), named(json!("Mo?mo")));
}

#[test]
fn a_hatch_that_arrives_changes_a_running_stream() {
    let home = tempdir().unwrap();
    let home = home.path();
    let stream = Stream::start(home, &[]);
    let explicit = Stream::start(home, &["--species=pebble"]);
    // Without a hatch there is no line about it.
    for (stream, species) in [(&stream, "sprout"), (&explicit, "pebble")] {
        assert_eq!(species_in(&stream.next()), species);
        assert_eq!(stream.next()["type"], "form");
        assert_eq!(stream.next()["type"], "level");
        assert_eq!(stream.next()["type"], "desktop");
        assert_eq!(species_in(&at_rest(stream)), species);
        assert_eq!(stream.next()["type"], "sessions");
        assert_eq!(stream.next()["type"], "state");
    }
    let expect = |name: Value, species: &str| {
        let is_new = |m: &Value| m["type"] == "buddy";
        assert_eq!(stream.wait_for("the name", is_new), named(name.clone()));
        assert_eq!(species_in(&at_rest(&stream)), species);
        let frame = stream.wait_for("a frame", |m| m["type"] == "frame");
        assert_eq!(species_in(&frame), species);
        assert_eq!(explicit.wait_for("the name", is_new), named(name));
        let frame = explicit.wait_for("a frame", |m| m["type"] == "frame");
        assert_eq!(species_in(&frame), "pebble");
    };
    hatch(home, "late", 9, "Late", "ember");
    expect(json!("Late"), "ember");
    // An earlier one of another device takes its place.
    hatch(home, "early", 5, "Early", "sprout");
    expect(json!("Early"), "sprout");
    fs::remove_file(home.join("events/early.jsonl")).unwrap();
    expect(json!("Late"), "ember");
    fs::remove_file(home.join("events/late.jsonl")).unwrap();
    expect(Value::Null, "sprout");
}

#[test]
fn a_rename_changes_the_name_in_a_running_stream() {
    let home = tempdir().unwrap();
    let home = home.path();
    hatch(home, "other", 5, "Momo", "ember");
    let stream = Stream::start(home, &[]);
    let is_name = |m: &Value| m["type"] == "buddy";
    assert_eq!(stream.wait_for("a name", is_name), named(json!("Momo")));
    for name in ["Kiki", "Momo"] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .args(["rename", name])
            .envs([("BUDDY_HOME", home), ("HOME", home)]);
        let output = {
            let _alone = alone();
            command.output().unwrap()
        };
        assert!(output.status.success());
        assert_eq!(stream.wait_for("a name", is_name), named(json!(name)));
    }
}

#[test]
fn another_species_changes_the_frames_in_a_running_stream() {
    let home = tempdir().unwrap();
    let home = home.path();
    hatch(home, "other", 5, "Momo", "ember");
    let stream = Stream::start(home, &[]);
    assert_eq!(species_in(&stream.next()), "ember");
    let change = json!({
        "v": 1, "id": "change", "device": "desk", "device_label": "desk", "at": 6, "host": "",
        "session": "", "project": "", "kind": "transformed",
        "buddy": "00000000-0000-4000-8000-00000000000b", "species": "pebble",
    });
    fs::write(home.join("events/desk.jsonl"), format!("{change}\n")).unwrap();
    let is_new = |m: &Value| m["type"] == "frame" && species_in(m) == "pebble";
    stream.wait_for("the new species", is_new);
}

#[test]
fn a_pet_of_the_users_own_stays_and_takes_the_name() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(
        home,
        "own-pet",
        "sheet.png",
        &png(&draw_sheet(&[1; 9]), sheet_size(9)),
    );
    hatch(home, "other", 5, "Momo", "ember");
    let stream = Stream::start(home, &["--pet=own-pet"]);
    let types: Vec<Value> = (0..9).map(|_| stream.next()["type"].clone()).collect();
    assert_eq!(
        types,
        [
            "picture", "show", "buddy", "form", "level", "desktop", "still", "sessions", "state"
        ]
    );
    // If it cannot be read, the hatched species stands in for it.
    let stream = Stream::start(home, &["--pet=nowhere"]);
    assert_eq!(stream.next()["type"], "notice");
    assert_eq!(species_in(&stream.next()), "ember");
}

/// A small sheet of a pet that can be read.
fn good_sheet() -> Vec<u8> {
    png(&draw_sheet(&[1; 9]), sheet_size(9))
}

#[test]
fn without_a_choice_the_only_readable_pet_is_sent() {
    let home = tempdir().unwrap();
    let home = home.path();
    hatch(home, "other", 5, "Momo", "ember");
    let first = |args: &[&str]| Stream::start(home, args).next();
    // What is there but no pet changes nothing, and nobody asked, so there is no line about it.
    fs::create_dir(home.join("pets")).unwrap();
    assert_eq!(species_in(&first(&[])), "ember");
    fs::write(home.join("pets/notes.txt"), "").unwrap();
    install(home, "a-broken-one", "sheet.png", b"no picture");
    install(home, "not an id", "sheet.png", &good_sheet());
    assert_eq!(species_in(&first(&[])), "ember");

    install(home, "mine", "sheet.png", &good_sheet());
    assert_eq!(first(&[])["type"], "picture");
    // Every mod from before this asks for a species, so it goes on getting frames.
    assert_eq!(species_in(&first(&["--species=pebble"])), "pebble");

    install(home, "other", "sheet.png", &good_sheet());
    assert_eq!(species_in(&first(&[])), "ember");
    assert_eq!(first(&["--pet=other"])["type"], "picture");
}

/// Runs `buddy look`, as the user does while views are open.
fn look(home: &Path, choice: &str) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(["look", choice])
        .envs([("BUDDY_HOME", home), ("HOME", home)]);
    let output = {
        let _alone = alone();
        command.output().unwrap()
    };
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{choice}: {errors}");
}

#[test]
fn the_look_of_the_device_comes_after_a_choice_for_the_view_and_before_the_only_pet() {
    let home = tempdir().unwrap();
    let home = home.path();
    hatch(home, "other", 5, "Momo", "ember");
    install(home, "mine", "sheet.png", &good_sheet());
    let first = |args: &[&str]| Stream::start(home, args).next();
    look(home, "--species=pebble");
    assert_eq!(species_in(&first(&[])), "pebble");
    assert_eq!(species_in(&first(&["--species=sprout"])), "sprout");
    assert_eq!(first(&["--pet=mine"])["type"], "picture");
    // A species stands in for a named pet that cannot be read: that of the view, else that of the device.
    for (args, species) in [
        (&["--pet=nowhere", "--species=sprout"][..], "sprout"),
        (&["--pet=nowhere"], "pebble"),
    ] {
        let stream = Stream::start(home, args);
        assert_eq!(stream.next()["type"], "notice");
        assert_eq!(species_in(&stream.next()), species);
    }
    look(home, "--hatched");
    assert_eq!(species_in(&first(&[])), "ember");
    // Several pets are no obstacle once one is chosen.
    install(home, "other", "sheet.png", &good_sheet());
    look(home, "--pet=other");
    assert_eq!(first(&[])["type"], "picture");
    assert_eq!(species_in(&first(&["--species=sprout"])), "sprout");
    look(home, "--reset");
    assert_eq!(species_in(&first(&[])), "ember");
}

#[test]
fn a_running_stream_follows_the_look_unless_it_was_asked_for_something() {
    let home = tempdir().unwrap();
    let home = home.path();
    hatch(home, "other", 5, "Momo", "ember");
    install(home, "mine", "sheet.png", &good_sheet());
    install(home, "other", "sheet.png", &good_sheet());
    let stream = Stream::start(home, &[]);
    let explicit = Stream::start(home, &["--species=sprout"]);
    let own = Stream::start(home, &["--pet=mine"]);
    let is_drawn = |m: &Value| ["frame", "picture"].iter().any(|t| m["type"] == *t);
    assert_eq!(species_in(&stream.wait_for("a frame", is_drawn)), "ember");
    stream.state();
    // The one before may still move until the stream sees it.
    let shows =
        |species: &'static str| move |m: &Value| m["type"] == "frame" && species_in(m) == species;
    look(home, "--species=pebble");
    stream.wait_for("the pebble", shows("pebble"));

    // Each pet comes with its own pictures, also one that was there before. They take the place of the last ones, so
    // that a reader never keeps more than those of one pet.
    let mut ids = HashSet::new();
    for pet in ["mine", "other", "mine"] {
        look(home, &format!("--pet={pet}"));
        let picture = stream.wait_for("a picture", |m| m["type"] == "picture");
        let show = json!({"v": 1, "type": "show", "picture": picture["id"]});
        assert_eq!(stream.next(), show, "{pet}");
        ids.insert(picture["id"].as_u64());
    }
    assert_eq!(ids.len(), 1, "{ids:?}");

    // The pet is gone since, and a look that can be drawn takes the notice back.
    fs::rename(home.join("pets/other"), home.join("pets/away")).unwrap();
    fs::write(home.join("look.json"), r#"{"kind":"pet","id":"other"}"#).unwrap();
    let is_notice = |m: &Value| m["type"] == "notice";
    let notice = stream.wait_for("a notice", is_notice);
    assert_eq!(notice["text"], "pet other not shown: pet.json is missing");
    assert_eq!(species_in(&stream.next()), "ember");
    look(home, "--species=sprout");
    assert_eq!(stream.wait_for("a notice", is_notice)["text"], "");
    assert_eq!(species_in(&stream.wait_for("a frame", is_drawn)), "sprout");

    // All that happened since says nothing to those that were asked for something.
    look(home, "--species=pebble");
    stream.wait_for("the pebble", shows("pebble"));
    drop(stream);
    let seen: Vec<Value> = explicit.messages.try_iter().collect();
    assert!(
        seen.iter()
            .filter(|m| m["type"] == "frame")
            .all(|m| species_in(m) == "sprout")
    );
    let seen: Vec<Value> = seen.into_iter().chain(own.messages.try_iter()).collect();
    assert!(!seen.iter().any(is_notice));
    assert_eq!(seen.iter().filter(|m| m["type"] == "picture").count(), 1);
}

/// The next picture of the pet at rest, which has another type than a frame and is otherwise like one.
fn at_rest(stream: &Stream) -> Value {
    let mut still = stream.wait_for("the pet at rest", |m| m["type"] == "still");
    still["type"] = json!("frame");
    still
}

#[test]
fn the_pet_at_rest_is_sent_at_the_start_and_with_each_other_pet() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &good_sheet());
    look(home, "--hatched");
    // It waves, which is not how it looks at rest.
    record(home, "own", "s", "needs_you", now());
    let stream = Stream::start(home, &[]);
    let sprout = at_rest(&stream);
    assert!(is_calm(&sprout));
    assert_eq!(species_in(&sprout), "sprout");

    look(home, "--species=ember");
    assert_eq!(species_in(&at_rest(&stream)), "ember");
    look(home, "--pet=mine");
    // The first picture of the idle row, although the pet waves.
    assert_eq!(origin(&at_rest(&stream)), (0, 0));
    // A repainted pet is another one.
    let repainted = png(&draw_sheet(&[2; 9]), sheet_size(9));
    fs::write(home.join("pets/mine/sheet.png"), repainted).unwrap();
    look(home, "--pet=mine");
    assert_eq!(origin(&at_rest(&stream)), (0, 0));
    // Back to what was there before the pet.
    look(home, "--species=ember");
    assert_eq!(species_in(&at_rest(&stream)), "ember");

    // Nothing else sends it again: not a state, not a pose, and not the look that is drawn already.
    look(home, "--species=ember");
    record(home, "own", "s", "finished", now() + 1);
    stream.wait_for("a state", |m| m["finished"] == 1);
    thread::sleep(Duration::from_secs(1));
    assert!(stream.messages.try_iter().all(|m| m["type"] != "still"));
}

#[test]
fn a_pet_that_was_repaired_or_repainted_is_read_again_when_it_is_chosen_again() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &good_sheet());
    look(home, "--pet=mine");
    let sheet = home.join("pets/mine/sheet.png");
    let good = fs::read(&sheet).unwrap();
    fs::write(&sheet, b"no picture").unwrap();
    let stream = Stream::start(home, &[]);
    let is_notice = |m: &Value| m["type"] == "notice";
    let text = stream.next()["text"].clone();
    assert!(text.as_str().unwrap().contains("damaged"), "{text}");

    fs::write(&sheet, good).unwrap();
    look(home, "--pet=mine");
    assert_eq!(stream.wait_for("a notice", is_notice)["text"], "");
    let first = stream.wait_for("a picture", |m| m["type"] == "picture");
    fs::write(&sheet, png(&draw_sheet(&[2; 9]), sheet_size(9))).unwrap();
    look(home, "--pet=mine");
    let second = stream.wait_for("a picture", |m| m["type"] == "picture");
    assert_eq!(first["id"], second["id"]);
}

#[test]
fn a_reader_that_skips_what_it_does_not_know_misses_nothing_else() {
    let home = tempdir().unwrap();
    record(home.path(), "own", "s", "finished", now());
    let stream = Stream::start(home.path(), &[]);
    let known = || {
        stream.wait_for("a known type", |m| {
            m["type"] == "frame" || m["type"] == "state"
        })
    };
    let start: Vec<Value> = (0..5).map(|_| known()).collect();
    assert!(start.iter().all(|m| m["v"] == 1));
    for frame in start.iter().filter(|m| m["type"] == "frame") {
        decode(frame);
    }
    let states: Vec<_> = start.iter().filter(|m| m["type"] == "state").collect();
    assert_eq!(states.len(), 1);
    // Nothing about the level is in the state.
    let keys: Vec<_> = states[0].as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        ["v", "type", "waiting", "finished", "working", "bottles"]
    );
}

#[test]
fn only_changes_are_sent() {
    let home = tempdir().unwrap();
    record(home.path(), "own", "s", "needs_you", now());
    let start = Instant::now();
    let stream = Stream::start(home.path(), &[]);
    let mut messages = Vec::new();
    while messages.last().is_none_or(|m: &Value| m["type"] != "state") {
        messages.push(stream.next());
    }
    // Nothing tells that a message will not come, so this has to take some time.
    thread::sleep(Duration::from_secs(2));
    messages.extend(stream.messages.try_iter());
    while messages.iter().filter(|m| m["type"] == "frame").count() < 2 {
        messages.push(stream.next());
    }
    // It draws at most eight times a second, and once at the start.
    let most = 1 + (start.elapsed().as_secs_f32() * 8.0) as usize;
    let (frames, others): (Vec<_>, Vec<_>) =
        messages.into_iter().partition(|m| m["type"] == "frame");
    let types: Vec<_> = others.iter().map(|m| &m["type"]).collect();
    assert_eq!(
        types,
        ["form", "level", "desktop", "still", "sessions", "state"]
    );
    assert!((2..=most).contains(&frames.len()), "{}", frames.len());
    assert!(frames.windows(2).all(|f| f[0] != f[1]));
}

#[test]
fn a_closed_stdout_ends_the_stream() {
    let home = tempdir().unwrap();
    for what in ["pipe", "socket"] {
        for read_first in [true, false] {
            let alone = alone();
            let (reader, writer): (OwnedFd, OwnedFd) = if what == "pipe" {
                let (reader, writer) = io::pipe().unwrap();
                (reader.into(), writer.into())
            } else {
                // Some programs connect their children with sockets.
                let (reader, writer) = UnixStream::pair().unwrap();
                (reader.into(), writer.into())
            };
            let mut child = frames(home.path(), &[]).stdout(writer).spawn().unwrap();
            drop(alone);
            let mut reader = fs::File::from(reader);
            if read_first {
                reader.read_exact(&mut [0]).unwrap();
            }
            drop(reader);
            ends(&mut child, what);
        }
    }
}

#[test]
fn signals_end_the_stream_even_when_nobody_reads() {
    let home = tempdir().unwrap();
    for signal in [Signal::TERM, Signal::INT, Signal::HUP] {
        for is_full in [false, true] {
            let alone = alone();
            let (mut reader, mut writer) = io::pipe().unwrap();
            let held = |reader: &io::PipeReader| rustix::io::ioctl_fionread(reader).unwrap();
            let mut before = 0;
            if is_full {
                // Fill the pipe up to a few messages, so that a write blocks soon.
                rustix::io::ioctl_fionbio(&writer, true).unwrap();
                while writer.write(&[b' '; 512]).is_ok() {}
                rustix::io::ioctl_fionbio(&writer, false).unwrap();
                reader.read_exact(&mut [0; 4096]).unwrap();
                before = held(&reader);
            }
            let mut child = frames(home.path(), &[]).stdout(writer).spawn().unwrap();
            drop(alone);
            if is_full {
                // It listens to signals before it writes anything.
                let asked = Instant::now();
                while held(&reader) == before {
                    assert!(asked.elapsed() < LIMIT, "never wrote anything");
                    thread::sleep(Duration::from_millis(5));
                }
                // Until nothing more fits in. If the machine is so busy that it only paused, it ends all the same.
                while before < held(&reader) {
                    before = held(&reader);
                    thread::sleep(Duration::from_millis(400));
                }
                assert!(child.try_wait().unwrap().is_none());
            } else {
                (&reader).read_exact(&mut [0]).unwrap();
            }
            kill_process(Pid::from_child(&child), signal).unwrap();
            ends(&mut child, &format!("{signal:?}, full: {is_full}"));
        }
    }
}

#[test]
fn a_failure_is_told_in_words_with_the_name_of_the_command() {
    let home = tempdir().unwrap();
    for name in ["frames", "watch"] {
        let alone = alone();
        let (_reader, mut writer) = io::pipe().unwrap();
        // Nothing fits in, and the child is not made to wait.
        rustix::io::ioctl_fionbio(&writer, true).unwrap();
        while writer.write(&[b' '; 512]).is_ok() {}
        while writer.write(b" ").is_ok() {}
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .arg(name)
            .envs([("BUDDY_HOME", home.path()), ("HOME", home.path())]);
        command.stdin(Stdio::null()).stderr(Stdio::piped());
        let child = command.stdout(writer).spawn().unwrap();
        drop(alone);
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert!(errors.starts_with(&format!("buddy {name}: ")), "{errors}");
        assert!(!errors.contains("Os {"), "{errors}");
    }
}

#[test]
fn the_stream_ends_with_its_parent_although_stdout_stays_open() {
    let home = tempdir().unwrap();
    let alone = alone();
    let mut parent = Command::new("/bin/sh")
        .args(["-c", "\"$0\" frames & read -r _"])
        .arg(env!("CARGO_BIN_EXE_buddy"))
        .env("BUDDY_HOME", home.path())
        .env("HOME", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    drop(alone);
    let messages = read_in_background(parent.stdout.take().unwrap());
    messages.recv_timeout(LIMIT).expect("no message");
    drop(parent.stdin.take());
    parent.wait().unwrap();
    // The channel closes once the last process that holds the pipe is gone.
    let left = Instant::now();
    while messages.recv_timeout(LIMIT).is_ok() {
        assert!(left.elapsed() < LIMIT, "still running");
    }
    assert!(left.elapsed() < LIMIT, "still running");
}

/// A sheet with this many frames in each row. A frame is a block 60 pixels wide and 80 high that starts
/// at 30, 100. Its red tells the row, its green the column, its blue runs down and the alpha of its left
/// half is low.
fn draw_sheet(counts: &[usize]) -> Vec<u8> {
    let (width, height) = sheet_size(counts.len());
    let pixel = |i: u32| {
        let (x, y) = (i % width, i / width);
        let (row, column) = (y / 208, x / 192);
        let (x, y) = (x % 192, y % 208);
        let is_drawn = (30..90).contains(&x) && (100..180).contains(&y);
        if !is_drawn || column as usize >= counts[row as usize] {
            return [0; 4];
        }
        let alpha = if x < 60 { 128 } else { 255 };
        [row as u8 * 10, column as u8 * 10, y as u8, alpha]
    };
    (0..width * height).flat_map(pixel).collect()
}

fn webp(pixels: &[u8], (width, height): (u32, u32)) -> Vec<u8> {
    let mut file = Vec::new();
    WebPEncoder::new(&mut file)
        .encode(pixels, width, height, ColorType::Rgba8)
        .unwrap();
    file
}

/// Row and column of a picture made by `draw_sheet`, after checking all of it.
fn origin(picture: &Value) -> (u8, u8) {
    let size = (&picture["width"], &picture["height"]);
    assert_eq!(size, (&json!(60), &json!(80)), "the margin is still there");
    let bytes = STANDARD
        .decode(picture["pixels"].as_str().unwrap())
        .unwrap();
    assert_eq!(bytes.len(), 60 * 80 * 4);
    let (row, column) = (bytes[0] / 10, bytes[1] / 10);
    for (i, pixel) in bytes.as_chunks::<4>().0.iter().enumerate() {
        let alpha = if i % 60 < 30 { 128 } else { 255 };
        let blue = 100 + (i / 60) as u8;
        assert_eq!(*pixel, [row * 10, column * 10, blue, alpha]);
    }
    (row, column)
}

#[test]
fn a_pet_plays_the_row_of_the_state_and_sends_each_picture_once() {
    let mut counts = vec![8; 11];
    (counts[0], counts[6], counts[7], counts[8]) = (3, 2, 4, 1);
    let (pixels, size) = (draw_sheet(&counts), sheet_size(11));
    for (name, file) in [
        ("sheet.png", png(&pixels, size)),
        ("sheet.webp", webp(&pixels, size)),
    ] {
        let home = tempdir().unwrap();
        let home = home.path();
        install(home, "own-pet", name, &file);
        let stream = Stream::start(home, &["--pet=own-pet"]);
        let mut known = HashMap::new();
        // Reads until each of these frames of a row was followed by the next one, wherever that was. A frame stays for
        // 250 ms. If the machine is too busy to look in that time, the stream goes on with the one after it, as it
        // should. Then it comes again with the next round, which for the idle row is after almost five seconds.
        let mut play = |row: u8, wanted: &[u8]| {
            let mut columns = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(60);
            let is_seen = |columns: &[u8]| {
                let steps = wanted.windows(2);
                !columns.is_empty()
                    && steps
                        .into_iter()
                        .all(|step| columns.windows(2).any(|w| w == step))
            };
            while !is_seen(&columns) {
                let left = deadline.saturating_duration_since(Instant::now());
                let message = stream.messages.recv_timeout(left).unwrap_or_else(|_| {
                    panic!("{name}: row {row} never played {wanted:?}, but {columns:?}")
                });
                assert_eq!(message["v"], 1);
                match message["type"].as_str().unwrap() {
                    "picture" => {
                        let id = message["id"].as_u64().unwrap();
                        let twice = known.insert(id, origin(&message));
                        assert!(twice.is_none(), "picture {id} was sent again");
                    }
                    "show" => {
                        let id = message["picture"].as_u64().unwrap();
                        let (from, column) = known[&id];
                        if from == row {
                            assert_ne!(columns.last(), Some(&column), "shown again");
                            columns.push(column);
                        }
                    }
                    "form" | "level" | "desktop" | "sessions" | "state" | "still" => {}
                    other => panic!("{name}: unexpected {other}"),
                }
            }
            assert_eq!(columns[0], 0, "{name}: row {row} starts elsewhere");
        };
        play(0, &[0, 1, 2, 0]);
        record(home, "own", "busy", "working", now());
        play(7, &[0, 1, 2, 3, 0]);
        record(home, "own", "done", "finished", now());
        play(8, &[0]);
        record(home, "own", "stuck", "needs_you", now());
        play(6, &[0, 1, 0]);
    }
}

#[test]
fn a_session_does_not_see_its_own_finished_bottle() {
    const OWN: &str = "00000000-0000-4000-8000-0000000000aa";
    const DEVICE: &str = "00000000-0000-4000-8000-0000000000dd";
    let home = tempdir().unwrap();
    let home = home.path();
    install(
        home,
        "own",
        "s.png",
        &png(&draw_sheet(&[1; 9]), sheet_size(9)),
    );
    fs::write(home.join("device-id"), DEVICE).unwrap();
    record(home, DEVICE, OWN, "finished", now());
    let from = format!("--from={OWN}");
    let inside = Stream::start(home, &["--pet=own", &from]);
    // The row of a frame is its red, by tens.
    let row = |stream: &Stream| {
        let picture = stream.wait_for("a picture", |m| m["type"] == "picture");
        STANDARD
            .decode(picture["pixels"].as_str().unwrap())
            .unwrap()[0]
            / 10
    };
    assert_eq!(row(&inside), 0);
    let state = inside.state();
    assert_eq!(
        (&state["bottles"], &state["finished"]),
        (&json!([]), &json!(0))
    );
    let outside = Stream::start(home, &["--pet=own"]);
    let state = outside.state();
    assert_eq!(state["bottles"].as_array().unwrap().len(), 1);
    assert_eq!(state["finished"], 1);

    // The bottle of a copy resumed on another device is listed alone, and the pet looks at it.
    record(home, "other", OWN, "finished", now());
    assert_eq!(row(&inside), 8);
    assert_eq!(inside.state()["bottles"].as_array().unwrap().len(), 1);

    // Waiting for the user is news in the session itself too.
    record(home, DEVICE, OWN, "needs_you", now());
    let state = inside.state();
    assert_eq!(state["waiting"], 1);
    assert_eq!(state["bottles"].as_array().unwrap().len(), 2);

    let refused = frames(home, &["--from=s1"]).output().unwrap();
    assert_eq!(refused.status.code(), Some(2));
}

/// Keeps these notes, each with its session and time.
fn keep_notes(home: &Path, notes: &[(&str, u64, &str)]) {
    let note = |(session, at, text): &(&str, u64, &str)| json!({"host": "claude", "session": session, "at": at, "text": text});
    let notes: Vec<_> = notes.iter().map(note).collect();
    // As a whole, so that a stream never sees half of it.
    let draft = home.join("draft");
    fs::write(&draft, json!(notes).to_string()).unwrap();
    fs::rename(draft, home.join("session-notes.json")).unwrap();
}

/// The files of a data directory and what they hold.
fn files(home: &Path) -> Vec<(String, Vec<u8>)> {
    let entries = [home.to_path_buf(), home.join("events")].map(|dir| fs::read_dir(dir).unwrap());
    let paths = entries.into_iter().flatten().map(|e| e.unwrap().path());
    let mut files: Vec<_> = paths
        .filter(|path| path.is_file())
        .map(|path| (path.display().to_string(), fs::read(&path).unwrap()))
        .collect();
    files.sort();
    files
}

const NOTED: &str = "00000000-0000-4000-8000-0000000000aa";
const DESK: &str = "00000000-0000-4000-8000-0000000000dd";

#[test]
fn a_running_stream_brings_the_notes_of_a_bottle_until_they_are_done() {
    let home = tempdir().unwrap();
    let home = home.path();
    fs::write(home.join("device-id"), DESK).unwrap();
    let at = now();
    record(home, DESK, NOTED, "finished", at);
    record(home, DESK, "plain", "finished", at - 1);
    // A copy of the session on another device, whose notes are not known here.
    record(home, "other", NOTED, "finished", at - 2);
    let stream = Stream::start(home, &[]);
    let notes = |state: &Value| {
        assert!(state.get("notes").is_none(), "{state}");
        let bottles = state["bottles"].as_array().unwrap().iter();
        bottles.map(|b| b.get("notes").cloned()).collect::<Vec<_>>()
    };
    assert_eq!(notes(&stream.state()), [None, None, None]);

    // The logs stay as they are, and the stream tells of the notes all the same.
    let taken = [
        (NOTED, at - 9, "check the\u{1b} lock"),
        (NOTED, at - 8, "ask"),
        (NOTED, at + 1, "too late for this one"),
    ];
    keep_notes(home, &taken);
    let before = files(home);
    let shown = Some(json!(["check the? lock", "ask"]));
    assert_eq!(notes(&stream.state()), [shown, None, None]);
    assert_eq!(files(home), before);

    let mut done = Command::new(env!("CARGO_BIN_EXE_buddy"));
    done.args(["note", "--done", "--session", NOTED])
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .stdin(Stdio::null());
    assert!(done.output().unwrap().status.success());
    assert_eq!(notes(&stream.state()), [None, None, None]);
}

/// Something else than Buddy may have written the file, and a reader refuses a line that is too long.
#[test]
fn of_too_many_notes_only_the_last_two_hundred_count() {
    let longest = shared("longest_line");
    let home = tempdir().unwrap();
    let home = home.path();
    fs::write(home.join("device-id"), DESK).unwrap();
    let at = now();
    let sessions: Vec<_> = (0..200).map(|n| format!("s{n}")).collect();
    for session in &sessions {
        record(home, DESK, session, "finished", at);
    }
    let long = "🦀".repeat(120);
    let five = |session| std::iter::repeat_n((session, at - 1, long.as_str()), 5);
    let notes: Vec<_> = sessions.iter().flat_map(|s| five(s.as_str())).collect();
    keep_notes(home, &notes);
    let state = Stream::start(home, &[]).state();
    let bottles = state["bottles"].as_array().unwrap();
    assert_eq!(bottles.len(), shared("most_bottles"));
    // Those of the last forty sessions.
    let counts = bottles.iter().filter_map(|b| b["notes"].as_array());
    assert_eq!(counts.map(Vec::len).collect::<Vec<_>>(), [5; 40]);
    let length = state.to_string().len();
    assert!(length < longest / 2, "{length}");
}

/// Its bottle is left out, so the state itself has them.
#[test]
fn a_session_sees_its_own_notes_after_its_turn_and_until_it_goes_on() {
    let home = tempdir().unwrap();
    let home = home.path();
    fs::write(home.join("device-id"), DESK).unwrap();
    let from = format!("--from={NOTED}");
    let at = now() - 60_000;
    let own = |id: &str, kind: &str, at: u64| {
        record_as(
            home,
            DESK,
            NOTED,
            &json!({"id": id, "kind": kind, "at": at}),
        );
    };
    let notes = |state: &Value| (state.get("notes").cloned(), state["bottles"].clone());
    let none = (None, json!([]));
    let shown = (Some(json!(["ask"])), json!([]));

    keep_notes(home, &[(NOTED, at, "ask"), ("s", at, "of another session")]);
    own("1", "working", at);
    let inside = Stream::start(home, &["--species=ember", &from]);
    assert_eq!(notes(&inside.state()), none, "it works");
    own("2", "finished", at + 1);
    assert_eq!(notes(&inside.state()), shown, "its turn has ended");

    // Opened on another device. Nothing of the state changes, so only a stream that starts now says it again.
    let opened = |id: &str, bottle: &str| {
        let what = json!({"id": id, "kind": "opened", "bottle": bottle, "at": now()});
        record_as(home, "other", NOTED, &what);
    };
    opened("3", "2");
    let start = || notes(&Stream::start(home, &["--species=ember", &from]).state());
    assert_eq!(start(), shown, "its bottle was opened");
    // A stream for nobody in particular has no such field.
    let outside = Stream::start(home, &["--species=ember"]).state();
    assert_eq!(notes(&outside), none);

    own("4", "working", at + 2);
    assert_eq!(notes(&inside.state()), none, "it goes on");
    own("5", "finished", at + 3);
    assert_eq!(start(), none, "the note has ended");

    // One that nobody opened stays, and goes with a request as with any bottle.
    keep_notes(home, &[(NOTED, at + 4, "again")]);
    own("6", "working", at + 5);
    own("7", "needs_you", at + 6);
    let state = inside.wait_for("a request", |m| m["waiting"] == 1);
    assert_eq!(state.get("notes"), None);
    assert_eq!(state["bottles"][0]["notes"], json!(["again"]));
}

#[test]
fn a_session_sees_its_own_notes_also_after_its_bottle_has_expired() {
    let home = tempdir().unwrap();
    let home = home.path();
    fs::write(home.join("device-id"), DESK).unwrap();
    let at = now() - 13 * 60 * 60_000;
    keep_notes(home, &[(NOTED, at - 1, "ask")]);
    record(home, DESK, NOTED, "finished", at);
    let from = format!("--from={NOTED}");
    let state = Stream::start(home, &[&from]).state();
    assert_eq!(
        (&state["notes"], &state["bottles"]),
        (&json!(["ask"]), &json!([]))
    );
}

#[test]
fn a_session_without_a_device_id_hides_nothing_and_creates_no_file() {
    const OWN: &str = "--from=00000000-0000-4000-8000-0000000000aa";
    let home = tempdir().unwrap();
    let stream = Stream::start(home.path(), &[OWN]);
    assert_eq!(stream.state()["bottles"], json!([]));
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);

    // Logs of other devices alone do not make it need an ID either.
    record(home.path(), "other", &OWN[7..], "finished", now());
    assert_eq!(stream.state()["bottles"].as_array().unwrap().len(), 1);
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
}

#[test]
fn a_pet_that_cannot_be_read_leaves_the_species_and_a_notice() {
    let home = tempdir().unwrap();
    let home = home.path();
    let good = png(&draw_sheet(&[1; 9]), sheet_size(9));
    let small = png(&[9; 64 * 64 * 4], (64, 64));
    // Says that it is enormous.
    let mut huge = Vec::new();
    let header = png::Encoder::new(&mut huge, 1536, 208 * 1_000_000).write_header();
    header
        .unwrap()
        .write_chunk(png::chunk::IDAT, &[0; 9])
        .unwrap();
    let empty = png(&draw_sheet(&[0; 9]), sheet_size(9));
    let eight_rows = png(&draw_sheet(&[1; 8]), sheet_size(8));
    for (id, sheet) in [
        ("text", b"not a picture".as_slice()),
        ("cut", &good[..good.len() / 2]),
        ("small", &small),
        ("huge", &huge),
        ("empty", &empty),
        ("eight-rows", &eight_rows),
    ] {
        install(home, id, "sheet.png", sheet);
    }
    let manifest = |id: &str, text: String| {
        install(home, id, "sheet.png", &good);
        fs::write(home.join("pets").join(id).join("pet.json"), text).unwrap();
    };
    manifest("broken", "{".into());
    manifest("pathless", "{}".into());
    manifest("endless", " ".repeat(100_000));
    let path = |path: &str| json!({ "spritesheetPath": path }).to_string();
    fs::write(home.join("outside.png"), &good).unwrap();
    manifest("above", path("../../outside.png"));
    manifest("absolute", path(home.join("outside.png").to_str().unwrap()));
    manifest("linked", path("link.png"));
    symlink(home.join("outside.png"), home.join("pets/linked/link.png")).unwrap();
    manifest("folder", path("."));
    manifest("lost", path("nowhere.png"));

    for (id, why) in [
        ("text", "damaged"),
        ("cut", "damaged"),
        ("small", "wrong size"),
        ("huge", "wrong size"),
        ("empty", "idle row is empty"),
        ("eight-rows", "wrong size"),
        ("broken", "spritesheetPath"),
        ("pathless", "spritesheetPath"),
        ("endless", "too large"),
        ("above", "outside its folder"),
        ("absolute", "outside its folder"),
        ("linked", "outside its folder"),
        ("folder", "not a file"),
        ("lost", "is missing"),
        ("unknown", "pet.json is missing"),
        ("../pets/text", "an ID has only"),
        ("-x", "pet.json is missing"),
        ("", "an ID has only"),
    ] {
        let stream = Stream::start(home, &[&format!("--pet={id}"), "--species=ember"]);
        let notice = stream.next();
        assert_eq!(notice["type"], "notice", "{id}");
        let text = notice["text"].as_str().unwrap();
        assert!(text.contains(why), "{id}: {text}");
        assert!(!text.contains(['\n', '/']), "{id}: {text}");
        assert!(is_calm(&stream.next()), "{id}");
        assert_eq!(stream.next()["type"], "form", "{id}");
        assert_eq!(stream.next()["type"], "level", "{id}");
        assert_eq!(stream.next()["type"], "desktop", "{id}");
        assert_eq!(stream.next()["type"], "still", "{id}");
        assert_eq!(stream.next()["type"], "sessions", "{id}");
        assert_eq!(stream.next()["type"], "state", "{id}");
    }
}

/// The color of the "z"s in a stream.
const NAP: [u8; 4] = [146, 130, 214, 255];

#[test]
fn a_species_naps_despite_bottles_until_something_happens() {
    let home = tempdir().unwrap();
    let is_nap = |m: &Value| m["type"] == "frame" && decode(m).concat().contains(&NAP);
    let is_awake = |m: &Value| m["type"] == "frame" && !decode(m).concat().contains(&NAP);
    record(home.path(), "b", "old", "finished", now() - 11 * 60_000);
    let stream = Stream::start(home.path(), &[]);
    assert!(is_nap(&stream.next()));
    let state = stream.state();
    assert_eq!(state["bottles"].as_array().unwrap().len(), 1);
    assert_eq!(state["napping"], true);
    record(home.path(), "c", "new", "ended", now());
    stream.wait_for("a frame without a nap", is_awake);
    assert_eq!(stream.state().get("napping"), None);
    record(home.path(), "c", "new", "needs_you", now());
    stream.wait_for("a wave", is_waving);
}

#[test]
fn a_pet_naps_in_pictures_that_are_sent_once() {
    let home = tempdir().unwrap();
    // A head on a wide body, with a feeler that leaves room above it.
    let size = sheet_size(9);
    let pixel = |i: u32| {
        let (x, y) = (i % size.0 % 192, i / size.0 % 208);
        let is_block = (60..90).contains(&x) && (100..150).contains(&y)
            || (10..150).contains(&x) && (150..180).contains(&y);
        let is_feeler = (70..73).contains(&x) && (10..100).contains(&y);
        let is_drawn = i % size.0 < 192 && (is_block || is_feeler);
        let row = (i / size.0 / 208) as u8;
        if is_drawn {
            [row * 10, 0, 0, 255]
        } else {
            [0; 4]
        }
    };
    let pixels: Vec<u8> = (0..size.0 * size.1).flat_map(pixel).collect();
    install(home.path(), "blocks", "sheet.png", &png(&pixels, size));
    record(home.path(), "b", "old", "finished", now() - 11 * 60_000);
    let stream = Stream::start(home.path(), &[]);
    let mut sent = Vec::new();
    let mut shown = Vec::new();
    while shown.len() < 3 {
        let message = stream.next();
        match message["type"].as_str().unwrap() {
            "picture" => sent.push(message["id"].clone()),
            "show" => shown.push(message["picture"].clone()),
            _ => {}
        }
    }
    // Two letters, and then only the lower one.
    assert_eq!(sent.len(), 2);
    assert_eq!(sent, shown[..2]);
    assert_eq!(shown[2], shown[0]);
    // Awake, it shows what it has not sent yet.
    record(home.path(), "c", "new", "working", now());
    stream.wait_for("another picture", |m| m["type"] == "picture");
}

/// A sheet with one block of this color in the first frame of each row.
fn painted(color: [u8; 3]) -> Vec<u8> {
    let mut sheet = draw_sheet(&[1; 9]);
    for pixel in sheet.as_chunks_mut::<4>().0.iter_mut().filter(|p| p[3] > 0) {
        pixel[..3].copy_from_slice(&color);
    }
    png(&sheet, sheet_size(9))
}

const MAIN: [u8; 3] = [220, 40, 30];
const FIRST: [u8; 3] = [40, 200, 30];
const SECOND: [u8; 3] = [40, 60, 220];

/// Gives the pet `mine` these fields in its `pet.json` beside the name of its main sheet.
fn describe(home: &Path, more: Value) {
    let manifest = with(json!({"spritesheetPath": "main.png"}), more);
    fs::write(home.join("pets/mine/pet.json"), manifest.to_string()).unwrap();
}

/// A pet with a sheet for `evolved` and one for `ascended`.
fn install_with_forms(home: &Path) {
    install(home, "mine", "main.png", &painted(MAIN));
    for (name, color) in [("a.png", FIRST), ("b.png", SECOND)] {
        fs::write(home.join("pets/mine").join(name), painted(color)).unwrap();
    }
    // The first form has the main sheet, whatever is said here, and nobody knows the last one.
    let forms =
        json!({"hatchling": "b.png", "ascended": "b.png", "evolved": "a.png", "mythic": "b.png"});
    describe(home, json!({ "forms": forms }));
}

/// The color of a picture made of `painted`.
fn color_in(picture: &Value) -> [u8; 3] {
    let pixels = STANDARD.decode(picture["pixels"].as_str().unwrap());
    let pixels = pixels.unwrap();
    [pixels[0], pixels[1], pixels[2]]
}

/// What `buddy status` says, as text and about the user's own pet with `--json`.
fn status(home: &Path) -> (String, Value) {
    let [text, json] = [&["status"][..], &["status", "--json"]].map(|args| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .args(args)
            .envs([("BUDDY_HOME", home), ("HOME", home)]);
        let _alone = alone();
        String::from_utf8(command.output().unwrap().stdout).unwrap()
    });
    let answer: Value = serde_json::from_str(&json).unwrap();
    (text, answer["own_pet"].clone())
}

#[test]
fn each_form_draws_the_highest_sheet_at_or_below_it_and_a_hatchling_the_main_one() {
    let home = tempdir().unwrap();
    let home = home.path();
    install_with_forms(home);
    for (form, color) in [
        ("hatchling", MAIN),
        ("evolved", FIRST),
        ("awakened", FIRST),
        ("ascended", SECOND),
        ("ascended-2", SECOND),
        ("ascended-3", SECOND),
        ("legendary", SECOND),
    ] {
        fs::write(home.join("form.json"), json!({"form": form}).to_string()).unwrap();
        for args in [&[][..], &["--pet=mine"]] {
            let stream = Stream::start(home, args);
            assert_eq!(color_in(&stream.next()), color, "{form}");
            assert_eq!(color_in(&at_rest(&stream)), color, "{form}");
        }
    }
}

#[test]
fn an_open_stream_goes_over_to_the_next_sheet_and_sends_nothing_for_the_same_one() {
    let home = with_buddy(LEVEL_30);
    let home = home.path();
    install_with_forms(home);
    // It rests and does not nap, so each sheet has one picture to show.
    record(home, "own", "s", "ended", now());
    let streams = [&[][..], &["--pet=mine"]].map(|args| Stream::start(home, args));
    let next = |stream: &Stream| {
        let wanted = |m: &Value| m["type"] == "picture" || m["type"] == "form";
        stream.wait_for("a picture or a form", wanted)
    };
    // The picture comes first, as after a new look, and then what is around it.
    let sees = |color: Option<[u8; 3]>, form: &str, milestone: Option<&str>| {
        for stream in &streams {
            if let Some(color) = color {
                let picture = next(stream);
                assert_eq!((color_in(&picture), &picture["id"]), (color, &json!(0)));
                assert_eq!(stream.next(), json!({"v": 1, "type": "show", "picture": 0}));
            }
            let message = next(stream);
            assert_eq!(message["key"], form);
            assert_eq!(
                message.get("milestone"),
                milestone.map(|m| json!(m)).as_ref()
            );
            if let Some(color) = color {
                assert_eq!(color_in(&at_rest(stream)), color);
            }
        }
    };
    sees(Some(MAIN), "hatchling", None);
    evolve(home);
    sees(Some(FIRST), "evolved", Some("Evolution"));
    evolve(home);
    sees(None, "awakened", Some("Awakening"));
    evolve(home);
    sees(Some(SECOND), "ascended", Some("First Ascension"));
    look(home, "--form=hatchling");
    sees(Some(MAIN), "hatchling", None);
    look(home, "--form=latest");
    sees(Some(SECOND), "ascended", None);
    // The level falls.
    earn(home, LEVEL_20);
    sees(Some(FIRST), "awakened", None);
}

#[test]
fn an_open_stream_shows_a_sheet_that_is_added_if_it_is_the_one_for_its_form() {
    let home = with_buddy(LEVEL_10);
    let home = home.path();
    evolve(home);
    record(home, "own", "s", "ended", now());
    install(home, "mine", "main.png", &painted(MAIN));
    let stream = Stream::start(home, &[]);
    assert_eq!(color_in(&at_rest(&stream)), MAIN);
    let elsewhere = tempdir().unwrap();
    let sheet = elsewhere.path().join("sheet.png");
    for (form, color, is_later) in [("evolved", FIRST, false), ("ascended", SECOND, true)] {
        fs::write(&sheet, painted(color)).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .args(["pet", "add", "--id=mine", "--form", form])
            .arg(&sheet)
            .envs([("BUDDY_HOME", home), ("HOME", home)]);
        let output = {
            let _alone = alone();
            command.output().unwrap()
        };
        assert!(output.status.success());
        let said = String::from_utf8(output.stdout).unwrap();
        let is_told = said
            .contains("It shows from the form Ascended on, which your Buddy does not have yet.");
        assert_eq!(
            (is_told, said.lines().count() == 3),
            (is_later, is_later),
            "{said}"
        );
        assert_eq!(color_in(&at_rest(&stream)), FIRST, "{form}");
    }
}

#[test]
fn a_sheet_that_cannot_be_read_leaves_the_main_one_and_status_says_why() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "main.png", &painted(MAIN));
    let folder = home.join("pets/mine");
    fs::write(home.join("outside.png"), painted(FIRST)).unwrap();
    symlink(home.join("outside.png"), folder.join("link.png")).unwrap();
    fs::write(folder.join("text.png"), "no picture").unwrap();
    fs::write(folder.join("small.png"), png(&[9; 64 * 64 * 4], (64, 64))).unwrap();
    let huge = fs::File::create(folder.join("huge.png")).unwrap();
    huge.set_len(32 * 1024 * 1024 + 1).unwrap();
    let absolute = home.join("outside.png");
    for (sheet, why) in [
        (json!("text.png"), "is damaged, or neither PNG nor WebP"),
        (json!("small.png"), "has the wrong size, 64 by 64 pixels"),
        (json!("huge.png"), "is too large"),
        (json!("../../outside.png"), "is outside its folder"),
        (json!(absolute.to_str().unwrap()), "is outside its folder"),
        (json!("link.png"), "is outside its folder"),
        (json!("nowhere.png"), "is missing"),
        (json!("."), "is not a file"),
        (json!(7), "is not a file"),
    ] {
        describe(home, json!({"forms": {"evolved": sheet}}));
        fs::write(home.join("form.json"), r#"{"form":"awakened"}"#).unwrap();
        let first = Stream::start(home, &["--pet=mine"]).next();
        assert_eq!(color_in(&first), MAIN, "{sheet}");
        let why =
            format!("sheet of pet mine for the form Evolved not used: its sprite sheet {why}");
        let (text, own) = status(home);
        let drawn = format!("\nDrawn as your own pet mine\n{why}\n");
        assert!(text.contains(&drawn), "{text}");
        assert_eq!(own, json!({"drawn": "mine", "why_not": why}));
        // It does not matter to a form that does not ask for it.
        fs::write(home.join("form.json"), r#"{"form":"hatchling"}"#).unwrap();
        assert_eq!(status(home).1, json!({"drawn": "mine", "why_not": null}));
    }
}

#[test]
fn the_main_sheet_and_not_that_of_a_lower_form_stands_in_for_a_broken_one() {
    let home = tempdir().unwrap();
    let home = home.path();
    install_with_forms(home);
    fs::write(home.join("pets/mine/b.png"), "no picture").unwrap();
    for (form, color, is_broken) in [("awakened", FIRST, false), ("ascended", MAIN, true)] {
        fs::write(home.join("form.json"), json!({"form": form}).to_string()).unwrap();
        assert_eq!(color_in(&Stream::start(home, &[]).next()), color, "{form}");
        let own = status(home).1;
        assert_eq!(own["drawn"], "mine");
        let why = "sheet of pet mine for the form Ascended not used: its sprite sheet is damaged, \
                   or neither PNG nor WebP";
        assert_eq!(
            own["why_not"],
            if is_broken { json!(why) } else { json!(null) }
        );
    }
}

#[test]
fn a_pet_whose_main_sheet_cannot_be_drawn_is_drawn_in_no_form() {
    let home = tempdir().unwrap();
    let home = home.path();
    install_with_forms(home);
    look(home, "--pet=mine");
    fs::write(home.join("pets/mine/main.png"), "no picture").unwrap();
    let why = "pet mine not shown: its sprite sheet is damaged, or neither PNG nor WebP";
    for form in ["hatchling", "evolved", "ascended"] {
        fs::write(home.join("form.json"), json!({"form": form}).to_string()).unwrap();
        for args in [&[][..], &["--pet=mine"]] {
            let stream = Stream::start(home, args);
            let notice = json!({"v": 1, "type": "notice", "text": why});
            assert_eq!(stream.next(), notice, "{form}");
            assert_eq!(species_in(&stream.next()), "sprout", "{form}");
        }
        let (text, own) = status(home);
        assert_eq!(own, json!({"drawn": null, "why_not": why}), "{form}");
        assert!(
            text.contains(&format!("\nDrawn as a species: {why}\n")),
            "{text}"
        );
    }
}

#[test]
fn an_aura_takes_the_place_of_the_color_of_the_pet_and_what_is_no_color_changes_nothing() {
    let home = tempdir().unwrap();
    let home = home.path();
    install_with_forms(home);
    let colors = |more: Value| {
        describe(home, more);
        let stream = Stream::start(home, &[]);
        let form = stream.wait_for("a form", |m| m["type"] == "form");
        form["colors"].clone()
    };
    let own = colors(json!({}));
    for form in ["hatchling", "awakened"] {
        fs::write(home.join("form.json"), json!({"form": form}).to_string()).unwrap();
        for aura in ["#66ccff", "#66CCFF"] {
            let more = json!({"aura": aura, "forms": {"evolved": "a.png"}});
            assert_eq!(colors(more), json!(["#66ccff", "#66ccff"]), "{form}");
        }
        for aura in [
            json!("66ccff"),
            json!("#66ccf"),
            json!("#66ccff0"),
            json!("#66ccfg"),
            json!("#+6ccff"),
            json!("#66ccé"),
            json!("blue"),
            json!(6),
            json!(null),
        ] {
            assert_eq!(colors(json!({ "aura": aura })), own, "{aura}");
            assert_eq!(status(home).1, json!({"drawn": "mine", "why_not": null}));
        }
    }
}
