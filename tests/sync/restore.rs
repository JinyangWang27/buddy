//! Logs that lost something, and `buddy sync restore`.

use std::fs;
#[cfg(unix)]
use std::io::Write;
use std::path::Path;
#[cfg(unix)]
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::Duration;

use serde_json::{Value, json};

use super::world::{Device, LACKS, NOT_OURS, OTHER, World, files, line, wait_until};
#[cfg(unix)]
use super::world::{Git, is_syncing, spawn};

#[test]
fn a_log_that_lost_something_never_replaces_the_copy_and_gets_it_back() {
    let world = World::new();
    type Damage = fn(&Path, &str, &str);
    let damages: [(&str, Damage); 6] = [
        ("deleted", |path, _, _| fs::remove_file(path).unwrap()),
        ("emptied", |path, _, _| fs::write(path, "").unwrap()),
        ("cut", |path, whole, _| {
            fs::write(path, &whole[..whole.len() - 9]).unwrap()
        }),
        ("older", |path, _, older| fs::write(path, older).unwrap()),
        ("edited", |path, whole, _| {
            fs::write(path, whole.replace("one", "eins")).unwrap()
        }),
        ("swapped", |path, whole, older| {
            fs::write(path, format!("{}{older}", &whole[older.len()..])).unwrap()
        }),
    ];
    let b = world.device("b");
    b.set_up();
    for (name, damage) in damages {
        let a = world.device(name);
        a.ask("one");
        let older = a.log(&a.id()).unwrap();
        a.ask("two");
        let whole = a.log(&a.id()).unwrap();
        a.set_up();
        damage(&a.log_path(&a.id()), &whole, &older);
        // With nothing new on this device, and then with something.
        a.held_back();
        a.ask("late");
        b.ask(name);
        b.ok(&["sync"]);
        let said = a.held_back();
        assert!(said.contains("1 changed"), "{name}: {said}");
        assert!(a.log(&b.id()).unwrap().contains(name));
        let status = a.run(&["sync", "status"]);
        assert_eq!(status.status.code(), Some(1));
        let status = String::from_utf8(status.stdout).unwrap();
        assert!(
            status.contains("was not sent: ") && status.contains("sync restore"),
            "{status}"
        );

        let old = a.log(&a.id());
        let said = a.ok(&["sync", "restore", "--yes"]);
        assert!(
            said.contains("This device's log was sent."),
            "{name}: {said}"
        );
        assert_eq!(a.sessions(), ["one", "two", "late"], "{name}");
        let backup = fs::read_to_string(a.home.join("log-before-restore.jsonl")).ok();
        assert_eq!(backup, old, "{name}");
        assert!(a.ok(&["sync"]).contains("log was unchanged"));
        a.ok(&["sync", "status"]);
        let said = a.ok(&["sync", "restore"]);
        assert!(
            said.starts_with("This device's log lacks nothing"),
            "{said}"
        );
        // The other device gets the whole log, and only its own order counts.
        b.ok(&["sync"]);
        assert_eq!(b.events(&a.id()), a.events(&a.id()), "{name}");
    }
}

#[test]
fn a_hook_leaves_the_copy_alone_after_a_loss_and_sends_again_after_the_way_out() {
    let world = World::new();
    let a = world.device("a");
    a.set_up();
    a.hook("web");
    wait_until("the event", || world.holds(&a, "web"));
    a.settle();
    let before = world.tip(&a);
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.hook("api");
    a.settle();
    assert_eq!(world.tip(&a), before);
    let record = a.record();
    assert_eq!(
        (&record["is_held_back"], &record["failures"]),
        (&json!(true), &json!(0))
    );
    a.ok(&["sync", "restore"]);
    a.hook("docs");
    wait_until("the next event", || world.holds(&a, "docs"));
    assert_eq!(a.sessions(), ["web", "api", "docs"]);
    a.settle();
}

