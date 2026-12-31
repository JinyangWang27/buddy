//! What leaves a device, what arrives on the others, and what is refused.

use std::collections::BTreeMap;
use std::fs;
#[cfg(unix)]
use std::process::Output;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::value::RawValue;
use serde_json::{Value, json};

use super::world::{Device, OTHER, THIRD, World, failure, files, line, output, parsed, with_news};
#[cfg(unix)]
use super::world::{Git, modes, script, spawn, wait_until};

/// What `buddy status` says about the only log it cannot read.
fn gap(device: &Device) -> String {
    let output = device.run(&["status"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    let gap = errors.strip_prefix("buddy status: incomplete, ").unwrap();
    assert_eq!(gap.lines().count(), 1, "{gap}");
    gap.trim_end().into()
}

#[test]
fn a_bottle_reaches_the_other_device_and_opening_it_there_clears_it_here() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("web");
    let said = a.set_up();
    let sent = "Received the logs of 0 other devices, 0 changed. This device's log was sent.\n";
    assert_eq!(said, sent);
    let said = b.set_up();
    assert!(said.starts_with("Received the log of 1 other device, 1 changed."));
    assert!(said.contains("no events to send"), "{said}");
    let name = format!("device-{}", &a.id()[..4]);
    let bottles = b.bottles();
    assert!(
        bottles.contains("web") && bottles.contains(&name),
        "{bottles}"
    );
    assert_eq!(b.events(&a.id()), a.events(&a.id()));

    let answer: Value = serde_json::from_str(&b.ok(&["open"])).unwrap();
    assert_eq!(answer["type"], "opened");
    assert_eq!(answer["jump"], "elsewhere");
    assert!(a.bottles().contains("web"));
    b.ok(&["sync"]);
    a.ok(&["sync"]);
    assert!(!a.bottles().contains("web"));
    assert_eq!(files(&a.home.join("events")).len(), 2);
}

#[test]
fn two_devices_agree_on_the_earlier_buddy_after_a_sync() {
    let world = World::new();
    let (a, b, c) = (world.device("a"), world.device("b"), world.device("c"));
    let buddy = |device: &Device| -> Value {
        let answer: Value = serde_json::from_str(&device.ok(&["status", "--json"])).unwrap();
        answer["buddy"].clone()
    };
    a.ok(&["hatch", "Early", "--species", "pebble"]);
    // The next one hatches later by the clock too.
    thread::sleep(Duration::from_millis(5));
    b.ok(&["hatch", "Late"]);
    let mut early = buddy(&a);
    assert_eq!(buddy(&b)["name"], "Late");

    a.set_up();
    b.set_up();
    a.ok(&["sync"]);
    // The later hatch is on both devices and counts for nothing.
    assert_eq!(a.events(&b.id())[0]["name"], "Late");
    for device in [&a, &b] {
        assert_eq!(buddy(device), early);
    }

    // A device that never hatched one has it too, and hatching there writes nothing.
    c.set_up();
    assert_eq!(buddy(&c), early);
    let said = c.ok(&["hatch", "Third"]);
    assert!(
        said.starts_with("Early the pebble is already here"),
        "{said}"
    );
    assert!(c.log(&c.id()).is_none());

    // The device appears under its new name everywhere, and nothing else changes.
    a.ok(&["device-name", "studio"]);
    a.ok(&["sync"]);
    b.ok(&["sync"]);
    early["hatched_on"] = "studio".into();
    assert_eq!(buddy(&a), early);
    assert_eq!(buddy(&b), early);
}

#[test]
fn a_rename_reaches_every_device_and_the_later_one_counts() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    let name = |device: &Device| -> Value {
        let answer: Value = serde_json::from_str(&device.ok(&["status", "--json"])).unwrap();
        answer["buddy"]["name"].clone()
    };
    a.ok(&["hatch", "Momo"]);
    a.set_up();
    b.set_up();
    // On two devices before the next sync.
    a.ok(&["rename", "First"]);
    thread::sleep(Duration::from_millis(5));
    b.ok(&["rename", "Second"]);
    for device in [&a, &b, &a] {
        device.ok(&["sync"]);
    }
    assert_eq!((name(&a), name(&b)), ("Second".into(), "Second".into()));
}

