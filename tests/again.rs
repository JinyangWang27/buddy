//! Runs the real binary to check what `buddy frames --again` gives to a program that plays an evolution again.

mod earned;
mod sheet;

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use tempfile::tempdir;

use earned::{earn_level, evolve};
use sheet::{install, png, sheet_size};

/// The forms in the order of the levels, with the milestone that names the evolution to each.
const FORMS: [(&str, &str); 7] = [
    ("hatchling", ""),
    ("evolved", "Evolution"),
    ("awakened", "Awakening"),
    ("ascended", "First Ascension"),
    ("ascended-2", "Second Ascension"),
    ("ascended-3", "Third Ascension"),
    ("legendary", "Legendary Ascension"),
];

fn buddy(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .envs([("BUDDY_HOME", home), ("HOME", home)])
        .stdin(Stdio::null());
    command
}

fn look(home: &Path, choice: &str) {
    let output = buddy(home, &["look", choice]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
}

/// The messages with which this evolution is played again.
fn again(home: &Path, key: &str) -> Vec<Value> {
    let output = buddy(home, &["frames", "--again", key]).output().unwrap();
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{key}: {output:?}"
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let messages = text.lines().map(|line| serde_json::from_str(line).unwrap());
    messages.collect()
}

/// Why it cannot be played again.
fn refused(home: &Path, key: &str) -> String {
    let output = buddy(home, &["frames", "--again", key]).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{key}: {output:?}");
    assert!(output.stdout.is_empty(), "{key}: {output:?}");
    String::from_utf8(output.stderr).unwrap()
}

/// The pet at rest and its form, as the stream that every view reads says them now.
fn drawn(home: &Path) -> (Value, Value) {
    let mut child = buddy(home, &["frames"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut messages = lines.map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let form = messages.find(|m| m["type"] == "form").unwrap();
    let still = messages.find(|m| m["type"] == "still").unwrap();
    let _ = child.kill();
    child.wait().unwrap();
    (still, form)
}

/// Every file below a folder, and what it holds.
fn files(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => found.extend(files(&path)),
            false => found.push((path.clone(), fs::read(&path).unwrap())),
        }
    }
    found.sort();
    found
}

fn without(message: &Value, fields: &[&str]) -> Value {
    let mut message = message.clone();
    for field in fields {
        message.as_object_mut().unwrap().remove(*field);
    }
    message
}

/// Checks what is played for each evolution against what the stream says of a Buddy with that form.
fn same_as_the_stream(home: &Path) {
    earn_level(home, 100, "legendary");
    let real: Vec<_> = FORMS
        .iter()
        .map(|(key, _)| {
            look(home, &format!("--form={key}"));
            drawn(home)
        })
        .collect();
    look(home, "--form=latest");
    for (i, pair) in real.windows(2).enumerate() {
        let (key, milestone) = FORMS[i + 1];
        let messages = again(home, key);
        let forms: Vec<_> = messages.iter().filter(|m| m["type"] == "form").collect();
        assert_eq!(forms[0], &pair[0].1, "{key}");
        assert_eq!(
            [&forms[1]["milestone"], &forms[1]["burst"]],
            [&json!(milestone), &json!(true)]
        );
        assert_eq!(without(forms[1], &["milestone", "burst"]), pair[1].1);
        assert_eq!(forms.len(), 2);
        // Each look comes before its form, and one that stays the same only once.
        let mut shown = None;
        let mut looks = Vec::new();
        for message in &messages {
            match message["type"] == "form" {
                true => looks.push(shown.clone().unwrap()),
                false => {
                    let picture = without(message, &["type", "id"]);
                    assert_ne!(shown, Some(picture.clone()), "{key}");
                    shown = Some(picture);
                }
            }
        }
        let still = |at: usize| without(&pair[at].0, &["type"]);
        assert_eq!(looks, [still(0), still(1)], "{key}");
    }
}

#[test]
fn a_species_has_the_look_and_the_effects_of_the_forms_before_and_after() {
    let home = tempdir().unwrap();
    same_as_the_stream(home.path());
    let frames = |key: &str| {
        let messages = again(home.path(), key);
        messages.iter().filter(|m| m["type"] == "frame").count()
    };
    assert_eq!(
        FORMS[1..]
            .iter()
            .map(|(key, _)| frames(key))
            .collect::<Vec<_>>(),
        [2, 1, 2, 1, 1, 1]
    );
}

/// A sheet with one block of this color in every row.
fn painted(color: [u8; 3]) -> Vec<u8> {
    let (width, height) = sheet_size(9);
    let [red, green, blue] = color;
    let pixel = |i: u32| match (i % width, i / width % 208) {
        (60..100, 80..140) => [red, green, blue, 255],
        _ => [0; 4],
    };
    let pixels: Vec<u8> = (0..width * height).flat_map(pixel).collect();
    png(&pixels, (width, height))
}

#[test]
fn a_pet_of_the_users_own_has_its_sheets_for_both_forms_or_the_same_one() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "main.png", &painted([220, 40, 30]));
    same_as_the_stream(home);
    let pictures = |key: &str| {
        let messages = again(home, key);
        messages.iter().filter(|m| m["type"] == "picture").count()
    };
    assert_eq!(["evolved", "ascended"].map(pictures), [1, 1]);
    let folder = home.join("pets").join("mine");
    fs::write(folder.join("b.png"), painted([40, 60, 220])).unwrap();
    let manifest = json!({"spritesheetPath": "main.png", "forms": {"ascended": "b.png"}});
    fs::write(folder.join("pet.json"), manifest.to_string()).unwrap();
    same_as_the_stream(home);
    assert_eq!(["evolved", "ascended"].map(pictures), [1, 2]);
}

