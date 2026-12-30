//! `buddy sync keep`, and the questions that it and a restore ask.

use std::fs;
#[cfg(unix)]
use std::io::Write;
#[cfg(unix)]
use std::process::Stdio;
#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::Duration;

use serde_json::{Value, json};

#[cfg(unix)]
use super::world::{Git, spawn, wait_until};
use super::world::{LACKS, NOT_OURS, OTHER, World, files, line, parsed};
#[cfg(unix)]
use crate::terminal;

const NO_TERMINAL: &str = "nothing was changed, because there is no terminal to ask in";

#[test]
fn a_device_can_keep_its_own_log_and_the_others_note_it_once() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.ask("two");
    a.ask("three");
    a.set_up();
    b.set_up();
    // Hosts and git itself refuse to delete this branch.
    let head = format!("refs/heads/{}", a.branch());
    world.on_remote(&["symbolic-ref", "HEAD", &head], b"");
    let genuine = a.log(&a.id()).unwrap();
    let forged = genuine.replacen("needs_you", "working", 1) + &line(&a.id(), "forged");
    a.forge(&forged);
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 1);
    assert!(a.why().starts_with(NOT_OURS));

    let said = a.ok(&["sync", "keep", "--yes"]);
    let counts = "last: 1 event with other content, 1 only there.\n";
    assert!(said.contains(counts), "{said}");
    assert!(said.contains("copy-before-keep-1.jsonl"), "{said}");
    assert_eq!(a.log(&a.id()).unwrap(), genuine);
    assert_eq!(a.saved(1), forged);
    assert_eq!(a.difference(), Value::Null);
    a.ok(&["sync", "status"]);
    let tip = world.tip(&a);
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    assert_eq!(world.tip(&a), tip);
    b.ok(&["sync"]);
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
    let counts = |found: &Value| {
        json!(["gone", "changed", "moved", "inserted"].map(|name| found[name].clone()))
    };
    assert_eq!(b.rewritten().len(), 2);
    assert_eq!(counts(&b.rewritten()[1]), json!([1, 1, 0, 0]));
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 2);

    // A shorter log is kept too. No saved copy ever takes the place of another one, and the same is saved once.
    let short = genuine.split_inclusive('\n').next().unwrap();
    fs::write(a.log_path(&a.id()), short).unwrap();
    assert!(a.why().contains(LACKS));
    let whole = a.copy();
    let said = a.ok(&["sync", "keep", "--yes"]);
    assert!(
        said.contains("differs from the log here: 2 events only there."),
        "{said}"
    );
    assert_eq!((a.saved(1), a.saved(2)), (forged.clone(), whole));
    b.ok(&["sync"]);
    assert_eq!(b.events(&a.id()).len(), 1);
    assert_eq!(b.rewritten().len(), 3);
    assert_eq!(counts(&b.rewritten()[2]), json!([2, 0, 0, 0]));
    a.forge(&forged);
    assert!(
        a.ok(&["sync", "keep", "--yes"])
            .contains("copy-before-keep-1.jsonl")
    );
    assert!(!a.home.join("copy-before-keep-3.jsonl").exists());
    // From here on, all is as ever.
    a.ask("later");
    assert!(a.ok(&["sync"]).contains("log was sent"));
    fs::write(a.log_path(&a.id()), short).unwrap();
    assert_eq!(a.difference()[0], "lacks");
}

