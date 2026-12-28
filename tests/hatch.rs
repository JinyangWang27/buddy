//! Runs the real binary to check `buddy hatch`, `buddy rename` and `buddy status` in temporary data directories.

mod sheet;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use sheet::{install, png, sheet_size};

const A: &str = "00000000-0000-4000-8000-00000000000a";
const B: &str = "00000000-0000-4000-8000-00000000000b";
const AT: u64 = 1_800_000_000_000;

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .env("BUDDY_HOME", home)
        // Nothing of the person who runs the tests is found.
        .env("HOME", home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn run(home: &Path, args: &[&str]) -> Output {
    command(home, args).output().unwrap()
}

fn ok(home: &Path, args: &[&str]) -> String {
    let output = run(home, args);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {errors}");
    assert_eq!(errors, "", "{args:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn status(home: &Path) -> Value {
    serde_json::from_str(&ok(home, &["status", "--json"])).unwrap()
}

fn name(home: &Path) -> Value {
    status(home)["buddy"]["name"].clone()
}

/// A line that hatches a Buddy, as a device writes it.
fn hatched(device: &str, id: &str, at: u64, name: &str) -> Value {
    json!({
        "v": 1, "id": id, "device": device, "device_label": "desk", "at": at,
        "host": "", "session": "", "project": "", "kind": "hatched",
        "buddy": device, "name": name, "species": "ember",
    })
}

/// A data directory with these logs, each named after its device.
fn home(logs: &[(&str, &[Value])]) -> TempDir {
    let home = tempdir().unwrap();
    let events = home.path().join("events");
    fs::create_dir(&events).unwrap();
    for (device, lines) in logs {
        let log: String = lines.iter().map(|line| format!("{line}\n")).collect();
        fs::write(events.join(format!("{device}.jsonl")), log).unwrap();
    }
    home
}

/// Every file of a data directory with its content.
fn files(home: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(home).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(self::files(&path));
        } else {
            files.push((path.display().to_string(), fs::read(&path).unwrap()));
        }
    }
    files.sort();
    files
}

#[test]
fn a_hatched_buddy_is_the_same_in_another_process() {
    let home = tempdir().unwrap();
    let home = home.path();
    let said = ok(home, &["hatch", " Momo ", "--species", "ember"]);
    assert_eq!(said, "Momo the ember has hatched.\n");
    ok(home, &["device-name", "studio"]);

    let answer = status(home);
    assert_eq!(status(home), answer);
    let buddy = &answer["buddy"];
    let id = buddy["id"].as_str().unwrap();
    assert_eq!(id.len(), 36);
    assert!(buddy["hatched_at"].as_u64().unwrap() > 0);
    let expected = json!({
        "v": 1,
        "buddy": {
            "id": id, "name": "Momo", "species": "ember",
            // The name of now, not the one it had when it hatched.
            "hatched_at": buddy["hatched_at"], "hatched_on": "studio",
        },
        "level": 1, "xp": 0,
        // What is in it has a test in `look.rs`.
        "looks": answer["looks"],
        "data_directory": home.to_str().unwrap(),
    });
    assert_eq!(answer, expected);
    assert_eq!(
        ok(home, &["status"]),
        format!("Momo the ember\nLevel 1, 0 XP\nIt hatched just now on studio\nID {id}\n")
    );
}

#[test]
fn the_status_tells_which_pet_of_the_users_own_is_drawn_or_why_none_is() {
    let home = tempdir().unwrap();
    let home = home.path();
    fs::create_dir(home.join("pets")).unwrap();
    let text = "No Buddy yet. Hatch one with `buddy hatch [NAME]`.\nLevel 1, 0 XP\n";
    assert_eq!(ok(home, &["status"]), text);
    assert!(status(home).get("own_pet").is_none());

    let torn = "pet a-torn-one not shown: its sprite sheet is damaged, or neither PNG nor WebP";
    install(home, "a-torn-one", "sheet.png", b"no picture");
    assert_eq!(
        ok(home, &["status"]),
        format!("{text}Drawn as a species: {torn}\n")
    );
    let expected = json!({"drawn": null, "why_not": torn});
    assert_eq!(status(home)["own_pet"], expected);
    assert_eq!(status(home)["v"], 1);

    let sheet = own_sheet();
    install(home, "mine", "sheet.png", &sheet);
    assert_eq!(
        ok(home, &["status"]),
        format!("{text}Drawn as your own pet mine\n")
    );
    let expected = json!({"drawn": "mine", "why_not": null});
    assert_eq!(status(home)["own_pet"], expected);

    install(home, "other", "sheet.png", &sheet);
    let why = &status(home)["own_pet"]["why_not"];
    assert!(why.as_str().unwrap().contains("there are several"));
}

