//! Runs the real binary to check `buddy level` on event logs written by hand, and `buddy --version`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

fn level(home: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("level")
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", output.status);
    assert!(output.stderr.is_empty(), "wrote to stderr");
    String::from_utf8(output.stdout).unwrap()
}

/// The three counts.
fn counts(home: &TempDir) -> [u64; 3] {
    let answer = answer(home);
    ["finished", "answered", "opened"].map(|name| answer[name].as_u64().unwrap())
}

/// Midnight in UTC.
const MIDNIGHT: u64 = 1_800_000_000_000 / DAY * DAY;
const DAY: u64 = 86_400_000;
const SECOND: u64 = 1_000;

/// One line of a log, 20 seconds after midnight for every one that its ID counts. `kind` is the name of a
/// kind, or `opened:` and the ID of a bottle.
fn line(device: &str, session: &str, id: &str, kind: &str) -> String {
    let n: u64 = id.parse().unwrap();
    line_at(device, session, id, kind, MIDNIGHT + n * 20 * SECOND)
}

fn line_at(device: &str, session: &str, id: &str, kind: &str, at: u64) -> String {
    let mut event = json!({
        "v": 1, "id": id, "device": device, "device_label": "laptop", "at": at,
        "host": "claude", "session": session, "project": "buddy", "kind": kind,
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

/// `count` turns of a session of device `a` that take this many seconds, one right after the other.
fn turns(session: &str, count: u64, start: u64, seconds: u64) -> String {
    let turn = |n| {
        let (id, at) = (
            format!("{session}-{start}-{n}"),
            start + n * seconds * SECOND,
        );
        let ends = at + seconds * SECOND;
        line_at("a", session, &format!("{id}-begins"), "working", at)
            + &line_at("a", session, &id, "finished", ends)
    };
    (0..count).map(turn).collect()
}

/// The names and numbers of what was not counted, without those that are 0.
fn not_counted(answer: &Value) -> Vec<(&str, u64)> {
    let all = answer["not_counted"].as_object().unwrap();
    let all = all
        .iter()
        .map(|(key, n)| (key.as_str(), n.as_u64().unwrap()));
    all.filter(|(_, n)| *n > 0).collect()
}

fn answer(home: &TempDir) -> Value {
    serde_json::from_str(&level(home.path(), &["--json"])).unwrap()
}

/// The log of device `a` with one session. The IDs count from 0.
fn session(kinds: &[&str]) -> TempDir {
    let lines = kinds.iter().enumerate();
    let lines = lines.map(|(i, kind)| line("a", "s", &i.to_string(), kind));
    home(&[("a", lines.collect())])
}

#[test]
fn the_program_tells_its_version_under_its_own_name() {
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    let expected = concat!("buddy ", env!("CARGO_PKG_VERSION"), "\n");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn without_logs_it_is_level_one_and_nothing_is_written() {
    let home = tempdir().unwrap();
    let missing = home.path().join("missing");
    for home in [home.path(), &missing] {
        assert_eq!(
            level(home, &[]),
            "Level 1 · Hatchling\n0 XP, 100 more for level 2\n1000 more for Growth at level 5\n\
             0 turns finished, 0 requests answered, 0 bottles opened\n"
        );
        let answer = level(home, &["--json"]);
        assert_eq!(
            answer,
            "{\"rules\":2,\"level\":1,\"xp\":0,\"level_xp\":0,\"next_level_xp\":100,\
             \"form\":\"hatchling\",\"ready\":[],\
             \"next_milestone\":{\"name\":\"Growth\",\"level\":5,\"xp\":1000},\
             \"finished\":0,\"answered\":0,\"opened\":0,\
             \"not_counted\":{\"turns_without_start\":0,\"turns_too_short\":0,\
             \"turns_over_session_limit\":0,\"turns_over_device_limit\":0,\
             \"answers_over_device_limit\":0,\"bottles\":0}}\n"
        );
    }
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn each_rule_counts_alone() {
    for (kinds, expected) in [
        (&["working", "working"][..], [0, 0, 0]),
        (&["working", "finished"], [1, 0, 0]),
        (&["working", "finished", "finished"], [1, 0, 0]),
        (&["needs_you", "working"], [0, 1, 0]),
        (&["needs_you", "ended"], [0, 0, 0]),
        (&["finished"], [0, 0, 0]),
        (&["needs_you", "opened:0"], [0, 0, 0]),
        (&["needs_you", "opened:0", "opened:0", "working"], [0, 1, 1]),
        (&["working", "opened:0", "opened:1", "opened:x"], [0, 0, 0]),
    ] {
        assert_eq!(counts(&session(kinds)), expected, "{kinds:?}");
    }
}

/// The table of examples in docs/progression.md, row by row.
#[test]
fn the_examples_of_the_specification() {
    let at = |seconds: u64| MIDNIGHT + seconds * SECOND;
    let one = |events: &[(&str, u64)]| -> String {
        let lines = events.iter().enumerate();
        let lines = lines.map(|(i, (kind, time))| line_at("a", "s", &i.to_string(), kind, *time));
        lines.collect()
    };
    let asks: String = (0..101)
        .map(|n| {
            line("a", "s", &format!("{}", 2 * n), "needs_you")
                + &line("a", "s", &format!("{}", 2 * n + 1), "working")
        })
        .collect();
    let four: String = (0..4)
        .map(|s| turns(&format!("s{s}"), 76, MIDNIGHT, 20))
        .collect();
    let late = one(&[("working", at(0) - 60_000), ("finished", at(60))]);
    // To see on which day it counted, that day is full already.
    let full = |day| -> String {
        (0..3)
            .map(|s| turns(&format!("f{s}"), 100, day, 20))
            .collect()
    };
    let back = one(&[("working", at(60)), ("finished", at(0) - 60_000)]);
    let over = "turns_over_device_limit";
    for (log, counted, left_out) in [
        (
            one(&[("working", at(0)), ("finished", at(20))]),
            [1, 0, 0],
            vec![],
        ),
        (
            one(&[("finished", at(0))]),
            [0; 3],
            vec![("turns_without_start", 1)],
        ),
        (
            one(&[("working", at(0)), ("finished", at(2)), ("opened:1", at(9))]),
            [0; 3],
            vec![("turns_too_short", 1), ("bottles", 1)],
        ),
        (
            turns("s", 101, MIDNIGHT, 20),
            [100, 0, 0],
            vec![("turns_over_session_limit", 1)],
        ),
        (four, [300, 0, 0], vec![(over, 4)]),
        (asks, [0, 100, 0], vec![("answers_over_device_limit", 1)]),
        (
            one(&[
                ("working", at(0)),
                ("needs_you", at(1)),
                ("needs_you", at(2)),
                ("working", at(3)),
                ("opened:1", at(4)),
                ("opened:2", at(5)),
            ]),
            [0, 1, 1],
            vec![("bottles", 1)],
        ),
        (late.clone(), [1, 0, 0], vec![]),
        (full(MIDNIGHT - DAY) + &late, [301, 0, 0], vec![]),
        (full(MIDNIGHT) + &late, [300, 0, 0], vec![(over, 1)]),
        (back.clone(), [1, 0, 0], vec![]),
        (full(MIDNIGHT - DAY) + &back, [300, 0, 0], vec![(over, 1)]),
        (full(MIDNIGHT) + &back, [301, 0, 0], vec![]),
    ] {
        let home = home(&[("a", log)]);
        assert_eq!(counts(&home), counted, "{left_out:?}");
        assert_eq!(not_counted(&answer(&home)), left_out);
    }
}

#[test]
fn it_tells_a_person_and_a_program_the_same() {
    // A request that is answered on the day of the first turns, and as many turns as fit into two days.
    let log = line_at("a", "s", "ask", "needs_you", MIDNIGHT)
        + &turns("s", 100, MIDNIGHT + SECOND, 20)
        + &turns("s", 55, MIDNIGHT + DAY, 20)
        + &line_at("a", "s", "open", "opened:ask", MIDNIGHT);
    let home = home(&[("a", log)]);
    assert_eq!(
        level(home.path(), &[]),
        "Level 6 · Hatchling\n1570 XP, 530 more for level 7\n2930 more for Evolution at level 10\n\
         155 turns finished, 1 request answered, 1 bottle opened\n"
    );
    let expected = json!({
        "rules": 2, "level": 6, "xp": 1570, "level_xp": 1500, "next_level_xp": 2100,
        "form": "hatchling", "ready": [],
        "next_milestone": {"name": "Evolution", "level": 10, "xp": 4500},
        "finished": 155, "answered": 1, "opened": 1,
        "not_counted": {
            "turns_without_start": 0, "turns_too_short": 0, "turns_over_session_limit": 0,
            "turns_over_device_limit": 0, "answers_over_device_limit": 0, "bottles": 0,
        },
    });
    assert_eq!(answer(&home), expected);
}

#[test]
fn what_was_not_counted_is_told_with_its_reason() {
    let last_line = |log: String| {
        let text = level(home(&[("a", log)]).path(), &[]);
        assert_eq!(text.lines().count(), 5, "{text}");
        text.lines().last().unwrap().to_owned()
    };
    // The example of the specification.
    let mut log = turns("short", 12, MIDNIGHT, 2) + &turns("s", 140, MIDNIGHT, 20);
    for n in 0..9 {
        log += &line(
            "a",
            "short",
            &n.to_string(),
            &format!("opened:short-{MIDNIGHT}-{n}"),
        );
    }
    assert_eq!(
        last_line(log),
        "Not counted: 12 turns under 5 seconds, 40 turns over the limit of a session for one day, \
         9 bottles opened"
    );
    // The others, in the singular.
    let mut log: String = (0..3)
        .map(|s| turns(&format!("s{s}"), 100, MIDNIGHT, 20))
        .collect();
    log += &turns("more", 1, MIDNIGHT, 20);
    log += &line("a", "end", "0", "finished");
    for n in 0..101 {
        log += &line("a", "ask", &format!("{}", 1000 + 2 * n), "needs_you");
        log += &line("a", "ask", &format!("{}", 1001 + 2 * n), "working");
    }
    log += &line("a", "end", "1", "opened:0");
    assert_eq!(
        last_line(log),
        "Not counted: 1 turn without a beginning, 1 turn over the limit of a device for one day, \
         1 answer over the limit of a device for one day, 1 bottle opened"
    );
}

#[test]
fn one_and_many_are_worded_apart() {
    let one = session(&["working", "finished"]);
    let text = level(one.path(), &[]);
    let counts = "1 turn finished, 0 requests answered, 0 bottles opened\n";
    assert!(text.ends_with(counts), "{text}");
    let two = session(&[
        "needs_you",
        "working",
        "needs_you",
        "finished",
        "opened:0",
        "opened:2",
    ]);
    let text = level(two.path(), &[]);
    let counts = "1 turn finished, 2 requests answered, 2 bottles opened\n";
    assert!(text.ends_with(counts), "{text}");
}

#[test]
fn two_devices_give_the_same_answer_in_either_order() {
    // Files are read by name, so swapping the names swaps the order.
    for (one, other) in [("a", "b"), ("b", "a")] {
        let first = line(one, "s", "1", "needs_you")
            + &line(one, "s", "2", "working")
            + &line(one, "s", "3", "finished")
            + &line(one, "s", "4", "opened:3");
        // The same session ID on another device is another session.
        let second = line(other, "s", "5", "opened:1")
            + &line(other, "s", "6", "opened:3")
            + &line(other, "s", "7", "working")
            + &line(other, "s", "8", "finished");
        let home = home(&[(one, first), (other, second)]);
        assert_eq!(counts(&home), [2, 1, 2]);
        assert_eq!(not_counted(&answer(&home)), []);
    }
}

/// Each device has limits of its own, and which log is read first plays no part.
#[test]
fn limits_hold_for_each_device_in_either_order() {
    let full: String = (0..4)
        .map(|s| turns(&format!("s{s}"), 90, MIDNIGHT, 15))
        .collect();
    let few = turns("s0", 7, MIDNIGHT, 15) + &turns("s1", 2, MIDNIGHT, 1);
    let of = |log: &str, device: &str| {
        // Another device has other event IDs.
        let log = log.replace("\"device\":\"a\"", &format!("\"device\":\"{device}\""));
        log.replace("\"id\":\"", &format!("\"id\":\"{device}-"))
    };
    let mut answers = Vec::new();
    for (one, other) in [("a", "b"), ("b", "a")] {
        let logs = home(&[(one, of(&full, one)), (other, of(&few, other))]);
        assert_eq!(counts(&logs), [307, 0, 0]);
        answers.push(answer(&logs));
    }
    assert_eq!(answers[0], answers[1]);
    let left_out = [("turns_too_short", 2), ("turns_over_device_limit", 60)];
    assert_eq!(not_counted(&answers[0]), left_out);
}

#[test]
fn the_time_zone_plays_no_part() {
    // 60 turns on either side of midnight in UTC, which is one day in any zone far enough from it.
    let log = turns("s", 60, MIDNIGHT - 2 * 60 * 60 * SECOND, 20) + &turns("s", 60, MIDNIGHT, 20);
    let home = home(&[("a", log)]);
    for zone in ["UTC", "Pacific/Kiritimati", "America/Los_Angeles"] {
        let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
            .args(["level", "--json"])
            .env("BUDDY_HOME", home.path())
            .env("TZ", zone)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            (&answer["finished"], not_counted(&answer)),
            (&json!(120), vec![]),
            "{zone}"
        );
    }
}

/// Nothing marks a log as older than the rules. What is in it counts by the same ones.
#[test]
fn an_old_log_counts_by_the_new_rules() {
    let long_ago = MIDNIGHT - 300 * DAY;
    // As it was before devices had names: the label is the name of the host.
    let log = turns("s", 140, long_ago, 20) + &turns("t", 25, long_ago, 1);
    let home = home(&[("a", log.replace("laptop", "laptop.local"))]);
    // Before, these were 165 turns and level 6.
    let answer = answer(&home);
    assert_eq!((&answer["level"], &answer["xp"]), (&json!(5), &json!(1000)));
    let left_out = [("turns_too_short", 25), ("turns_over_session_limit", 40)];
    assert_eq!(not_counted(&answer), left_out);
}

#[test]
fn a_second_copy_of_a_log_counts_once() {
    let log = line("b", "s", "1", "needs_you")
        + &line("b", "s", "2", "finished")
        + &line("b", "s", "3", "opened:1");
    for copy in ["a copy", "c copy"] {
        let home = home(&[("b", log.clone()), (copy, log.clone())]);
        assert_eq!(counts(&home), [1, 1, 1]);
    }
}

#[test]
fn malformed_lines_are_skipped() {
    let newer = line("a", "s", "9", "finished").replace("\"v\":1", "\"v\":2");
    let log = line("a", "s", "1", "needs_you")
        + "not json\n\n{\"v\":1}\n"
        + &newer
        + &line("a", "s", "2", "working")
        // Still on its way, without a line break.
        + line("a", "s", "3", "finished").trim_end();
    assert_eq!(counts(&home(&[("a", log)])), [0, 1, 0]);
}

#[test]
fn it_leaves_the_data_directory_alone_even_with_sync_set_up() {
    let log = line("a", "s", "1", "finished");
    let home = home(&[("a", log.clone())]);
    // Enough for hooks and views to start a sync.
    fs::write(home.path().join("sync.json"), "{}").unwrap();
    level(home.path(), &[]);
    level(home.path(), &["--json"]);
    let names = |dir: &Path| {
        let entries = fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name()).collect();
        names.sort();
        names
    };
    let events = home.path().join("events");
    assert_eq!(names(home.path()), ["events", "sync.json"]);
    assert_eq!(names(&events), ["a.jsonl"]);
    assert_eq!(fs::read_to_string(events.join("a.jsonl")).unwrap(), log);
}

/// Two logs that together hold this many XP, a multiple of 25, or 5 less if `is_below`. On each day, which one device
/// has for itself, up to 100 requests end their turns, for 25 XP each.
///
/// A third log holds a Buddy that has evolved to the last form, so that its form is that of the level.
fn logs_with(xp: u64, is_below: bool, devices: [&str; 2]) -> TempDir {
    assert_eq!(xp % 25, 0);
    let mut logs = [String::new(), String::new()];
    let last = xp / 25 - 1;
    for n in 0..=last {
        let day = n / 100;
        let device = (day % 2) as usize;
        let at = MIDNIGHT + day * DAY + n % 100 * 60 * SECOND;
        let mut add = |id: String, kind: &str, at| {
            logs[device] += &line_at(devices[device], "s", &id, kind, at);
        };
        add(format!("{n}-asks"), "needs_you", at);
        if is_below && n == last {
            // Only an answer and its bottle.
            add(format!("{n}-goes-on"), "working", at + 20 * SECOND);
            add(format!("{n}-opened"), &format!("opened:{n}-asks"), at);
        } else {
            add(format!("{n}-ends"), "finished", at + 20 * SECOND);
        }
    }
    let [one, other] = logs;
    home(&[
        (devices[0], one),
        (devices[1], other),
        ("c", hatched() + &evolved("legendary")),
    ])
}

/// A line about the Buddy itself.
fn of_buddy(id: &str, more: &Value) -> String {
    let mut event = json!({
        "v": 1, "id": id, "device": "c", "device_label": "laptop", "at": MIDNIGHT, "host": "", "session": "",
        "project": "", "buddy": "00000000-0000-4000-8000-00000000000c",
    });
    let more = more.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(more);
    format!("{event}\n")
}

fn hatched() -> String {
    let more = json!({"kind": "hatched", "name": "Momo", "species": "ember"});
    of_buddy("hatch", &more)
}

fn evolved(form: &str) -> String {
    of_buddy("evolve", &json!({"kind": "evolved", "form": form}))
}

fn status(home: &TempDir) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .args(["status", "--json"])
        .env("BUDDY_HOME", home.path())
        .env("HOME", home.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", output.status);
    serde_json::from_slice(&output.stdout).unwrap()
}

/// The milestones of `docs/evolution.md`: the level, its total, the name, and the key and the title of the form from
/// there on.
const MILESTONES: [(u64, u64, &str, &str, &str); 7] = [
    (5, 1000, "Growth", "hatchling", "Hatchling"),
    (10, 4500, "Evolution", "evolved", "Evolved"),
    (20, 19000, "Awakening", "awakened", "Awakened"),
    (30, 43500, "First Ascension", "ascended", "Ascended"),
    (50, 122_500, "Second Ascension", "ascended-2", "Ascended II"),
    (75, 277_500, "Third Ascension", "ascended-3", "Ascended III"),
    (
        100,
        495_000,
        "Legendary Ascension",
        "legendary",
        "Legendary",
    ),
];

#[test]
fn just_below_and_at_each_milestone_the_form_and_the_next_one_are_those_of_the_table() {
    let mut before = ("hatchling", "Hatchling");
    for (i, (starts, total, name, key, title)) in MILESTONES.into_iter().enumerate() {
        let next = MILESTONES.get(i + 1).copied();
        let next = next.map(|(level, xp, name, ..)| (name, level, xp));
        for (is_below, level, xp, (key, title), next) in [
            (
                true,
                starts - 1,
                total - 5,
                before,
                Some((name, starts, total)),
            ),
            (false, starts, total, (key, title), next),
        ] {
            // Files are read by name, so swapping the names swaps the order.
            for devices in [["a", "b"], ["b", "a"]] {
                let home = logs_with(total, is_below, devices);
                let answer = answer(&home);
                assert_eq!(
                    (&answer["level"], &answer["xp"]),
                    (&json!(level), &json!(xp))
                );
                assert_eq!(answer["form"], key, "{level}");
                let expected =
                    next.map(|(name, level, xp)| json!({"name": name, "level": level, "xp": xp}));
                assert_eq!(
                    answer.get("next_milestone"),
                    Some(&json!(expected)),
                    "{level}"
                );

                let text = self::level(home.path(), &[]);
                let mut lines = text.lines();
                assert_eq!(lines.next().unwrap(), format!("Level {level} · {title}"));
                assert!(lines.next().unwrap().starts_with(&format!("{xp} XP, ")));
                if let Some((name, at, total)) = next {
                    let expected = format!("{} more for {name} at level {at}", total - xp);
                    assert_eq!(lines.next().unwrap(), expected);
                }
                assert!(lines.next().unwrap().contains(" finished, "), "{text}");

                let forms = &status(&home)["forms"];
                assert_eq!(forms["drawn"], key, "{level}");
                let form = |(at, key, title, milestone): (u64, &str, &str, Option<&str>)| {
                    json!({
                        "key": key, "title": title, "milestone": milestone, "level": at, "reached": at <= level,
                        "evolved": true,
                    })
                };
                // Growth has no form.
                let others = MILESTONES[1..].iter();
                let others =
                    others.map(|(at, _, name, key, title)| (*at, *key, *title, Some(*name)));
                let all = [(1, "hatchling", "Hatchling", None)]
                    .into_iter()
                    .chain(others);
                assert_eq!(forms["all"], all.map(form).collect::<Value>(), "{level}");
                assert_eq!(forms["effects"], true);
                for none in ["chosen", "why_not"] {
                    assert_eq!(forms.get(none), Some(&Value::Null), "{none}");
                }
                assert_eq!(forms["ready"], json!([]));
                assert_eq!(forms["is_chosen_unknown"], false);
                assert_eq!(forms.as_object().unwrap().len(), 7);

                // The level alone brings no form, and makes ready what it has reached.
                fs::write(home.path().join("events/c.jsonl"), hatched()).unwrap();
                let answer = self::answer(&home);
                assert_eq!(answer["form"], "hatchling", "{level}");
                let ready = MILESTONES[1..].iter().filter(|(at, ..)| *at <= level);
                let ready = ready.map(|(_, _, name, key, title)| {
                    json!({"key": key, "title": title, "milestone": name})
                });
                assert_eq!(answer["ready"], ready.collect::<Value>(), "{level}");
                let forms = &status(&home)["forms"];
                assert_eq!(
                    (&forms["drawn"], &forms["ready"]),
                    (&json!("hatchling"), &answer["ready"])
                );
            }
        }
        before = (key, title);
    }
}

/// Every file below this folder with what is in it.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.push((path.clone(), Vec::new()));
            found.extend(files(&path));
        } else {
            let content = fs::read(&path).unwrap();
            found.push((path, content));
        }
    }
    found.sort();
    found
}

#[test]
fn naming_the_form_writes_nothing() {
    let home = logs_with(4500, false, ["a", "b"]);
    let before = files(home.path());
    assert!(before.len() > 2);
    assert!(level(home.path(), &[]).starts_with("Level 10 · Evolved\n"));
    level(home.path(), &["--json"]);
    status(&home);
    assert_eq!(files(home.path()), before);
}

#[test]
fn a_closed_pipe_is_no_failure() {
    let home = tempdir().unwrap();
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let status = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("level")
        .env("BUDDY_HOME", home.path())
        .stdin(Stdio::null())
        .stdout(writer)
        .status()
        .unwrap();
    assert!(status.success(), "{status}");
}
