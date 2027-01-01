//! Plays what the hooks of the real agent programs got to the real binary. `payloads/README.md` says how that was
//! recorded.
// `buddy connect` has no entries for some of them on Windows.
#![cfg(unix)]

mod yaml;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::Value;
use tempfile::{TempDir, tempdir};

fn buddy(home: &Path, args: &[&str], input: &str) -> Output {
    buddy_with(&[], home, args, input)
}

fn buddy_with(variables: &[(String, String)], home: &Path, args: &[&str], input: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    // Those of the terminal that runs the tests are none of its business.
    for name in [
        "TERM_PROGRAM",
        "TMUX_PANE",
        "REX_BLOCK",
        "CMUX_SURFACE_ID",
        "_HERMES_GATEWAY",
    ] {
        command.env_remove(name);
    }
    let mut child = command
        .args(args)
        .envs(variables.iter().cloned())
        .env("BUDDY_HOME", home.join("data"))
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    output
}

/// What an agent leaves for a hook beside the payload, if Buddy looks at that.
const BESIDE: &str = "beside.json";

/// Puts that where it was, in this home folder. Returns the variables that the agent sets for its hooks.
fn lay_beside(home: &Path, session: &str) -> Vec<(String, String)> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/payloads")
        .join(session)
        .join(BESIDE);
    let Ok(beside) = fs::read_to_string(file) else {
        return Vec::new();
    };
    let beside: Value = serde_json::from_str(&beside).unwrap();
    let here = home.to_str().unwrap();
    let variables: Vec<(String, String)> = beside["variables"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, value)| {
            let value = value.as_str().unwrap().replace("/home/you", here);
            (name.clone(), value)
        })
        .collect();
    let notes = home.join(".hermes/terminal-sessions");
    fs::create_dir_all(&notes).unwrap();
    for (name, note) in beside["terminal-sessions"].as_object().unwrap() {
        fs::write(notes.join(name), note.to_string()).unwrap();
    }
    variables
}

/// The payloads of a recorded session in their order, each with the name of its event.
fn recorded(session: &str) -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/payloads")
        .join(session);
    let mut files: Vec<(u32, String, PathBuf)> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| !path.ends_with(BESIDE))
        .map(|path| {
            let stem = path.file_stem().unwrap().to_str().unwrap();
            let (number, event) = stem.split_once('-').unwrap();
            (number.parse().unwrap(), event.into(), path)
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|(_, event, path)| (event, fs::read_to_string(path).unwrap()))
        .collect()
}

/// Whether an agent with these settings runs a hook for this payload.
fn is_asked_for(settings: &Value, event: &str, payload: &Value) -> bool {
    let entries = settings["hooks"][event].as_array();
    entries.into_iter().flatten().any(|entry| {
        // Every matcher of Buddy is a list of plain words, one of them with the marks for a whole word.
        entry["matcher"].as_str().is_none_or(|matcher| {
            let about = [&payload["notification_type"], &payload["tool_name"]];
            let words = matcher.trim_start_matches('^').trim_end_matches('$');
            words
                .split('|')
                .any(|word| about.iter().any(|about| *about == word))
        })
    })
}

/// Connects the agent and plays a session of it. Returns what landed in the log: the event and the kind of each line.
fn play(agent: &str, session: &str) -> Vec<(String, String)> {
    play_in(&tempdir().unwrap(), agent, session)
}