/// The sheet of a pet that can be read.
fn own_sheet() -> Vec<u8> {
    let (width, height) = sheet_size(9);
    // One block in the first frame of the idle row.
    let pixel = |i: u32| {
        [if i % width < 90 && i / width < 90 {
            255
        } else {
            0
        }; 4]
    };
    let pixels: Vec<u8> = (0..width * height).flat_map(pixel).collect();
    png(&pixels, (width, height))
}

#[test]
fn beside_a_pet_of_the_users_own_the_species_is_only_a_stand_in() {
    for (args, species, said) in [
        (
            &["hatch"][..],
            "sprout",
            "Levey has hatched. It is drawn as your own pet dragon.\n",
        ),
        // Whoever chose a species learns what became of it, also if it is the usual one.
        (
            &["hatch", "--species", "sprout"],
            "sprout",
            "Levey has hatched. It is drawn as your own pet dragon, and as the sprout where that cannot \
             be drawn.\n",
        ),
        (
            &["hatch", "--species", "ember"],
            "ember",
            "Levey has hatched. It is drawn as your own pet dragon, and as the ember where that cannot \
             be drawn.\n",
        ),
    ] {
        let home = tempdir().unwrap();
        let home = home.path();
        ok(home, &["device-name", "studio"]);
        install(home, "dragon", "sheet.png", &own_sheet());
        assert_eq!(ok(home, args), said);
        assert_eq!(
            ok(home, &["hatch", "Other", "--species", "pebble"]),
            "Levey is already here, hatched just now on studio. Nothing was changed.\n"
        );
        let answer = status(home);
        assert_eq!(answer["buddy"]["species"], species);
        assert_eq!(answer["own_pet"]["drawn"], "dragon");
        let id = answer["buddy"]["id"].as_str().unwrap();
        assert_eq!(
            ok(home, &["status"]),
            format!(
                "Levey\nLevel 1, 0 XP\nIt hatched just now on studio\nID {id}\n\
                 Drawn as your own pet dragon, and as the {species} where that cannot be drawn\n"
            )
        );

        // With a second pet, the views draw the species, so it is part of the name again.
        install(home, "other", "sheet.png", &own_sheet());
        let text = ok(home, &["status"]);
        assert!(
            text.starts_with(&format!("Levey the {species}\n")),
            "{text}"
        );
        assert!(text.contains("\nDrawn as a species: "), "{text}");
        let text = ok(home, &["hatch"]);
        let expected = format!("Levey the {species} is already here");
        assert!(text.starts_with(&expected), "{text}");
    }
}

#[test]
fn without_a_name_and_a_species_it_is_levey_the_sprout() {
    let home = tempdir().unwrap();
    let said = ok(home.path(), &["hatch"]);
    assert_eq!(said, "Levey the sprout has hatched.\n");
}

#[test]
fn a_second_hatch_writes_nothing_and_says_who_is_there() {
    let home = tempdir().unwrap();
    let home = home.path();
    ok(home, &["hatch", "Momo"]);
    ok(home, &["device-name", "studio"]);
    let before = files(home);
    let said = ok(home, &["hatch", "Other", "--species", "glint"]);
    let expected =
        "Momo the sprout is already here, hatched just now on studio. Nothing was changed.\n";
    assert_eq!(said, expected);
    assert_eq!(files(home), before);
}