#[test]
fn nothing_is_replaced_without_a_terminal_unless_that_is_asked_for() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    a.forge(&genuine.replacen("needs_you", "working", 1));
    let before = a.state();
    for command in ["keep", "restore"] {
        let output = a.run(&["sync", command]);
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(
            said.contains("last: 1 event with other content.\n"),
            "{said}"
        );
        assert!(!said.contains("[y/N]"), "{said}");
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(
            errors.contains(NO_TERMINAL) && errors.contains("--yes"),
            "{errors}"
        );
        assert_eq!(errors.lines().count(), 1);
        assert_eq!(a.state(), before);
    }
    // What is only missing comes back without a question, but `keep` always asks.
    a.forge(&genuine);
    a.ok(&["sync"]);
    fs::write(
        a.log_path(&a.id()),
        genuine.split_inclusive('\n').next().unwrap(),
    )
    .unwrap();
    let before = a.state();
    assert_eq!(a.run(&["sync", "keep"]).status.code(), Some(1));
    assert_eq!(a.state(), before);
    a.ok(&["sync", "restore"]);
    assert_eq!(a.events(&a.id()), parsed(&genuine));
    // Unless somebody else wrote what is missing.
    a.forge(&(genuine + &line(&a.id(), "forged")));
    let before = a.state();
    assert_eq!(a.run(&["sync", "restore"]).status.code(), Some(1));
    assert_eq!(a.state(), before);
    a.ok(&["sync", "restore", "--yes"]);
    assert_eq!(a.events(&a.id()).len(), 3);
    // The copy is the one from here, and the log was edited since.
    a.ok(&["sync"]);
    let edited = a.log(&a.id()).unwrap().replacen("needs_you", "working", 1);
    fs::write(a.log_path(&a.id()), edited).unwrap();
    assert!(a.why().contains("was changed since this device sent it"));
    let before = a.state();
    assert_eq!(a.run(&["sync", "restore"]).status.code(), Some(1));
    assert_eq!(a.state(), before);
}

#[test]
fn a_log_that_no_device_would_take_is_not_kept() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    let (tip, id) = (world.tip(&a), a.id());
    let long = "x".repeat(1 << 20);
    let large: String = (0..33).map(|n| line(&id, &format!("{n}{long}"))).collect();
    fs::write(a.log_path(&id), large).unwrap();
    assert!(
        a.fails(&["sync", "keep", "--yes"])
            .contains("too large to send")
    );
    assert_eq!(world.tip(&a), tip);
    assert!(!a.home.join("copy-before-keep-1.jsonl").exists());
}

#[test]
fn keep_refuses_a_log_that_is_not_there_and_replaces_nothing_without_need() {
    let world = World::new();
    let a = world.device("a");
    assert!(a.fails(&["sync", "keep", "--yes"]).contains("not set up"));
    a.ask("one");
    // Not even a branch is needed for what a sync would do anyway.
    let remote = world.remote();
    a.ok(&["sync", "git", remote.to_str().unwrap()]);
    a.delete_branch();
    let said = a.ok(&["sync", "keep"]);
    assert!(
        said.contains("There is nothing to replace.") && said.contains("log was sent"),
        "{said}"
    );
    a.ask("two");
    let said = a.ok(&["sync", "keep"]);
    assert!(
        said.contains("There is nothing to replace.") && said.contains("log was sent"),
        "{said}"
    );
    assert!(!a.home.join("copy-before-keep-1.jsonl").exists());

    let (path, id) = (a.log_path(&a.id()), a.id());
    let whole = a.log(&id).unwrap();
    let tip = world.tip(&a);
    for text in ["", "nonsense\n", &line(OTHER, "1")] {
        fs::write(&path, text).unwrap();
        assert!(
            a.fails(&["sync", "keep", "--yes"])
                .contains("holds no events"),
            "{text}"
        );
    }
    fs::remove_file(&path).unwrap();
    assert!(
        a.fails(&["sync", "keep", "--yes"])
            .contains("holds no events")
    );
    fs::create_dir(&path).unwrap();
    assert!(
        a.fails(&["sync", "keep", "--yes"])
            .contains("cannot read the event log")
    );
    fs::remove_dir(&path).unwrap();
    fs::write(&path, whole.split_inclusive('\n').next().unwrap()).unwrap();
    for damaged in [None, Some("nonsense")] {
        match damaged {
            Some(text) => fs::write(a.home.join("device-id"), text).unwrap(),
            None => fs::remove_file(a.home.join("device-id")).unwrap(),
        }
        let before = files(&a.home);
        for command in ["keep", "restore"] {
            let errors = a.fails(&["sync", command, "--yes"]);
            assert!(errors.contains("the ID of this device is gone"), "{errors}");
        }
        assert_eq!(files(&a.home), before);
    }
    fs::write(a.home.join("device-id"), &id).unwrap();
    assert_eq!(world.tip(&a), tip);
    assert!(!a.home.join("copy-before-keep-1.jsonl").exists());

    // Nothing names another branch or device.
    for more in ["x", OTHER, "--device=x"] {
        assert_eq!(
            a.run(&["sync", "keep", "--yes", more]).status.code(),
            Some(2)
        );
    }
}

