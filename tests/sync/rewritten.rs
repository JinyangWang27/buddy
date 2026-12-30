//! Logs of other devices that were rewritten, and how they are reported.

use std::fs;

use serde_json::{Value, json};

use super::world::{Device, World, line};
#[cfg(unix)]
use super::world::{OTHER, modes, with_news};

const REWRITTEN: &str = "rewritten-logs.json";

#[test]
fn a_rewritten_log_is_taken_in_and_reported_once_where_it_arrives() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ok(&["device-name", "laptop"]);
    a.ask("one");
    a.ask("two");
    let two = a.log(&a.id()).unwrap();
    // A turn of a minute, so that there is XP.
    let turn = [("working", 60_000), ("finished", 120_000)].map(|(kind, at)| {
        let mut event: Value = serde_json::from_str(&line(&a.id(), kind)).unwrap();
        (event["kind"], event["at"]) = (json!(kind), json!(at));
        event["device_label"] = json!("laptop");
        format!("{event}\n")
    });
    fs::write(a.log_path(&a.id()), two + &turn.concat()).unwrap();
    a.set_up();
    b.set_up();
    let log = a.log(&a.id()).unwrap();
    let (one, two) = log.split_at(log.find('\n').unwrap() + 1);
    let slipped_in = line(&a.id(), "slipped-in").replace("desk", "laptop");
    a.rewrite(&(one.replace("needs_you", "working") + &slipped_in + two));

    let said =
        "Received the log of 1 other device, 1 changed. This device has no events to send yet.\n";
    assert_eq!(b.ok(&["sync"]), said);
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
    let finding = "\nThe log of laptop no longer begins with the events this device had seen, noticed just now: \
                   1 event changed, 1 inserted\n\
                   Likely causes: you ran `buddy sync keep` on that device, or deleted its branch, the repository went back or you set up \
                   an older one, or somebody wrote the branch by hand.\n\
                   If you did not want this, do not run `buddy sync restore` on that device, even if Buddy \
                   suggests it there: its own log would take over the changes. If its own log is right, run \
                   `buddy sync keep` there.\n";
    let (there, here) = (a.ok(&["status"]), b.ok(&["status"]));
    // The events count as on the device that wrote them, which has nothing to report.
    assert_eq!(here.strip_suffix(finding), there.strip_suffix('\n'));
    let mut found = b.rewritten();
    assert!(found[0]["noticed_at"].take().is_u64());
    let expected = json!([{
        "device": a.id(), "name": "laptop", "noticed_at": null,
        "gone": 0, "changed": 1, "moved": 0, "inserted": 1,
    }]);
    assert_eq!(json!(found), expected);
    let level = b.ok(&["level", "--json"]);
    assert_eq!(level, a.ok(&["level", "--json"]));
    let level: Value = serde_json::from_str(&level).unwrap();
    assert_ne!(level["xp"], 0);
    assert_eq!(a.rewritten(), [] as [Value; 0]);
    assert!(!a.home.join(REWRITTEN).exists());
    // Sync only points to it, and that is no fault.
    let hint = "\nThe log of at least one other device was rewritten, see `buddy status`.\n";
    assert!(b.ok(&["sync", "status"]).ends_with(hint));
    assert!(!a.ok(&["sync", "status"]).contains("rewritten"));

    // The same log again is nothing new, nor is one that goes on from there.
    b.ok(&["sync"]);
    a.ask("three");
    a.ok(&["sync"]);
    b.ask("here");
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 1);
    // The record stays on the device, also without sync.
    for branch in [a.branch(), b.branch()] {
        let names = world.on_remote(&["ls-tree", "-r", "--name-only", &branch], b"");
        assert_eq!(names, "events.jsonl");
    }
    assert!(!world.holds(&b, "slipped-in"));
    #[cfg(unix)]
    {
        let modes = modes(&b.home);
        let record = modes.iter().find(|(path, ..)| path.ends_with(REWRITTEN));
        assert_eq!(record.unwrap().2, 0o600);
    }
    b.ok(&["sync", "off"]);
    b.set_up();
    assert_eq!(b.rewritten().len(), 1);

    // Another rewrite is another finding.
    a.rewrite(two);
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 2);
    let status = b.ok(&["status"]);
    assert!(
        status.contains(
            "noticed 2 times, last just now: 3 events gone (all are in `buddy status --json`)\n"
        ),
        "{status}"
    );
}