#[test]
fn a_change_of_species_reaches_every_device_and_the_first_one_counts() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    let species = |device: &Device| -> Value {
        let answer: Value = serde_json::from_str(&device.ok(&["status", "--json"])).unwrap();
        answer["buddy"]["species"].clone()
    };
    a.ok(&["hatch", "Momo"]);
    a.grow();
    a.set_up();
    b.set_up();
    // On two devices before the next sync.
    a.ok(&["species", "dragon", "--yes"]);
    thread::sleep(Duration::from_millis(5));
    b.ok(&["species", "ember", "--yes"]);
    assert_eq!(
        (species(&a), species(&b)),
        ("dragon".into(), "ember".into())
    );
    for device in [&a, &b, &a] {
        device.ok(&["sync"]);
    }
    assert_eq!(
        (species(&a), species(&b)),
        ("dragon".into(), "dragon".into())
    );
}

#[test]
fn two_devices_that_both_evolve_have_one_evolution_after_a_sync() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    let status = |device: &Device| -> Value {
        serde_json::from_str(&device.ok(&["status", "--json"])).unwrap()
    };
    a.ok(&["hatch", "Momo"]);
    a.grow();
    a.set_up();
    b.set_up();
    // On two devices before the next sync.
    for device in [&a, &b] {
        assert_eq!(status(device)["forms"]["drawn"], "hatchling");
        device.ok(&["evolve"]);
    }
    for device in [&a, &b, &a, &b] {
        device.ok(&["sync"]);
    }
    for device in [&a, &b] {
        // Both events are there and are one evolution.
        for log in [&a, &b] {
            let events = device.events(&log.id());
            let count = events.iter().filter(|e| e["kind"] == "evolved").count();
            assert_eq!(count, 1);
        }
        let status = status(device);
        assert_eq!(status["forms"]["drawn"], "evolved");
        assert_eq!(status["forms"]["ready"].as_array().unwrap().len(), 0);
        assert_eq!(status.get("rewritten_logs"), None);
        assert_eq!(status.get("lost_events"), None);
    }
}

/// The first change would count again once it is back, and a second one for nothing.
#[test]
fn a_change_of_species_that_got_lost_here_is_not_made_again() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.grow();
    let before = a.log(&a.id()).unwrap();
    a.set_up();
    a.ok(&["species", "dragon", "--yes"]);
    a.settle();
    a.ok(&["sync"]);
    // The log comes back from an older backup.
    fs::write(a.log_path(&a.id()), &before).unwrap();
    a.held_back();
    let why = "may have changed its species already: the repository holds 1 event of this device that its log \
               here lacks. Take it back with `buddy sync restore`";
    let output = a.run(&["species", "ember", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(errors, format!("buddy species: your Buddy {why}\n"));
    assert_eq!(a.ok(&["species"]), format!("Momo the sprout\nIt {why}\n"));
    assert!(!a.ok(&["status"]).contains("It can change"));
    assert_eq!(a.log(&a.id()).unwrap(), before);
    a.ok(&["sync", "restore"]);
    assert!(a.ok(&["status"]).starts_with("Momo the dragon\n"));
}

#[test]
fn what_leaves_has_the_current_name_a_fixed_identity_and_one_file() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    let id = a.id();
    #[cfg(unix)]
    let host = rustix::system::uname()
        .nodename()
        .to_string_lossy()
        .into_owned();
    #[cfg(not(unix))]
    let host = "old-host".to_string();
    // A line from before devices had names, with a field of a later version.
    let mut old: Value = serde_json::from_str(&line(&id, "old")).unwrap();
    old["device_label"] = json!(host);
    old["later"] = json!({"kept": true});
    let before = format!("{old}\n{}", a.log(&id).unwrap());
    fs::write(a.log_path(&id), &before).unwrap();
    a.ok(&["device-name", "desk"]);
    a.set_up();
    // The log on the device stays as it was.
    assert_eq!(a.log(&id).unwrap(), before);

    let branch = a.branch();
    assert_eq!(world.branches(), [branch.as_str(), "main"]);
    let sent = world.on_remote(&["show", &format!("{branch}:events.jsonl")], b"");
    let sent: Vec<Value> = sent
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|event| event["device_label"] == "desk"));
    assert_eq!(sent[0]["later"], old["later"]);
    let tree = world.on_remote(&["ls-tree", "-r", "--name-only", &branch], b"");
    assert_eq!(tree, "events.jsonl");
    let format = "--format=%an <%ae> %at %cn <%ce> %ct [%P]";
    let commit = world.on_remote(&["log", format, &branch], b"");
    let who = "Buddy <buddy@localhost> 946684800";
    assert_eq!(commit, format!("{who} {who} []"));

    // Every object the remote holds, reachable or not.
    let list = "--batch-check=%(objecttype) %(objectname)";
    let objects = world.on_remote(&["cat-file", "--batch-all-objects", list], b"");
    // Three for the log, and three for the branch that belongs to no device.
    assert_eq!(objects.lines().count(), 6, "{objects}");
    for object in objects.lines() {
        let (kind, name) = object.split_once(' ').unwrap();
        if kind != "tree" {
            let content = world.on_remote(&["cat-file", kind, name], b"");
            assert!(!content.contains(&host), "{kind} holds the host name");
        }
    }
}

