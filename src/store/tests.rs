use tempfile::{TempDir, tempdir};

use crate::base::names::new_id;
use crate::events::{Kind, SCHEMA};
use crate::terminal::Pane;

use super::*;

pub(super) const NOW: u64 = 1_800_000_000_000;

pub(super) fn store() -> (TempDir, Store) {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    (dir, Store::at(home))
}

/// More than any queue takes, so that only an error ends the wait.
pub(super) const PATIENCE: Duration = Duration::from_secs(60);

pub(super) fn event(device: &str, id: &str, kind: Kind) -> Event {
    Event {
        schema: SCHEMA,
        id: id.into(),
        device: device.into(),
        device_label: "test".into(),
        at: NOW,
        host: "claude".into(),
        session: device.into(),
        project: "buddy".into(),
        kind,
    }
}

/// A new event of a session.
pub(super) fn of(host: &str, session: &str) -> Event {
    Event {
        id: new_id(),
        host: host.into(),
        session: session.into(),
        ..event("a", "1", Kind::Working)
    }
}

pub(super) fn line(event: &Event) -> String {
    serde_json::to_string(event).unwrap() + "\n"
}

#[test]
fn only_the_latest_sessions_keep_their_name_and_hooks_at_once_lose_none() {
    let (_dir, store) = store();
    store.device().unwrap();
    let name = |session: &str, title: &str| {
        let event = of("claude", session);
        store.record_session_name(&event, title, PATIENCE).unwrap();
    };
    thread::scope(|scope| {
        for n in 0..20 {
            let name = &name;
            scope.spawn(move || name(&format!("s{n}"), "one of many"));
        }
    });
    assert_eq!(store.session_names().unwrap().len(), 20);
    for n in 20..NAMES {
        name(&format!("s{n}"), "later");
    }
    // The one that was longest without a prompt goes, and not the one that was named first.
    name("s0", "one of many");
    name("new", "the last");
    let names = store.session_names().unwrap();
    assert_eq!(names.len(), NAMES);
    let has = |session: &str| names.iter().any(|known| known.session == session);
    assert!(has("s0") && has("new"));
    // An ID that no agent has, and one that has to be forgotten.
    name(&"s".repeat(LONGEST_SESSION + 1), "long");
    name("s0", "");
    let names = store.session_names().unwrap();
    assert_eq!(names.len(), NAMES - 1);
    assert_eq!(names.last().unwrap().name, "the last");
}

#[test]
fn concurrent_first_runs_agree_on_the_device_and_keep_every_line() {
    let (_dir, store) = store();
    let ids: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = (0..8)
            .map(|run| {
                let store = &store;
                scope.spawn(move || {
                    let device = store.device().unwrap();
                    for n in 0..25 {
                        let event = event(&device, &format!("{run}-{n}"), Kind::Working);
                        store.append(&event).unwrap();
                    }
                    device
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert!(ids.iter().all(|id| *id == ids[0]));
    let mut reader = store.reader();
    reader.poll();
    assert_eq!(reader.logs()[&ids[0]].len(), 200);
    // The ID, the logs and their lock.
    assert_eq!(fs::read_dir(&store.home).unwrap().count(), 3);
}

/// Each of these would be read whole by every command that needs it.
#[test]
fn a_file_that_is_longer_than_buddy_writes_counts_as_damaged_and_is_filled_again() {
    let (_dir, store) = store();
    let device = store.device().unwrap();
    // Without the limit, what stands at the start would count.
    let too_long = |file: &Path, start: &str| {
        let mut text = start.as_bytes().to_vec();
        text.resize(LONGEST_OWN as usize + 1, b' ');
        fs::write(file, &text).unwrap();
        text.pop();
        text
    };
    let name = r#"[{"host":"claude","session":"s1","name":"login"}]"#;
    let fits = too_long(&store.session_names_file(), name);
    assert!(store.session_names().unwrap().is_empty());
    fs::write(store.session_names_file(), fits).unwrap();
    assert_eq!(store.session_names().unwrap().len(), 1);
    too_long(&store.session_names_file(), name);
    let event = of("claude", "s2");
    store
        .record_session_name(&event, "search", PATIENCE)
        .unwrap();
    assert_eq!(store.session_names().unwrap().len(), 1);

    let fits = too_long(&store.waiting_plans_file(), r#"["1"]"#);
    assert!(!store.is_waiting_plan("1"));
    fs::write(store.waiting_plans_file(), fits).unwrap();
    assert!(store.is_waiting_plan("1"));
    too_long(&store.waiting_plans_file(), r#"["1"]"#);
    store.record_waiting_plan("2", PATIENCE).unwrap();
    assert!(store.is_waiting_plan("2") && !store.is_waiting_plan("1"));

    let panes = store.home.join("panes.json");
    let console = r#"[{"host":"claude","session":"s1","terminal":"console","process":1,"born":1}]"#;
    let fits = too_long(&panes, console);
    assert!(store.pane("claude", "s1").is_none());
    fs::write(&panes, fits).unwrap();
    assert!(store.pane("claude", "s1").is_some());
    too_long(&panes, console);
    let event = Event {
        device: device.clone(),
        ..of("claude", "s2")
    };
    let written = store.append(&event).unwrap();
    let pane = Some(Pane::Console {
        process: 2,
        born: 2,
    });
    assert!(store.record_pane(&written, pane, PATIENCE).unwrap());
    assert!(store.pane("claude", "s2").is_some() && store.pane("claude", "s1").is_none());

    // What these mean when they are damaged is up to those who ask.
    for (file, read) in [
        (store.sync_file(), Store::sync_setup as fn(&Store) -> _),
        (store.sync_status_file(), Store::sync_status),
        (store.rewritten_logs_file(), Store::rewritten_logs),
        (store.usage_file(), Store::usage),
    ] {
        let fits = too_long(&file, "{}");
        assert_eq!(read(&store).unwrap(), Some(Vec::new()));
        fs::write(&file, &fits).unwrap();
        assert_eq!(read(&store).unwrap(), Some(fits));
        fs::remove_file(&file).unwrap();
        assert_eq!(read(&store).unwrap(), None);
    }
    too_long(&store.home.join("device-id"), &device);
    assert_eq!(store.known_device(), None);
    let error = store.device().unwrap_err();
    assert_eq!(error.to_string(), "device-id is not a UUID");
}