#[test]
fn a_repository_that_went_back_is_reported_and_its_way_forward_is_not() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    let old = world.tip(&a);
    a.ask("two");
    a.ok(&["sync"]);
    b.set_up();
    let branch = format!("refs/heads/{}", a.branch());
    world.on_remote(&["update-ref", &branch, &old], b"");
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 1);
    assert_eq!(b.rewritten()[0]["gone"], 1);
    assert!(a.ok(&["sync"]).contains("log was sent"));
    b.ok(&["sync"]);
    assert_eq!(b.events(&a.id()).len(), 2);
    assert_eq!(b.rewritten().len(), 1);
}

#[test]
fn what_is_no_edit_is_not_reported() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.set_up();
    let own = a.log_path(&a.id());
    let log = || a.log(&a.id()).unwrap();
    let add = |text: &str| fs::write(&own, log() + text).unwrap();
    // Each time, something new arrives and all of it is there.
    let arrives = |what: &str| {
        a.ask(what);
        assert!(a.ok(&["sync"]).contains("log was sent"), "{what}");
        assert!(b.ok(&["sync"]).contains(", 1 changed."), "{what}");
        assert_eq!(b.rewritten(), [] as [Value; 0], "{what}");
        assert!(!b.home.join(REWRITTEN).exists(), "{what}");
        assert!(b.log(&a.id()).unwrap().contains(what));
    };
    arrives("growth");

    let first = log().split_inclusive('\n').next().unwrap().to_string();
    add(&first);
    arrives("a line twice");
    let whole = log();

    a.ok(&["device-name", "desk"]);
    arrives("a new name");

    add("{\"v\":1,\"id\":\"to");
    arrives("an interrupted write");
    add("{\"v\":1,\"id\":to}\n");
    arrives("a damaged line");
    fs::write(&own, log().replace("{\"v\":1,\"id\":to}\n", "")).unwrap();
    arrives("without the damaged line");

    // An older log, an edited one, and one with another order. Nothing of that is sent before the way out.
    let swapped = whole[first.len()..].to_string() + &first;
    for damaged in [first.clone(), whole.replace("growth", "edited"), swapped] {
        fs::write(&own, damaged).unwrap();
        a.ask("after the loss");
        a.held_back();
        b.ok(&["sync"]);
        a.ok(&["sync", "restore", "--yes"]);
        arrives("a restore");
    }

    let branch = format!("refs/heads/{}", a.branch());
    world.on_remote(&["update-ref", "-d", &branch], b"");
    b.ok(&["sync"]);
    arrives("a new branch");

    for device in [&a, &b] {
        device.ok(&["sync", "off"]);
    }
    a.ask("alone");
    for device in [&a, &b] {
        device.set_up();
    }
    arrives("sync off and on");

    // The copy that arrived was damaged, cut off or lost here.
    let copy = b.log_path(&a.id());
    let arrived = b.log(&a.id()).unwrap();
    let damaged = arrived.replacen("{\"", "{", 2);
    let cut = arrived[..arrived.len() / 2].to_string();
    for text in [damaged, cut, String::new(), "nonsense".into()] {
        fs::write(&copy, text).unwrap();
        arrives("a damaged copy");
    }
    fs::remove_file(&copy).unwrap();
    arrives("the first copy");
}

#[cfg(unix)]
#[test]
fn a_copy_that_could_not_be_read_is_replaced_without_a_report() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return;
    }
    let world = World::new();
    let a = with_news(&world);
    let path = a.log_path(OTHER);
    fs::write(&path, line(OTHER, "unknown")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    a.ok(&["sync"]);
    assert_eq!(a.events(OTHER).len(), 2);
    assert_eq!(a.rewritten(), [] as [Value; 0]);
}

/// Each of them sends only a log that begins with all that the repository holds. So a third device sees it grow.
#[test]
fn two_computers_with_one_device_id_are_not_reported() {
    let world = World::new();
    let (a, copy, witness) = (
        world.device("a"),
        world.device("copy"),
        world.device("witness"),
    );
    a.ask("web");
    a.set_up();
    witness.set_up();
    fs::create_dir_all(copy.home.join("events")).unwrap();
    for file in ["device-id", &format!("events/{}.jsonl", a.id())] {
        fs::copy(a.home.join(file), copy.home.join(file)).unwrap();
    }
    copy.ask("there");
    copy.set_up();
    witness.ok(&["sync"]);
    for (device, session) in [(&a, "here"), (&copy, "there again"), (&a, "here again")] {
        device.ask(session);
        device.held_back();
        device.ok(&["sync", "restore", "--yes"]);
        witness.ok(&["sync"]);
        assert!(witness.log(&a.id()).unwrap().contains(session));
    }
    assert_eq!(witness.rewritten(), [] as [Value; 0]);
}