#[test]
fn two_computers_with_one_device_id_do_not_overwrite_each_other() {
    let world = World::new();
    let (a, copy) = (world.device("a"), world.device("copy"));
    a.ask("web");
    a.set_up();
    fs::create_dir_all(copy.home.join("events")).unwrap();
    for file in ["device-id", &format!("events/{}.jsonl", a.id())] {
        fs::copy(a.home.join(file), copy.home.join(file)).unwrap();
    }
    copy.ask("there");
    copy.set_up();
    a.ask("here");
    a.held_back();
    a.ok(&["sync", "restore", "--yes"]);
    assert_eq!(a.sessions(), ["web", "there", "here"]);
    copy.held_back();
}

#[cfg(unix)]
#[test]
fn the_way_out_follows_a_setup_that_changes_while_it_waits() {
    use std::os::unix::fs::OpenOptionsExt;
    let world = World::new();
    let second = world.repository("second.git");
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let other = world.device("other");
    other.ok(&["sync", "git", second.to_str().unwrap()]);
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ask("late");
    let log = a.log(&a.id());
    let setup = a.home.join("sync.json");
    for (new, complaint) in [
        (Some(other.home.join("sync.json")), "holds no copy"),
        (None, "not set up"),
    ] {
        let first = fs::read(&setup).unwrap();
        // What `buddy sync git` and `buddy sync off` do while they hold the lock.
        let lock = fs::File::create(a.home.join("sync.lock")).unwrap();
        lock.lock().unwrap();
        // A pipe with a name in place of the setup shows when it is read, and holds up who reads it.
        fs::remove_file(&setup).unwrap();
        assert!(
            Command::new("mkfifo")
                .arg(&setup)
                .status()
                .unwrap()
                .success()
        );
        let mut command = a.command(&["sync", "restore"]);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = spawn(&mut command);
        let mut pipe = None;
        wait_until("a look at the first setup", || {
            // Without a reader, this fails at once instead of waiting for one.
            let mut options = fs::OpenOptions::new();
            options
                .write(true)
                .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
            pipe = options.open(&setup).ok();
            pipe.is_some()
        });
        fs::remove_file(&setup).unwrap();
        fs::remove_dir_all(a.home.join("sync")).unwrap();
        if let Some(new) = new {
            fs::copy(new, &setup).unwrap();
        }
        // Only now does it get the first setup, and the next look finds the second.
        pipe.unwrap().write_all(&first).unwrap();
        drop(lock);
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert!(errors.contains(complaint), "{errors}");
        assert_eq!(a.log(&a.id()), log);
        let refs = ["--git-dir", second.to_str().unwrap(), "for-each-ref"];
        assert_eq!(world.git(&refs, b""), "");
        fs::write(&setup, first).unwrap();
        fs::create_dir_all(a.home.join("sync")).unwrap();
    }
}