#[test]
fn a_hatch_without_its_line_break_is_found_and_gets_no_rival() {
    let home = home(&[]);
    let home = home.path();
    fs::write(home.join("device-id"), A).unwrap();
    let log = home.join(format!("events/{A}.jsonl"));
    // Long ago by any clock, and cut short right before the line break.
    fs::write(&log, hatched(A, "1", 1, "Momo").to_string()).unwrap();
    assert_eq!(status(home)["buddy"], Value::Null);

    let said = ok(home, &["hatch", "Other"]);
    assert!(said.starts_with("Momo the ember is already here"), "{said}");
    assert!(said.ends_with(" Nothing was changed.\n"), "{said}");
    assert_eq!(name(home), "Momo");

    // Only its line was closed. From then on nothing is written at all.
    let line = format!("{}\n", hatched(A, "1", 1, "Momo"));
    assert_eq!(fs::read_to_string(&log).unwrap(), line);
    let before = files(home);
    let said = ok(home, &["hatch", "Other"]);
    assert!(said.ends_with(" Nothing was changed.\n"), "{said}");
    assert_eq!(files(home), before);
}

#[cfg(unix)]
#[test]
fn what_cannot_be_read_stops_a_hatch_and_is_told_by_the_status() {
    use std::os::unix::fs::PermissionsExt;

    if rustix::process::geteuid().is_root() {
        return;
    }
    let momo = hatched(A, "1", AT, "Momo");
    let home = home(&[(A, &[momo]), (B, &[hatched(B, "2", AT + 1, "Late")])]);
    let home = home.path();
    let events = home.join("events");
    let log = events.join(format!("{A}.jsonl"));
    let names = || {
        let entries = fs::read_dir(home).unwrap();
        entries.map(|e| e.unwrap().file_name()).collect::<Vec<_>>()
    };
    let before = files(home);
    for (path, mode, what, seen) in [
        (&log, 0o644, "the event log", json!("Late")),
        (&events, 0o755, "the event logs", Value::Null),
    ] {
        let allow = |mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        // Without the other log, only the file that cannot be read may hold a Buddy.
        let other = events.join(format!("{B}.jsonl"));
        let away = home.join("away");
        fs::rename(&other, &away).unwrap();
        allow(0o000);
        let hatch = run(home, &["hatch", "Other"]);
        let left = names();
        allow(mode);
        fs::rename(&away, &other).unwrap();
        assert_eq!(hatch.status.code(), Some(1));
        assert!(hatch.stdout.is_empty());
        let errors = String::from_utf8(hatch.stderr).unwrap();
        assert!(
            errors.starts_with(&format!("buddy hatch: cannot read {what}")),
            "{errors}"
        );
        assert_eq!(errors.lines().count(), 1, "{errors}");
        assert_eq!(left.len(), 2, "{left:?}");
        assert_eq!(files(home), before);

        // The status shows what it has.
        allow(0o000);
        let output = run(home, &["status", "--json"]);
        allow(mode);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stderr.is_empty());
        let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(answer["buddy"]["name"], seen);
        assert_eq!(answer["gaps"].as_array().unwrap().len(), 1);
        allow(0o000);
        let output = run(home, &["status"]);
        allow(mode);
        assert_eq!(output.status.code(), Some(1));
        let errors = String::from_utf8(output.stderr).unwrap();
        let start = format!("buddy status: incomplete, cannot read {what}");
        assert!(errors.starts_with(&start), "{errors}");
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(!said.contains("Hatch one"), "{said}");
    }
    assert_eq!(name(home), "Momo");
}

#[test]
fn a_buddy_from_another_device_is_adopted_without_writing() {
    let home = home(&[(A, &[hatched(A, "1", AT, "Momo")])]);
    let before = files(home.path());
    let said = ok(home.path(), &["hatch", "Other"]);
    assert!(said.starts_with("Momo the ember is already here"), "{said}");
    assert_eq!(files(home.path()), before);
}

#[test]
fn hatching_at_the_same_moment_gives_one_buddy() {
    let home = tempdir().unwrap();
    let names: Vec<String> = (0..8).map(|n| format!("Buddy {n}")).collect();
    let children: Vec<_> = names
        .iter()
        .map(|name| command(home.path(), &["hatch", name]).spawn().unwrap())
        .collect();
    let said: Vec<String> = children
        .into_iter()
        .map(|child| {
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success());
            String::from_utf8(output.stdout).unwrap()
        })
        .collect();
    let name = name(home.path());
    let name = name.as_str().unwrap();
    assert!(said.iter().all(|text| text.starts_with(name)), "{said:?}");
    let new = said.iter().filter(|text| text.contains("has hatched"));
    assert_eq!(new.count(), 1);
}