#[test]
fn a_copy_that_cannot_be_saved_is_not_replaced() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    let tip = world.tip(&a);
    // Its draft has no place.
    let draft = a.home.join("copy-before-keep.jsonl.new");
    fs::create_dir_all(draft.join("taken")).unwrap();
    assert_eq!(a.run(&["sync", "keep", "--yes"]).status.code(), Some(1));
    assert_eq!(world.tip(&a), tip);
    fs::remove_dir_all(&draft).unwrap();
    a.ok(&["sync", "keep", "--yes"]);
    assert_ne!(world.tip(&a), tip);
}

/// The lease names the copy that was shown, so another one never goes unseen.
#[cfg(unix)]
#[test]
fn a_copy_that_changes_right_before_it_is_replaced_stays() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let id = a.id();
    let newer = format!("{genuine}{}{}", line(&id, "x"), line(&id, "y"));
    a.forge(&newer);
    let new_tip = world.tip(&a);
    a.forge(&genuine.replacen("needs_you", "working", 1));
    let script = format!(
        "exec git --git-dir '{}' update-ref refs/heads/{} {new_tip}\n",
        world.remote().display(),
        a.branch()
    );
    // Not through the stand-in, which would take it for an overlap.
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|git| git.is_file())
        .unwrap();
    let script = script.replacen("exec git", &format!("exec '{}'", real.display()), 1);
    fs::write(world.dir.path().join("before-push"), script).unwrap();
    let output = a.run(&["sync", "keep", "--yes"]);
    fs::remove_file(world.dir.path().join("before-push")).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.contains("last: 1 event with other content.\n"),
        "{said}"
    );
    assert!(
        said.contains("Now: ") && said.contains("last: 2 events only there.\n"),
        "{said}"
    );
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("nothing was replaced"), "{errors}");
    assert_eq!(world.tip(&a), new_tip);
    assert_eq!(a.log(&id).unwrap(), genuine);
    assert_eq!(a.difference(), json!(["lacks", false, 2, 0, 0, 0]));
}

/// Nothing is known about the copy, and a push that failed must not make it look like another one.
#[test]
fn a_keep_that_fails_accuses_nobody() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.ok(&["sync", "off"]);
    let edited = a.log(&a.id()).unwrap().replacen("needs_you", "working", 1);
    fs::write(a.log_path(&a.id()), edited).unwrap();
    let remote = world.remote();
    assert!(
        !a.run(&["sync", "git", remote.to_str().unwrap()])
            .status
            .success()
    );
    let expected = json!(["differs", null, 0, 1, 0, 0]);
    assert_eq!(a.difference(), expected);
    world.on_remote(&["config", "receive.denyNonFastForwards", "true"], b"");
    for _ in 0..2 {
        assert_eq!(a.run(&["sync", "keep", "--yes"]).status.code(), Some(1));
        assert_eq!(a.difference(), expected);
    }
}

/// As a host that protects the branch does.
#[test]
fn a_host_that_refuses_to_replace_a_branch_is_quoted_and_nothing_changes() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    world.on_remote(&["config", "receive.denyNonFastForwards", "true"], b"");
    let (tip, why) = (world.tip(&a), a.why());
    let output = a.run(&["sync", "keep", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("git push failed") && errors.contains("non-fast-forward"),
        "{errors}"
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("copy-before-keep-1.jsonl")
    );
    assert_eq!(world.tip(&a), tip);
    assert_eq!(a.why(), why);
    world.on_remote(&["config", "receive.denyNonFastForwards", "false"], b"");
    a.ok(&["sync", "keep", "--yes"]);
    assert_eq!(parsed(&a.copy()), a.events(&a.id()));
}

