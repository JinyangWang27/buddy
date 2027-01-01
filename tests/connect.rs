//! Runs the real binary to check how it adds its hooks to the settings of the agent programs and removes
//! them. Every run gets a home and config directories of its own.
#![cfg(unix)]

mod terminal;
mod yaml;

use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rustix::io::write;
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use terminal::{spawn_asking, wait, wait_for, wait_for_question};

const BUDDY: &str = env!("CARGO_BIN_EXE_buddy");
/// A variable that means nothing to anyone.
const NONE: &str = "BUDDY_TEST_NO_VARIABLE";
/// What differs between the agent programs. The entries come from the docs.
struct Host {
    name: &'static str,
    /// `NONE` if its folder is always the one in the home.
    variable: &'static str,
    /// The config directory in the home.
    directory: &'static str,
    /// The folder of the file in the config directory, if it is not that itself.
    folder: &'static str,
    file: &'static str,
    backup: &'static str,
    /// The heading above the entries that a user can paste.
    heading: &'static str,
    events: &'static [&'static str],
    /// The event at the end of a turn.
    stop: &'static str,
    /// Settings with hooks of others, some of them for that event.
    busy: &'static str,
    /// A payload that the hook of a new session records.
    payload: &'static str,
    is_yaml: bool,
    /// The keys of a new file, and what `disconnect` leaves of it.
    keys: &'static [&'static str],
    emptied: &'static str,
}

const CLAUDE: Host = Host {
    name: "claude",
    variable: "CLAUDE_CONFIG_DIR",
    directory: ".claude",
    folder: "",
    file: "settings.json",
    backup: "settings.json.buddy-backup",
    heading: "\n#### By hand\n",
    events: &[
        "UserPromptSubmit",
        "PostToolUse",
        "PostToolUseFailure",
        "Notification",
        "Stop",
        "SessionEnd",
    ],
    stop: "Stop",
    busy: BUSY,
    payload: r#"{"hook_event_name":"Stop","session_id":"demo","cwd":"/tmp/demo"}"#,
    is_yaml: false,
    keys: &["hooks"],
    emptied: "{}",
};
const CODEX: Host = Host {
    name: "codex",
    variable: "CODEX_HOME",
    directory: ".codex",
    folder: "",
    file: "hooks.json",
    backup: "hooks.json.buddy-backup",
    heading: "\n#### Codex hooks by hand\n",
    events: &[
        "UserPromptSubmit",
        "PostToolUse",
        "PermissionRequest",
        "PreToolUse",
        "Stop",
        "Interrupt",
        "SessionEnd",
    ],
    ..CLAUDE
};

const COPILOT: Host = Host {
    name: "copilot",
    variable: "COPILOT_HOME",
    directory: ".copilot",
    folder: "hooks",
    file: "buddy.json",
    backup: "buddy.json.buddy-backup",
    heading: "\n#### Copilot hooks by hand\n",
    events: &[
        "UserPromptSubmit",
        "PostToolUse",
        "PostToolUseFailure",
        "Notification",
        "PreToolUse",
        "Stop",
        "SessionEnd",
    ],
    keys: &["version", "hooks"],
    emptied: r#"{"version": 1, "hooks": {}}"#,
    ..CLAUDE
};

const QWEN: Host = Host {
    name: "qwen",
    variable: "QWEN_HOME",
    directory: ".qwen",
    heading: "\n#### Qwen hooks by hand\n",
    ..CLAUDE
};

const CODEBUDDY: Host = Host {
    name: "codebuddy",
    variable: "CODEBUDDY_CONFIG_DIR",
    directory: ".codebuddy",
    heading: "\n#### CodeBuddy hooks by hand\n",
    ..CLAUDE
};
const WORKBUDDY: Host = Host {
    name: "workbuddy",
    variable: "WORKBUDDY_CONFIG_DIR",
    directory: ".workbuddy",
    heading: "\n#### WorkBuddy hooks by hand\n",
    events: &[
        "UserPromptSubmit",
        "PostToolUse",
        "PostToolUseFailure",
        "Notification",
        "PermissionRequest",
        "Stop",
        "SessionEnd",
    ],
    ..CLAUDE
};
const QWENWORK: Host = Host {
    name: "qwenwork",
    variable: NONE,
    directory: ".qwenwork",
    heading: "\n#### QwenWork hooks by hand\n",
    ..WORKBUDDY
};
/// What only holds for settings in YAML is in `connect_yaml.rs`.
const HERMES: Host = Host {
    name: "hermes",
    variable: "HERMES_HOME",
    directory: ".hermes",
    folder: "",
    file: "config.yaml",
    backup: "config.yaml.buddy-backup",
    heading: "\n#### Hermes hooks by hand\n",
    events: &[
        "pre_llm_call",
        "post_tool_call",
        "pre_approval_request",
        "post_approval_response",
        "pre_tool_call",
        "on_session_end",
        "on_session_finalize",
    ],
    stop: "on_session_end",
    busy: "\
model: {default: some/model}
hooks:
  on_session_end:
    - command: say done
  pre_tool_call:
    - matcher: terminal
      command: check --all
      timeout: 9
  pre_verify: []
display:
  personality: kind
",
    payload: r#"{"hook_event_name":"pre_llm_call","session_id":"demo","cwd":"/tmp/demo","extra":{"platform":"cli"}}"#,
    is_yaml: true,
    keys: &["hooks"],
    emptied: "{}",
};
/// Every one.
const HOSTS: [&Host; 8] = [
    &CLAUDE, &CODEX, &COPILOT, &QWEN, &CODEBUDDY, &WORKBUDDY, &QWENWORK, &HERMES,
];

