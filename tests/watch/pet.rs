//! Which species or pet the view draws, and in which state.

use std::fs;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::json;
use tempfile::tempdir;

use super::desk::{
    OWN, all_output, block_sheet, code, color, hatch, spawn_watch_with, watch_sized,
};
use crate::sheet::install;
use crate::terminal::{read_in_background, wait, wait_for, wait_longer_for};

const SPROUT: &[u8] = b"2;131;187;120";

#[test]
fn the_view_draws_the_hatched_species_unless_another_was_asked_for() {
    // The color of each body, softened as in every small pane.
    const EMBER: &[u8] = b"2;214;122;77";
    const PEBBLE: &[u8] = b"2;160;123;94";
    for (hatched, args, expected) in [
        (false, &[][..], SPROUT),
        (true, &[], EMBER),
        (true, &["--species", "pebble"], PEBBLE),
        (true, &["--species", "sprout"], SPROUT),
    ] {
        let home = tempdir().unwrap();
        let home = home.path();
        if hatched {
            hatch(home, "Momo", "ember");
        }
        let (mut child, _tty, mut master) =
            spawn_watch_with(home, &home.join("no-commands"), args, false);
        let output = read_in_background(master.try_clone().unwrap());
        assert!(wait_for(&output, expected), "{hatched} {args:?}");
        if !hatched {
            // One that arrives while the view is open, as with a sync.
            hatch(home, "Momo", "ember");
            assert!(wait_for(&output, EMBER), "never changed");
            let change = json!({
                "v": 1, "id": "change", "device": "desk", "device_label": "desk", "at": 2,
                "host": "", "session": "", "project": "", "kind": "transformed", "buddy": OWN,
                "species": "pebble",
            });
            fs::write(home.join("events/desk.jsonl"), format!("{change}\n")).unwrap();
            assert!(wait_for(&output, PEBBLE), "never became another species");
        }
        master.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
    }
}

#[test]
fn the_only_pet_of_the_users_own_is_drawn_in_every_size() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    for size in [(80, 8), (40, 10), (79, 24), (80, 23), (80, 24), (120, 50)] {
        let is_quiet = size.0 < 80 || size.1 < 24;
        let (mut child, _tty, mut master) = watch_sized(home, &[], size);
        let output = read_in_background(master.try_clone().unwrap());
        // Both frames of the idle row, then the first one again. The second one stays for a quarter of a second.
        // If the machine is too busy to draw it in that time, it comes again after four and a half.
        for column in [0, 1, 0] {
            let wanted = code(color(0, column, 200), is_quiet);
            let is_seen = wait_longer_for(&output, &wanted, Duration::from_secs(30));
            assert!(is_seen, "{size:?}: {column}");
        }
        master.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
    }
}

#[test]
fn a_pet_of_the_users_own_takes_the_row_of_the_state() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    let (mut child, _tty, mut master) = watch_sized(home, &[], (80, 8));
    let output = read_in_background(master.try_clone().unwrap());
    let shows = |row| wait_for(&output, &code(color(row, 0, 200), true));
    assert!(shows(0));
    let events = home.join("events");
    fs::create_dir_all(&events).unwrap();
    let mut log = String::new();
    for (kind, row) in [("working", 7), ("finished", 8), ("needs_you", 6)] {
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let event = json!({
            "v": 1, "id": kind, "device": "elsewhere", "device_label": "desk", "at": at.as_millis() as u64,
            "host": "claude", "session": kind, "project": "p", "kind": kind,
        });
        log += &format!("{event}\n");
        fs::write(events.join("elsewhere.jsonl"), &log).unwrap();
        assert!(shows(row), "{kind}");
    }
    master.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}

#[test]
fn a_low_pane_shows_a_nap_until_something_happens() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    let events = home.join("events");
    fs::create_dir_all(&events).unwrap();
    let record = |device: &str, kind: &str, minutes: u64| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let event = json!({
            "v": 1, "id": kind, "device": device, "device_label": "desk",
            "at": now.as_millis() as u64 - minutes * 60_000,
            "host": "claude", "session": kind, "project": "p", "kind": kind,
        });
        fs::write(events.join(format!("{device}.jsonl")), format!("{event}\n")).unwrap();
    };
    record("elsewhere", "finished", 11);
    let (mut child, _tty, mut master) = watch_sized(home, &[], (80, 8));
    let output = read_in_background(master.try_clone().unwrap());
    // The letters, which come before the review row that the bottle would select.
    assert!(wait_for(&output, &code([44, 62, 58], true)));
    record("third", "ended", 0);
    assert!(wait_for(&output, &code(color(8, 0, 200), true)));
    master.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}