/// A signal at each moment of the way out. The log is as it was or whole again, and nothing is sent.
#[cfg(unix)]
#[test]
fn an_interrupted_way_out_does_nothing_by_halves_and_exchanges_nothing_more() {
    use rustix::process::{Pid, Signal, kill_process};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ask("late");
    let (log, tip) = (a.log(&a.id()), world.tip(&a));
    let stop = |child: &Child, signal| kill_process(Pid::from_child(child), signal).unwrap();
    let complaint = |child: Child| {
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stderr).unwrap()
    };
    let is_as_before = |errors: &str, fetches: usize| {
        assert!(
            errors.contains("this device's log is as it was"),
            "{errors}"
        );
        assert_eq!((a.log(&a.id()), world.tip(&a)), (log.clone(), tip.clone()));
        assert_eq!(git.fetches(), fetches);
        assert!(!a.home.join("log-before-restore.jsonl").exists());
    };

    // While it fetches.
    let before = git.fetches();
    git.hold();
    let child = spawn(&mut a.command(&["sync", "restore"]));
    wait_until("the fetch", || git.fetches() > before);
    stop(&child, Signal::INT);
    is_as_before(&complaint(child), before + 1);
    git.let_go();
    // The git that was stopped could not tidy up.
    let _ = fs::remove_dir(git.dir.join("busy"));

    // After that, when the new log is about to take its place.
    let lock = fs::File::create(a.home.join("log.lock")).unwrap();
    lock.lock().unwrap();
    let child = spawn(&mut a.command(&["sync", "restore"]));
    let draft = a.home.join(format!("events/.{}.new", a.id()));
    wait_until("the draft", || draft.exists());
    stop(&child, Signal::TERM);
    drop(lock);
    is_as_before(&complaint(child), before + 2);
    assert!(!draft.exists());

    // When it has. The child cannot say so yet, because nobody reads what is already in the way.
    let (mut reader, mut writer) = UnixStream::pair().unwrap();
    writer.set_nonblocking(true).unwrap();
    while writer.write(&[b'.'; 1024]).is_ok() {}
    while writer.write(b".").is_ok() {}
    writer.set_nonblocking(false).unwrap();
    let mut command = a.command(&["sync", "restore"]);
    let command = command.stdout(OwnedFd::from(writer)).stderr(Stdio::piped());
    let child = command.spawn().unwrap();
    // It holds the other end too.
    command.stdout(Stdio::null());
    wait_until("the restored log", || {
        a.sessions() == ["one", "two", "late"]
    });
    stop(&child, Signal::INT);
    let mut said = String::new();
    std::io::Read::read_to_string(&mut reader, &mut said).unwrap();
    let errors = complaint(child);
    assert!(said.contains("2 events came back"), "{said}");
    assert!(
        errors.contains("log was restored, and the next sync sends it"),
        "{errors}"
    );
    assert_eq!((world.tip(&a), git.fetches()), (tip.clone(), before + 3));

    // While it syncs afterwards. What a hook asked for meanwhile waits for the next occasion.
    fs::remove_file(a.log_path(&a.id())).unwrap();
    let script = git.dir.join("before-push");
    fs::write(
        &script,
        "echo x > \"$dir/pushing\"; exec /bin/sleep 20\n"
            .replace("$dir", git.dir.to_str().unwrap()),
    )
    .unwrap();
    fs::write(a.home.join("sync.wanted"), "").unwrap();
    let mut command = a.command(&["sync", "restore"]);
    a.ask("later");
    let child = spawn(&mut command);
    wait_until("the push", || git.dir.join("pushing").exists());
    stop(&child, Signal::INT);
    let errors = complaint(child);
    assert!(errors.contains("log was restored"), "{errors}");
    let fetches = git.fetches();
    thread::sleep(Duration::from_millis(500));
    assert!(!is_syncing(&a.home));
    assert_eq!(git.fetches(), fetches);
    fs::remove_file(&script).unwrap();
    let _ = fs::remove_dir(git.dir.join("busy"));
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(a.sessions(), ["one", "two", "later"]);
}

#[test]
fn the_way_out_takes_nothing_from_a_repository_that_a_sync_refuses() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ask("late");
    let log = a.log(&a.id());
    let tip = world.tip(&a);
    let refused = |complaint: &str| {
        for args in [&["sync"][..], &["sync", "restore"]] {
            let errors = a.fails(args);
            assert!(errors.contains(complaint), "{args:?}: {errors}");
            assert_eq!(a.log(&a.id()), log);
            assert!(!a.home.join("log-before-restore.jsonl").exists());
        }
    };
    let other = |n: usize| format!("refs/heads/device/00000000-0000-4000-8000-{n:012}");
    for n in 0..65 {
        world.on_remote(&["update-ref", &other(n), &tip], b"");
    }
    refused("more than 64 devices");
    for n in 0..65 {
        world.on_remote(&["update-ref", "-d", &other(n)], b"");
    }
    world.plant(
        &a.branch(),
        "events.jsonl",
        &vec![b'\n'; 32 * 1024 * 1024 + 1],
    );
    refused("it is too large");
    world.plant(&a.branch(), "other.jsonl", b"");
    refused("its branch has no events.jsonl");
    let own = format!("refs/heads/{}", a.branch());
    world.on_remote(&["update-ref", &own, &tip], b"");
    a.ok(&["sync", "restore"]);
    assert_eq!(a.sessions(), ["web", "late"]);
}

