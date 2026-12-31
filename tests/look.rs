//! Runs the real binary to check `buddy look` and what it changes in `buddy hatch` and `buddy status`. How the
//! views follow it is checked in `frames.rs` and `watch/`.

mod sheet;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use tempfile::tempdir;

use sheet::{install, png, sheet_size};

const FOLLOW: &str = "Open views follow, except those with a pet or species of their own.\n";
const NONE: &str = "No look is chosen on this device. Buddy looks like your own pet if there is exactly one, else \
                    like its own species.";

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .env("BUDDY_HOME", home)
        // Nothing of the person who runs the tests is found.
        .env("HOME", home)
        .stdin(Stdio::null());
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

/// Exit code and stderr of a command that fails and prints nothing else.
fn fails(home: &Path, args: &[&str]) -> (Option<i32>, String) {
    let output = run(home, args);
    assert!(!output.status.success(), "{args:?}");
    assert!(output.stdout.is_empty(), "{args:?}");
    let errors = String::from_utf8(output.stderr).unwrap();
    (output.status.code(), errors)
}

fn status(home: &Path) -> Value {
    serde_json::from_str(&ok(home, &["status", "--json"])).unwrap()
}

/// A pet that can be read: one block in the first frame of the idle row.
fn own_sheet() -> Vec<u8> {
    let (width, height) = sheet_size(9);
    let is_drawn = |i: u32| i % width < 90 && i / width < 90;
    let pixels = (0..width * height).flat_map(|i| [if is_drawn(i) { 255 } else { 0 }; 4]);
    png(&pixels.collect::<Vec<u8>>(), (width, height))
}

#[test]
fn a_look_is_kept_told_and_forgotten() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &own_sheet());
    assert_eq!(ok(home, &["look"]), format!("{NONE}\n"));
    // Asking writes nothing.
    assert!(!home.join("look.json").exists());
    assert_eq!(status(home).get("look"), None);
    for (args, said, look, drawn) in [
        (
            &["--species", "dragon"][..],
            "Buddy looks like the dragon on this device.",
            json!({"kind": "species", "species": "dragon"}),
            None,
        ),
        (
            &["--pet", "mine"],
            "Buddy looks like your own pet mine on this device.",
            json!({"kind": "pet", "id": "mine"}),
            Some("mine"),
        ),
        (
            &["--hatched"],
            "Buddy looks like its own species on this device.",
            json!({"kind": "hatched"}),
            None,
        ),
    ] {
        let args = [&["look"], args].concat();
        assert_eq!(ok(home, &args), format!("{said} {FOLLOW}"));
        assert_eq!(ok(home, &["look"]), format!("{said}\n"));
        let answer = status(home);
        assert_eq!(answer["look"], look);
        // Nothing is said about a pet where a species was chosen.
        let own = drawn.map(|id| json!({"drawn": id, "why_not": null}));
        assert_eq!(answer.get("own_pet"), own.as_ref(), "{args:?}");
    }
    for _ in 0..2 {
        assert_eq!(ok(home, &["look", "--reset"]), format!("{NONE} {FOLLOW}"));
        assert!(!home.join("look.json").exists());
    }
    assert_eq!(status(home)["own_pet"]["drawn"], "mine");
    // No draft is left, and nothing got into the logs.
    let names = fs::read_dir(home).unwrap().map(|e| e.unwrap().file_name());
    assert_eq!(names.collect::<Vec<_>>(), ["pets"]);
}

#[test]
fn status_offers_what_there_is_to_choose_and_says_what_is_drawn() {
    let home = tempdir().unwrap();
    let home = home.path();
    let looks = || status(home)["looks"].clone();
    let species = |name: &str| json!({"kind": "species", "species": name});
    let all = ["glint", "sprout", "ripple", "ember", "pebble", "dragon"];
    let nothing = json!({"drawn": species("sprout"), "species": all, "pets": []});
    assert_eq!(looks(), nothing);
    ok(home, &["hatch", "--species", "ember"]);
    assert_eq!(looks()["drawn"], species("ember"));
    // The only pet is drawn without a choice, also beside one that cannot be read. What is no ID cannot be chosen.
    install(home, "mine", "sheet.png", &own_sheet());
    install(home, "torn", "sheet.png", b"no picture");
    fs::create_dir(home.join("pets/not an id")).unwrap();
    assert_eq!(looks()["pets"], json!(["mine", "torn"]));
    assert_eq!(looks()["drawn"], json!({"kind": "pet", "id": "mine"}));
    ok(home, &["look", "--species=dragon"]);
    assert_eq!(looks()["drawn"], species("dragon"));
    ok(home, &["look", "--hatched"]);
    assert_eq!(looks()["drawn"], species("ember"));
    // A species stands in for a pet that is gone.
    ok(home, &["look", "--pet=mine"]);
    fs::remove_dir_all(home.join("pets/mine")).unwrap();
    assert_eq!(looks()["drawn"], species("ember"));
}