#[test]
fn a_wrong_species_or_name_writes_nothing() {
    let parent = tempdir().unwrap();
    let home = parent.path().join("home");
    for args in [
        &["hatch", "Momo", "--species", "unicorn"][..],
        &["hatch", ""],
        &["hatch", "  "],
        &["hatch", &"x".repeat(33)],
        &["hatch", "a\nb"],
    ] {
        let output = run(&home, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty() && !output.stderr.is_empty());
    }
    assert!(!home.exists());
}

#[test]
fn two_hatches_give_the_earlier_buddy_in_either_read_order() {
    for (one, other) in [(A, B), (B, A)] {
        let early = hatched(one, "9", AT, "Early");
        let late = hatched(other, "1", AT + 1, "Late");
        let home = home(&[(one, &[early]), (other, &[late])]);
        assert_eq!(name(home.path()), "Early");
    }
}

#[test]
fn a_tie_goes_to_the_lower_event_id() {
    for (one, other) in [(A, B), (B, A)] {
        let low = hatched(one, "1", AT, "Low");
        let high = hatched(other, "2", AT, "High");
        assert_eq!(name(home(&[(one, &[low]), (other, &[high])]).path()), "Low");
    }
}

#[test]
fn an_invalid_hatch_is_skipped_and_never_shown() {
    let good = hatched(B, "2", AT + 1, "Good");
    for (field, value) in [
        ("name", json!("a\u{1b}[2Jb")),
        ("name", json!("")),
        ("name", json!("x".repeat(33))),
        ("name", json!(7)),
        ("species", json!("Unicorn")),
        ("species", json!("a\u{1b}[2Jb")),
        ("species", Value::Null),
        ("buddy", json!("../../etc")),
        ("at", json!(-1)),
        ("v", json!(2)),
    ] {
        let mut bad = hatched(A, "1", AT, "Bad");
        bad[field] = value;
        let both = home(&[(A, &[bad.clone()]), (B, std::slice::from_ref(&good))]);
        assert_eq!(name(both.path()), "Good", "{bad}");
        // Alone it does not keep the user from hatching one.
        let alone = home(&[(A, &[bad.clone()])]);
        assert_eq!(status(alone.path())["buddy"], Value::Null, "{bad}");
        ok(alone.path(), &["hatch", "Mine"]);
        assert_eq!(name(alone.path()), "Mine", "{bad}");
    }
}

#[test]
fn a_species_of_a_newer_version_is_no_reason_to_hatch_another() {
    let mut newer = hatched(A, "1", AT, "Momo");
    newer["species"] = json!("unicorn");
    let home = home(&[(A, &[newer])]);
    let home = home.path();
    let said = ok(home, &["status"]);
    assert!(said.starts_with("Momo the unicorn\n"), "{said}");
    let hint = "This version of Buddy does not know the unicorn and draws a sprout instead. A newer version of Buddy may know it.";
    assert!(said.contains(hint), "{said}");
    assert_eq!(status(home)["buddy"]["species"], "unicorn");
    // With a pet of the user's own, no sprout is drawn.
    install(home, "mine", "sheet.png", &own_sheet());
    let said = ok(home, &["status"]);
    let end = "\nDrawn as your own pet mine, and as the sprout where that cannot be drawn\n\
               This version of Buddy does not know the unicorn. A newer version of Buddy may know it.\n";
    assert!(said.ends_with(end), "{said}");
    fs::remove_dir_all(home.join("pets")).unwrap();
    let said = ok(home, &["hatch", "Second"]);
    assert!(
        said.starts_with("Momo the unicorn is already here"),
        "{said}"
    );
    let said = ok(home, &["rename", "Kiki"]);
    assert_eq!(said, "Momo the unicorn is now called Kiki.\n");
    assert_eq!(name(home), "Kiki");
}