#[test]
fn an_unchanged_log_is_not_pushed_and_a_changed_one_replaces_the_commit() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let commit = || world.on_remote(&["rev-parse", &a.branch()], b"");
    let first = commit();
    // A push would fail now.
    let reference = world.remote().join("refs/heads").join(a.branch());
    let lock = reference.with_extension("lock");
    fs::write(&lock, "").unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    assert_eq!(commit(), first);
    a.ask("api");
    assert!(a.fails(&["sync"]).contains("git push failed"));
    fs::remove_file(&lock).unwrap();
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_ne!(commit(), first);
    let count = world.on_remote(&["rev-list", "--count", &a.branch()], b"");
    assert_eq!(count, "1");
    // A branch that disappeared is sent again.
    world.on_remote(
        &["update-ref", "-d", &format!("refs/heads/{}", a.branch())],
        b"",
    );
    assert!(a.ok(&["sync"]).contains("log was sent"));
}

#[test]
fn received_logs_are_checked_and_never_replace_the_own_one() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let (id, own) = (a.id(), a.log(&a.id()));
    let good = line(OTHER, "1");
    let mixed = format!(
        "{good}{}nonsense\n{}",
        line(&id, "2"),
        line(OTHER, "3").trim_end()
    );
    world.plant(&format!("device/{OTHER}"), "events.jsonl", mixed.as_bytes());
    world.plant(&a.branch(), "events.jsonl", line(&id, "forged").as_bytes());
    world.plant("device/not-an-id", "events.jsonl", good.as_bytes());
    world.plant("main", "events.jsonl", good.as_bytes());
    assert!(
        a.held_back()
            .starts_with("Received the log of 1 other device, 1 changed.")
    );
    assert_eq!(a.log(&id), own);
    assert_eq!(a.log(OTHER), Some(good.clone()));
    assert_eq!(files(&a.home.join("events")).len(), 2);

    // The device is gone from the remote, its log stays.
    for branch in [&format!("device/{OTHER}"), &a.branch()] {
        world.on_remote(&["update-ref", "-d", &format!("refs/heads/{branch}")], b"");
    }
    assert!(
        a.ok(&["sync"])
            .starts_with("Received the logs of 0 other devices")
    );
    assert_eq!(a.log(OTHER), Some(good));
}

