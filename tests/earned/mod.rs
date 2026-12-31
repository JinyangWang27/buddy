//! Made-up logs of a Buddy that has come far.
// Not every test that includes this uses all of it.
#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// Made-up logs of a Buddy that has just reached this level, and has evolved to `form` on another device.
pub fn earn_level(home: &Path, level: u64, form: &str) {
    earn(home, 50 * level * (level - 1), form);
}

/// Made-up logs that hold this many XP, a multiple of 25, and a session that has just ended, so that the pet is awake
/// and at rest. On each day, 100 requests end their turns. The Buddy has evolved to `form`, and `hatchling` stands for
/// one that never has, because an event for the first form counts for nothing.
pub fn earn(home: &Path, xp: u64, form: &str) {
    const DAY: u64 = 86_400_000;
    let line = |id: &str, kind: &str, at: u64| {
        let event = json!({
            "v": 1, "id": id, "device": "elsewhere", "device_label": "desk", "at": at,
            "host": "claude", "session": "s", "project": "p", "kind": kind,
        });
        format!("{event}\n")
    };
    let of_buddy = |id: &str, more: Value| {
        let mut event = json!({
            "v": 1, "id": id, "device": "elsewhere", "device_label": "desk", "at": 1, "host": "", "session": "",
            "project": "", "buddy": "00000000-0000-4000-8000-00000000000b",
        });
        let more = more.as_object().unwrap().clone();
        event.as_object_mut().unwrap().extend(more);
        format!("{event}\n")
    };
    let hatched = json!({"kind": "hatched", "name": "Momo", "species": "sprout"});
    let evolved = json!({"kind": "evolved", "form": form});
    let mut log = of_buddy("hatch", hatched) + &of_buddy("evolve", evolved);
    for n in 0..xp / 25 {
        let at = 15_000 * DAY + n / 100 * DAY + n % 100 * 60_000;
        log += &line(&format!("{n}-asks"), "needs_you", at);
        log += &line(&format!("{n}-ends"), "finished", at + 20_000);
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    log += &line("ended", "ended", now.as_millis() as u64);
    let events = home.join("events");
    fs::create_dir_all(&events).unwrap();
    // A view that runs must not see half of it.
    fs::write(events.join("new"), log).unwrap();
    fs::rename(events.join("new"), events.join("elsewhere.jsonl")).unwrap();
}

/// The user evolves the Buddy by one step, on this device.
pub fn evolve(home: &Path) {
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("evolve")
        .envs([("BUDDY_HOME", home), ("HOME", home)])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}