#[test]
fn what_cannot_be_drawn_is_refused_and_changes_nothing() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "torn", "sheet.png", b"no picture");
    ok(home, &["look", "--species=ember"]);
    for (pet, why) in [
        ("torn", "pet torn not shown: its sprite sheet is damaged"),
        ("nowhere", "pet nowhere not shown: pet.json is missing"),
        ("../pets/torn", "pet not shown: an ID has only letters"),
        ("", "pet not shown: an ID has only letters"),
    ] {
        let (code, text) = fails(home, &["look", &format!("--pet={pet}")]);
        assert_eq!(code, Some(1), "{pet}");
        assert!(text.starts_with(&format!("buddy look: {why}")), "{text}");
        assert!(
            text.ends_with("The look of this device stays as it was\n"),
            "{text}"
        );
    }
    for args in [
        &["look", "--species=unicorn"][..],
        &["look", "--species=ember", "--hatched"],
        &["look", "--pet=torn", "--reset"],
        &["look", "ember"],
    ] {
        assert_eq!(fails(home, args).0, Some(2), "{args:?}");
    }
    assert_eq!(
        ok(home, &["look"]),
        "Buddy looks like the ember on this device.\n"
    );
}

#[test]
fn a_pet_that_is_gone_since_leaves_a_species_and_never_another_pet() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &own_sheet());
    ok(home, &["look", "--pet=mine"]);
    fs::rename(home.join("pets/mine"), home.join("pets/other")).unwrap();
    let why = "pet mine not shown: pet.json is missing";
    assert_eq!(
        ok(home, &["look"]),
        format!(
            "Buddy looks like your own pet mine on this device.\nA species stands in for it: {why}.\n"
        )
    );
    let answer = status(home);
    assert_eq!(answer["own_pet"], json!({"drawn": null, "why_not": why}));
    assert_eq!(answer["look"], json!({"kind": "pet", "id": "mine"}));
    let text = ok(home, &["status"]);
    assert!(
        text.ends_with(&format!("\nDrawn as a species: {why}\n")),
        "{text}"
    );
}

#[test]
fn a_sheet_for_a_form_that_is_gone_leaves_the_main_one_and_the_look_says_so() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &own_sheet());
    let manifest = json!({"spritesheetPath": "sheet.png", "forms": {"evolved": "gone.png"}});
    fs::write(home.join("pets/mine/pet.json"), manifest.to_string()).unwrap();
    // It can still be chosen.
    ok(home, &["look", "--pet=mine"]);
    let look = "Buddy looks like your own pet mine on this device.\n";
    assert_eq!(ok(home, &["look"]), look);
    fs::write(home.join("form.json"), r#"{"form":"evolved"}"#).unwrap();
    let why = "Its main sheet stands in: sheet of pet mine for the form Evolved not used: its sprite sheet is missing.";
    let form = "This device shows the form Evolved.";
    assert_eq!(ok(home, &["look"]), format!("{look}{why}\n{form}\n"));
}