#[test]
fn a_log_that_is_too_large_or_missing_is_refused_without_stopping_the_rest() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    let large = "00000000-0000-4000-8000-00000000000c";
    let missing = "00000000-0000-4000-8000-00000000000d";
    let mut log = line(large, "1").into_bytes();
    log.resize(32 * 1024 * 1024 + 1, b'\n');
    world.plant(&format!("device/{large}"), "events.jsonl", &log);
    world.plant(&format!("device/{missing}"), "other.txt", b"x");
    let good = line(OTHER, "1");
    world.plant(&format!("device/{OTHER}"), "events.jsonl", good.as_bytes());
    let remote = world.remote();
    let output = a.run(&["sync", "git", remote.to_str().unwrap()]);
    assert!(output.status.success());
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(errors.lines().count(), 2, "{errors}");
    assert!(errors.contains(&format!("{large}: it is too large")));
    assert!(errors.contains(&format!("{missing}: its branch has no events.jsonl")));
    assert_eq!(a.log(OTHER), Some(good));
    assert_eq!(files(&a.home.join("events")).len(), 2);
}

#[cfg(unix)]
#[test]
fn a_copy_of_another_log_that_may_not_be_read_is_replaced() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return;
    }
    let world = World::new();
    let a = with_news(&world);
    fs::set_permissions(a.log_path(OTHER), fs::Permissions::from_mode(0o000)).unwrap();
    assert!(gap(&a).contains(OTHER));
    let said = "Received the logs of 2 other devices, 2 changed. This device's log was sent.\n";
    assert_eq!(a.ok(&["sync"]), said);
    assert!(world.holds(&a, "api"));
    for device in [OTHER, THIRD] {
        assert_eq!(a.events(device).len(), 2);
    }
    a.ok(&["sync", "status"]);
    assert!(a.run(&["status"]).status.success());
}

#[test]
fn what_is_in_the_way_of_another_log_stops_neither_the_rest_nor_the_own_one() {
    let world = World::new();
    let a = with_news(&world);
    fs::remove_file(a.log_path(OTHER)).unwrap();
    fs::create_dir(a.log_path(OTHER)).unwrap();
    // Both commands name the same fault in the same words.
    let gap = gap(&a);
    let output = a.run(&["sync"]);
    assert_eq!(output.status.code(), Some(1));
    let said = "Received the log of 1 other device, 1 changed. This device's log was sent.\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), said);
    let errors = String::from_utf8(output.stderr).unwrap();
    let expected = format!(
        "buddy sync: skipped the log of {OTHER}: {gap}\n\
         buddy sync: a fault on this device kept out at least one log\n"
    );
    assert_eq!(errors, expected);
    assert!(world.holds(&a, "api"));
    assert_eq!(a.events(THIRD).len(), 2);
    let names = files(&a.home.join("events"));
    assert!(names.iter().all(|name| !name.starts_with('.')), "{names:?}");

    // After a sync in the background, only the status can tell.
    let output = a.run(&["sync", "status"]);
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stdout).unwrap();
    let expected = format!("\nThe log of {OTHER} was skipped: {gap}\n");
    assert!(said.ends_with(&expected), "{said}");
    assert_eq!(a.record()["failures"], 0);

    // Without its branch there is nothing to skip.
    let branch = format!("refs/heads/device/{OTHER}");
    let tip = world.on_remote(&["rev-parse", &branch], b"");
    world.on_remote(&["update-ref", "-d", &branch], b"");
    a.ok(&["sync"]);
    assert!(!a.ok(&["sync", "status"]).contains("skipped"));
    world.on_remote(&["update-ref", &branch, &tip], b"");
    assert_eq!(a.run(&["sync"]).status.code(), Some(1));

    fs::remove_dir(a.log_path(OTHER)).unwrap();
    a.ok(&["sync"]);
    assert_eq!(a.events(OTHER).len(), 2);
    assert!(!a.ok(&["sync", "status"]).contains("skipped"));
}