fn play_in(home: &TempDir, agent: &str, session: &str) -> Vec<(String, String)> {
    let file = home.path().join("settings.json");
    let args = ["connect", agent, "--yes", "--file", file.to_str().unwrap()];
    let said = String::from_utf8(buddy(home.path(), &args, "").stdout).unwrap();
    // JSON is YAML too.
    let settings = yaml::read(&fs::read_to_string(&file).unwrap());
    let log = || {
        let events = home.path().join("data/events");
        let files = fs::read_dir(events).into_iter().flatten();
        files
            .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
            .collect::<String>()
    };
    let mut told = Vec::new();
    let variables = lay_beside(home.path(), session);
    let recorded = recorded(session);
    let first = recorded[0].1.clone();
    for (event, payload) in recorded {
        let parsed: Value = serde_json::from_str(&payload).unwrap();
        if !is_asked_for(&settings, &event, &parsed) {
            continue;
        }
        let before = log().lines().count();
        let output = buddy_with(&variables, home.path(), &["hook", agent], &payload);
        assert!(output.stdout.is_empty(), "{agent} {event}: {output:?}");
        for line in log().lines().skip(before) {
            let line: Value = serde_json::from_str(line).unwrap();
            assert_eq!(line["host"], agent);
            assert_eq!(line["project"], "web");
            // The first ID in each recording. Another one is that of a subagent.
            let id = line["session"].as_str().unwrap();
            let is_first = id.ends_with("-000000000001") || first.contains(&format!("\"{id}\""));
            assert!(is_first, "{event}: {id}");
            // For the others, a plan is like any approval.
            let is_about_plan = agent == "copilot" && parsed["tool_name"] == "exit_plan_mode";
            let about = if is_about_plan { " of the plan" } else { "" };
            told.push((
                format!("{event}{about}"),
                line["kind"].as_str().unwrap().into(),
            ));
        }
    }
    // The prompt, the command, the reply and the path.
    for private in [
        "touch",
        "Make a file",
        "Do it",
        "color",
        "Done.",
        "/home/you",
    ] {
        assert!(!log().contains(private), "{agent}: {private}");
    }
    assert!(
        !said.contains("does not say when it waits"),
        "{agent}: {said}"
    );
    told
}

#[track_caller]
fn assert_told(agent: &str, session: &str, expected: &[(&str, &str)]) {
    let told = play(agent, session);
    let told: Vec<_> = told
        .iter()
        .map(|(event, kind)| (event.as_str(), kind.as_str()))
        .collect();
    assert_eq!(told, expected);
}

#[test]
fn a_real_session_of_claude_code_is_told_from_start_to_end() {
    let expected = [
        ("UserPromptSubmit", "working"),
        ("Notification", "needs_you"),
        ("PostToolUse", "working"),
        ("Stop", "finished"),
        ("SessionEnd", "ended"),
    ];
    assert_told("claude", "claude", &expected);
    assert_told("claude", "claude-name", &expected);
}

#[test]
fn a_real_session_shows_the_name_its_user_gave_it_and_keeps_it_out_of_the_log() {
    for (session, shown) in [
        ("claude", "claude · web · device-"),
        ("claude-name", "claude · web · login · device-"),
    ] {
        let home = tempdir().unwrap();
        play_in(&home, "claude", session);
        let bottles = String::from_utf8(buddy(home.path(), &["watch"], "").stdout).unwrap();
        assert!(bottles.starts_with(shown), "{bottles}");
        for log in fs::read_dir(home.path().join("data/events")).unwrap() {
            let log = fs::read_to_string(log.unwrap().path()).unwrap();
            assert!(!log.contains("login"), "{log}");
        }
    }
}

#[test]
fn a_real_session_of_codex_is_told_from_start_to_end() {
    let expected = [
        ("UserPromptSubmit", "working"),
        ("PermissionRequest", "needs_you"),
        ("PostToolUse", "working"),
        ("Stop", "finished"),
        ("SessionEnd", "ended"),
    ];
    assert_told("codex", "codex", &expected);
}

/// The same is told whether a tool, a question or a plan waits for the user, and also if a subagent asks: its own
/// hooks name it in place of the session, and its end is not that of the turn.
#[test]
fn a_real_session_of_copilot_is_told_from_start_to_end() {
    for (session, asks, goes_on) in [
        ("copilot", "Notification", "PostToolUse"),
        ("copilot-question", "Notification", "PostToolUse"),
        (
            "copilot-plan",
            "PreToolUse of the plan",
            "PostToolUse of the plan",
        ),
        // Another tool ends while the plan waits, and that tells nothing.
        (
            "copilot-plan-beside",
            "PreToolUse of the plan",
            "PostToolUse of the plan",
        ),
        ("copilot-failure", "Notification", "PostToolUseFailure"),
        ("copilot-subagent", "Notification", "PostToolUse"),
    ] {
        println!("{session}");
        let expected = [
            ("UserPromptSubmit", "working"),
            (asks, "needs_you"),
            (goes_on, "working"),
            ("Stop", "finished"),
            ("SessionEnd", "ended"),
        ];
        assert_told("copilot", session, &expected);
    }
}

