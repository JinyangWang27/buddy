//! What the commands say if the log here and the copy in the repository differ.

use std::fs;

use serde_json::{Value, json};

use super::world::{Device, LACKS, NOT_OURS, World, line};

#[test]
fn a_copy_that_somebody_changed_is_not_taken_for_a_loss() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let (one, two) = genuine.split_at(genuine.find('\n').unwrap() + 1);
    let added = line(&a.id(), "forged");
    for (forged, difference, counts) in [
        (
            format!("{genuine}{added}"),
            json!(["lacks", false, 1, 0, 0, 0]),
            "1 event only there",
        ),
        (
            format!("{}{added}{two}", one.replace("needs_you", "working")),
            json!(["differs", false, 1, 1, 0, 0]),
            "1 event with other content, 1 only there",
        ),
        (
            format!("{two}{one}"),
            json!(["differs", false, 0, 0, 1, 0]),
            "1 event in another place",
        ),
        (
            two.to_string(),
            json!(["differs", false, 0, 0, 0, 1]),
            "1 event only here among the others",
        ),
    ] {
        a.forge(&forged);
        let why = a.why();
        assert!(why.starts_with(&format!("{NOT_OURS}{counts}. ")), "{why}");
        assert!(why.contains(&format!("changed the branch {}. ", a.branch())));
        assert!(why.contains("`buddy sync restore`") && why.contains("`buddy sync keep`"));
        assert_eq!(a.difference(), difference);
        // Without a Buddy, it may be there.
        let maybe = format!("the sync repository may hold your Buddy: {why}");
        let status = a.ok(&["status"]);
        assert!(
            status.starts_with(&format!("No Buddy here, but {maybe}.\n")),
            "{status}"
        );
        assert_eq!(status.matches("Possible causes").count(), 1);
        for (command, what) in [("hatch", "Kiki"), ("rename", "Kiki"), ("species", "ember")] {
            let output = a.run(&[command, what]);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            let errors = String::from_utf8(output.stderr).unwrap();
            assert_eq!(errors, format!("buddy {command}: {maybe}\n"));
        }
        // The way out keeps the log as it is.
        a.delete_branch();
        assert!(a.ok(&["sync"]).contains("log was sent"));
        a.ok(&["sync", "status"]);
        assert_eq!(a.difference(), Value::Null);
        assert_eq!(a.log(&a.id()).unwrap(), genuine);
    }

    // With a Buddy, the status says it too. A hook stays silent and sends nothing.
    a.ok(&["hatch", "Momo"]);
    a.settle();
    a.ok(&["sync"]);
    a.forge(&(a.log(&a.id()).unwrap() + &added));
    let tip = world.tip(&a);
    a.hook("three");
    a.settle();
    assert_eq!(world.tip(&a), tip);
    let why = a.why();
    let status = a.ok(&["status"]);
    assert!(status.starts_with("Momo the sprout\n"), "{status}");
    assert!(
        status.ends_with(&format!("\nThis device's log cannot be sent: {why}.\n")),
        "{status}"
    );
}

#[test]
fn what_happened_to_the_log_here_is_told_as_that() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.ask("one");
    a.ask("two");
    a.set_up();
    let whole = a.log(&a.id()).unwrap();
    let path = a.log_path(&a.id());

    fs::write(&path, whole.replace("\"one\"", "\"eins\"")).unwrap();
    let why = a.why();
    let start = "the log here was changed since this device sent it: 1 event with other content. `buddy sync restore`";
    assert!(why.starts_with(start), "{why}");
    assert_eq!(a.difference(), json!(["differs", true, 0, 1, 0, 0]));
    assert!(a.ok(&["status"]).contains(&why));
    a.ok(&["sync", "restore", "--yes"]);
    assert_eq!(a.difference(), Value::Null);

    // A loss is told as before, also if new events came since.
    let first = whole.split_inclusive('\n').next().unwrap();
    fs::write(&path, first).unwrap();
    // No sync has noticed yet.
    assert_eq!(a.difference(), json!(["lacks", null, 0, 0, 0, 0]));
    a.ask("late");
    let why = a.why();
    assert_eq!(
        why,
        format!("the repository holds 2 events {LACKS} them back with `buddy sync restore`")
    );
    assert_eq!(a.difference(), json!(["lacks", true, 2, 0, 0, 0]));
    assert!(!a.ok(&["status"]).contains("not sent"));
    // What the user puts right is right at once, but only a sync sends it.
    let short = a.log(&a.id()).unwrap();
    fs::write(&path, &whole).unwrap();
    assert_eq!(a.difference(), Value::Null);
    let status = a.ok(&["sync", "status"]);
    assert!(
        status.contains("not sent, but it changed since"),
        "{status}"
    );
    fs::write(&path, short).unwrap();
    a.ok(&["sync", "restore"]);
    assert_eq!(a.events(&a.id()).len(), 4);
    a.ok(&["sync", "status"]);
}