impl Host {
    /// The command this binary writes. Only plain characters are left alone by the shell.
    fn own(&self) -> String {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-+,@%:".contains(c);
        let program = if BUDDY.chars().all(is_plain) {
            BUDDY.into()
        } else {
            format!("'{BUDDY}'")
        };
        // Hermes runs it without a shell.
        let tail = if self.is_yaml {
            ""
        } else {
            " 2>/dev/null || true"
        };
        format!("{program} hook {}{tail}", self.name)
    }

    /// The text in the docs that a user can paste.
    fn documented_text(&self) -> &'static str {
        let docs = include_str!("../docs/integration-reference.md");
        let section = docs.split(self.heading).nth(1).unwrap();
        let start = if self.is_yaml {
            "```yaml\n"
        } else {
            "```json\n"
        };
        let block = section.split(start).nth(1).unwrap();
        block.split("```").next().unwrap()
    }

    fn documented(&self) -> Value {
        self.read(self.documented_text())
    }

    fn read(&self, text: &str) -> Value {
        if self.is_yaml {
            return yaml::read(text);
        }
        serde_json::from_str(text).unwrap()
    }

    /// The group that Buddy adds for an event: the documented one with the longer command.
    fn group(&self, event: &str) -> Value {
        let mut group = self.documented()["hooks"][event][0].clone();
        *command_in(&mut group) = self.own().into();
        group
    }
}

/// The command of the only hook in a group, or of a hook that stands without one, as for Copilot and Hermes.
fn command_in(group: &mut Value) -> &mut Value {
    match group.get("hooks") {
        Some(_) => &mut group["hooks"][0]["command"],
        None if group.get("bash").is_some() => &mut group["bash"],
        None => &mut group["command"],
    }
}