#[test]
fn a_name_with_direction_characters_counts_and_is_shown_without_them() {
    let raw = "a\u{202e}b\u{2066}c";
    let home = home(&[(A, &[hatched(A, "1", AT, raw)])]);
    let home = home.path();
    assert_eq!(name(home), "a?b?c");
    for args in [&["status"][..], &["hatch"], &["watch"]] {
        let text = ok(home, args);
        assert!(text.contains("a?b?c"), "{text}");
        assert!(!text.contains(['\u{202e}', '\u{2066}']), "{text}");
    }
    // It is compared as it is in the log.
    let same = ok(home, &["rename", raw]);
    assert_eq!(
        same,
        "Your Buddy is already called a?b?c. Nothing was changed.\n"
    );
    let renamed = ok(home, &["rename", "x\u{200f}y"]);
    assert_eq!(renamed, "a?b?c the ember is now called x?y.\n");
}

#[test]
fn the_name_of_another_device_cannot_control_the_terminal() {
    let mut line = hatched(A, "1", AT, "Momo");
    line["device_label"] = "a\u{1b}[2J\nb".into();
    let home = home(&[(A, &[line])]);
    assert!(ok(home.path(), &["status"]).contains(" on a?[2J?b\n"));
    assert!(ok(home.path(), &["hatch"]).contains(" on a?[2J?b."));
    assert_eq!(status(home.path())["buddy"]["hatched_on"], "a?[2J?b");
}

#[test]
fn logs_without_a_hatch_have_a_level_but_no_buddy() {
    let event = |id: &str, at: u64, kind: &str| {
        json!({
            "v": 1, "id": id, "device": A, "device_label": "desk", "at": at,
            "host": "claude", "session": "s", "project": "web", "kind": kind,
        })
    };
    let turn = [
        event("0", AT - 20_000, "working"),
        event("1", AT, "finished"),
    ];
    let old = home(&[(A, &turn)]);
    let missing = old.path().join("missing");
    for (home, xp) in [(old.path(), 10), (&missing, 0)] {
        let before = files(old.path());
        let answer = status(home);
        assert_eq!(
            answer,
            json!({
                "v": 1, "buddy": null, "level": 1, "xp": xp, "looks": answer["looks"],
                "data_directory": home.to_str().unwrap(),
            })
        );
        assert_eq!(
            ok(home, &["status"]),
            format!("No Buddy yet. Hatch one with `buddy hatch [NAME]`.\nLevel 1, {xp} XP\n")
        );
        assert_eq!(files(old.path()), before);
    }

    // The hatch earns nothing and changes no view.
    let views = || [&["level", "--json"][..], &["watch"]].map(|args| ok(old.path(), args));
    let before = views();
    ok(old.path(), &["hatch"]);
    assert_eq!(views(), before);
}

/// A line that renames the Buddy with this ID, as a device writes it.
fn renamed(device: &str, id: &str, at: u64, buddy: &str, name: &str) -> Value {
    json!({
        "v": 1, "id": id, "device": device, "device_label": "desk", "at": at,
        "host": "", "session": "", "project": "", "kind": "renamed",
        "buddy": buddy, "name": name,
    })
}

#[test]
fn a_renamed_buddy_is_the_same_buddy_under_its_new_name() {
    let home = tempdir().unwrap();
    let home = home.path();
    ok(home, &["hatch", "Momo", "--species", "ember"]);
    let mut expected = status(home);
    for (args, name, said) in [
        (
            ["rename", " Kiki "],
            "Kiki",
            "Momo the ember is now called Kiki.\n",
        ),
        (
            ["rename", "Lulu"],
            "Lulu",
            "Kiki the ember is now called Lulu.\n",
        ),
        // Also back to one it had before.
        (
            ["rename", "Momo"],
            "Momo",
            "Lulu the ember is now called Momo.\n",
        ),
    ] {
        assert_eq!(ok(home, &args), said);
        // Nothing else changes, not even the XP.
        expected["buddy"]["name"] = name.into();
        assert_eq!(status(home), expected);
        let text = ok(home, &["status"]);
        assert!(text.starts_with(&format!("{name} the ember\n")), "{text}");
        let text = ok(home, &["hatch", "Other"]);
        let here = format!("{name} the ember is already here, hatched ");
        assert!(text.starts_with(&here), "{text}");
        let text = ok(home, &["watch"]);
        assert_eq!(
            text,
            format!("{name} is enjoying the sunshine on the beach.\n")
        );
    }

    let before = files(home);
    let said = "Your Buddy is already called Momo. Nothing was changed.\n";
    assert_eq!(ok(home, &["rename", "Momo"]), said);
    assert_eq!(files(home), before);

    // The species is no part of the name beside a pet of the user's own.
    install(home, "dragon", "sheet.png", &own_sheet());
    assert_eq!(ok(home, &["rename", "Kiki"]), "Momo is now called Kiki.\n");
}