/// Readers count an event once, so a line that repeats one is neither a loss nor a change.
#[test]
fn lines_that_only_repeat_an_event_are_not_taken_for_a_loss() {
    const REPEATS: &str =
        "the log here has every event of the repository's copy, but some are not there equally";
    for is_repeated_here in [true, false] {
        let world = World::new();
        let (a, b) = (world.device("a"), world.device("b"));
        a.ask("one");
        a.ask("two");
        let path = a.log_path(&a.id());
        let once = a.log(&a.id()).unwrap();
        let first = once.split_inclusive('\n').next().unwrap();
        // The second line with that ID says something else, and nobody counts that either.
        let twice = first.to_string() + &first.replace("needs_you", "working") + &once;
        let (here, there) = match is_repeated_here {
            true => (&twice, &once),
            false => (&once, &twice),
        };
        fs::write(&path, there).unwrap();
        a.set_up();
        b.set_up();
        let seen = |device: &Device| (device.bottles(), device.ok(&["level"]));
        let before = (seen(&a), seen(&b));

        fs::write(&path, here).unwrap();
        // Also before a sync noticed.
        assert_eq!(a.difference(), json!(["repeats", null, 0, 0, 0, 0]));
        a.ask("late");
        let tip = world.tip(&a);
        let why = a.why();
        assert!(why.starts_with(REPEATS), "{why}");
        assert_eq!(world.tip(&a), tip);
        assert_eq!(a.difference(), json!(["repeats", true, 0, 0, 0, 0]));
        let status = a.ok(&["status"]);
        assert!(status.starts_with("No Buddy yet."), "{status}");
        assert!(status.contains(&why), "{status}");

        // A loss after that is one at once, and also for the next sync.
        let whole = a.log(&a.id()).unwrap();
        fs::write(&path, format!("{first}{first}{first}")).unwrap();
        assert_eq!(a.difference(), json!(["lacks", true, 0, 0, 0, 0]));
        let refused = a.run(&["hatch", "Momo"]);
        assert_eq!(refused.status.code(), Some(1));
        assert!(
            String::from_utf8(refused.stderr)
                .unwrap()
                .contains("log lacks events")
        );
        assert!(a.why().contains("holds 1 event of this device"));
        assert_eq!(a.difference(), json!(["lacks", true, 1, 0, 0, 0]));
        fs::write(&path, &whole).unwrap();
        assert!(a.why().starts_with(REPEATS));

        // Without the ID, nothing tells that all events are here, also if none was ever sent.
        let id = a.id();
        let mut record = a.record();
        (record["sent"], record["seen"]) = (json!(0), Value::Null);
        fs::write(a.home.join("sync-status.json"), record.to_string()).unwrap();
        fs::remove_file(a.home.join("device-id")).unwrap();
        assert_eq!(a.difference()[0], "unknown");
        assert!(a.ok(&["status"]).contains("the ID of this device is gone"));
        fs::write(a.home.join("device-id"), id).unwrap();

        // The way out takes the lines of the copy, keeps what is new, and the next events leave again.
        let late = whole.split_inclusive('\n').next_back().unwrap();
        let counted = seen(&a);
        a.ok(&["sync", "restore"]);
        assert_eq!(
            a.log(&a.id()).unwrap().lines().count(),
            there.lines().count() + 1
        );
        assert!(a.log(&a.id()).unwrap().ends_with(late));
        assert_eq!(seen(&a), counted);
        assert_eq!(a.difference(), Value::Null);
        assert_eq!(seen(&b), before.1);
        a.ask("later");
        assert!(a.ok(&["sync"]).contains("log was sent"));
        b.ok(&["sync"]);
        assert_eq!(b.rewritten(), [] as [Value; 0]);
        assert_eq!(b.events(&a.id()).len(), a.events(&a.id()).len());

        // No Buddy can be missing, so one may hatch.
        let log = a.log(&a.id()).unwrap();
        fs::write(&path, first.to_string() + &log).unwrap();
        assert!(a.why().starts_with(REPEATS));
        a.ok(&["hatch", "Momo"]);
        a.settle();

        // Somebody else repeated a line there. That is still not the copy from here.
        a.ok(&["sync", "restore"]);
        a.forge(&(first.to_string() + &a.log(&a.id()).unwrap()));
        let why = a.why();
        let counts = "the same events, but some not equally often. Possible causes: ";
        assert!(why.starts_with(&format!("{NOT_OURS}{counts}")), "{why}");
        assert_eq!(a.difference(), json!(["repeats", false, 0, 0, 0, 0]));
    }
}