#[cfg(unix)]
#[test]
fn a_person_is_asked_and_only_a_yes_changes_anything() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let forged = genuine.replacen("needs_you", "working", 1);
    for command in ["keep", "restore"] {
        a.forge(&forged);
        let before = a.state();
        for (keys, code) in [
            (&b"n\n"[..], Some(0)),
            (b"\n", Some(0)),
            (b"maybe\n", Some(0)),
            // The end of the input, and Ctrl-C.
            (b"\x04", Some(0)),
            (b"\x03", None),
        ] {
            let (ended, said) = a.answers(&["sync", command], || {}, keys);
            assert_eq!(ended, code, "{command} {keys:?}: {said}");
            assert_eq!(
                said.contains("Nothing was changed."),
                code.is_some(),
                "{said}"
            );
            assert_eq!(a.state(), before, "{command} {keys:?}");
        }
        // Meanwhile, agents go on working and nobody waits for the answer.
        let meanwhile = || {
            a.ask(command);
            assert_eq!(a.run(&["sync"]).status.code(), Some(1));
        };
        let (ended, said) = a.answers(&["sync", command], meanwhile, b"y\n");
        assert_eq!(ended, Some(0), "{said}");
        assert!(a.log(&a.id()).unwrap().contains(command));
        assert_eq!(
            a.log(&a.id()).unwrap().contains("working"),
            command == "restore"
        );
        assert_eq!(a.difference(), Value::Null);
        assert!(a.ok(&["sync"]).contains("log was unchanged"));
        fs::write(a.log_path(&a.id()), &genuine).unwrap();
        a.delete_branch();
        a.ok(&["sync"]);
    }
}

#[cfg(unix)]
#[test]
fn a_yes_counts_only_for_what_was_shown() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let forged = genuine.replacen("needs_you", "working", 1);
    let second = world.repository("second.git");
    for command in ["keep", "restore"] {
        let reset = || {
            fs::write(a.log_path(&a.id()), &genuine).unwrap();
            a.delete_branch();
            a.ok(&["sync"]);
            a.forge(&forged);
        };
        // The copy, the log here, whose log it is and where.
        let other = forged.clone() + &line(&a.id(), "more");
        reset();
        let (ended, said) = a.answers(&["sync", command], || a.forge(&other), b"y\n");
        assert_eq!(ended, Some(1), "{said}");
        assert!(
            said.contains("last: 1 event with other content, 1 only there."),
            "{said}"
        );
        assert!(said.contains("nothing was replaced"), "{said}");
        assert_eq!(a.copy(), other);
        assert_eq!(a.log(&a.id()).unwrap(), genuine);

        // The next two are sent as before, but no longer read here. The last one only adds a line,
        // but no agent writes one with the ID of an event that the copy has.
        let label = format!("\"device_label\":\"device-{}\",", &a.id()[..4]);
        let more = line(&a.id(), "more");
        let copy = format!("{forged}{more}");
        for edited in [
            genuine.replacen("one", "eins", 1),
            genuine.replacen(&label, "", 1),
            genuine.replacen(&label, &format!("{label}{label}"), 1),
            format!("{genuine}{more}"),
        ] {
            assert_ne!(edited, genuine);
            reset();
            a.forge(&copy);
            let edit = || fs::write(a.log_path(&a.id()), &edited).unwrap();
            let (ended, said) = a.answers(&["sync", command], edit, b"y\n");
            assert_eq!(ended, Some(1), "{said}");
            assert!(said.contains("nothing was replaced"), "{said}");
            assert_eq!(a.log(&a.id()).unwrap(), edited);
            assert_eq!(a.copy(), copy);
        }

        reset();
        let setup = fs::read(a.home.join("sync.json")).unwrap();
        let tip = world.tip(&a);
        let refspec = format!("{tip}:refs/heads/{}", a.branch());
        world.on_remote(
            &[
                "push",
                "--quiet",
                "--force",
                second.to_str().unwrap(),
                &refspec,
            ],
            b"",
        );
        let text = String::from_utf8(setup.clone())
            .unwrap()
            .replace("remote.git", "second.git");
        let switch = || fs::write(a.home.join("sync.json"), &text).unwrap();
        let (ended, said) = a.answers(&["sync", command], switch, b"y\n");
        assert_eq!(ended, Some(1), "{said}");
        let args = [
            "--git-dir",
            second.to_str().unwrap(),
            "rev-parse",
            &a.branch(),
        ];
        assert_eq!(world.git(&args, b""), tip);
        fs::write(a.home.join("sync.json"), &setup).unwrap();
        assert!(!a.home.join("copy-before-keep-1.jsonl").exists());
        assert!(!a.home.join("log-before-restore.jsonl").exists());
    }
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

