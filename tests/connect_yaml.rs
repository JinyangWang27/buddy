//! Runs the real binary to check how it changes the settings of Hermes, which are YAML. What holds for the settings of
//! every agent is in `connect.rs`.
#![cfg(unix)]

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use tempfile::{TempDir, tempdir};

const BUDDY: &str = env!("CARGO_BIN_EXE_buddy");
/// In the style of the file that Hermes comes with.
const BUSY: &str = "\
# My settings
model:
  default: 'some/model'   # the cheap one
  provider: auto

toolsets: [hermes-cli, \"web\"]
hooks:
  # Mine
  post_tool_call:
  - matcher: terminal|write_file
    command: ~/bin/check --all

# How it talks
display:
    personality: |
      hooks:
        none
";

struct Setup(TempDir);

impl Setup {
    fn with(settings: &str) -> Self {
        let setup = Self(tempdir().unwrap());
        fs::create_dir(setup.0.path().join("hermes")).unwrap();
        fs::write(setup.file(), settings).unwrap();
        setup
    }

    fn file(&self) -> PathBuf {
        self.0.path().join("hermes/config.yaml")
    }

    fn text(&self) -> String {
        fs::read_to_string(self.file()).unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(BUDDY)
            .args(args)
            .env("HOME", self.0.path().join("home"))
            .env("HERMES_HOME", self.0.path().join("hermes"))
            .env("BUDDY_HOME", self.0.path().join("data"))
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }
}

/// The entries in the docs that a user can paste, with the command that this binary writes.
fn documented() -> String {
    let docs = include_str!("../docs/integration-reference.md");
    let section = docs.split("\n#### Hermes hooks by hand\n").nth(1).unwrap();
    let block = section.split("```yaml\n").nth(1).unwrap();
    let block = block.split("```").next().unwrap();
    block.replace(": buddy hook hermes", &format!(": {}", own()))
}

fn own() -> String {
    format!("{BUDDY} hook hermes")
}

#[test]
fn a_fresh_directory_gets_the_file_with_exactly_the_documented_entries() {
    let setup = Setup(tempdir().unwrap());
    let out = setup.ok(&["connect", "hermes", "--yes"]);
    assert_eq!(setup.text(), documented());
    assert!(out.contains("will be created"), "{out}");
    assert!(out.contains("It asks once about each"), "{out}");
    assert!(setup.ok(&["connect", "hermes"]).contains("already"));
    setup.ok(&["disconnect", "hermes", "--yes"]);
    assert_eq!(setup.text(), "");
}

#[test]
fn every_line_but_those_of_the_hooks_stays() {
    let setup = Setup::with(BUSY);
    let out = setup.ok(&["connect", "hermes", "--yes"]);
    assert!(out.contains("comments will go"), "{out}");
    let text = setup.text();
    let (before, rest) = BUSY.split_once("hooks:\n").unwrap();
    let (_, after) = rest.split_once("\n\n").unwrap();
    assert!(text.starts_with(before), "{text}");
    assert!(text.ends_with(&format!("\n\n{after}")), "{text}");
    let theirs = "hooks:\n  post_tool_call:\n    - matcher: \"terminal|write_file\"\n      command: \"~/bin/check \
                  --all\"\n    - command: ";
    assert!(text.contains(theirs), "{text}");
    assert_eq!(text.matches(&own()).count(), 7);
    let backup = setup.file().with_file_name("config.yaml.buddy-backup");
    assert_eq!(fs::read_to_string(backup).unwrap(), BUSY);

    // Again there is nothing to do, and the way back leaves what is not Buddy's.
    assert!(setup.ok(&["connect", "hermes"]).contains("already"));
    let out = setup.ok(&["disconnect", "hermes", "--yes"]);
    assert!(!out.contains("comments will go"), "{out}");
    let text = setup.text();
    assert!(!text.contains("buddy"), "{text}");
    assert_eq!(text.matches("command:").count(), 1);
    assert!(text.ends_with(&format!("\n\n{after}")), "{text}");
}

#[test]
fn a_file_without_hooks_comes_back_as_it_was() {
    for settings in [
        "# Only a comment\n",
        "model: {default: x}\n\n# The end\n",
        "a: 1",
    ] {
        let setup = Setup::with(settings);
        let out = setup.ok(&["connect", "hermes", "--yes"]);
        assert!(!out.contains("will change"), "{out}");
        assert!(setup.text().starts_with(settings));
        setup.ok(&["disconnect", "hermes", "--yes"]);
        assert_eq!(setup.text().trim_end(), settings.trim_end());
    }
}

#[test]
fn pasted_entries_and_an_old_path_are_updated_in_place() {
    for command in ["buddy hook hermes", "'/old place/buddy' hook hermes"] {
        let setup = Setup::with(&documented().replace(&own(), &format!("\"{command}\"")));
        let out = setup.ok(&["connect", "hermes", "--yes"]);
        assert!(out.contains("Changed 7 entries"), "{out}");
        assert_eq!(setup.text(), documented());
    }
}

#[test]
fn a_file_it_cannot_change_alone_is_refused_and_untouched() {
    for (settings, why) in [
        ("a: [\n", "it is not valid YAML"),
        ("- a\n", "it does not hold one YAML mapping"),
        ("a: 1\na: 2\n", "it is not valid YAML"),
        ("{\"model\": \"x\"}\n", "without changing more"),
        (
            "\"hooks\":\n  on_session_end: []\n",
            "without changing more",
        ),
        ("hooks:\n  - a\n", "is not"),
        ("hooks:\n  on_session_end: 1.5\n", "does not understand"),
    ] {
        let setup = Setup::with(settings);
        let output = setup.run(&["connect", "hermes", "--yes"]);
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(!output.status.success(), "{settings}");
        assert!(error.contains(why), "{settings}{error}");
        assert_eq!(setup.text(), settings);
        assert_eq!(
            fs::read_dir(setup.0.path().join("hermes")).unwrap().count(),
            1
        );
    }
}