/// The first sync after an update knows no mark, and must not suspect anybody.
#[test]
fn after_an_update_a_loss_is_a_loss() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let update = |is_held_back: bool| {
        let new = a.record();
        let old: serde_json::Map<String, Value> = [
            "attempt", "success", "failures", "failed", "error", "sent", "kept_out",
        ]
        .into_iter()
        .map(|name| (name.to_string(), new[name].clone()))
        .chain([("is_held_back".to_string(), json!(is_held_back))])
        .collect();
        fs::write(a.home.join("sync-status.json"), json!(old).to_string()).unwrap();
    };
    let path = a.log_path(&a.id());
    let whole = a.log(&a.id()).unwrap();
    update(false);
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    assert!(a.record()["mark"].is_string());

    update(false);
    fs::write(&path, whole.split_inclusive('\n').next().unwrap()).unwrap();
    assert!(a.why().contains(LACKS));
    assert_eq!(a.difference(), json!(["lacks", null, 1, 0, 0, 0]));
    // What the old one held back.
    update(true);
    assert_eq!(a.difference(), json!(["unknown", null, 0, 0, 0, 0]));
    let status = String::from_utf8(a.run(&["sync", "status"]).stdout).unwrap();
    assert!(
        status.contains("not sent: the log here may lack events") && !status.contains("restore"),
        "{status}"
    );
    // One that did not notice yet. The line may have repeated an event.
    update(false);
    assert_eq!(a.difference()[0], "unknown");
    a.ok(&["sync", "restore"]);
    assert_eq!(a.log(&a.id()).unwrap().lines().count(), 2);
    // From here on, it knows.
    a.forge(&(whole.clone() + &line(&a.id(), "forged")));
    assert!(a.why().starts_with(NOT_OURS));

    // Without a mark, a copy that differs is no loss either, and nobody is suspected of having sent it.
    update(false);
    a.forge(&whole.replacen("needs_you", "working", 1));
    let why = a.why();
    assert!(why.starts_with(
        "the repository's copy of this device's log differs from the log here: 1 event with"
    ));
    assert!(why.contains("the log here was edited"));
}

#[test]
fn ordinary_use_never_looks_like_a_changed_copy() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.ask("there");
    b.set_up();
    let path = a.log_path(&a.id());
    // Each time, a loss is a loss, and what was known of the copy is right.
    let loses = |what: &str| {
        let whole = fs::read(&path).unwrap();
        fs::write(&path, "").unwrap();
        a.ask(what);
        let why = a.why();
        assert!(why.contains(LACKS), "{what}: {why}");
        assert_ne!(a.difference()[1], false, "{what}");
        a.ok(&["sync", "restore"]);
        assert!(fs::read(&path).unwrap().len() > whole.len());
        a.ok(&["sync", "status"]);
        b.ok(&["sync"]);
    };
    loses("a loss");
    a.ask("two");
    b.ask("there");
    for device in [&a, &b, &a] {
        device.ok(&["sync"]);
    }
    loses("growth");
    a.ok(&["device-name", "desk"]);
    a.ok(&["sync"]);
    loses("a new name");
    a.ok(&["device-name", "laptop"]);
    loses("a new name that was not sent");
    a.hook("by itself");
    a.settle();
    loses("a sync by itself");
    a.ok(&["sync", "off"]);
    a.set_up();
    loses("sync off and on");
    // The same address again, as `docs/recovery.md` advises for a damaged local repository.
    a.set_up();
    loses("the same address");
    let second = world.repository("second.git");
    a.ok(&["sync", "git", second.to_str().unwrap()]);
    a.ask("elsewhere");
    a.ok(&["sync"]);
    // The first one holds an older copy.
    a.set_up();
    loses("another address and back");
    a.delete_branch();
    a.ok(&["sync"]);
    loses("a new branch");
}