/// Whoever can write to the repository can put anything there, and a default branch cannot be deleted.
#[test]
fn a_copy_that_cannot_be_read_can_be_replaced_too() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.set_up();
    let large = "x".repeat(33 << 20);
    let huge = "x".repeat(101 << 20);
    for (n, (name, content, reason)) in [
        ("other.txt", "x", "its branch has no events.jsonl"),
        ("events.jsonl", &*large, "it is too large"),
        ("events.jsonl", &*huge, "it is too large"),
    ]
    .into_iter()
    .enumerate()
    {
        world.plant(&a.branch(), name, content.as_bytes());
        let before = a.state();
        let errors = a.fails(&["sync"]);
        assert!(
            errors.contains(reason) && errors.contains("`buddy sync keep`"),
            "{errors}"
        );
        assert!(a.fails(&["sync", "restore", "--yes"]).contains(reason));
        // It asks like any other.
        let output = a.run(&["sync", "keep"]);
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(said.contains(&format!("cannot be read: {reason}. So nothing tells")));
        assert_eq!(
            said.contains("Nothing of it can be saved"),
            n != 1,
            "{said}"
        );
        assert_eq!(a.state(), before);
        let said = a.ok(&["sync", "keep", "--yes"]);
        assert_eq!(
            said.contains("Nothing of the copy from before was saved."),
            n != 1
        );
        assert_eq!(parsed(&a.copy()), a.events(&a.id()));
        a.ok(&["sync", "status"]);
        b.ok(&["sync"]);
        assert_eq!(b.events(&a.id()), a.events(&a.id()));
    }
    assert!(a.saved(1) == large);
    assert!(!a.home.join("copy-before-keep-2.jsonl").exists());
}

/// Nothing of it can be compared, so only the mark tells that it is another one.
#[cfg(unix)]
#[test]
fn a_copy_that_cannot_be_read_is_replaced_only_as_it_was_shown() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    world.plant(&a.branch(), "other.txt", b"x");
    let meanwhile = || world.plant(&a.branch(), "other.txt", b"y");
    let (ended, said) = a.answers(&["sync", "keep"], meanwhile, b"y\n");
    assert_eq!(ended, Some(1), "{said}");
    assert!(said.contains("nothing was replaced"), "{said}");
    let file = format!("{}:other.txt", a.branch());
    assert_eq!(world.on_remote(&["show", &file], b""), "y");
}

#[test]
fn a_copy_is_saved_to_the_letter() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    let whole = line(&a.id(), "forged");
    let cut = whole.trim_end();
    for copy in [cut, &whole] {
        a.forge(copy);
        a.ok(&["sync", "keep", "--yes"]);
    }
    assert_eq!((&*a.saved(1), &*a.saved(2)), (cut, &*whole));
}

/// Readers skip the first line of the copy, but a restore mends it, and then that is the one that counts.
#[test]
fn a_restore_asks_if_mending_the_copy_changes_an_event() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let mut nameless = parsed(&genuine).remove(0);
    nameless
        .as_object_mut()
        .unwrap()
        .remove("device_label")
        .unwrap();
    nameless["project"] = json!("forged");
    a.forge(&format!("{nameless}\n{genuine}"));
    a.ok(&["sync", "off"]);
    let remote = world.remote();
    let output = a.run(&["sync", "git", remote.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(a.difference(), json!(["repeats", null, 0, 0, 0, 0]));
    let before = a.state();
    let output = a.run(&["sync", "restore"]);
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.contains("log here: 1 event with other content.\n"),
        "{said}"
    );
    assert_eq!(a.state(), before);
    a.ok(&["sync", "restore", "--yes"]);
    assert!(a.bottles().contains("forged"));
}