/// Whatever ends a sync after the logs of others had their turn, both commands tell what was skipped.
#[cfg(unix)]
#[test]
fn what_was_skipped_is_told_also_if_the_own_log_does_not_leave() {
    use rustix::process::{Pid, Signal, kill_process};
    let world = World::new();
    let a = with_news(&world);
    fs::remove_file(a.log_path(OTHER)).unwrap();
    fs::create_dir(a.log_path(OTHER)).unwrap();
    let gap = gap(&a);
    let forget = || {
        let mut record = a.record();
        record["kept_out"] = json!([]);
        fs::write(a.home.join("sync-status.json"), record.to_string()).unwrap();
    };
    let tells = |output: Output, end: &str| {
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{errors}");
        let lines: Vec<&str> = errors.lines().collect();
        let skipped = format!("buddy sync: skipped the log of {OTHER}: {gap}");
        assert_eq!((lines.len(), lines[0]), (2, skipped.as_str()), "{errors}");
        assert!(lines[1].contains(end), "{errors}");
        let output = a.run(&["sync", "status"]);
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(
            said.contains(&format!("\nThe log of {OTHER} was skipped: {gap}\n")),
            "{said}"
        );
        forget();
        said
    };

    // The remote refuses the push.
    let hooks = world.remote().join("hooks");
    fs::create_dir_all(&hooks).unwrap();
    script(&hooks.join("pre-receive"), "exit 1");
    let said = tells(a.run(&["sync"]), "git push failed");
    assert!(said.contains("The latest attempt failed"), "{said}");

    // A signal comes during the push.
    let pushing = world.dir.path().join("pushing");
    let wait = format!("echo x > '{}'\nexec /bin/sleep 20", pushing.display());
    script(&hooks.join("pre-receive"), &wait);
    let child = spawn(&mut a.command(&["sync"]));
    wait_until("the push", || pushing.exists());
    kill_process(Pid::from_child(&child), Signal::TERM).unwrap();
    tells(child.wait_with_output().unwrap(), "stopped by a signal");
    fs::remove_file(hooks.join("pre-receive")).unwrap();

    // This device's log cannot be read.
    let (own, kept) = (a.log_path(&a.id()), a.home.join("kept"));
    fs::rename(&own, &kept).unwrap();
    fs::create_dir(&own).unwrap();
    tells(a.run(&["sync"]), "cannot read the event log");
    fs::remove_dir(&own).unwrap();
    fs::rename(&kept, &own).unwrap();

    // It lacks something.
    let away = line(&a.id(), "away");
    world.plant(&a.branch(), "events.jsonl", away.as_bytes());
    let said = tells(a.run(&["sync"]), "is not the one that was sent from here");
    assert!(said.contains("This device's log was not sent"), "{said}");
}

#[test]
fn failures_are_one_line_and_cost_nothing() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    let own = a.log(&a.id());
    let nowhere = world.dir.path().join("nowhere.git");
    let errors = a.fails(&["sync", "git", nowhere.to_str().unwrap()]);
    assert!(errors.contains("git fetch failed"), "{errors}");
    // It is remembered, so the next run tries again.
    assert!(a.fails(&["sync"]).contains("git fetch failed"));
    world.repository("nowhere.git");
    assert!(a.ok(&["sync"]).contains("log was sent"));

    let mut without_git = a.command(&["sync"]);
    without_git.env("PATH", world.dir.path().join("person"));
    let errors = failure(output(&mut without_git));
    assert!(errors.contains("git was not found"), "{errors}");
    assert_eq!(a.log(&a.id()), own);
}

#[test]
fn a_second_run_does_not_mix_with_the_first() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let lock = fs::File::create(a.home.join("sync.lock")).unwrap();
    lock.lock().unwrap();
    for args in [&["sync"][..], &["sync", "off"]] {
        assert!(a.fails(args).contains("another `buddy sync` is running"));
    }
    // One that is about to end is waited for.
    thread::scope(|scope| {
        scope.spawn(|| a.ok(&["sync"]));
        thread::sleep(Duration::from_millis(500));
        drop(lock);
    });
    a.ok(&["sync"]);
}