#[cfg(unix)]
#[test]
fn logs_behind_a_link_that_leads_nowhere_are_not_taken_for_lost() {
    let world = World::new();
    let device = world.device("a");
    device.hook("one");
    device.set_up();
    let (events, disk, away) = (
        device.home.join("events"),
        world.dir.path().join("disk"),
        world.dir.path().join("away"),
    );
    fs::rename(&events, &away).unwrap();
    std::os::unix::fs::symlink(&disk, &events).unwrap();
    let reason = format!("the link {events:?} leads to something that is not there");
    // The way out of a loss would be wrong here.
    for args in [&["sync"][..], &["sync", "restore"]] {
        let error = device.fails(args);
        assert!(error.contains(&reason) && !error.contains("`buddy sync restore`"));
    }
    let answer = device.run(&["status", "--json"]);
    let answer: Value = serde_json::from_slice(&answer.stdout).unwrap();
    assert_eq!(answer.get("lost_events"), None);
    let status = String::from_utf8(device.run(&["sync", "status"]).stdout).unwrap();
    assert!(status.contains(&reason), "{status}");
    // Nothing took its place, and with the disk everything is back.
    fs::rename(&away, &disk).unwrap();
    assert!(
        device
            .ok(&["sync"])
            .contains("This device's log was unchanged.")
    );
    assert!(device.bottles().contains("one"));
}

#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_read_is_neither_sent_nor_restored() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return;
    }
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("web");
    a.set_up();
    a.ask("api");
    b.ask("other");
    b.set_up();
    let (path, log, tip) = (a.log_path(&a.id()), a.log(&a.id()), world.tip(&a));
    let allow = |mode| fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    for args in [&["sync"][..], &["sync", "restore"]] {
        let errors = a.fails(args);
        assert!(errors.contains("cannot read the event log"), "{errors}");
    }
    assert!(!a.run(&["sync", "status"]).status.success());
    assert_eq!(world.tip(&a), tip);
    // The logs of others still arrive.
    assert!(a.log(&b.id()).is_some());
    allow(0o644);
    assert_eq!(a.log(&a.id()), log);
    assert!(a.ok(&["sync"]).contains("log was sent"));
}

/// The copy only grows, whether the fragment of an interrupted write is the last line, closed or taken out.
#[test]
fn a_write_that_was_interrupted_never_leaves_and_holds_nothing_back() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let copy = || world.on_remote(&["show", &format!("{}:events.jsonl", a.branch())], b"");
    let path = a.log_path(&a.id());
    let fragment = "{\"v\":1,\"id\":\"to";
    fs::write(&path, a.log(&a.id()).unwrap() + fragment).unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    let before = copy();
    a.ask("api");
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert!(copy().starts_with(&before) && !copy().contains(fragment));
    assert_eq!(copy().lines().count(), 2);
    a.ok(&["sync", "status"]);
    let clean = a
        .log(&a.id())
        .unwrap()
        .replace(&format!("{fragment}\n"), "");
    fs::write(&path, clean).unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    // An event that lacks only its line break is sent once that is there.
    fs::write(
        &path,
        a.log(&a.id()).unwrap() + line(&a.id(), "whole").trim_end(),
    )
    .unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    a.ask("docs");
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(copy().lines().count(), 4);
}

