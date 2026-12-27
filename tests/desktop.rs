//! Runs the real binary to check `buddy desktop`, the switch of the desktop pet.

use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

use tempfile::tempdir;

/// Runs `buddy` and returns what it says. It has to succeed without a complaint.
fn buddy(home: &Path, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command.args(args).env("BUDDY_HOME", home);
    let output = command.stdin(Stdio::null()).output().unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success() && errors.is_empty(), "{errors}");
    String::from_utf8(output.stdout).unwrap()
}

const ON: &str = "The desktop pet is on. Turn it off with `buddy desktop off`.\n";
const OFF: &str = "The desktop pet is off. Turn it on with `buddy desktop on`.\n";

/// What `buddy desktop` says at both ways to ask, which has to be the same.
fn is_on(home: &Path) -> bool {
    let said = buddy(home, &["desktop"]);
    assert_eq!(buddy(home, &["desktop", "status"]), said);
    let is_on = said == ON;
    assert!(is_on || said == OFF, "{said}");
    is_on
}

fn names(home: &Path) -> Vec<String> {
    let entries = fs::read_dir(home).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn the_desktop_pet_is_on_until_it_is_turned_off() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    assert!(is_on(&home));
    assert!(!home.exists(), "asking created the data directory");
    // It was on before, so there is nothing to write down.
    assert!(buddy(&home, &["desktop", "on"]).starts_with("The desktop pet is on."));
    assert!(names(&home).is_empty());

    // Each of them can be repeated.
    for _ in 0..2 {
        assert!(buddy(&home, &["desktop", "off"]).starts_with("The desktop pet is off."));
        assert!(!is_on(&home));
        assert_eq!(names(&home), ["desktop-off"]);
    }
    for _ in 0..2 {
        assert!(buddy(&home, &["desktop", "on"]).starts_with("The desktop pet is on."));
        assert!(is_on(&home));
        assert!(names(&home).is_empty());
    }
}

#[test]
fn the_desktop_pet_and_the_strip_have_switches_of_their_own() {
    let home = tempdir().unwrap();
    let home = home.path();
    let is_strip_on = || buddy(home, &["strip"]).starts_with("The strip is on.");
    for strip in ["on", "off"] {
        buddy(home, &["strip", strip]);
        for desktop in ["off", "on"] {
            buddy(home, &["desktop", desktop]);
            assert_eq!(is_strip_on(), strip == "on");
            assert_eq!(is_on(home), desktop == "on");
        }
    }
    buddy(home, &["desktop", "off"]);
    for strip in ["on", "off"] {
        buddy(home, &["strip", strip]);
        assert!(!is_on(home));
    }
}

#[cfg(unix)]
#[test]
fn only_the_user_can_read_the_switch() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    buddy(&home, &["desktop", "off"]);
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&home), 0o700);
    assert_eq!(mode(&home.join("desktop-off")), 0o600);
}

#[cfg(unix)]
#[test]
fn turning_it_off_leaves_alone_what_a_link_leads_to() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    fs::create_dir(&home).unwrap();
    let (switch, target) = (home.join("desktop-off"), dir.path().join("target"));
    std::os::unix::fs::symlink(&target, &switch).unwrap();
    // Nobody can know what is behind a link that leads nowhere.
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command.args(["desktop", "off"]).env("BUDDY_HOME", &home);
    let output = command.output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty() && !output.stderr.is_empty());
    assert!(!target.exists());

    fs::write(&target, "something else").unwrap();
    assert!(!is_on(&home));
    buddy(&home, &["desktop", "off"]);
    assert!(!is_on(&home));
    buddy(&home, &["desktop", "on"]);
    assert!(is_on(&home));
    assert_eq!(fs::read_to_string(&target).unwrap(), "something else");
}
