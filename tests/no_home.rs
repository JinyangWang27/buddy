//! Runs the real binary where there is no place for its data: without `BUDDY_HOME` and without a home directory.
//!
//! A missing `HOME` is not enough for that, because the system then says where the home of the user is, and the test would
//! reach real data. A relative one counts as none, on every system.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use tempfile::{TempDir, tempdir};

/// A command that needs the data directory for whatever it does.
const NEEDS_DATA: &[&[&str]] = &[
    &["watch"],
    &["watch", "--species", "ember"],
    &["open"],
    &["open", "--finished"],
    &["frames"],
    &["hatch"],
    &["rename", "Momo"],
    &["species"],
    &["species", "ember", "--yes"],
    &["evolve"],
    &["evolve", "--json"],
    &["look"],
    &["look", "--species", "ember"],
    &["pet", "add", "pet"],
    &["status"],
    &["status", "--json"],
    &["level"],
    &["level", "--json"],
    &["line"],
    &["usage"],
    &["tokens"],
    &["tokens", "--json"],
    &["note", "buy milk"],
    &["notes"],
    &["skills"],
    &["learn", "greet"],
    &["forget", "greet"],
    &["device-name"],
    &["device-name", "desk"],
    &["sync"],
    &["sync", "setup", "--yes"],
    &["sync", "git", "file:///nowhere"],
    &["sync", "status"],
    &["sync", "restore", "--yes"],
    &["sync", "keep", "--yes"],
    &["sync", "off"],
    &["desktop"],
    &["desktop", "on"],
    &["desktop", "off"],
];

/// The commands with a test of their own below.
const OTHERS: &[&str] = &["run", "connect", "disconnect", "hook"];

const WHY: &str = "there is no usable home directory, and so no place for the data of Buddy. Set BUDDY_HOME to a folder for it";

/// A repository with a recipe, because some commands only look for their data in one.
fn place() -> TempDir {
    let dir = tempdir().unwrap();
    let skills = dir.path().join(".buddy/skills");
    fs::create_dir_all(&skills).unwrap();
    // As much of a repository as Buddy looks at.
    fs::create_dir(dir.path().join(".git")).unwrap();
    fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    let recipe = r#"{"v":1,"id":"greet","command":["echo","hello"],"reducer":"test-failures","timeout_seconds":60}"#;
    fs::write(skills.join("greet.json"), recipe).unwrap();
    dir
}

fn run(place: &Path, args: &[&str], input: &[u8]) -> Output {
    run_with(place, args, input, &[])
}

/// With these variables too.
fn run_with(place: &Path, args: &[&str], input: &[u8], vars: &[(&str, &str)]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command.args(args).current_dir(place);
    for name in [
        "BUDDY_HOME",
        "QWEN_HOME",
        "XDG_DATA_HOME",
        "LOCALAPPDATA",
        "CLAUDE_CONFIG_DIR",
    ] {
        command.env_remove(name);
    }
    let mut child = command
        .env("HOME", "home")
        .env("USERPROFILE", "home")
        .envs(vars.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Whoever fails at once reads nothing.
    let _ = child.stdin.take().unwrap().write_all(input);
    child.wait_with_output().unwrap()
}

/// Nothing may be created where the program was started, which is what a relative home would mean.
fn assert_untouched(place: &Path) {
    let names = fs::read_dir(place).unwrap();
    let mut names: Vec<_> = names.map(|entry| entry.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names, [".buddy", ".git"]);
}

#[test]
fn every_command_that_needs_the_data_fails_in_the_same_way() {
    let place = place();
    for args in NEEDS_DATA {
        let output = run(place.path(), args, b"");
        assert_eq!(output.status.code(), Some(1), "{args:?} {output:?}");
        assert!(output.stdout.is_empty(), "{args:?} {output:?}");
        let errors = String::from_utf8(output.stderr).unwrap();
        // A note that is not taken is given back.
        let start = format!("buddy {}: {WHY}", args[0]);
        assert!(errors.starts_with(&start), "{args:?} {errors}");
        assert_untouched(place.path());
    }
}

/// The same would hold for the folders in which a system keeps data.
#[test]
fn a_relative_folder_for_data_is_none() {
    let place = place();
    let vars = [("XDG_DATA_HOME", "data"), ("LOCALAPPDATA", "data")];
    let output = run_with(place.path(), &["note", "buy milk"], b"", &vars);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.starts_with(&format!("buddy note: {WHY}")),
        "{errors}"
    );
    assert_untouched(place.path());
}