#[test]
fn the_latest_name_counts_in_either_read_order_and_only_for_the_buddy_that_counts() {
    for (one, other) in [(A, B), (B, A)] {
        let born = hatched(one, "0", AT, "Born");
        let late = renamed(other, "1", AT + 2, one, "Late");
        for (earlier, expected) in [
            (renamed(one, "2", AT + 1, one, "Early"), "Late"),
            // The higher ID of two at the same time.
            (renamed(one, "2", AT + 2, one, "Same"), "Same"),
        ] {
            let logs = home(&[
                (one, &[born.clone(), earlier]),
                (other, std::slice::from_ref(&late)),
            ]);
            assert_eq!(name(logs.path()), expected);
        }
        // The Buddy of the other device lost to the earlier hatch, and its new name with it.
        let lost = hatched(other, "3", AT + 1, "Lost");
        let vain = renamed(other, "4", AT + 9, other, "Vain");
        let logs = home(&[(one, std::slice::from_ref(&born)), (other, &[lost, vain])]);
        assert_eq!(name(logs.path()), "Born");
    }
}

#[test]
fn an_invalid_rename_is_skipped_and_never_shown() {
    for (field, value) in [
        ("name", json!("a\u{1b}[2Jb")),
        ("name", json!("")),
        ("name", json!(" x")),
        ("name", json!("x".repeat(33))),
        ("name", json!(7)),
        ("buddy", json!(null)),
        ("at", json!(-1)),
        ("v", json!(2)),
    ] {
        let mut bad = renamed(B, "3", AT + 2, A, "Bad");
        bad[field] = value;
        let good = renamed(A, "2", AT + 1, A, "Good");
        let logs = home(&[
            (A, &[hatched(A, "1", AT, "Born"), good]),
            (B, &[bad.clone()]),
        ]);
        assert_eq!(name(logs.path()), "Good", "{bad}");
    }
}

#[test]
fn a_name_given_here_counts_after_one_from_a_clock_that_runs_ahead() {
    // The year 2100.
    let ahead = 4_102_444_800_000;
    let theirs = renamed(B, "2", ahead, A, "Ahead");
    let home = home(&[(A, &[hatched(A, "1", AT, "Born")]), (B, &[theirs])]);
    let said = ok(home.path(), &["rename", "Mine"]);
    assert_eq!(said, "Ahead the ember is now called Mine.\n");
    assert_eq!(name(home.path()), "Mine");
}

#[test]
fn a_name_without_its_line_break_counts_before_the_next_one() {
    let home = home(&[]);
    let home = home.path();
    fs::write(home.join("device-id"), A).unwrap();
    let (born, later) = (
        hatched(A, "1", AT, "Born"),
        renamed(A, "2", 4_102_444_800_000, A, "Later"),
    );
    fs::write(
        home.join(format!("events/{A}.jsonl")),
        format!("{born}\n{later}"),
    )
    .unwrap();
    assert_eq!(name(home), "Born");
    let said = "Later the ember is now called Mine.\n";
    assert_eq!(ok(home, &["rename", "Mine"]), said);
    assert_eq!(name(home), "Mine");
}