#[test]
fn a_file_that_makes_no_sense_is_told_and_can_be_replaced() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &own_sheet());
    let why = "look.json not used: it is damaged, or a newer version of Buddy wrote it";
    for (again, text) in [
        ("--hatched", r#"{"kind":"hat","hat":"red"}"#),
        // An ID that would move the cursor or leave the folder is never printed.
        ("--reset", r#"{"kind":"pet","id":"\u001b[2J"}"#),
        ("--reset", r#"{"kind":"pet","id":"../mine"}"#),
    ] {
        fs::write(home.join("look.json"), text).unwrap();
        let (code, text) = fails(home, &["look"]);
        assert_eq!(code, Some(1));
        let hint = "Choose again, or forget it with `buddy look --reset`";
        assert_eq!(text, format!("buddy look: {why}. {hint}\n"));
        let answer = status(home);
        assert_eq!(answer["own_pet"], json!({"drawn": null, "why_not": why}));
        assert_eq!(answer.get("look"), None);
        ok(home, &["look", again]);
        ok(home, &["look"]);
    }
}

#[test]
fn the_name_goes_without_the_species_where_another_one_is_drawn() {
    let home = tempdir().unwrap();
    let home = home.path();
    ok(home, &["look", "--species=dragon"]);
    let drawn = "as the dragon, which `buddy look` chose";
    let said = ok(home, &["hatch", "Momo", "--species=ember"]);
    assert_eq!(said, format!("Momo has hatched. It is drawn {drawn}.\n"));
    let text = ok(home, &["status"]);
    assert!(text.starts_with("Momo\nLevel 1"), "{text}");
    assert!(text.ends_with(&format!("\nDrawn {drawn}\n")), "{text}");
    // Who it is stays the same.
    assert_eq!(status(home)["buddy"]["species"], "ember");
    for look in ["--species=ember", "--hatched", "--reset"] {
        ok(home, &["look", look]);
        let text = ok(home, &["status"]);
        assert!(text.starts_with("Momo the ember\n"), "{look}: {text}");
        assert!(!text.contains("Drawn"), "{look}: {text}");
    }
}

#[test]
fn a_species_only_a_newer_version_knows_is_not_said_to_be_drawn_as_a_sprout_beside_another_look() {
    let home = tempdir().unwrap();
    let home = home.path();
    fs::create_dir(home.join("events")).unwrap();
    let hatch = json!({
        "v": 1, "id": "1", "device": "other", "device_label": "desk", "at": 1,
        "host": "", "session": "", "project": "", "kind": "hatched",
        "buddy": "00000000-0000-4000-8000-00000000000b", "name": "Momo", "species": "unicorn",
    });
    fs::write(home.join("events/other.jsonl"), format!("{hatch}\n")).unwrap();
    for species in ["pebble", "sprout"] {
        ok(home, &["look", "--species", species]);
        let text = ok(home, &["status"]);
        let end = format!(
            "\nDrawn as the {species}, which `buddy look` chose\n\
             This version of Buddy does not know the unicorn. A newer version of Buddy may know it.\n"
        );
        assert!(text.starts_with("Momo\n") && text.ends_with(&end), "{text}");
    }
}

#[test]
fn something_else_in_place_of_the_file_is_told_by_name() {
    let home = tempdir().unwrap();
    let home = home.path();
    let file = home.join("look.json");
    fs::create_dir(&file).unwrap();
    let (_, text) = fails(home, &["look"]);
    let expected = "buddy look: look.json not used: it is a link or no file. ";
    assert!(text.starts_with(expected), "{text}");
    for choice in ["--hatched", "--reset"] {
        let (_, text) = fails(home, &["look", choice]);
        let expected = "buddy look: cannot replace look.json: ";
        assert!(text.starts_with(expected), "{text}");
    }
    fs::remove_dir(&file).unwrap();
    fs::write(&file, " ".repeat(5000)).unwrap();
    let (_, text) = fails(home, &["look"]);
    let expected = "buddy look: look.json not used: it is longer than 1024 bytes. ";
    assert!(text.starts_with(expected), "{text}");
    ok(home, &["look", "--hatched"]);
    assert_eq!(status(home)["look"], json!({"kind": "hatched"}));
}

#[test]
fn the_effects_are_a_choice_of_their_own_that_no_look_changes() {
    let home = tempdir().unwrap();
    let home = home.path();
    let (look, form) = (home.join("look.json"), home.join("form.json"));
    let effects = || status(home)["forms"]["effects"].clone();
    let on = "The effects around the pet are on. Every open view follows.\n";
    let off = "The effects around the pet are off on this device.";
    assert_eq!(effects(), true);
    // Without a choice there is nothing to keep.
    assert_eq!(ok(home, &["look", "--effects", "on"]), on);
    assert_eq!(fs::read_dir(home).unwrap().count(), 0);

    ok(home, &["look", "--species=dragon"]);
    let chosen = fs::read(&look).unwrap();
    for _ in 0..2 {
        let said = ok(home, &["look", "--effects", "off"]);
        assert_eq!(said, format!("{off} Every open view follows.\n"));
        assert_eq!(fs::read_to_string(&form).unwrap(), r#"{"effects":false}"#);
    }
    assert_eq!(fs::read(&look).unwrap(), chosen);
    assert_eq!(effects(), false);
    let dragon = "Buddy looks like the dragon on this device.";
    assert_eq!(ok(home, &["look"]), format!("{dragon}\n{off}\n"));
    // Neither another look nor none brings them back.
    for choice in ["--species=ember", "--hatched", "--reset"] {
        ok(home, &["look", choice]);
        assert_eq!(effects(), false, "{choice}");
    }
    assert!(!look.exists());

    ok(home, &["look", "--species=dragon"]);
    let chosen = fs::read(&look).unwrap();
    assert_eq!(ok(home, &["look", "--effects=on"]), on);
    assert_eq!(effects(), true);
    assert_eq!(fs::read(&look).unwrap(), chosen);
    // No draft is left either.
    let names = fs::read_dir(home).unwrap().map(|e| e.unwrap().file_name());
    let mut names: Vec<_> = names.collect();
    names.sort();
    assert_eq!(names, ["form.lock", "look.json"]);
    for args in [
        &["look", "--effects"][..],
        &["look", "--effects=dim"],
        &["look", "--effects=off", "--reset"],
        &["look", "--effects=off", "--species=ember"],
    ] {
        assert_eq!(fails(home, args).0, Some(2), "{args:?}");
    }
    assert!(!form.exists());
}

#[test]
fn two_choices_at_once_are_both_kept() {
    for _ in 0..25 {
        let home = tempdir().unwrap();
        let calls = ["--form=hatchling", "--effects=off"].map(|choice| {
            let mut command = command(home.path(), &["look", choice]);
            command.stdout(Stdio::null()).stderr(Stdio::piped());
            command.spawn().unwrap()
        });
        for call in calls {
            let output = call.wait_with_output().unwrap();
            assert!(output.status.success(), "{output:?}");
        }
        let text = fs::read(home.path().join("form.json")).unwrap();
        let kept: Value = serde_json::from_slice(&text).unwrap();
        assert_eq!(kept, json!({"form": "hatchling", "effects": false}));
    }
}

#[test]
fn a_view_does_not_wait_for_a_choice_but_another_choice_does() {
    let home = tempdir().unwrap();
    let home = home.path();
    ok(home, &["look", "--effects=off"]);
    let lock = fs::File::open(home.join("form.lock")).unwrap();
    lock.lock().unwrap();
    assert_eq!(status(home)["forms"]["effects"], false);
    let why = "buddy look: cannot replace form.json: another `buddy look` is running\n";
    let (code, errors) = fails(home, &["look", "--form=hatchling"]);
    assert_eq!((code, errors.as_str()), (Some(1), why));
    drop(lock);
    ok(home, &["look", "--form=hatchling"]);
}

#[test]
fn a_form_file_that_makes_no_sense_is_told_by_status_and_can_be_replaced() {
    let home = tempdir().unwrap();
    let home = home.path();
    let form = home.join("form.json");
    let damaged = "form.json not used: it is damaged, or a newer version of Buddy wrote it";
    for again in ["on", "off"] {
        for text in ["{", r#"{"effects":"\u001b[2J"}"#, "[]"] {
            fs::write(&form, text).unwrap();
            let forms = &status(home)["forms"];
            assert_eq!(
                (&forms["effects"], &forms["why_not"]),
                (&json!(true), &json!(damaged))
            );
            let said = ok(home, &["status"]);
            assert!(said.ends_with(&format!("\n{damaged}\n")), "{said}");
            // It is not about the look.
            assert_eq!(ok(home, &["look"]), format!("{NONE}\n"));
        }
        ok(home, &["look", "--effects", again]);
        assert_eq!(form.exists(), again == "off");
        assert!(!ok(home, &["status"]).contains("form.json"));
        assert_eq!(status(home)["forms"]["why_not"], json!(null));
    }
    // A chosen form stays.
    fs::write(&form, r#"{"form":"evolved","effects":false}"#).unwrap();
    ok(home, &["look", "--effects=on"]);
    assert_eq!(fs::read_to_string(&form).unwrap(), r#"{"form":"evolved"}"#);
    ok(home, &["look", "--effects=off"]);
    assert_eq!(
        fs::read_to_string(&form).unwrap(),
        r#"{"form":"evolved","effects":false}"#
    );

    // Nothing is written that could not be read again.
    let long = format!(r#"{{"later":"{}"}}"#, "x".repeat(1012));
    fs::write(&form, &long).unwrap();
    let (_, text) = fails(home, &["look", "--effects=off"]);
    assert_eq!(
        text,
        "buddy look: cannot replace form.json: it would be longer than 1024 bytes\n"
    );
    assert_eq!(fs::read_to_string(&form).unwrap(), long);

    fs::remove_file(&form).unwrap();
    fs::create_dir(&form).unwrap();
    let said = ok(home, &["status"]);
    assert!(
        said.ends_with("\nform.json not used: it is a link or no file\n"),
        "{said}"
    );
    for choice in ["--effects=off", "--effects=on"] {
        let (_, text) = fails(home, &["look", choice]);
        assert!(
            text.starts_with("buddy look: cannot replace form.json: "),
            "{text}"
        );
    }
}
