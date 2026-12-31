//! Made-up logs of a Buddy that has come far.
// Not every test that includes this uses all of it.
#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

/// Made-up logs of a Buddy that has just reached this level, and with it the form of the level.
pub fn earn_level(home: &Path, level: u64) {
    earn(home, 50 * level * (level - 1));
}

/// Made-up logs that hold this many XP, a multiple of 25, and a session that has just ended, so that the pet is awake
/// and at rest. On each day, 100 requests end their turns.
pub fn earn(home: &Path, xp: u64) {
    const DAY: u64 = 86_400_000;
    let line = |id: &str, kind: &str, at: u64| {
        let event = json!({
            "v": 1, "id": id, "device": "elsewhere", "device_label": "desk", "at": at,
            "host": "claude", "session": "s", "project": "p", "kind": kind,
        });
        format!("{event}\n")
    };
    let mut log = String::new();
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