#[cfg(unix)]
#[test]
fn whatever_buddy_creates_is_for_the_user_only() {
    use std::os::unix::fs::PermissionsExt;

    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    b.ask("there");
    b.set_up();
    let use_it = |text: &str| {
        a.ask(text);
        a.ok(&["device-name", text]);
        a.ok(&["look", "--hatched"]);
        a.set_up();
        a.settle();
        a.ok(&["sync"]);
        // The log loses what it had, and gets it back.
        fs::write(a.log_path(&a.id()), "").unwrap();
        a.ask("late");
        a.settle();
        a.ok(&["sync", "restore"]);
        a.settle();
    };
    use_it("web");
    a.ok(&["hatch", "Momo"]);
    a.settle();
    let short = a.log(&a.id()).unwrap();
    fs::write(a.log_path(&a.id()), short.split_once('\n').unwrap().1).unwrap();
    a.ok(&["sync", "keep", "--yes"]);
    let made = modes(&a.home);
    let names: Vec<_> = made
        .iter()
        .map(|(path, ..)| path.strip_prefix(&a.home).unwrap().to_str().unwrap())
        .collect();
    for name in [
        "",
        "copy-before-keep-1.jsonl",
        "device-id",
        "device-name",
        "events",
        "hatch.lock",
        "log-before-restore.jsonl",
        "log.lock",
        "look.json",
        "sync",
        "sync/git",
        "sync.json",
        "sync.lock",
        "sync-status.json",
    ] {
        assert!(names.contains(&name), "{name} is not in {names:?}");
    }
    for (path, is_folder, mode) in &made {
        let wanted = if *is_folder { 0o700 } else { 0o600 };
        assert_eq!(*mode, wanted, "{}", path.display());
    }

    // As an earlier version left them. What is written to is closed again. The data directory is not, because
    // the user named it, and what the user put there is not either.
    for (path, is_folder, _) in &made {
        let mode = if *is_folder { 0o755 } else { 0o644 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
    fs::create_dir(a.home.join("pets")).unwrap();
    fs::set_permissions(a.home.join("pets"), fs::Permissions::from_mode(0o755)).unwrap();
    use_it("api");
    let open: Vec<_> = modes(&a.home)
        .into_iter()
        .filter(|(.., mode)| mode & 0o077 != 0)
        .map(|(path, ..)| path.strip_prefix(&a.home).unwrap().to_path_buf())
        .collect();
    let mut open: Vec<_> = open.iter().map(|path| path.to_str().unwrap()).collect();
    // Whether a sync by itself was due the second time depends on when the first one was.
    open.retain(|path| *path != "sync-background.lock");
    open.sort_unstable();
    // Written once or, like the lock of a hatch and the copy of the other device, not again here.
    let other = format!("events/{}.jsonl", b.id());
    assert_eq!(
        open,
        [
            "",
            "copy-before-keep-1.jsonl",
            "device-id",
            &other,
            "hatch.lock",
            "pets"
        ]
    );
}

#[cfg(unix)]
#[test]
fn what_is_recorded_during_a_sync_counts_as_sent_with_the_rest() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("web");
    a.set_up();
    let path = a.log_path(&a.id());
    let before = fs::read(&path).unwrap();
    git.hold();
    let fetches = git.fetches();
    let child = spawn(&mut a.command(&["sync"]));
    wait_until("the fetch", || git.fetches() > fetches);
    // As a hook adds it, but without asking for another sync.
    let log = [&before[..], line(&a.id(), "late").as_bytes()].concat();
    fs::write(&path, &log).unwrap();
    git.let_go();
    assert!(child.wait_with_output().unwrap().status.success());
    assert!(world.holds(&a, "late"));
    assert_eq!(a.record()["sent"], 2);
    assert!(a.ok(&["status"]).starts_with("No Buddy yet."));
    fs::write(&path, &before).unwrap();
    assert!(a.ok(&["status"]).contains("`buddy sync restore`"));
}

#[test]
fn a_new_device_without_events_may_hatch_after_a_sync() {
    let world = World::new();
    let a = world.device("a");
    a.set_up();
    assert!(a.ok(&["status"]).starts_with("No Buddy yet."));
    a.ok(&["hatch", "Momo"]);
    a.settle();
}

/// Whoever can write to the repository can put anything into a line, and a newer Buddy adds fields.
#[test]
fn an_event_with_large_or_unknown_fields_is_an_event_like_any_other() {
    let list = format!("[{}0]", "0,".repeat(50_000));
    let text = format!("\"{}\"", "a".repeat(100_000));
    let many: String = (0..10_000).map(|n| format!("\"{n}\":{n},")).collect();
    // Each with a change deep inside. Only the fields themselves are changed, never another part of a log.
    let large = [
        (format!("\"x\":{list},"), "0,", "7,"),
        (format!("\"name\":{list},"), "0,", "7,"),
        (format!("\"x\":{text},"), "aaaa", "aaab"),
        (many, ":0,", ":7,"),
        // Of ordinary size, and with numbers that no other type holds.
        (
            r#""later":{"b":1.50,"a":[1e2,123456789012345678901234567890],"b":null},"#.into(),
            "1.50",
            "1.5",
        ),
    ];
    // The fields of a line, each value as it was written.
    let raw = |line: &str| -> BTreeMap<String, String> {
        let fields: BTreeMap<String, Box<RawValue>> = serde_json::from_str(line).unwrap();
        let fields = fields.into_iter();
        fields
            .map(|(name, value)| (name, value.get().into()))
            .collect()
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now = format!("\"at\":{}", now.as_millis());
    for (n, (more, before, after)) in large.iter().enumerate() {
        let world = World::new();
        let (a, b) = (world.device("a"), world.device("b"));
        a.ask("one");
        let own = a.log(&a.id()).unwrap();
        // It waits as well, so it shows whether a reader counts it.
        let event = |more: &str| {
            let line = line(&a.id(), "large").replacen("\"at\":1", &now, 1);
            line.replacen('{', &format!("{{{more}"), 1)
        };
        let large = event(more);
        let log = format!("{own}{large}");
        fs::write(a.log_path(&a.id()), &log).unwrap();
        let status: Value = serde_json::from_str(&a.ok(&["status", "--json"])).unwrap();
        assert_eq!(status["gaps"], Value::Null, "{n}");
        assert_eq!(a.ok(&["line"]), "2 waiting\n", "{n}");
        assert!(a.set_up().contains("log was sent"), "{n}");
        // Every value left as it was written.
        let copy = world.on_remote(&["show", &format!("{}:events.jsonl", a.branch())], b"");
        let (mut wanted, mut sent) = (raw(&large), raw(copy.lines().nth(1).unwrap()));
        assert_ne!(wanted.remove("device_label"), sent.remove("device_label"));
        assert!(wanted.len() > 8 && wanted == sent, "{n}");
        assert_eq!(parsed(&copy).len(), 2);
        assert!(
            b.set_up()
                .starts_with("Received the log of 1 other device, 1 changed.")
        );
        assert_eq!(b.log(&a.id()).unwrap().trim_end(), copy);
        assert_eq!(b.ok(&["line"]), "2 waiting\n", "{n}");
        assert!(a.ok(&["sync"]).contains("log was unchanged"), "{n}");

        // It is lost, and comes back as it was.
        fs::write(a.log_path(&a.id()), &own).unwrap();
        a.held_back();
        a.ok(&["sync", "restore"]);
        assert_eq!(a.log(&a.id()).unwrap().trim_end(), copy, "{n}");
        b.ok(&["sync"]);
        assert!(b.rewritten().is_empty(), "{n}");

        // It says something else, deep inside, and the owner keeps that.
        let other = more.replacen(before, after, 1);
        assert_ne!(other, *more);
        let changed = format!("{own}{}", event(&other));
        fs::write(a.log_path(&a.id()), &changed).unwrap();
        assert_eq!(a.run(&["sync"]).status.code(), Some(1), "{n}");
        a.ok(&["sync", "keep", "--yes"]);
        b.ok(&["sync"]);
        assert_eq!(b.rewritten()[0]["changed"], 1, "{n}");
        assert_eq!(b.ok(&["line"]), "2 waiting\n", "{n}");
    }
}