/// The ways in `docs/recovery.md` for a data directory that is gone or came from a backup.
#[test]
fn a_data_directory_that_is_gone_or_from_a_backup_gets_its_events_back() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.set_up();
    let backup = world.device("backup");
    fs::create_dir_all(backup.home.join("events")).unwrap();
    let log = format!("events/{}.jsonl", a.id());
    for file in ["device-id", "sync.json", "sync-status.json", &log] {
        fs::copy(a.home.join(file), backup.home.join(file)).unwrap();
    }
    a.ask("since");
    a.ok(&["sync"]);
    let whole = a.events(&a.id());

    // All of it is gone. This is a new device then, and nothing is held back.
    let new = world.device("new");
    let said = new.set_up();
    assert!(said.contains("1 changed"), "{said}");
    assert!(new.ok(&["status"]).starts_with("Momo the sprout"));
    assert_eq!(new.difference(), Value::Null);
    new.ask("new");
    new.ok(&["sync"]);

    // Only the logs are gone.
    fs::remove_dir_all(a.home.join("events")).unwrap();
    assert!(a.why().contains(LACKS));
    a.ok(&["sync", "restore"]);
    assert_eq!(a.events(&a.id()), whole);

    // All of it came from a backup. It was another data directory that sent the copy, and that is named.
    let why = backup.why();
    assert!(why.starts_with(NOT_OURS) && why.contains("backup"), "{why}");
    backup.ok(&["sync", "restore", "--yes"]);
    assert_eq!(backup.events(&a.id()), whole);
    backup.ask("later");
    backup.ok(&["sync"]);

    // The same, but without what the last syncs knew.
    fs::write(backup.log_path(&a.id()), "").unwrap();
    backup.set_up_again();
    assert!(backup.why().contains(LACKS));
    backup.ok(&["sync", "restore"]);
}

#[test]
fn two_computers_with_one_device_id_learn_of_each_other_and_none_is_stuck() {
    let world = World::new();
    let (a, copy) = (world.device("a"), world.device("copy"));
    a.ask("web");
    a.set_up();
    fs::create_dir_all(copy.home.join("events")).unwrap();
    let log = format!("events/{}.jsonl", a.id());
    for file in ["device-id", "sync.json", "sync-status.json", &log] {
        fs::copy(a.home.join(file), copy.home.join(file)).unwrap();
    }
    // The first one that has something new sends it as before.
    copy.ask("there");
    copy.ok(&["sync"]);
    for (n, (device, session)) in [(&a, "here"), (&copy, "there again"), (&a, "here again")]
        .into_iter()
        .enumerate()
    {
        device.ask(session);
        let tip = world.tip(&a);
        let why = device.why();
        assert!(why.starts_with(NOT_OURS), "{why}");
        assert!(why.contains("a second computer uses the same device ID"));
        // Nothing happens by itself however often it is tried.
        device.why();
        assert_eq!(world.tip(&a), tip);
        device.ok(&["sync", "restore", "--yes"]);
        assert_eq!(device.sessions().len(), 3 + n);
        device.ok(&["sync", "status"]);
    }
    // Once the other one has started over, nobody is in the way.
    fs::remove_dir_all(&copy.home).unwrap();
    copy.set_up();
    for device in [&a, &copy, &a] {
        device.ask("alone");
        device.ok(&["sync"]);
    }
}
