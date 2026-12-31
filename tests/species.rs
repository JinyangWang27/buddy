//! Runs the real binary to check `buddy species` in temporary data directories. How a running stream follows is checked
//! in `frames.rs`.

mod sheet;
#[cfg(unix)]
mod terminal;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use sheet::{install, png, sheet_size};

const A: &str = "00000000-0000-4000-8000-00000000000a";
const B: &str = "00000000-0000-4000-8000-00000000000b";
const AT: u64 = 1_800_000_000_000;
const DAY: u64 = 24 * 60 * 60_000;
/// How many turns make level 9 and how many level 10.
const TOO_FEW: u64 = 449;
const ENOUGH: u64 = 450;

const ASKS: &str = "Momo the sprout becomes Momo the dragon, on all your devices.\n\
                    This works only once and cannot be undone.\n";
const DONE: &str = "Momo the sprout is now Momo the dragon.\n";

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .env("BUDDY_HOME", home)
        // Nothing of the person who runs the tests is found.
        .env("HOME", home);
    command
}

fn run(home: &Path, args: &[&str]) -> Output {
    command(home, args).stdin(Stdio::null()).output().unwrap()
}

fn ok(home: &Path, args: &[&str]) -> String {
    let output = run(home, args);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {errors}");
    assert_eq!(errors, "", "{args:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// What a command that fails says on stdout and on stderr.
fn fails(home: &Path, args: &[&str]) -> (String, String) {
    let output = run(home, args);
    assert_eq!(output.status.code(), Some(1), "{args:?}");
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (text(output.stdout), text(output.stderr))
}

fn status(home: &Path) -> Value {
    serde_json::from_str(&ok(home, &["status", "--json"])).unwrap()
}

fn buddy(home: &Path) -> Value {
    status(home)["buddy"].clone()
}

/// An event that belongs to no session, as a device writes it.
fn event(device: &str, id: &str, at: u64, kind: Value) -> Value {
    let mut event = json!({
        "v": 1, "id": id, "device": device, "device_label": "desk", "at": at,
        "host": "", "session": "", "project": "",
    });
    let fields = kind.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(fields);
    event
}

/// The Buddy has the ID of the device it hatched on.
fn hatched(device: &str, at: u64, name: &str) -> Value {
    let kind = json!({"kind": "hatched", "buddy": device, "name": name, "species": "sprout"});
    event(device, &format!("hatch-{device}"), at, kind)
}

fn transformed(device: &str, id: &str, at: u64, buddy: &str, species: &str) -> Value {
    let kind = json!({"kind": "transformed", "buddy": buddy, "species": species});
    event(device, id, at, kind)
}

/// Turns that all earn XP: no session has more in a day than count.
fn turns(count: u64) -> impl Iterator<Item = Value> {
    (0..count).flat_map(|i| {
        let start = AT + i / 90 * DAY + i % 90 * 10_000;
        [("working", start), ("finished", start + 6_000)].map(|(kind, at)| {
            let session =
                json!({"kind": kind, "host": "claude", "session": format!("s{}", i / 90)});
            event(A, &format!("{kind}-{i}"), at, session)
        })
    })
}

/// A data directory with these logs, each named after its device. It belongs to the first one.
fn home(logs: &[(&str, Vec<Value>)]) -> TempDir {
    let home = tempdir().unwrap();
    let events = home.path().join("events");
    fs::create_dir(&events).unwrap();
    for (device, lines) in logs {
        let log: String = lines.iter().map(|line| format!("{line}\n")).collect();
        fs::write(events.join(format!("{device}.jsonl")), log).unwrap();
    }
    fs::write(home.path().join("device-id"), logs[0].0).unwrap();
    home
}

/// The line of level 10 about its evolution.
const READY: &str = "Ready: Evolution, with buddy evolve\n";

/// With Momo the sprout, and this many turns.
fn grown(count: u64) -> TempDir {
    let log = [hatched(A, AT, "Momo")].into_iter().chain(turns(count));
    home(&[(A, log.collect())])
}

fn log(home: &Path) -> String {
    fs::read_to_string(home.join(format!("events/{A}.jsonl"))).unwrap()
}

/// The sheet of a pet that can be read.
fn own_sheet() -> Vec<u8> {
    let (width, height) = sheet_size(9);
    // One block in the first frame of the idle row.
    let is_drawn = |i: u32| i % width < 90 && i / width < 90;
    let pixels = (0..width * height).flat_map(|i| [if is_drawn(i) { 255 } else { 0 }; 4]);
    png(&pixels.collect::<Vec<u8>>(), (width, height))
}

#[test]
fn from_level_10_on_the_species_changes_once_and_nothing_else_does() {
    let home = grown(ENOUGH);
    let home = home.path();
    let mut expected = buddy(home);
    let can = "It can change its species once, with `buddy species SPECIES`\n";
    assert_eq!(ok(home, &["species"]), format!("Momo the sprout\n{can}"));
    let said = ok(home, &["status"]);
    let start = format!("Momo the sprout\nLevel 10, 4500 XP\n{READY}{can}It hatched ");
    assert!(said.starts_with(&start), "{said}");

    // What it is already uses nothing up.
    let before = log(home);
    let same = "The species of your Buddy is already sprout. Nothing was changed.\n";
    assert_eq!(ok(home, &["species", "sprout"]), same);
    // Nobody is there to ask.
    let (said, errors) = fails(home, &["species", "dragon"]);
    assert_eq!(said, ASKS);
    assert!(errors.starts_with("buddy species: nothing was changed, because there is no terminal"));
    assert!(errors.contains("--yes"), "{errors}");
    assert_eq!(log(home), before);

    assert_eq!(
        ok(home, &["species", "dragon", "--yes"]),
        format!("{ASKS}{DONE}")
    );
    expected["species"] = "dragon".into();
    assert_eq!(buddy(home), expected);
    // By this, the menu of the desktop pet marks what is drawn.
    let drawn = json!({"kind": "species", "species": "dragon"});
    assert_eq!(status(home)["looks"]["drawn"], drawn);
    assert_eq!(log(home).lines().count(), before.lines().count() + 1);
    let said = ok(home, &["status"]);
    let start = format!("Momo the dragon\nLevel 10, 4500 XP\n{READY}It hatched ");
    assert!(said.starts_with(&start), "{said}");
    let said = ok(home, &["hatch", "Other"]);
    assert!(
        said.starts_with("Momo the dragon is already here, hatched "),
        "{said}"
    );

    let before = log(home);
    let same = "The species of your Buddy is already dragon. Nothing was changed.\n";
    assert_eq!(ok(home, &["species", "dragon", "--yes"]), same);
    // Also not back.
    let why = "can change its species only once, and has done so. \
               `buddy look` can show another one on this device";
    let errors = format!("buddy species: your Buddy {why}\n");
    for species in ["sprout", "ember"] {
        assert_eq!(
            fails(home, &["species", species, "--yes"]),
            (String::new(), errors.clone())
        );
    }
    assert_eq!(
        ok(home, &["species"]),
        format!("Momo the dragon\nIt {why}\n")
    );
    assert_eq!(log(home), before);
    // The name still changes as often as anybody likes.
    let said = ok(home, &["rename", "Kiki"]);
    assert_eq!(said, "Momo the dragon is now called Kiki.\n");
    assert_eq!(buddy(home)["species"], "dragon");
}

#[test]
fn before_level_10_the_species_stays() {
    let home = grown(TOO_FEW);
    let home = home.path();
    let before = log(home);
    let why = "can change its species once, from level 10 on, and is at level 9. \
               `buddy look` can show another one on this device";
    let errors = format!("buddy species: your Buddy {why}\n");
    for args in [&["species", "dragon"][..], &["species", "dragon", "--yes"]] {
        assert_eq!(fails(home, args), (String::new(), errors.clone()));
    }
    let same = "The species of your Buddy is already sprout. Nothing was changed.\n";
    assert_eq!(ok(home, &["species", "sprout"]), same);
    assert_eq!(
        ok(home, &["species"]),
        format!("Momo the sprout\nIt {why}\n")
    );
    assert!(!ok(home, &["status"]).contains("change its species"));
    assert_eq!(log(home), before);
    assert!(!home.join("hatch.lock").exists());
}

#[test]
fn the_question_tells_what_this_device_goes_on_drawing() {
    let change = |prepare: &dyn Fn(&Path)| {
        let home = grown(ENOUGH);
        prepare(home.path());
        let said = ok(home.path(), &["species", "dragon", "--yes"]);
        assert_eq!(buddy(home.path())["species"], "dragon");
        (said, ok(home.path(), &["status"]))
    };
    let (said, status) = change(&|home| install(home, "mine", "sheet.png", &own_sheet()));
    let drawn = "as your own pet mine, and as the dragon where that cannot be drawn";
    let asks = ASKS.replace("devices.", &format!("devices. It is drawn {drawn}."));
    assert_eq!(said, format!("{asks}{DONE}"));
    assert!(status.ends_with(&format!("\nDrawn {drawn}\n")), "{status}");

    let (said, status) = change(&|home| _ = ok(home, &["look", "--species=ember"]));
    let drawn = "as the ember, which `buddy look` chose";
    let asks = ASKS.replace("devices.", &format!("devices. It is drawn {drawn}."));
    assert_eq!(said, format!("{asks}{DONE}"));
    assert!(status.ends_with(&format!("\nDrawn {drawn}\n")), "{status}");
}

/// The level is that of the logs a device holds, which may lack some. So whoever reads a change does not ask for it.
#[test]
fn the_first_change_counts_in_either_read_order_and_at_any_level() {
    for (one, other) in [(A, B), (B, A)] {
        let born = hatched(one, AT, "Born");
        let species = |logs: &[(&str, Vec<Value>)]| buddy(home(logs).path())["species"].clone();
        let late = transformed(one, "1", AT + 2, one, "dragon");
        for (earlier, expected) in [
            (transformed(other, "2", AT + 1, one, "glint"), "glint"),
            // The lower ID of two at the same time.
            (transformed(other, "2", AT + 2, one, "glint"), "dragon"),
            (transformed(other, "2", AT + 1, one, "unicorn"), "unicorn"),
            // It was meant for another Buddy.
            (transformed(other, "2", AT + 1, other, "glint"), "dragon"),
            // These are no species of any version.
            (
                transformed(other, "2", AT + 1, one, "a\u{1b}[2Jb"),
                "dragon",
            ),
            (transformed(other, "2", AT + 1, one, ""), "dragon"),
        ] {
            let logs = [
                (one, vec![born.clone(), late.clone()]),
                (other, vec![earlier]),
            ];
            assert_eq!(species(&logs), expected);
        }
        // The Buddy of the other device lost to the earlier hatch, and its new species with it.
        let lost = hatched(other, AT + 1, "Lost");
        let vain = transformed(other, "3", AT + 2, other, "glint");
        assert_eq!(
            species(&[(one, vec![born]), (other, vec![lost, vain])]),
            "sprout"
        );
    }
}

#[test]
fn what_is_no_species_or_has_no_buddy_writes_nothing() {
    let parent = tempdir().unwrap();
    let home = parent.path().join("home");
    let errors = "buddy species: there is no Buddy yet, hatch one with `buddy hatch [NAME]`\n";
    for args in [&["species"][..], &["species", "dragon", "--yes"]] {
        assert_eq!(fails(&home, args), (String::new(), errors.into()));
    }
    for args in [
        &["species", "unicorn"][..],
        &["species", "Dragon"],
        &["species", "--yes"],
        &["species", "dragon", "ember"],
    ] {
        assert_eq!(run(&home, args).status.code(), Some(2), "{args:?}");
    }
    assert!(!home.exists());
}

#[cfg(unix)]
#[test]
fn only_a_yes_changes_the_species() {
    use std::io::Write;

    for (keys, is_changed) in [("y\n", true), ("\n", false), ("n\n", false)] {
        let home = grown(ENOUGH);
        let home = home.path();
        let before = log(home);
        let (mut child, tty, mut master, output) =
            terminal::spawn_asking(command(home, &["species", "dragon"]), (100, 20));
        assert!(terminal::wait_for_question(&output, &tty), "no question");
        // Meanwhile nobody else has to wait.
        ok(home, &["rename", "Kiki"]);
        master.write_all(keys.as_bytes()).unwrap();
        assert!(terminal::wait(&mut child).success());
        let expected = if is_changed { "dragon" } else { "sprout" };
        assert_eq!(buddy(home)["species"], expected, "{keys:?}");
        let added = if is_changed { 2 } else { 1 };
        assert_eq!(log(home).lines().count(), before.lines().count() + added);
    }
}

/// Another device can have used the only change, or its older Buddy can take the place of this one.
#[cfg(unix)]
#[test]
fn what_arrives_during_the_question_can_make_the_answer_void() {
    use std::io::Write;

    for (theirs, name, species) in [
        (transformed(B, "1", AT + 1, A, "glint"), "Momo", "glint"),
        (hatched(B, AT - 1, "Kiki"), "Kiki", "sprout"),
    ] {
        let home = grown(ENOUGH);
        let home = home.path();
        let before = log(home);
        let (mut child, tty, mut master, output) =
            terminal::spawn_asking(command(home, &["species", "dragon"]), (100, 20));
        assert!(terminal::wait_for_question(&output, &tty), "no question");
        let other = home.join(format!("events/{B}.jsonl"));
        fs::write(other, format!("{theirs}\n")).unwrap();
        master.write_all(b"y\n").unwrap();
        assert_eq!(terminal::wait(&mut child).code(), Some(1));
        let buddy = buddy(home);
        assert_eq!(
            (&buddy["name"], &buddy["species"]),
            (&name.into(), &species.into())
        );
        assert_eq!(log(home), before);
    }
}

#[test]
fn nothing_is_promised_while_a_log_cannot_be_read() {
    let home = grown(ENOUGH);
    let home = home.path();
    fs::write(home.join(format!("events/{B}.jsonl")), "damaged\n").unwrap();
    let output = run(home, &["status"]);
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stdout).unwrap();
    let start = format!("Momo the sprout\nLevel 10, 4500 XP\n{READY}It hatched ");
    assert!(said.starts_with(&start), "{said}");
    for args in [&["species"][..], &["species", "dragon", "--yes"]] {
        let (said, errors) = fails(home, args);
        assert_eq!(said, "");
        assert!(
            errors.starts_with("buddy species: cannot read "),
            "{errors}"
        );
    }
}