#[test]
fn a_damaged_line_stays_here_and_costs_no_event() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let log = a.log(&a.id()).unwrap() + "{\"v\":1,\"id\":to}\n";
    fs::write(a.log_path(&a.id()), &log).unwrap();
    a.ask("api");
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(
        world
            .on_remote(&["show", &format!("{}:events.jsonl", a.branch())], b"")
            .lines()
            .count(),
        2
    );
    // Taking the line out changes nothing for the others.
    let clean = a.log(&a.id()).unwrap().replace("{\"v\":1,\"id\":to}\n", "");
    fs::write(a.log_path(&a.id()), clean).unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
}

#[test]
fn the_way_out_needs_a_repository_that_holds_a_copy() {
    let world = World::new();
    let a = world.device("a");
    assert!(a.fails(&["sync", "restore"]).contains("not set up"));
    a.set_up();
    assert!(
        a.fails(&["sync", "restore"])
            .contains("no copy of this device's log")
    );
}

#[test]
fn a_buddy_that_was_lost_with_the_log_is_not_replaced_by_another() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.set_up();
    assert_eq!(a.record()["sent"], 1);
    let way = "`buddy sync restore`";
    let refuses = || {
        let output = a.run(&["hatch", "Kiki"]);
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert!(errors.contains(way), "{errors}");
    };
    fs::remove_file(a.log_path(&a.id())).unwrap();
    // No sync has noticed yet.
    assert!(a.ok(&["status"]).contains(way));
    refuses();
    a.held_back();
    assert!(a.ok(&["status"]).contains(way));
    refuses();

    a.ok(&["sync", "restore"]);
    let said = a.ok(&["status"]);
    assert!(said.starts_with("Momo the sprout") && !said.contains(way));
    assert_eq!(a.record()["is_held_back"], false);

    // Without sync, nothing else holds them.
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ok(&["sync", "off"]);
    a.ok(&["hatch", "Kiki"]);
}

/// The sync that follows a restore may fail, and then the restore itself has to tell what the repository holds.
#[cfg(unix)]
#[test]
fn a_loss_right_after_a_restore_is_noticed_also_if_its_sync_failed() {
    let world = World::new();
    let git = Git::new(&world);
    for (name, is_lost) in [("whole", false), ("short", true)] {
        let a = git.device(&world, name);
        a.ask("web");
        a.set_up();
        let path = a.log_path(&a.id());
        assert_eq!(a.record()["sent"], 1);
        if is_lost {
            fs::remove_file(&path).unwrap();
            a.held_back();
        }
        a.ask("late");
        // The repository is out of reach between the fetch and the push.
        let (remote, away) = (world.remote(), world.dir.path().join("away.git"));
        let script = format!("mv '{}' '{}'\n", remote.display(), away.display());
        let script_path = world.dir.path().join("before-push");
        fs::write(&script_path, script).unwrap();
        let output = a.run(&["sync", "restore"]);
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(errors.contains("git push failed"), "{name}: {errors}");
        fs::remove_file(&script_path).unwrap();
        assert_eq!(a.sessions(), ["web", "late"]);
        let record = a.record();
        assert_eq!(
            (&record["is_held_back"], &record["sent"]),
            (&json!(false), &json!(1))
        );
        assert!(a.ok(&["status"]).starts_with("No Buddy yet."));
        fs::remove_file(&path).unwrap();
        assert!(a.ok(&["status"]).contains("`buddy sync restore`"), "{name}");
        fs::rename(&away, &remote).unwrap();
    }
}