/// The same is told whether a tool, a question or a plan waits for the user, and also by the server that the desktop app
/// shows in its window.
#[test]
fn a_real_session_of_qwen_code_is_told_from_start_to_end() {
    for session in ["qwen", "qwen-question", "qwen-plan", "qwen-desktop"] {
        println!("{session}");
        let expected = [
            ("UserPromptSubmit", "working"),
            ("Notification", "needs_you"),
            ("PostToolUse", "working"),
            ("Stop", "finished"),
            ("SessionEnd", "ended"),
        ];
        assert_told("qwen", session, &expected);
    }
    // Here it asks twice, for the subagent and in it.
    let expected = [
        ("UserPromptSubmit", "working"),
        ("Notification", "needs_you"),
        ("Notification", "needs_you"),
        ("PostToolUse", "working"),
        ("Stop", "finished"),
        ("SessionEnd", "ended"),
    ];
    assert_told("qwen", "qwen-subagent", &expected);
}

/// Its first notification tells of the sign-in and has no session.
#[test]
fn a_real_session_of_codebuddy_code_is_told_from_start_to_end() {
    for session in ["codebuddy", "codebuddy-question"] {
        println!("{session}");
        let expected = [
            ("UserPromptSubmit", "working"),
            ("Notification", "needs_you"),
            ("PostToolUse", "working"),
            ("Stop", "finished"),
            ("SessionEnd", "ended"),
        ];
        assert_told("codebuddy", session, &expected);
    }
}

/// WorkBuddy runs the same program, but was never recorded itself. With its entries, a request is told twice if the
/// program shows it.
#[test]
fn the_program_in_workbuddy_is_told_from_start_to_end() {
    let expected = [
        ("UserPromptSubmit", "working"),
        ("PermissionRequest", "needs_you"),
        ("Notification", "needs_you"),
        ("PostToolUse", "working"),
        ("Stop", "finished"),
        ("SessionEnd", "ended"),
    ];
    assert_told("workbuddy", "codebuddy", &expected);
}

/// Since 1.1, Hermes runs its hooks in a process that all terminals share, so they say nothing of the folder. And after a
/// review, which it starts by itself, nobody waits for anything. That tells nothing, or has no hooks at all since 1.1.
#[test]
fn a_real_session_of_hermes_is_told_from_start_to_end() {
    for version in ["hermes", "hermes-0.19"] {
        let assert_told = |session: &str, expected: &[(&str, &str)]| {
            let session = format!("{version}{session}");
            println!("{session}");
            assert_told("hermes", &session, expected);
        };
        for session in ["", "-review"] {
            let expected = [
                ("pre_llm_call", "working"),
                ("pre_approval_request", "needs_you"),
                ("post_approval_response", "working"),
                ("on_session_end", "finished"),
                ("on_session_finalize", "ended"),
            ];
            assert_told(session, &expected);
        }
        let expected = [
            ("pre_llm_call", "working"),
            ("pre_tool_call", "needs_you"),
            ("post_tool_call", "working"),
            ("on_session_end", "finished"),
            ("on_session_finalize", "ended"),
        ];
        assert_told("-question", &expected);
        let expected = [("pre_llm_call", "working"), ("on_session_end", "ended")];
        assert_told("-stopped", &expected);
        // The subagent runs beside the user's session, which goes on by itself once that is done.
        let expected = [
            ("pre_llm_call", "working"),
            ("on_session_end", "finished"),
            ("pre_llm_call", "working"),
            ("on_session_end", "finished"),
            ("on_session_finalize", "ended"),
        ];
        assert_told("-subagent", &expected);
    }
}