/// So that nobody adds a command without deciding what it does then.
#[test]
fn these_tests_go_through_every_command() {
    let help = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("--help")
        .output();
    let help = String::from_utf8(help.unwrap().stdout).unwrap();
    let (_, commands) = help.split_once("Commands:\n").unwrap();
    let (commands, _) = commands.split_once("\n\n").unwrap();
    let names = commands.lines().filter_map(|line| {
        // The lines of a long description are farther to the right.
        let name = line.strip_prefix("  ")?;
        name.split(' ').next().filter(|name| !name.is_empty())
    });
    let mut names: Vec<_> = names.filter(|name| *name != "help").collect();
    names.sort_unstable();
    let needs_data = NEEDS_DATA.iter().map(|args| args[0]);
    let mut known: Vec<_> = needs_data.chain(OTHERS.iter().copied()).collect();
    known.sort_unstable();
    known.dedup();
    assert_eq!(names, known);
}

/// A hook must never disturb its agent, so it only says so.
#[test]
fn a_hook_says_so_and_succeeds() {
    let place = place();
    let payload = br#"{"hook_event_name":"Stop","session_id":"s1","cwd":"/a/web"}"#;
    let output = run(place.path(), &["hook", "claude"], payload);
    assert!(output.status.success() && output.stdout.is_empty());
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(errors, format!("buddy hook: {WHY}\n"));
    assert_untouched(place.path());
}

/// The status line gets everything all the same.
#[test]
fn what_comes_through_usage_is_passed_on() {
    let place = place();
    let input =
        br#"{"session_id":"s1","rate_limits":{"five_hour":{"used_percentage":1,"resets_at":1}}}"#;
    let output = run(place.path(), &["usage", "--tee"], input);
    assert_eq!(output.stdout, input);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(errors, format!("buddy usage: {WHY}\n"));
    assert_untouched(place.path());
}

/// A bundled skill needs no data, and a recipe cannot be known as learned.
#[test]
fn a_bundled_skill_runs_and_a_recipe_does_not() {
    let place = place();
    let passed = b"     Running unittests src/lib.rs (target/debug/deps/web-0123456789abcdef)\n\nrunning 1 test\ntest a ... ok\n\n\
        test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let output = run(place.path(), &["run", "test-failures"], passed);
    assert!(
        output.stderr.is_empty() && !output.stdout.is_empty(),
        "{output:?}"
    );
    if cfg!(unix) {
        let output = run(place.path(), &["run", "greet"], b"");
        assert!(output.stdout.is_empty() && !output.status.success());
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(errors.starts_with(&format!("buddy run: {WHY}")), "{errors}");
    }
    assert_untouched(place.path());
}

/// The settings of an agent are in the home directory too, but `BUDDY_HOME` does not name them.
#[test]
fn an_agent_is_connected_only_in_a_file_that_is_named() {
    let place = place();
    let why = "there is no usable home directory, so nobody knows where the settings of Claude Code are. Name the file with \
        `--file`";
    for command in ["connect", "disconnect"] {
        let output = run(place.path(), &[command, "claude", "--yes"], b"");
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(errors, format!("buddy {command}: {why}\n"));
        assert_untouched(place.path());
    }
    // Qwen Code knows a `~` in its variable, which leads nowhere then. It must not become a folder of that name.
    let tilde = [("QWEN_HOME", "~/.qwen")];
    let output = run_with(place.path(), &["connect", "qwen", "--yes"], b"", &tilde);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_untouched(place.path());

    if cfg!(unix) {
        let folder = [("QWEN_HOME", "qwen")];
        let output = run_with(place.path(), &["connect", "qwen", "--yes"], b"", &folder);
        assert!(output.status.success(), "{output:?}");
        assert!(place.path().join("qwen/settings.json").exists());
    }
    let file = place.path().join("settings.json");
    let named = ["connect", "claude", "--yes", "--file", "settings.json"];
    let output = run(place.path(), &named, b"");
    assert!(output.status.success() && file.exists(), "{output:?}");
}