#[test]
fn only_an_evolution_that_the_buddy_has_had_and_has_the_level_for_is_played() {
    let home = tempdir().unwrap();
    let home = home.path();
    for key in ["hatchling", "latest", "", "mythic-9", "--effects"] {
        let output = buddy(home, &["frames", &format!("--again={key}")]).output();
        let output = output.unwrap();
        let why = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{why}");
        assert_eq!(why.trim_end(), "buddy frames: no evolution has this key");
    }
    // Without a Buddy.
    assert!(refused(home, "evolved").contains("cannot be played again"));
    // One that is only ready.
    earn_level(home, 30, "evolved");
    again(home, "evolved");
    let why = "buddy frames: Awakening cannot be played again: the Buddy is now Evolved";
    assert_eq!(refused(home, "awakened").trim_end(), why);
    evolve(home);
    again(home, "awakened");
    // The level falls, and the form with it.
    earn_level(home, 12, "awakened");
    again(home, "evolved");
    assert_eq!(refused(home, "awakened").trim_end(), why);
}

#[test]
fn it_writes_nothing_and_a_chosen_form_plays_no_part() {
    let home = tempdir().unwrap();
    let home = home.path();
    earn_level(home, 30, "ascended");
    let expected = again(home, "ascended");
    look(home, "--form=hatchling");
    let before = files(home);
    assert_eq!(again(home, "ascended"), expected);
    refused(home, "legendary");
    assert_eq!(files(home), before);
    assert_eq!(drawn(home).1["key"], "hatchling");
}

#[test]
fn with_the_effects_off_there_is_a_name_and_no_burst() {
    let home = tempdir().unwrap();
    let home = home.path();
    earn_level(home, 30, "ascended");
    look(home, "--effects=off");
    let messages = again(home, "ascended");
    let forms: Vec<_> = messages.iter().filter(|m| m["type"] == "form").collect();
    for form in &forms {
        assert_eq!([&form["glow"], &form["aura"], &form["particles"]], [0; 3]);
        assert_eq!(form.get("burst"), None);
    }
    assert_eq!(forms[0].get("milestone"), None);
    assert_eq!(forms[1]["milestone"], "First Ascension");
}