/// What a look finds is on record, whatever becomes of the command.
#[test]
fn what_the_question_shows_is_known_from_then_on() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    assert_eq!(a.difference(), Value::Null);
    assert_eq!(a.run(&["sync", "keep"]).status.code(), Some(1));
    assert_eq!(a.difference(), json!(["lacks", false, 1, 0, 0, 0]));
}

#[cfg(unix)]
#[test]
fn an_answer_counts_only_after_the_question() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    a.forge(&genuine.replacen("needs_you", "working", 1));
    let before = a.state();
    for command in ["keep", "restore"] {
        let fetches = git.fetches();
        git.hold();
        let command = a.command(&["sync", command]);
        let (mut child, tty, mut master) = terminal::spawn(command, true);
        let output = terminal::read_in_background(master.try_clone().unwrap());
        wait_until("the fetch", || git.fetches() > fetches);
        master.write_all(b"y\ny\ny").unwrap();
        // The terminal repeats what it has got.
        assert!(terminal::wait_for(&output, b"y\r\ny\r\ny"));
        git.let_go();
        assert!(terminal::wait_for_question(&output, &tty));
        thread::sleep(Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_none(), "it took an old answer");
        master.write_all(b"n\n").unwrap();
        assert_eq!(terminal::wait(&mut child).code(), Some(0));
        assert_eq!(a.state(), before);
    }
}

#[cfg(unix)]
#[test]
fn half_a_terminal_is_none() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    let before = a.state();
    for is_input in [false, true] {
        let (tty, mut master) = terminal::open((80, 20));
        let mut command = a.command(&["sync", "keep"]);
        command.stderr(Stdio::piped());
        if is_input {
            command.stdin(tty).stdout(Stdio::piped());
        } else {
            command.stdin(Stdio::piped()).stdout(tty);
        }
        let mut child = spawn(&mut command);
        if is_input {
            master.write_all(b"y\n").unwrap();
        } else {
            child.stdin.take().unwrap().write_all(b"y\n").unwrap();
        }
        assert_eq!(terminal::wait(&mut child).code(), Some(1), "{is_input}");
        let mut errors = String::new();
        std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut errors).unwrap();
        assert!(errors.contains(NO_TERMINAL), "{errors}");
        assert_eq!(a.state(), before);
    }
}

/// Only while it asks does a signal end Buddy at once. After that, it says what became of the log.
#[cfg(unix)]
#[test]
fn a_signal_during_the_push_after_a_yes_is_answered() {
    use rustix::process::{Pid, Signal, kill_process};

    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    let tip = world.tip(&a);
    let pushing = git.dir.join("pushing");
    let script = format!("echo x > '{}'; exec /bin/sleep 20\n", pushing.display());
    fs::write(git.dir.join("before-push"), script).unwrap();
    let command = a.command(&["sync", "keep"]);
    let (mut child, tty, mut master, output) = terminal::spawn_asking(command, (200, 20));
    assert!(terminal::wait_for_question(&output, &tty));
    master.write_all(b"y\n").unwrap();
    wait_until("the push", || pushing.exists());
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    assert_eq!(terminal::wait(&mut child).code(), Some(1));
    let wanted = b"stopped by a signal. The next `buddy sync` tells";
    assert!(terminal::wait_for(&output, wanted));
    assert_eq!(world.tip(&a), tip);
    assert_eq!(a.difference()[0], "unknown");
    fs::remove_file(git.dir.join("before-push")).unwrap();
    let _ = fs::remove_dir(git.dir.join("busy"));
    assert!(a.why().starts_with(NOT_OURS));
}