/// Whoever restores accepts the copy, so a loss after that is one. The sync that follows would find that out too,
/// so it fails here before it can.
#[cfg(unix)]
#[test]
fn a_copy_that_a_restore_took_over_is_the_only_one_known_after_it() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("web");
    a.set_up();
    let web = a.log(&a.id()).unwrap();
    let (remote, away) = (world.remote(), world.dir.path().join("away.git"));
    let leaves = format!("mv '{}' '{}'\n", remote.display(), away.display());
    // A push that never arrives.
    a.ask("late");
    fs::write(world.dir.path().join("before-push"), &leaves).unwrap();
    assert!(a.fails(&["sync"]).contains("git push failed"));
    fs::remove_file(world.dir.path().join("before-push")).unwrap();
    fs::rename(&away, &remote).unwrap();
    let abandoned = a.record()["sending"].as_str().unwrap().to_string();

    a.forge(&(web + &line(&a.id(), "from elsewhere")));
    let taken = world.tip(&a);
    assert!(a.why().starts_with(NOT_OURS));
    // The restore fetches, and the sync after it cannot any more.
    let once = world.dir.path().join("once");
    let second = format!(
        "[ -e '{0}' ] || {{ : > '{0}'; exit; }}\n{leaves}",
        once.display()
    );
    fs::write(world.dir.path().join("before-fetch"), second).unwrap();
    let output = a.run(&["sync", "restore", "--yes"]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("git fetch failed"), "{errors}");
    fs::remove_file(world.dir.path().join("before-fetch")).unwrap();
    fs::rename(&away, &remote).unwrap();
    assert_eq!(a.record()["mark"], json!(taken));
    assert_eq!(a.record()["sending"], Value::Null);
    assert_eq!(a.events(&a.id()).len(), 3);

    fs::write(a.log_path(&a.id()), "").unwrap();
    assert!(a.why().contains(LACKS));
    assert_eq!(a.difference(), json!(["lacks", true, 2, 0, 0, 0]));
    // Nobody but somebody else can have put the abandoned one there.
    let local = a.home.join("sync/git");
    let branch = format!("+{abandoned}:refs/heads/{}", a.branch());
    let remote = remote.to_str().unwrap();
    let push = [
        "--git-dir",
        local.to_str().unwrap(),
        "push",
        "--quiet",
        remote,
        &branch,
    ];
    world.git(&push, b"");
    assert!(a.why().starts_with(NOT_OURS));
}

/// Both ways in `docs/recovery.md`. Until then, whatever only reports or refuses leaves everything as it is.
#[test]
fn without_its_id_a_device_is_told_that_and_gets_no_new_one_by_asking() {
    const GONE: &str =
        "the ID of this device is gone, because the file device-id is missing or cannot be read.";
    let world = World::new();
    for is_written_back in [true, false] {
        let name = is_written_back.to_string();
        let a = world.device(&name);
        a.ok(&["hatch", "Momo"]);
        a.set_up();
        a.settle();
        let (id, log) = (a.id(), a.log(&a.id()).unwrap());
        fs::remove_file(a.home.join("device-id")).unwrap();
        fs::remove_dir_all(a.home.join("events")).unwrap();
        for damaged in [None, Some("nonsense")] {
            if let Some(text) = damaged {
                fs::write(a.home.join("device-id"), text).unwrap();
            }
            for is_held_back in [false, true] {
                let mut record = a.record();
                record["is_held_back"] = json!(is_held_back);
                fs::write(a.home.join("sync-status.json"), record.to_string()).unwrap();
                let before = files(&a.home);
                let said = a.ok(&["status"]);
                assert!(
                    said.contains(GONE) && !said.contains("sync restore"),
                    "{said}"
                );
                a.ok(&["status", "--json"]);
                let output = a.run(&["sync", "status"]);
                let said = String::from_utf8(output.stdout).unwrap();
                assert!(said.contains(GONE), "{said}");
                assert_eq!(said.contains("was not sent"), is_held_back, "{said}");
                for command in ["hatch", "rename"] {
                    let output = a.run(&[command, "Kiki"]);
                    assert_eq!(output.status.code(), Some(1));
                    let errors = String::from_utf8(output.stderr).unwrap();
                    assert!(
                        errors.contains(GONE) && !errors.contains("sync restore"),
                        "{errors}"
                    );
                }
                assert_eq!(files(&a.home), before);
            }
        }
        if is_written_back {
            fs::write(a.home.join("device-id"), &id).unwrap();
            a.held_back();
            a.ok(&["sync", "restore"]);
            assert_eq!(a.events(&id).len(), log.lines().count());
        } else {
            fs::remove_file(a.home.join("device-id")).unwrap();
            a.ok(&["sync"]);
            assert_ne!(a.id(), id);
            assert_eq!(a.events(&id).len(), log.lines().count());
        }
        a.ok(&["sync", "status"]);
        assert!(a.ok(&["status"]).starts_with("Momo the sprout"));
    }
}