#[test]
fn a_rename_closes_the_last_line_before_it_looks_for_the_buddy() {
    let home = home(&[]);
    let home = home.path();
    fs::write(home.join("device-id"), A).unwrap();
    let log = home.join(format!("events/{A}.jsonl"));
    // The hatch itself lacks its line break.
    fs::write(&log, hatched(A, "1", AT, "Momo").to_string()).unwrap();
    let said = "Momo the ember is now called Mine.\n";
    assert_eq!(ok(home, &["rename", "Mine"]), said);
    assert_eq!(name(home), "Mine");

    // The name asked for is the known one, but another one is about to count.
    let later = renamed(A, "3", 4_102_444_800_000, A, "Later");
    let text = fs::read_to_string(&log).unwrap();
    fs::write(&log, format!("{text}{later}")).unwrap();
    assert_eq!(name(home), "Mine");
    let said = "Later the ember is now called Mine.\n";
    assert_eq!(ok(home, &["rename", "Mine"]), said);
    assert_eq!(name(home), "Mine");

    // The other way round, the name is there already, and only its line is closed.
    let last = renamed(A, "4", 4_102_444_900_000, A, "Last");
    let text = fs::read_to_string(&log).unwrap();
    fs::write(&log, format!("{text}{last}")).unwrap();
    let said = "Your Buddy is already called Last. Nothing was changed.\n";
    assert_eq!(ok(home, &["rename", "Last"]), said);
    assert_eq!(fs::read_to_string(&log).unwrap(), format!("{text}{last}\n"));
}