fn each(test: impl Fn(&'static Host)) {
    for host in HOSTS {
        println!("{}", host.name);
        test(host);
    }
}

/// Without those whose settings are in YAML, where Buddy changes the lines of the hooks and not the whole file.
fn each_with_json(test: impl Fn(&'static Host)) {
    each(|host| {
        if !host.is_yaml {
            test(host);
        }
    });
}

/// Other settings and the hooks of others, in an order that is not the alphabet's.
const BUSY: &str = r#"{
    "model": "opus",
    "env": { "ZED": "1", "ALPHA": "2" },
    "hooks": {
        "Stop": [
            { "matcher": "", "hooks": [{ "type": "command", "command": "say done" }] }
        ],
        "PreToolUse": [
            { "matcher": "Bash", "hooks": [{ "type": "command", "command": "check", "timeout": 9 }] }
        ],
        "PreCompact": [],
        "Setup": [{ "matcher": "init", "hooks": [] }]
    },
    "alpha": [1, 2.5, null]
}
"#;

struct Setup {
    host: &'static Host,
    root: TempDir,
}

struct Ran {
    ok: bool,
    out: String,
    err: String,
}

impl Setup {
    fn new(host: &'static Host) -> Self {
        Self {
            host,
            root: tempdir().unwrap(),
        }
    }

    fn with(host: &'static Host, settings: &str) -> Self {
        let setup = Self::new(host);
        fs::create_dir_all(setup.config()).unwrap();
        fs::write(setup.settings(), settings).unwrap();
        setup
    }

    /// The folder of the settings file.
    fn config(&self) -> PathBuf {
        let root = self.root.path();
        let config = match self.host.variable {
            NONE => root.join("home").join(self.host.directory),
            _ => root.join("config"),
        };
        config.join(self.host.folder)
    }

    fn settings(&self) -> PathBuf {
        self.config().join(self.host.file)
    }

    fn backup(&self) -> PathBuf {
        self.config().join(self.host.backup)
    }

    fn command(&self, args: &[&str]) -> Command {
        let home = self.root.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let mut command = Command::new(BUDDY);
        command
            .args(args)
            .current_dir(self.root.path())
            .env("HOME", home)
            // Those of the other hosts are there to be left alone.
            .envs(HOSTS.map(|host| (host.variable, self.root.path().join("other-host"))))
            .env(self.host.variable, self.root.path().join("config"))
            .env("BUDDY_HOME", self.root.path().join("data"));
        command
    }

    fn run(&self, args: &[&str]) -> Ran {
        let ran = run(self.command(args));
        assert!(!self.root.path().join("other-host").exists());
        ran
    }

    fn ok(&self, args: &[&str]) -> String {
        let ran = self.run(args);
        assert!(ran.ok, "{args:?}: {}{}", ran.out, ran.err);
        assert_eq!(ran.err, "", "{args:?}");
        ran.out
    }

    /// Answers the question in a terminal and returns whether the command succeeded.
    fn answer(&self, args: &[&str], keys: &[u8]) -> bool {
        let (mut child, tty, master, output) = spawn_asking(self.command(args), (40, 10));
        assert!(wait_for_question(&output, &tty), "no question");
        write(&master, keys).unwrap();
        let status = wait(&mut child);
        drop(tty);
        status.success()
    }

    fn text(&self) -> String {
        fs::read_to_string(self.settings()).unwrap()
    }

    /// What the settings say, in either format.
    fn json(&self) -> Value {
        self.read(&self.settings())
    }

    fn read(&self, path: &Path) -> Value {
        self.host.read(&fs::read_to_string(path).unwrap())
    }

    /// The names in the config directory.
    fn files(&self) -> Vec<String> {
        let files = fs::read_dir(self.config()).unwrap();
        let mut names: Vec<_> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn run(mut command: Command) -> Ran {
    let output = command.stdin(Stdio::null()).output().unwrap();
    Ran {
        ok: output.status.success(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

#[test]
fn a_fresh_directory_gets_the_file_with_exactly_the_documented_entries() {
    each(|host| {
        let setup = Setup::new(host);
        let out = setup.ok(&["connect", host.name, "--yes"]);
        let hooks = setup.json()["hooks"].clone();
        assert_eq!(keys(&setup.json()), host.keys);
        assert_eq!(keys(&hooks), host.events);
        for event in host.events {
            assert_eq!(hooks[event], json!([host.group(event)]), "{event}");
            assert!(out.contains(&format!("Add to {event}:\n    {}", host.own())));
        }
        assert!(out.contains(setup.settings().to_str().unwrap()), "{out}");
        assert!(out.contains("will be created"), "{out}");
        assert_eq!(setup.files(), [host.file]);
    });
}

#[test]
fn without_a_config_directory_in_the_environment_it_is_the_one_in_the_home() {
    each(|host| {
        for unset in [true, false] {
            let setup = Setup::new(host);
            let mut command = setup.command(&["connect", host.name, "--yes"]);
            if unset {
                command.env_remove(host.variable);
            } else {
                command.env(host.variable, "");
            }
            assert!(run(command).ok);
            let file = setup
                .root
                .path()
                .join("home")
                .join(host.directory)
                .join(host.folder)
                .join(host.file);
            assert_eq!(keys(&setup.read(&file)["hooks"]), host.events);
            assert!(!setup.root.path().join("config").exists());
        }
    });
}

#[test]
fn everything_else_in_the_file_stays_and_keeps_its_order() {
    each_with_json(|host| {
        let setup = Setup::with(host, BUSY);
        let before = setup.json();
        let out = setup.ok(&["connect", host.name, "--yes"]);
        let after = setup.json();
        assert_eq!(keys(&after), ["model", "env", "hooks", "alpha"]);
        assert_eq!(keys(&after["env"]), ["ZED", "ALPHA"]);
        assert_eq!(after["alpha"], before["alpha"]);
        let events = keys(&after["hooks"]);
        assert_eq!(events[..4], ["Stop", "PreToolUse", "PreCompact", "Setup"]);
        for event in ["Stop", "PreToolUse", "PreCompact", "Setup"] {
            let mut expected = before["hooks"][event].clone();
            if host.events.contains(&event) {
                expected.as_array_mut().unwrap().push(host.group(event));
            }
            assert_eq!(after["hooks"][event], expected, "{event}");
        }

        // The indentation and the last line break stay, but short lists are spread out.
        assert!(setup.text().starts_with("{\n    \"model\""));
        assert!(setup.text().ends_with("}\n"));
        assert!(out.contains("Line breaks and spaces in the file will change."));
        assert_eq!(fs::read_to_string(setup.backup()).unwrap(), BUSY);
        assert!(out.contains(host.backup), "{out}");
        assert_eq!(setup.files(), [host.file, host.backup]);
    });
}

#[test]
fn repeating_changes_nothing_and_asks_nothing() {
    each(|host| {
        let setup = Setup::with(host, host.busy);
        setup.ok(&["connect", host.name, "--yes"]);
        let text = setup.text();
        // Without --yes and without a terminal, a question would fail.
        let out = setup.ok(&["connect", host.name]);
        assert!(out.contains("already connected"), "{out}");
        assert_eq!(setup.text(), text);
        assert_eq!(fs::read_to_string(setup.backup()).unwrap(), host.busy);
    });
}

#[test]
fn entries_pasted_from_the_docs_are_updated_and_not_duplicated() {
    each(|host| {
        let mut pasted = host.documented();
        assert_eq!(keys(&pasted["hooks"]), host.events);
        let setup = Setup::with(host, host.documented_text());
        let out = setup.ok(&["connect", host.name, "--yes"]);
        assert_eq!(
            out.matches("    from buddy hook ").count(),
            host.events.len(),
            "{out}"
        );
        assert!(!out.contains("Add to"), "{out}");
        for event in host.events {
            *command_in(&mut pasted["hooks"][event][0]) = host.own().into();
            assert_eq!(
                pasted["hooks"][event],
                json!([host.group(event)]),
                "{event}"
            );
        }
        assert_eq!(setup.json(), pasted);
    });
}

#[test]
fn an_entry_with_another_path_is_updated_in_place() {
    each_with_json(|host| {
        let old = format!(
            "\"/old place/buddy\" hook {} 2>/dev/null || true",
            host.name
        );
        let settings = json!({"hooks": {"Stop": [{"matcher": "x", "hooks": [
            {"type": "command", "command": "first"},
            {"type": "command", "command": old, "timeout": 3, "statusMessage": "hm"},
            {"type": "command", "command": "last"},
        ]}]}});
        let setup = Setup::with(host, &settings.to_string());
        let out = setup.ok(&["connect", host.name, "--yes"]);
        let change = format!("Change in Stop:\n    from {old}\n    to   {}\n", host.own());
        assert!(out.contains(&change), "{out}");
        let mut expected = settings["hooks"]["Stop"].clone();
        expected[0]["hooks"][1]["command"] = host.own().into();
        assert_eq!(setup.json()["hooks"]["Stop"], expected);
    });
}

#[test]
fn a_hook_that_only_mentions_buddy_is_not_its_own() {
    each_with_json(|host| {
        let own = format!("buddy hook {}", host.name);
        let other = if host.name == "claude" {
            "codex"
        } else {
            "claude"
        };
        let stop = json!([{"hooks": [
            {"type": "command", "command": format!("notify '{own}'")},
            {"type": "command", "command": format!("{own}; say done")},
            {"type": "command", "command": format!("/opt/buddy/run hook {}", host.name)},
            {"type": "command", "command": format!("buddy hook {other}")},
            {"type": "prompt", "command": own},
            {"type": "command"},
        ]}]);
        let settings = json!({"hooks": {"Stop": stop}});
        let setup = Setup::with(host, &settings.to_string());
        assert!(setup.ok(&["disconnect", host.name]).contains("no entries"));
        let out = setup.ok(&["connect", host.name, "--yes"]);
        assert!(!out.contains("Change in"), "{out}");
        let expected = json!([stop[0], host.group("Stop")]);
        assert_eq!(setup.json()["hooks"]["Stop"], expected);
        setup.ok(&["disconnect", host.name, "--yes"]);
        assert_eq!(setup.json(), settings);
    });
}

#[test]
fn a_file_it_does_not_understand_is_refused_and_untouched() {
    each_with_json(|host| {
        for (settings, why) in [
            ("", "not valid JSON"),
            ("{ \"model\": \"opus\", }", "not valid JSON"),
            ("{} // mine", "not valid JSON"),
            ("[]", "JSON object"),
            (r#"{"a": 1, "b": 2, "a": 1}"#, "the key \"a\" appears twice"),
            (
                r#"{"hooks": {"Stop": []}, "hooks": {}}"#,
                "the key \"hooks\" appears twice",
            ),
            (
                r#"{"hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": "buddy hook claude", "command": "say done"}
            ]}]}}"#,
                "the key \"command\" appears twice",
            ),
            (r#"{"hooks": null}"#, "`hooks`"),
            (r#"{"hooks": []}"#, "`hooks`"),
            (r#"{"hooks": {"Stop": {}}}"#, "`hooks.Stop`"),
            (r#"{"hooks": {"Other": ["buddy"]}}"#, "`hooks.Other`"),
            (r#"{"hooks": {"Stop": [{"matcher": ""}]}}"#, "`hooks.Stop`"),
            (r#"{"hooks": {"Stop": [{"hooks": ["x"]}]}}"#, "`hooks.Stop`"),
        ] {
            // For Copilot, that is a hook of someone else.
            if host.name == "copilot" && settings.contains("matcher") {
                continue;
            }
            for action in ["connect", "disconnect"] {
                let setup = Setup::with(host, settings);
                let ran = setup.run(&[action, host.name, "--yes"]);
                assert!(!ran.ok, "{settings}");
                assert_eq!(ran.out, "", "{settings}");
                assert!(ran.err.starts_with(&format!("buddy {action}: ")));
                assert!(ran.err.contains(why), "{settings}: {}", ran.err);
                assert!(ran.err.contains(host.file), "{}", ran.err);
                assert_eq!(setup.text(), settings);
                assert_eq!(setup.files(), [host.file]);
            }
        }
    });
}

#[test]
fn a_link_survives_and_the_file_it_leads_to_changes() {
    each(|host| {
        let setup = Setup::new(host);
        let shared = setup.root.path().join("shared");
        let other = setup.root.path().join("other");
        let there = other.join(host.folder);
        for directory in [&shared, &there, &setup.config()] {
            fs::create_dir_all(directory).unwrap();
        }
        let target = shared.join("target.json");
        fs::write(&target, host.busy).unwrap();
        // One of them relative, as people make them.
        let config = setup.config();
        let depth = config.strip_prefix(setup.root.path()).unwrap();
        let up: PathBuf = depth.iter().map(|_| "..").collect();
        symlink(up.join("shared/target.json"), setup.settings()).unwrap();
        symlink(&target, there.join(host.file)).unwrap();

        let out = setup.ok(&["connect", host.name, "--yes"]);
        let real = fs::canonicalize(&target).unwrap();
        assert!(
            out.contains(&format!("It leads to:   {}", real.display())),
            "{out}"
        );
        let is_link = |path: &Path| fs::symlink_metadata(path).unwrap().is_symlink();
        assert!(is_link(&setup.settings()) && is_link(&there.join(host.file)));
        assert!(!is_link(&target));
        let connected = setup.read(&target);
        assert_eq!(connected["hooks"][host.stop][1], host.group(host.stop));
        assert_eq!(setup.read(&there.join(host.file)), connected);
        let backup = shared.join("target.json.buddy-backup");
        assert_eq!(fs::read_to_string(backup).unwrap(), host.busy);
        assert_eq!(setup.files(), [host.file]);

        let mut second = setup.command(&["connect", host.name]);
        second.env(host.variable, &other);
        assert!(run(second).out.contains("already connected"));

        setup.ok(&["disconnect", host.name, "--yes"]);
        assert!(is_link(&setup.settings()));
        assert_eq!(setup.read(&target), host.read(host.busy));
    });
}

#[test]
fn a_link_to_nothing_is_refused() {
    each(|host| {
        let setup = Setup::new(host);
        fs::create_dir_all(setup.config()).unwrap();
        symlink("nowhere.json", setup.settings()).unwrap();
        let ran = setup.run(&["connect", host.name, "--yes"]);
        assert!(!ran.ok && ran.err.contains("link"), "{}", ran.err);
        assert_eq!(setup.files(), [host.file]);
    });
}

#[test]
fn the_permissions_stay_also_on_the_backup() {
    each(|host| {
        for mode in [0o600, 0o640, 0o664] {
            let setup = Setup::with(host, host.busy);
            fs::set_permissions(setup.settings(), Permissions::from_mode(mode)).unwrap();
            setup.ok(&["connect", host.name, "--yes"]);
            for file in [setup.settings(), setup.backup()] {
                let found = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
                assert_eq!(found, mode, "{}", file.display());
            }
        }
    });
}

#[test]
fn the_backup_holds_what_was_there_before_the_last_change() {
    each(|host| {
        let setup = Setup::with(host, host.busy);
        setup.ok(&["connect", host.name, "--yes"]);
        let connected = setup.text();
        setup.ok(&["disconnect", host.name, "--yes"]);
        assert_eq!(fs::read_to_string(setup.backup()).unwrap(), connected);
    });
}

#[test]
fn without_a_terminal_and_without_yes_nothing_changes() {
    each(|host| {
        let fresh = Setup::new(host);
        let ran = fresh.run(&["connect", host.name]);
        assert!(!ran.ok);
        assert!(
            ran.out.contains(&format!("Add to {}:", host.stop)),
            "{}",
            ran.out
        );
        assert!(ran.err.contains("--yes"), "{}", ran.err);
        assert!(!fresh.config().exists());

        let setup = Setup::with(host, host.busy);
        assert!(!setup.run(&["connect", host.name]).ok);
        assert_eq!(setup.text(), host.busy);
        setup.ok(&["connect", host.name, "--yes"]);
        let connected = setup.text();
        let ran = setup.run(&["disconnect", host.name]);
        assert!(!ran.ok && ran.out.contains(&format!("Remove from {}:", host.stop)));
        assert_eq!(setup.text(), connected);
    });
}

#[test]
fn only_a_clear_yes_in_the_terminal_writes() {
    each(|host| {
        let setup = Setup::with(host, host.busy);
        // The last one is the end of input.
        for no in ["n\n", "\n", "yikes\n", "\x04"] {
            assert!(setup.answer(&["connect", host.name], no.as_bytes()));
            assert_eq!(setup.text(), host.busy, "{no:?}");
            assert_eq!(setup.files(), [host.file]);
        }
        assert!(setup.answer(&["connect", host.name], b"y\n"));
        assert_eq!(setup.json()["hooks"][host.stop][1], host.group(host.stop));
        let connected = setup.text();
        assert!(setup.answer(&["disconnect", host.name], b"\n"));
        assert_eq!(setup.text(), connected);
        assert!(setup.answer(&["disconnect", host.name], b"Yes\n"));
        assert_eq!(setup.json(), host.read(host.busy));
    });
}

#[test]
fn a_file_that_changes_during_the_question_is_not_overwritten() {
    each(|host| {
        let setup = Setup::with(host, host.busy);
        let (mut child, tty, master, output) =
            spawn_asking(setup.command(&["connect", host.name]), (40, 10));
        assert!(wait_for_question(&output, &tty));
        fs::write(setup.settings(), "{}").unwrap();
        write(&master, b"y\n").unwrap();
        assert!(!wait(&mut child).success());
        assert_eq!(setup.text(), "{}");
        assert_eq!(setup.files(), [host.file]);
    });
}

#[test]
fn a_path_that_leads_elsewhere_after_the_question_is_not_written() {
    each(|host| {
        let (first, second) = ("a.json", "b.json");
        // What the settings are before and after the question: a link to a file, or a file of their own.
        for (before, after) in [
            (Some(first), Some(second)),
            (None, Some(second)),
            (Some(first), None),
        ] {
            let setup = Setup::with(host, host.busy);
            for name in [first, second] {
                fs::write(setup.config().join(name), host.busy).unwrap();
            }
            let place = |target: Option<&str>| {
                fs::remove_file(setup.settings()).unwrap();
                match target {
                    Some(target) => symlink(target, setup.settings()).unwrap(),
                    None => fs::write(setup.settings(), host.busy).unwrap(),
                }
            };
            place(before);
            let (mut child, tty, master, output) =
                spawn_asking(setup.command(&["connect", host.name]), (40, 10));
            assert!(wait_for_question(&output, &tty));
            // The content is the same everywhere, so only the path tells.
            place(after);
            write(&master, b"y\n").unwrap();
            assert!(wait_for(&output, b"leads to another file"));
            assert!(!wait(&mut child).success(), "{before:?} {after:?}");
            assert_eq!(setup.files(), [first, second, host.file]);
            for name in [first, second, host.file] {
                let text = fs::read_to_string(setup.config().join(name)).unwrap();
                assert_eq!(text, host.busy, "{name}");
            }
            let link = fs::read_link(setup.settings()).ok();
            assert_eq!(link, after.map(PathBuf::from));
        }
    });
}

#[test]
fn connecting_and_disconnecting_gives_back_the_same_content() {
    each_with_json(|host| {
        for settings in [BUSY, "{}", "{\n\t\"b\": 1,\n\t\"a\": 2\n}"] {
            let setup = Setup::with(host, settings);
            setup.ok(&["connect", host.name, "--yes"]);
            setup.ok(&["disconnect", host.name, "--yes"]);
            let original = if settings == "{}" {
                host.emptied
            } else {
                settings
            };
            let expected: Value = serde_json::from_str(original).unwrap();
            // As text, because comparing objects ignores the order.
            assert_eq!(setup.json().to_string(), expected.to_string());
            if settings != BUSY && original == settings {
                assert_eq!(setup.text(), settings);
            }
            let out = setup.ok(&["disconnect", host.name]);
            assert!(out.contains("no entries"), "{out}");
        }
    });
}

#[test]
fn numbers_stay_exactly_as_they_are_written() {
    // One item per line, as Buddy writes it, so that the whole text can be compared.
    const NUMBERS: &str = r#"{
  "large": 8.533e+68,
  "small": 5.445618932859895e-120,
  "short": 1e2,
  "capital": 1E2,
  "padded": 1.10,
  "zero": -0,
  "long": 12345678901234567890123,
  "beyond": 1e400,
  "text": "1.10",
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "say done",
            "timeout": 9.50
          }
        ]
      }
    ]
  },
  "list": [
    1.0,
    -2.50e-3
  ]
}
"#;
    each_with_json(|host| {
        let setup = Setup::with(host, NUMBERS);
        let out = setup.ok(&["connect", host.name, "--yes"]);
        assert!(!out.contains("Line breaks and spaces"), "{out}");
        // Nothing but new lines, except for the comma behind the last item of a list.
        let text = setup.text();
        let mut lines = text.lines().map(|line| line.trim_end_matches(','));
        for line in NUMBERS.lines().map(|line| line.trim_end_matches(',')) {
            assert!(lines.any(|new| new == line), "{line} is gone from {text}");
        }
        let has_limit = |field: &str| text.contains(&format!("\"{field}\": 5\n"));
        assert!(has_limit("timeout") || has_limit("timeoutSec"), "{text}");
        setup.ok(&["disconnect", host.name, "--yes"]);
        assert_eq!(setup.text(), NUMBERS);
    });
}

#[test]
fn disconnecting_tidies_only_what_it_emptied() {
    each_with_json(|host| {
        let buddy = |program: &str| {
            let command = format!("{program} hook {}", host.name);
            json!({"type": "command", "command": command})
        };
        let other = json!({"type": "command", "command": "say done"});
        let settings = json!({"z": 1, "hooks": {
        "Stop": [
            {"matcher": "", "hooks": []},
            {"hooks": [buddy("buddy")]},
            {"hooks": [buddy("/old/buddy"), other]},
        ],
        "SubagentStop": [{"hooks": [buddy("buddy")]}],
        "SessionEnd": [],
    }, "a": 2});
        let setup = Setup::with(host, &settings.to_string());
        let out = setup.ok(&["disconnect", host.name, "--yes"]);
        assert_eq!(out.matches("Remove from").count(), 3, "{out}");
        let expected = json!({"z": 1, "hooks": {
        "Stop": [{"matcher": "", "hooks": []}, {"hooks": [other]}],
        "SessionEnd": [],
    }, "a": 2});
        assert_eq!(setup.json().to_string(), expected.to_string());
    });
}

#[test]
fn an_option_names_another_file() {
    each(|host| {
        let setup = Setup::with(host, host.busy);
        let args = [host.name, "--file", "project/config/hooks.json", "--yes"];
        setup.ok(&[&["connect"], &args[..]].concat());
        let file = setup.root.path().join("project/config/hooks.json");
        assert_eq!(keys(&setup.read(&file)["hooks"]), host.events);
        setup.ok(&[&["disconnect"], &args[..]].concat());
        let emptied: Value = serde_json::from_str(host.emptied).unwrap();
        assert_eq!(setup.read(&file), emptied);
        assert_eq!(setup.text(), host.busy);
    });
}

#[test]
fn a_binary_with_another_name_or_an_unusual_path() {
    each(|host| {
        let setup = Setup::new(host);
        let directory = setup.root.path().join("it's a place");
        fs::create_dir(&directory).unwrap();
        let start = |name: &str| {
            let program = directory.join(name);
            // Only once. macOS may kill a program whose file was written again after it ran.
            if !program.exists() {
                // Linux starts no file that anyone has open for writing. A copy made in this process could
                // be, by a child that another test starts meanwhile and that inherits it.
                let copy = Command::new("cp").arg(BUDDY).arg(&program).status();
                assert!(copy.unwrap().success());
            }
            let mut command = Command::new(program);
            let like = setup.command(&[]);
            for (name, value) in like.get_envs() {
                command.env(name, value.unwrap());
            }
            command.args(["connect", host.name, "--yes"]);
            command
        };
        let ran = run(start("buddy-dev"));
        assert!(!ran.ok && ran.err.contains("rename"), "{}", ran.err);
        assert!(!setup.config().exists());

        assert!(run(start("buddy")).ok);
        assert!(run(start("buddy")).out.contains("already connected"));
        // The shell finds the program behind the quotes, and the entry records an event.
        let hook = command_in(&mut setup.json()["hooks"][host.stop][0]).clone();
        let script = format!("echo '{}' | {}", host.payload, hook.as_str().unwrap());
        let mut shell = Command::new("sh");
        shell.args(["-c", &script]).env_clear();
        shell.env("HOME", setup.root.path().join("home"));
        shell.env("BUDDY_HOME", setup.root.path().join("data"));
        assert!(run(shell).ok);
        assert!(setup.root.path().join("data/events").exists());

        // Once the program is gone, the hook stays quiet and succeeds. Hermes itself sees to that.
        if host.is_yaml {
            return;
        }
        fs::remove_dir_all(&directory).unwrap();
        let mut shell = Command::new("sh");
        shell.args(["-c", &script]);
        let ran = run(shell);
        assert!(ran.ok && ran.out.is_empty() && ran.err.is_empty());
    });
}

#[test]
fn trust_is_left_to_the_user_in_codex() {
    let setup = Setup::with(&CODEX, BUSY);
    let config = setup.config().join("config.toml");
    let key = format!("{}:stop:0:0", setup.settings().display());
    let trust = format!("# mine\n[hooks.state.{key:?}]\ntrusted_hash = \"sha256:1\"\n");
    fs::write(&config, &trust).unwrap();
    let steps = "Codex skips new and changed hooks until you trust them. It asks at its next start \
                 (\"Hooks need review\"), or open /hooks. Buddy cannot do this for you.\n";
    let again = "Codex skips a changed hook until you trust it again in /hooks.\n";

    let out = setup.ok(&["connect", "codex", "--yes"]);
    assert!(out.contains(steps) && !out.contains(again), "{out}");
    assert!(!setup.text().contains("trust"));
    // What was there keeps its place, which is part of the key.
    let original: Value = serde_json::from_str(BUSY).unwrap();
    for event in ["Stop", "PreToolUse"] {
        let first = &setup.json()["hooks"][event][0];
        assert_eq!(first, &original["hooks"][event][0]);
    }

    // An entry that changes has to be trusted again, and the user hears it before agreeing.
    let old = setup.text().replace(BUDDY, "/old/buddy");
    fs::write(setup.settings(), &old).unwrap();
    let ran = setup.run(&["connect", "codex"]);
    assert!(!ran.ok && ran.out.contains(again), "{}", ran.out);
    setup.ok(&["connect", "codex", "--yes"]);

    let out = setup.ok(&["disconnect", "codex", "--yes"]);
    assert!(!out.contains("trust"), "{out}");
    assert_eq!(fs::read_to_string(&config).unwrap(), trust);
    assert_eq!(setup.files(), ["config.toml", CODEX.file, CODEX.backup]);
}

#[test]
fn disconnecting_says_which_hooks_of_others_codex_may_ask_about_again() {
    let hook = |command: &str| json!({"hooks": [{"type": "command", "command": command}]});
    let settings = json!({"hooks": {
        "Stop": [hook("buddy hook codex"), hook("say done")],
        "Interrupt": [hook("say stopped"), hook("buddy hook codex")],
    }});
    let setup = Setup::with(&CODEX, &settings.to_string());
    let ran = setup.run(&["disconnect", "codex"]);
    let caution = "Hooks of others move up in Stop. Codex remembers trust by place";
    assert!(!ran.ok && ran.out.contains(caution), "{}", ran.out);
}

#[test]
fn a_repeated_connection_reminds_of_trust_where_the_agent_asks_for_it() {
    each(|host| {
        let setup = Setup::new(host);
        assert_eq!(setup.ok(&["disconnect", host.name]).lines().count(), 1);
        setup.ok(&["connect", host.name, "--yes"]);
        let text = setup.text();
        let settings = setup.settings();
        let mut expected = format!(
            "Buddy is already connected. Nothing to change in {}.\n",
            settings.display()
        );
        if host.name == "codex" {
            expected += "Buddy cannot see whether Codex trusts these hooks. If no events arrive, open \
                         /hooks in Codex and trust them.\n";
        }
        if host.name == "hermes" {
            expected += "Buddy cannot see whether you allowed these hooks in Hermes. If no events arrive, `hermes hooks \
                         list` tells.\n";
        }
        // Without a terminal, a question would fail.
        assert_eq!(setup.ok(&["connect", host.name]), expected);
        assert_eq!(setup.text(), text);
        assert_eq!(setup.files(), [host.file]);
    });
}

/// Each agent reads its hooks at another moment, and Codex and Hermes ask before they run them. So this is the last thing
/// `connect` and `disconnect` say, after the result.
#[test]
fn what_is_left_to_the_user_is_said_last_for_each_agent() {
    const TRUST: &str = "Codex skips new and changed hooks until you trust them. It asks at its next start (\"Hooks \
         need review\"), or open /hooks. Buddy cannot do this for you.\n";
    const ALLOW: &str = "Now start `hermes` in a terminal. It asks once about each of these entries: answer y.\n\
         Then restart whatever else of Hermes is open, such as its app. Hooks that you have not allowed yet are left \
         out there without a word.\n";
    each(|host| {
        let step = match host.name {
            "claude" => {
                "Claude Code sessions that are already open may keep their old hooks until you restart them or open \
                 /hooks in them once.\n"
            }
            "codex" => {
                "Codex sessions that are already open may keep their old hooks until you restart them.\n"
            }
            "copilot" => {
                "Copilot sessions that are already open may keep their old hooks until you restart them.\n"
            }
            "qwen" => {
                "Qwen Code sessions that are already open may keep their old hooks until you restart them, and so \
                 does the desktop app.\n"
            }
            "codebuddy" => {
                "CodeBuddy Code sessions that are already open may keep their old hooks until you restart them.\n"
            }
            "workbuddy" => "Quit WorkBuddy and open it again. Closing its window is not enough.\n",
            "qwenwork" => {
                "Quit QwenWork and open it again, because it reads the hooks when it starts.\n"
            }
            "hermes" => "Restart Hermes, because it reads its hooks when it starts.\n",
            name => panic!("what is left to the user of {name}?"),
        };
        let begin = match host.name {
            "codex" => format!("{TRUST}{step}"),
            "hermes" => ALLOW.into(),
            _ => step.into(),
        };
        let setup = Setup::new(host);
        let settings = setup.settings();
        let count = host.events.len();
        let out = setup.ok(&["connect", host.name, "--yes"]);
        let (_, end) = out.split_once("\nChanged ").unwrap();
        assert_eq!(
            end,
            format!("{count} entries in {}.\n{begin}", settings.display())
        );
        let out = setup.ok(&["disconnect", host.name, "--yes"]);
        let (_, end) = out.split_once("\nChanged ").unwrap();
        // Now that the file is there, by its path behind every link.
        let real = fs::canonicalize(&settings).unwrap();
        let backup = fs::canonicalize(setup.backup()).unwrap();
        assert_eq!(
            end,
            format!(
                "{count} entries in {}.\nThe previous content is in {}.\n{step}",
                real.display(),
                backup.display()
            )
        );
    });
}

#[test]
fn only_who_connects_an_agent_that_nobody_has_tried_is_warned_and_before_the_question() {
    each(|host| {
        let title = match host.name {
            "workbuddy" => Some("WorkBuddy"),
            "qwenwork" => Some("QwenWork"),
            _ => None,
        };
        let warning = title.map_or(String::new(), |title| {
            format!(
                "Nobody has tried Buddy with {title} yet. Its sessions may not show up, or your Buddy may not wave \
                 when one waits. Please say how it went at https://github.com/JinyangWang27/buddy/issues.\n"
            )
        });
        let setup = Setup::new(host);
        // Without a terminal, the question fails. All that was said by then comes before it.
        let about_the_change = |action: &str| {
            let ran = setup.run(&[action, host.name]);
            assert!(!ran.ok, "{}", ran.out);
            let (_, end) = ran
                .out
                .split_once("\nAll other settings and hooks stay.\n")
                .unwrap();
            end.to_owned()
        };
        assert_eq!(about_the_change("connect"), warning);
        setup.ok(&["connect", host.name, "--yes"]);
        assert_eq!(about_the_change("disconnect"), "");
    });
}

/// `HOSTS` is written by hand. The help of the program names every agent it knows.
#[test]
fn these_tests_go_through_every_agent() {
    let out = Setup::new(&CLAUDE).ok(&["connect", "--help"]);
    let (_, values) = out.split_once("Possible values:\n").unwrap();
    let known: Vec<&str> = values
        .lines()
        .map_while(|line| line.trim_start().strip_prefix("- "))
        .map(|line| line.split_once(':').unwrap().0)
        .collect();
    assert_eq!(known, HOSTS.map(|host| host.name));
}

/// Qwen Code has switches among its events. In settings of the others, they are something Buddy does not know.
#[test]
fn the_switches_of_qwen_for_all_hooks_stay() {
    let switches =
        json!({"hooks": {"enabled": true, "disabled": ["say-done"], "notifications": true}});
    let setup = Setup::with(&QWEN, &switches.to_string());
    setup.ok(&["connect", "qwen", "--yes"]);
    let mut settings = setup.read(&setup.settings());
    assert_eq!(settings["hooks"]["Stop"][0], QWEN.group("Stop"));
    for (name, value) in switches["hooks"].as_object().unwrap() {
        assert_eq!(&settings["hooks"][name], value);
    }
    setup.ok(&["disconnect", "qwen", "--yes"]);
    settings = setup.read(&setup.settings());
    assert_eq!(settings, switches);

    let setup = Setup::with(&CLAUDE, &switches.to_string());
    assert!(!setup.run(&["connect", "claude", "--yes"]).ok);
}

/// Within quotes, the shell leaves the `~` to the program. Codex does not know it.
#[test]
fn qwen_code_and_buddy_agree_on_a_tilde() {
    for (host, folder) in [(&QWEN, "home/mine"), (&CODEX, "~/mine")] {
        let setup = Setup::new(host);
        let mut command = setup.command(&["connect", host.name, "--yes"]);
        let ran = run({
            command.env(host.variable, "~/mine");
            command
        });
        assert!(ran.ok, "{}", ran.err);
        assert!(setup.root.path().join(folder).join(host.file).exists());
    }
}

/// Copilot takes a hook without a group, also under its own names of the events, and a group as Claude Code has it.
#[test]
fn hooks_of_others_for_copilot_stay_in_either_layout() {
    let buddy =
        |field: &str| json!({"type": "command", field: "buddy hook copilot", "timeoutSec": 9});
    let other = |field: &str| json!({"type": "command", field: "say done", "matcher": "x"});
    let settings = json!({"version": 1, "hooks": {
        "Stop": [other("bash"), buddy("bash"), {"hooks": [other("command"), buddy("command")]}],
        "agentStop": [other("command"), buddy("command")],
        "SessionEnd": [buddy("bash")],
    }});
    let setup = Setup::with(&COPILOT, &settings.to_string());
    let out = setup.ok(&["connect", "copilot", "--yes"]);
    assert_eq!(out.matches("Change in").count(), 4, "{out}");
    let mut expected = settings["hooks"].clone();
    let own = COPILOT.own();
    expected["Stop"][1]["bash"] = own.clone().into();
    expected["Stop"][2]["hooks"][1]["command"] = own.clone().into();
    expected["agentStop"][1]["command"] = own.clone().into();
    expected["SessionEnd"][0]["bash"] = own.into();
    for event in ["Stop", "agentStop", "SessionEnd"] {
        assert_eq!(setup.json()["hooks"][event], expected[event], "{event}");
    }
    setup.ok(&["disconnect", "copilot", "--yes"]);
    let left = json!({"version": 1, "hooks": {
        "Stop": [other("bash"), {"hooks": [other("command")]}],
        "agentStop": [other("command")],
    }});
    assert_eq!(setup.json(), left);
}

/// Copilot warns of a version in its settings, and calls a file of hooks without `hooks` broken.
#[test]
fn copilot_can_read_what_is_left_without_a_complaint() {
    for (file, before, after) in [
        ("settings.json", "{}", r#"{"hooks": {}}"#),
        (
            "settings.json",
            r#"{"theme": "dark"}"#,
            r#"{"theme": "dark"}"#,
        ),
        ("mine.json", r#"{"hooks": {}}"#, r#"{"hooks": {}}"#),
        ("mine.json", "{}", COPILOT.emptied),
    ] {
        let setup = Setup::new(&COPILOT);
        let path = setup.root.path().join(file);
        fs::write(&path, before).unwrap();
        let args = ["copilot", "--yes", "--file", file];
        setup.ok(&[&["connect"], &args[..]].concat());
        let has_version = setup.read(&path).get("version").is_some();
        assert_eq!(has_version, after.contains("version"), "{file} {before}");
        setup.ok(&[&["disconnect"], &args[..]].concat());
        assert_eq!(
            setup.read(&path),
            serde_json::from_str::<Value>(after).unwrap()
        );
    }
}

/// Copilot knows a command for each system. A hook is Buddy's only if all of them are.
#[test]
fn a_hook_of_copilot_that_someone_else_shares_is_theirs() {
    let shared = json!([
        {"type": "command", "bash": "buddy hook copilot", "powershell": "say done"},
        {"type": "command", "command": "buddy hook copilot", "bash": "say done"},
        {"type": "command", "bash": "buddy hook copilot", "osx": "say done"},
    ]);
    let settings = json!({"version": 1, "hooks": {"Stop": shared}});
    let setup = Setup::with(&COPILOT, &settings.to_string());
    setup.ok(&["connect", "copilot", "--yes"]);
    let stop = setup.json()["hooks"]["Stop"].clone();
    assert_eq!(
        stop.as_array().unwrap()[..3],
        shared.as_array().unwrap()[..]
    );
    assert_eq!(stop[3], COPILOT.group("Stop"));
    setup.ok(&["disconnect", "copilot", "--yes"]);
    assert_eq!(setup.json(), settings);

    // Both are Buddy's, and one stands without a type.
    let both = json!([
        {"type": "command", "command": "buddy hook copilot", "bash": "/old/buddy hook copilot"},
        {"bash": "/old/buddy hook copilot"},
    ]);
    let setup = Setup::with(&COPILOT, &json!({"hooks": {"Stop": both}}).to_string());
    let out = setup.ok(&["connect", "copilot", "--yes"]);
    assert_eq!(out.matches("Change in").count(), 2, "{out}");
    let own = COPILOT.own();
    let expected = json!([{"type": "command", "command": own, "bash": own}, {"bash": own}]);
    assert_eq!(setup.json()["hooks"]["Stop"], expected);
}