/// What the record says about one log is never told about another.
#[test]
fn what_is_known_of_a_copy_goes_with_the_id_of_the_device() {
    let world = World::new();
    let quiet = |device: &Device| {
        assert_eq!(device.difference(), Value::Null);
        assert!(device.ok(&["status"]).starts_with("No Buddy yet."));
        assert!(!device.ok(&["sync", "status"]).contains("not sent"));
    };
    // The ID is gone while the log is held back, and this goes on as a new device or gets its ID again.
    for is_written_back in [true, false] {
        let name = is_written_back.to_string();
        let a = world.device(&name);
        a.ask("one");
        a.ask("two");
        a.set_up();
        let id = a.id();
        a.forge(&(a.log(&id).unwrap() + &line(&id, "forged")));
        let why = a.why();
        assert!(why.starts_with(NOT_OURS));
        let id_file = a.home.join("device-id");
        fs::remove_file(&id_file).unwrap();
        if is_written_back {
            fs::write(&id_file, &id).unwrap();
            assert!(a.why().starts_with(NOT_OURS));
            a.delete_branch();
        } else {
            // As the next hook does.
            a.ask("new");
            assert_ne!(a.id(), id);
            quiet(&a);
        }
        a.ok(&["sync"]);
        quiet(&a);
        assert_eq!(a.record()["device"], json!(a.id()));
        // A loss of the log it has now.
        fs::write(a.log_path(&a.id()), "").unwrap();
        assert!(a.ok(&["status"]).contains("`buddy sync restore`"));
        assert!(a.why().contains(LACKS));
        assert_eq!(a.difference()[1], true);
        a.ok(&["sync", "restore"]);
        quiet(&a);
    }

    // Another ID that has a branch already. The marks of the first one say nothing about it.
    let a = world.device("other-id");
    a.ask("one");
    a.set_up();
    let first = a.id();
    world.plant(
        &format!("device/{OTHER}"),
        "events.jsonl",
        line(OTHER, "1").as_bytes(),
    );
    fs::write(a.home.join("device-id"), OTHER).unwrap();
    quiet(&a);
    // The address again keeps what is known only for the same device.
    a.set_up_again();
    assert_eq!(a.difference(), json!(["lacks", null, 1, 0, 0, 0]));
    a.ok(&["sync", "restore"]);
    // Back at the first, nothing of the second is left.
    fs::write(a.home.join("device-id"), &first).unwrap();
    quiet(&a);

    // A record from before the ID was in it counts for the device that reads it.
    a.ok(&["sync"]);
    let mut record = a.record();
    record.as_object_mut().unwrap().remove("device");
    fs::write(a.home.join("sync-status.json"), record.to_string()).unwrap();
    fs::remove_file(a.log_path(&first)).unwrap();
    assert!(a.why().contains(LACKS));
    assert_eq!(a.record()["device"], json!(first));
}

/// `docs/recovery.md`: what a copied data directory recorded goes to the repository before it starts over.
#[test]
fn a_copied_data_directory_starts_over_without_losing_an_event() {
    let world = World::new();
    let (a, copy) = (world.device("a"), world.device("copy"));
    a.ask("web");
    a.set_up();
    fs::create_dir_all(copy.home.join("events")).unwrap();
    let log = format!("events/{}.jsonl", a.id());
    for file in ["device-id", "sync.json", "sync-status.json", &log] {
        fs::copy(a.home.join(file), copy.home.join(file)).unwrap();
    }
    copy.ask("there");
    a.ask("here");
    a.ok(&["sync"]);
    copy.ok(&["sync", "restore", "--yes"]);
    fs::remove_dir_all(&copy.home).unwrap();
    copy.set_up();
    assert_ne!(copy.id(), a.id());
    // The old one takes over what the new one had sent, once.
    assert!(a.why().starts_with(NOT_OURS));
    a.ok(&["sync", "restore", "--yes"]);
    copy.ask("new");
    for device in [&copy, &a, &copy, &a] {
        device.ok(&["sync"]);
    }
    assert_eq!(a.sessions(), ["web", "here", "there"]);
    assert_eq!(copy.events(&a.id()), a.events(&a.id()));
    assert_eq!(a.events(&copy.id()).len(), 1);
}