#[test]
fn what_was_asked_for_comes_before_the_only_pet_and_the_species_before_none_or_several() {
    const PEBBLE: &[u8] = b"2;160;123;94";
    const SEVERAL: &str = "buddy watch: no pet of your own shown: there are several, choose one";
    let one = tempdir().unwrap();
    install(one.path(), "mine", "sheet.png", &block_sheet(200));
    // One that cannot be read does not count.
    install(one.path(), "a-broken-one", "sheet.png", b"no picture");
    let two = tempdir().unwrap();
    install(two.path(), "mine", "sheet.png", &block_sheet(200));
    install(two.path(), "other", "sheet.png", &block_sheet(100));
    let broken = tempdir().unwrap();
    install(broken.path(), "torn", "sheet.png", b"no picture");
    let empty = tempdir().unwrap();
    fs::create_dir(empty.path().join("pets")).unwrap();
    let none = tempdir().unwrap();

    let mine = code(color(0, 0, 200), true);
    let other = code(color(0, 0, 100), true);
    let torn = "buddy watch: pet torn not shown: its sprite sheet is damaged";
    for (home, args, drawn, said) in [
        (&one, &[][..], &mine[..], ""),
        (&one, &["--species", "pebble"], PEBBLE, ""),
        (&one, &["--pet", "mine", "--species", "pebble"], &mine, ""),
        (&one, &["--pet=nowhere"], SPROUT, "pet nowhere not shown"),
        (&one, &["--pet=../pets/mine"], SPROUT, "an ID has only"),
        (&two, &[], SPROUT, SEVERAL),
        (&two, &["--pet=other"], &other, ""),
        (&two, &["--species=pebble"], PEBBLE, ""),
        (&broken, &[], SPROUT, torn),
        (&broken, &["--pet=torn", "--species=pebble"], PEBBLE, torn),
        (&empty, &[], SPROUT, ""),
        (&none, &[], SPROUT, ""),
    ] {
        let seen = all_output(home.path(), args, (40, 10));
        for color in [SPROUT, PEBBLE, &mine, &other] {
            let has = seen.contains(std::str::from_utf8(color).unwrap());
            assert_eq!(has, color == drawn, "{args:?}: {color:?}");
        }
        // The reason comes once, after the view has left the screen.
        let (view, after) = seen.rsplit_once("\x1b[?1049l").unwrap();
        assert!(!view.contains("buddy watch:"), "{args:?}");
        let times = after.matches("buddy watch:").count();
        assert_eq!(times, usize::from(!said.is_empty()), "{args:?}: {after}");
        assert!(after.contains(said), "{args:?}: {after}");
    }
    assert_eq!(fs::read_dir(none.path()).unwrap().count(), 0);

    // In a pipe, stdout stays as it is and stderr has the reason.
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("watch")
        .env("BUDDY_HOME", broken.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success());
    let sunshine = "Levey is enjoying the sunshine on the beach.\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), sunshine);
    assert!(String::from_utf8(output.stderr).unwrap().starts_with(torn));
}

#[test]
fn an_open_view_follows_the_look_of_the_device() {
    const PEBBLE: &[u8] = b"2;160;123;94";
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    install(home, "other", "sheet.png", &block_sheet(100));
    let mine = code(color(0, 0, 200), true);
    let look = |choice: &str| {
        let command = Command::new(env!("CARGO_BIN_EXE_buddy"))
            .args(["look", choice])
            .env("BUDDY_HOME", home)
            .output();
        assert!(command.unwrap().status.success(), "{choice}");
    };
    look("--species=pebble");
    let (mut child, _tty, mut master) =
        spawn_watch_with(home, &home.join("no-commands"), &[], false);
    let output = read_in_background(master.try_clone().unwrap());
    assert!(wait_for(&output, PEBBLE), "not the look");
    look("--pet=mine");
    assert!(wait_for(&output, &mine), "never became the pet");
    look("--hatched");
    assert!(wait_for(&output, SPROUT), "never became the species");
    master.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}