#[test]
fn renaming_fails_without_a_buddy_or_with_a_name_that_is_none() {
    let parent = tempdir().unwrap();
    let home = parent.path().join("home");
    let output = run(&home, &["rename", "Momo"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let errors = "buddy rename: there is no Buddy yet, hatch one with `buddy hatch [NAME]`\n";
    assert_eq!(String::from_utf8(output.stderr).unwrap(), errors);
    for args in [
        &["rename"][..],
        &["rename", ""],
        &["rename", "  "],
        &["rename", &"x".repeat(33)],
        &["rename", "a\nb"],
    ] {
        assert_eq!(run(&home, args).status.code(), Some(2), "{args:?}");
    }
    assert!(!home.exists());
}

#[cfg(unix)]
#[test]
fn what_cannot_be_read_stops_a_rename() {
    use std::os::unix::fs::PermissionsExt;

    if rustix::process::geteuid().is_root() {
        return;
    }
    let home = home(&[
        (A, &[hatched(A, "1", AT, "Momo")]),
        (B, &[renamed(B, "2", AT + 1, A, "Kiki")]),
    ]);
    let home = home.path();
    let before = files(home);
    let log = home.join(format!("events/{B}.jsonl"));
    let allow = |mode| fs::set_permissions(&log, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    let output = run(home, &["rename", "Other"]);
    allow(0o644);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let errors = String::from_utf8(output.stderr).unwrap();
    let start = "buddy rename: cannot read the event log";
    assert!(errors.starts_with(start), "{errors}");
    assert_eq!(files(home), before);
}

/// A lock of the data directory that somebody holds.
fn hold(home: &Path, name: &str) -> fs::File {
    let lock = fs::File::create(home.join(name)).unwrap();
    lock.lock().unwrap();
    lock
}

#[test]
fn a_command_that_waits_in_vain_says_what_runs_and_names_no_file() {
    let momo = hatched(A, "1", AT, "Momo");
    let (none, one) = (home(&[]), home(&[(A, std::slice::from_ref(&momo))]));
    // Its last line lacks the line break, which has to be written first.
    let unfinished = home(&[]);
    fs::write(unfinished.path().join("device-id"), A).unwrap();
    let log = unfinished.path().join(format!("events/{A}.jsonl"));
    fs::write(log, momo.to_string()).unwrap();
    let hatch = "another `buddy hatch`, `buddy rename` or `buddy species` is running";
    thread::scope(|scope| {
        for (home, lock, args, text) in [
            (&none, "hatch.lock", &["hatch", "Kiki"][..], hatch),
            (&one, "hatch.lock", &["rename", "Kiki"], hatch),
            (
                &unfinished,
                "log.lock",
                &["rename", "Kiki"],
                "`buddy sync restore` is replacing this device's log",
            ),
            (
                &one,
                "strips.lock",
                &["strip", "on"],
                "another `buddy strip` or a hook that opens a strip is running",
            ),
        ] {
            scope.spawn(move || {
                let _lock = hold(home.path(), lock);
                let output = run(home.path(), args);
                assert_eq!(output.status.code(), Some(1), "{args:?}");
                assert!(output.stdout.is_empty(), "{args:?}");
                let errors = String::from_utf8(output.stderr).unwrap();
                assert_eq!(errors, format!("buddy {}: {text}\n", args[0]));
            });
        }
    });
}

#[test]
fn after_a_loss_the_status_leads_to_the_way_out_and_nothing_hatches() {
    const WAY: &str = "the sync repository may hold your Buddy: the log here may lack events that the sync \
                       repository holds, or differ from them. `buddy sync` compares the two and says what helps";
    let other = json!({
        "v": 1, "id": "7", "device": A, "device_label": "desk", "at": AT, "host": "claude",
        "session": "s", "project": "web", "kind": "working",
    });
    let setup = r#"{"transport":"git","url":"/nowhere/x.git"}"#;
    for (record, is_set_up, is_lost) in [
        // Noticed by a sync of an earlier version, which kept neither why nor how much.
        (json!({"attempt": AT, "is_held_back": true}), true, true),
        // The log holds fewer lines than at the last one. They may have repeated an event.
        (json!({"attempt": AT, "sent": 2}), true, true),
        (json!({"attempt": AT, "sent": 1}), true, false),
        // As an older version wrote it.
        (json!({"attempt": AT, "success": AT}), true, false),
        (json!({"attempt": AT, "is_held_back": true}), false, false),
    ] {
        let home = home(&[(A, std::slice::from_ref(&other))]);
        let home = home.path();
        fs::write(home.join("device-id"), A).unwrap();
        if is_set_up {
            fs::write(home.join("sync.json"), setup).unwrap();
        }
        fs::write(home.join("sync-status.json"), record.to_string()).unwrap();
        let before = files(home);
        let said = ok(home, &["status"]);
        let answer = status(home);
        assert_eq!(answer["buddy"], Value::Null);
        assert_eq!(files(home), before);
        if !is_lost {
            assert!(said.starts_with("No Buddy yet. Hatch one"), "{said}");
            assert!(answer.get("lost_events").is_none(), "{answer}");
            continue;
        }
        assert_eq!(said, format!("No Buddy here, but {WAY}.\nLevel 1, 0 XP\n"));
        assert_eq!(answer["lost_events"], true);
        for command in ["hatch", "rename"] {
            let output = run(home, &[command, "Kiki"]);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            let errors = String::from_utf8(output.stderr).unwrap();
            assert_eq!(errors, format!("buddy {command}: {WAY}\n"));
            assert_eq!(files(home), before);
        }
    }
}

#[test]
fn the_status_names_the_data_directory_it_reads() {
    let dir = tempdir().unwrap();
    let named = dir.path().join("named");
    // Without the slash at the end, as the data directory is used.
    let with_slash = format!("{}/", named.display());
    let answer = status(Path::new(&with_slash));
    assert_eq!(answer["data_directory"], named.to_str().unwrap());
    assert!(!named.exists(), "status created the data directory");

    // A relative one is named as an absolute path, since the reader may run in another folder.
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .args(["status", "--json"])
        .env("BUDDY_HOME", "named")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    // The temporary folder may be reached through a link, as on macOS.
    let folder = dir.path().canonicalize().unwrap();
    let found = Path::new(answer["data_directory"].as_str().unwrap());
    assert!(found.is_absolute(), "{found:?}");
    assert!(found == named || found == folder.join("named"), "{found:?}");

    // Without `BUDDY_HOME`, the place where this system keeps data.
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(["status", "--json"])
        .env_remove("BUDDY_HOME")
        .env("HOME", dir.path())
        .env("XDG_DATA_HOME", dir.path().join("data"))
        .env("LOCALAPPDATA", dir.path().join("local"))
        .stdin(Stdio::null());
    let output = command.output().unwrap();
    assert!(output.status.success());
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected = if cfg!(target_os = "macos") {
        dir.path().join("Library/Application Support/buddy")
    } else if cfg!(windows) {
        dir.path().join("local/buddy")
    } else {
        dir.path().join("data/buddy")
    };
    let expected: std::path::PathBuf = expected.components().collect();
    assert_eq!(answer["data_directory"], expected.to_str().unwrap());
}