/// As `docs/recovery.md` says: the damaged lines are deleted, and all others stay as they are.
#[test]
fn deleting_a_damaged_line_after_a_sync_is_no_loss() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.ask("api");
    let path = a.log_path(&a.id());
    let healthy = fs::read_to_string(&path).unwrap();
    let [first, last]: [&str; 2] = healthy.lines().collect::<Vec<_>>().try_into().unwrap();
    let damaged = "x".repeat(500);
    fs::write(&path, format!("{first}\n{damaged}\n{last}\n{damaged}\n")).unwrap();
    a.set_up();
    assert_eq!(a.record()["sent"], 2);
    assert_eq!(a.run(&["status"]).status.code(), Some(1));
    fs::write(&path, &healthy).unwrap();
    let answer: Value = serde_json::from_str(&a.ok(&["status", "--json"])).unwrap();
    assert!(answer.get("lost_events").is_none(), "{answer}");
    assert!(a.ok(&["status"]).starts_with("No Buddy yet."));

    // Together with a line that was sent, it is one.
    fs::write(&path, format!("{first}\n")).unwrap();
    assert!(a.ok(&["status"]).contains("`buddy sync restore`"));
    fs::write(&path, &healthy).unwrap();
    let output = a.run(&["hatch", "Momo"]);
    assert!(output.status.success());
    a.settle();
}

/// A restore gives up if events are added without a pause.
#[test]
fn the_way_out_that_waits_in_vain_for_the_log_says_why() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ask("late");
    let log = a.log(&a.id());
    let lock = fs::File::create(a.home.join("log.lock")).unwrap();
    lock.lock_shared().unwrap();
    let errors = a.fails(&["sync", "restore"]);
    assert!(errors.contains("events are being added"), "{errors}");
    assert!(!errors.contains("log.lock"), "{errors}");
    assert_eq!(a.log(&a.id()), log);
}

/// An event that readers do not understand must not cost one that they do, on either side.
#[test]
fn a_restore_mends_what_can_no_longer_be_read_and_keeps_what_can() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let path = a.log_path(&a.id());
    let whole = a.log(&a.id()).unwrap();
    let bottles = a.bottles();
    // The name of the device is gone from the first line.
    let mut first: Value = serde_json::from_str(whole.lines().next().unwrap()).unwrap();
    first
        .as_object_mut()
        .unwrap()
        .remove("device_label")
        .unwrap();
    let rest = whole.split_once('\n').unwrap().1;
    fs::write(&path, format!("{first}\n{rest}")).unwrap();
    assert_ne!(a.bottles(), bottles);
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    let said = a.ok(&["sync", "restore"]);
    assert!(said.contains("1 changed back"), "{said}");
    assert_eq!(a.bottles(), bottles);
    assert!(a.ok(&["sync", "restore"]).contains("lacks nothing"));

    // The copy has the first event only as a newer Buddy may have written it.
    let whole = a.log(&a.id()).unwrap();
    a.forge(&whole.replacen("\"v\":1", "\"v\":9", 1));
    a.ok(&["sync", "restore", "--yes"]);
    assert_eq!(a.events(&a.id()).len(), 3);
    assert_eq!(a.bottles().lines().count(), bottles.lines().count());
    assert!(a.bottles().contains("one"));
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
}