/// Nobody can compare such a copy, so its replacement must be on record in another way than one of a copy that
/// differs. Else the log here seems to be all there is, and another Buddy could hatch.
#[cfg(unix)]
#[test]
fn a_keep_of_an_unreadable_copy_that_may_have_arrived_is_not_forgotten() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    world.plant(&a.branch(), "other.txt", b"x");
    let remote = world.remote();
    let away = world.dir.path().join("away.git");
    let script = format!("mv '{}' '{}'\n", remote.display(), away.display());
    fs::write(git.dir.join("before-push"), script).unwrap();
    assert_eq!(a.difference(), Value::Null);
    let output = a.run(&["sync", "keep", "--yes"]);
    fs::remove_file(git.dir.join("before-push")).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("The next `buddy sync` tells"), "{errors}");
    let unknown = json!(["unknown", null, 0, 0, 0, 0]);
    assert_eq!(a.difference(), unknown);
    assert_eq!(a.run(&["hatch", "Momo"]).status.code(), Some(1));
    // As long as nothing can be compared, that stays.
    a.fails(&["sync"]);
    assert_eq!(a.difference(), unknown);
    fs::rename(&away, &remote).unwrap();
    assert!(a.fails(&["sync"]).contains("cannot be read"));
    assert_eq!(a.difference(), unknown);
    a.ok(&["sync", "keep", "--yes"]);
    assert_eq!(a.difference(), Value::Null);
    a.ok(&["hatch", "Momo"]);
}

/// What another device did about a forged event is its own, and `keep` cannot take that back.
#[test]
fn who_opened_a_forged_bottle_keeps_that_event_and_nothing_else() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.set_up();
    let xp = b.ok(&["level", "--json"]);
    let genuine = a.log(&a.id()).unwrap();
    let mut forged = parsed(&genuine).remove(0);
    forged["id"] = json!("00000000-0000-4000-8000-0000000000ff");
    forged["session"] = json!("forged session");
    forged["project"] = json!("forged project");
    // Else the genuine one is the first to open.
    forged["at"] = json!(forged["at"].as_u64().unwrap() - 60_000);
    a.forge(&format!("{genuine}{forged}\n"));
    b.ok(&["sync"]);
    assert!(b.bottles().contains("forged project"));
    assert!(b.ok(&["open"]).contains("forged"));
    let id = b.id();
    a.ok(&["sync", "keep", "--yes"]);
    for device in [&b, &a, &b] {
        device.ok(&["sync"]);
    }
    for device in [&a, &b] {
        assert!(!device.bottles().contains("forged"));
        assert!(device.bottles().contains("one"));
        let log = device.log(&id).unwrap();
        assert!(log.contains("forged session") && log.contains("forged project"));
        assert_eq!(device.ok(&["level", "--json"]), xp);
    }
}

/// Whoever can change files here can act for another device. That one still loses nothing of its own.
#[test]
fn a_device_whose_log_another_one_replaced_sends_it_again() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    b.ask("one");
    b.set_up();
    a.ask("here");
    a.set_up();
    fs::write(a.home.join("device-id"), b.id()).unwrap();
    b.ask("two");
    b.ok(&["sync"]);
    let whole = b.events(&b.id());
    assert!(a.why().contains(LACKS));
    a.ok(&["sync", "keep", "--yes"]);
    assert_eq!(parsed(&b.copy()).len(), 1);
    b.ok(&["sync"]);
    assert_eq!(b.events(&b.id()), whole);
    assert_eq!(parsed(&b.copy()), whole);
}

/// What is about to be replaced is on record before the push begins.
#[cfg(unix)]
#[test]
fn a_keep_that_is_killed_during_the_push_leaves_a_record() {
    use rustix::process::{Pid, Signal, kill_process};

    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    world.plant(&a.branch(), "other.txt", b"x");
    let [pushing, go] = ["pushing", "go"].map(|name| git.dir.join(name));
    let script = format!(
        "echo x > '{}'; while [ ! -e '{}' ]; do /bin/sleep 0.02; done\n",
        pushing.display(),
        go.display()
    );
    fs::write(git.dir.join("before-push"), script).unwrap();
    let mut child = spawn(&mut a.command(&["sync", "keep", "--yes"]));
    wait_until("the push", || pushing.exists());
    kill_process(Pid::from_child(&child), Signal::KILL).unwrap();
    child.wait().unwrap();
    assert_eq!(a.difference()[0], "unknown");
    // Git goes on, and the log arrives after all.
    fs::write(&go, "").unwrap();
    wait_until("the end of git", || !git.dir.join("busy").exists());
    a.ok(&["sync"]);
    assert_eq!(a.difference(), Value::Null);
    assert_eq!(parsed(&a.copy()), a.events(&a.id()));
}