#[test]
fn a_finding_stays_in_json_after_30_days_and_a_damaged_record_stops_nothing() {
    const DAY: u64 = 24 * 60 * 60_000;
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.set_up();
    a.rewrite(&line(&a.id(), "1"));
    b.ok(&["sync"]);
    let record = b.home.join(REWRITTEN);
    let mut findings: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let noticed = findings[0]["noticed_at"].as_u64().unwrap();
    for (days, is_shown) in [(29, true), (30, false)] {
        findings[0]["noticed_at"] = json!(noticed - days * DAY);
        // What the file holds may control no terminal.
        findings[0]["name"] = json!("lap\u{1b}\u{202e}top");
        fs::write(&record, findings.to_string()).unwrap();
        let status = b.ok(&["status"]);
        assert_eq!(status.contains("noticed 29 days ago"), is_shown, "{status}");
        assert_eq!(status.contains("The log of lap??top"), is_shown, "{status}");
        assert_eq!(b.rewritten().len(), 1);
        assert_eq!(b.rewritten()[0]["name"], "lap??top");
    }

    fs::write(&record, "[{\"device\":").unwrap();
    assert_eq!(b.rewritten(), [] as [Value; 0]);
    assert!(!b.ok(&["status"]).contains("no longer begins"));
    a.rewrite(&line(&a.id(), "2"));
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 1);

    // One that cannot be read is not replaced, and the log arrives all the same.
    #[cfg(unix)]
    if !rustix::process::geteuid().is_root() {
        use std::os::unix::fs::PermissionsExt;
        let set = |mode| fs::set_permissions(&record, fs::Permissions::from_mode(mode)).unwrap();
        let before = fs::read(&record).unwrap();
        set(0o000);
        a.rewrite(&line(&a.id(), "unnoted"));
        assert!(b.ok(&["sync"]).contains(", 1 changed."));
        assert_eq!(b.rewritten(), [] as [Value; 0]);
        b.ok(&["sync", "status"]);
        set(0o600);
        assert_eq!(fs::read(&record).unwrap(), before);
    }

    // Without a place for the record, the log arrives all the same.
    fs::remove_file(&record).unwrap();
    fs::create_dir(&record).unwrap();
    a.rewrite(&line(&a.id(), "3"));
    assert!(b.ok(&["sync"]).contains(", 1 changed."));
    assert_eq!(b.events(&a.id())[0]["id"], "3");
    assert_eq!(b.rewritten(), [] as [Value; 0]);
}

/// What the docs say about a branch that somebody wrote by hand. The device it belongs to suggests a restore,
/// and that would make the forgery its own.
#[test]
fn a_forged_branch_is_undone_by_deleting_or_replacing_it_also_after_a_restore() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.ask("two");
    a.set_up();
    b.set_up();
    let (genuine, own) = (a.log(&a.id()).unwrap(), a.log_path(&a.id()));
    let forge = || {
        let forged = genuine.replacen("needs_you", "working", 1);
        world.plant(&a.branch(), "events.jsonl", forged.as_bytes());
    };
    let delete = || {
        let remote = world.remote();
        let remote = remote.to_str().unwrap();
        world.git(
            &[
                "-C",
                remote,
                "push",
                "--quiet",
                remote,
                "--delete",
                &a.branch(),
            ],
            b"",
        );
    };
    let is_forged = |device: &Device| device.log(&a.id()).unwrap().contains("working");

    forge();
    b.ok(&["sync"]);
    assert_eq!(b.rewritten()[0]["changed"], 1);
    a.held_back();
    delete();
    assert!(a.ok(&["sync"]).contains("log was sent"));
    a.ok(&["sync", "status"]);
    b.ok(&["sync"]);
    assert!(!is_forged(&a) && !is_forged(&b));
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
    assert_eq!(b.rewritten().len(), 2);

    // Who followed the suggestion has the log from before.
    forge();
    b.ok(&["sync"]);
    a.held_back();
    a.ok(&["sync", "restore", "--yes"]);
    assert!(is_forged(&a));
    fs::copy(a.home.join("log-before-restore.jsonl"), &own).unwrap();
    a.held_back();
    a.ok(&["sync", "keep", "--yes"]);
    b.ok(&["sync"]);
    assert_eq!(a.log(&a.id()).unwrap(), genuine);
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
}
