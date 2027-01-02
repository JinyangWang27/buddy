//! Runs the real binary the way the agents run hooks.

#[cfg(unix)]
mod executable;

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

#[cfg(unix)]
use executable::write_script;

const SECRET: &str = "do not store this";
/// The variables that decide about the pane.
const TERMINALS: [&str; 8] = [
    "TERM_PROGRAM",
    "REX_BLOCK",
    "REX_SERVER",
    "TMUX_PANE",
    "TMUX",
    "CMUX_SURFACE_ID",
    "CMUX_SOCKET_PATH",
    "_HERMES_GATEWAY",
];

/// Claude Code tells its hooks with it where the session was started.
const PROJECT: &str = "CLAUDE_PROJECT_DIR";

/// Runs one hook and checks what must hold for every input. Returns its stderr.
fn hook(home: &Path, args: &[&str], input: &[u8]) -> String {
    hook_in(&[], home, args, input)
}

/// The same with the variables a terminal sets. Those of the real one are never passed on.
fn hook_in(terminal: &[(&str, &str)], home: &Path, args: &[&str], input: &[u8]) -> String {
    finish(start_in(terminal, home, args, input))
}

fn start_in(terminal: &[(&str, &str)], home: &Path, args: &[&str], input: &[u8]) -> Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    for name in TERMINALS {
        command.env_remove(name);
    }
    // That of a session that runs the tests.
    command.env_remove(PROJECT);
    let mut child = command
        .envs(terminal.iter().copied())
        .arg("hook")
        .args(args)
        .env("BUDDY_HOME", home)
        // No program below the real home directory is ever found.
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child
}

fn finish(child: Child) -> String {
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    String::from_utf8(output.stderr).unwrap()
}

fn send(home: &TempDir, session: &str, event: &str, extra: Value) {
    let mut payload = json!({
        "session_id": session,
        "transcript_path": format!("/private/{SECRET}.jsonl"),
        "cwd": "/Users/someone/secret-client/buddy",
        "hook_event_name": event,
    });
    let fields = extra.as_object().unwrap().clone();
    payload.as_object_mut().unwrap().extend(fields);
    let errors = hook(home.path(), &["claude"], payload.to_string().as_bytes());
    assert_eq!(errors, "", "{event}");
}

const CODEX_SESSION: &str = "00000000-0000-7000-8000-0000000000c1";

/// Shaped like the input schemas of Codex 0.179.0, with a value to look for in each private field.
fn codex_payload(event: &str) -> Value {
    let mut payload = json!({
        "session_id": CODEX_SESSION,
        "transcript_path": format!("/Users/someone/.codex/sessions/{SECRET}.jsonl"),
        "cwd": "/Users/someone/secret-client/buddy",
        "hook_event_name": event,
    });
    let turn = json!({"turn_id": SECRET, "model": SECRET, "permission_mode": "default"});
    let tool = json!({
        "tool_name": "Bash",
        "tool_use_id": SECRET,
        "tool_input": {"command": SECRET, "description": SECRET},
    });
    let parts = match event {
        "SessionEnd" => vec![json!({"reason": "other"})],
        "UserPromptSubmit" => vec![turn, json!({"prompt": SECRET})],
        "PreToolUse" => vec![turn, tool],
        // A permission request has no `tool_use_id`, but one more field to leave out does no harm.
        "PermissionRequest" => vec![turn, tool],
        "PostToolUse" => vec![turn, tool, json!({"tool_response": {"output": SECRET}})],
        "Stop" => vec![
            turn,
            json!({"stop_hook_active": false, "last_assistant_message": SECRET}),
        ],
        _ => vec![turn],
    };
    for part in parts {
        let part = part.as_object().unwrap().clone();
        payload.as_object_mut().unwrap().extend(part);
    }
    payload
}

fn send_codex(home: &TempDir, event: &str, extra: Value) {
    let mut payload = codex_payload(event);
    let fields = extra.as_object().unwrap().clone();
    payload.as_object_mut().unwrap().extend(fields);
    let errors = hook(home.path(), &["codex"], payload.to_string().as_bytes());
    assert_eq!(errors, "", "{event}");
}

fn log(home: &TempDir) -> String {
    let Ok(device) = fs::read_to_string(home.path().join("device-id")) else {
        return String::new();
    };
    let path = home.path().join(format!("events/{device}.jsonl"));
    fs::read_to_string(path).unwrap_or_default()
}

/// The same while there may be none yet.
fn logs(home: &TempDir) -> String {
    let has_log =
        fs::read_dir(home.path().join("events")).is_ok_and(|mut entries| entries.next().is_some());
    if has_log { log(home) } else { String::new() }
}

fn kinds(home: &TempDir) -> Vec<String> {
    let kind = |line| serde_json::from_str::<Value>(line).unwrap()["kind"].clone();
    let text = |kind: Value| kind.as_str().unwrap().to_string();
    log(home).lines().map(kind).map(text).collect()
}

#[test]
fn each_mapped_event_appends_one_line_without_private_data() {
    for (event, extra, kind) in [
        ("UserPromptSubmit", json!({"prompt": SECRET}), "working"),
        (
            "PostToolUse",
            json!({"tool_name": "SecretTool", "tool_input": {"command": SECRET}}),
            "working",
        ),
        ("PostToolUseFailure", json!({"error": SECRET}), "working"),
        (
            "Stop",
            json!({"last_assistant_message": SECRET}),
            "finished",
        ),
        ("SessionEnd", json!({"reason": "other"}), "ended"),
    ] {
        let home = tempdir().unwrap();
        send(&home, "s1", event, extra);
        assert_line(&home, kind);
    }
    for notification in [
        "permission_prompt",
        "elicitation_dialog",
        "elicitation_url_dialog",
    ] {
        let home = tempdir().unwrap();
        let extra = json!({"message": SECRET, "notification_type": notification});
        send(&home, "s1", "Notification", extra);
        assert_line(&home, "needs_you");
    }
}

fn assert_line(home: &TempDir, kind: &str) {
    assert_line_of(home, "claude", "s1", kind);
}

fn assert_line_of(home: &TempDir, host: &str, session: &str, kind: &str) {
    let text = log(home);
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.ends_with('\n'));
    for private in [SECRET, "SecretTool", "secret-client", "someone", "/"] {
        assert!(!text.contains(private), "{private} in {text}");
    }
    let line: Value = serde_json::from_str(&text).unwrap();
    let device = fs::read_to_string(home.path().join("device-id")).unwrap();
    assert_eq!(line["v"], 1);
    assert_eq!(line["device"], device);
    assert_eq!(line["host"], host);
    assert_eq!(line["session"], session);
    assert_eq!(line["project"], "buddy");
    assert_eq!(line["kind"], kind);
    assert!(line["at"].as_u64().unwrap() > 0);
    assert!(!line["id"].as_str().unwrap().is_empty());
    assert_eq!(line["device_label"], format!("device-{}", &device[..4]));
    // A new field would leave the device with every sync, so adding one must be deliberate.
    assert_eq!(line.as_object().unwrap().len(), 9);
}

/// Runs `buddy device-name`. Returns its stdout if it succeeded, else its stderr.
fn device_name(home: &TempDir, args: &[&str]) -> Result<String, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("device-name")
        .args(args)
        .env("BUDDY_HOME", home.path())
        .env("HOME", home.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let errors = String::from_utf8(output.stderr).unwrap();
    if !output.status.success() {
        assert!(
            output.stdout.is_empty(),
            "{args:?} failed and wrote to stdout"
        );
        return Err(errors);
    }
    assert_eq!(errors, "", "{args:?}");
    Ok(String::from_utf8(output.stdout).unwrap())
}

fn labels(home: &TempDir) -> Vec<String> {
    let event = |line| serde_json::from_str::<Value>(line).unwrap();
    let label = |event: Value| event["device_label"].as_str().unwrap().to_string();
    log(home).lines().map(event).map(label).collect()
}

/// The name of a device whose user chose none.
fn default_name(home: &TempDir) -> String {
    let device = fs::read_to_string(home.path().join("device-id")).unwrap();
    format!("device-{}", &device[..4])
}

#[test]
fn a_device_without_a_name_is_called_after_its_id() {
    let home = tempdir().unwrap();
    // This also works before the first event.
    let printed = device_name(&home, &[]).unwrap();
    send(&home, "s1", "Stop", json!({}));
    send_codex(&home, "Stop", json!({}));
    let name = default_name(&home);
    assert_eq!(printed, format!("{name}\n"));
    assert_eq!(labels(&home), [name.as_str(); 2]);
    assert!(!home.path().join("device-name").exists());
    #[cfg(unix)]
    {
        let system = rustix::system::uname();
        let host = system.nodename().to_string_lossy();
        assert_ne!(name, host);
        assert_ne!(name, host.split('.').next().unwrap());
    }
}

#[test]
fn events_carry_the_name_the_user_chose_from_then_on() {
    let home = tempdir().unwrap();
    send(&home, "s1", "Stop", json!({}));
    let before = log(&home);
    let longest = "ä".repeat(32);
    for name in ["  Büro am Fenster \n", &longest] {
        let line = format!("{}\n", name.trim());
        assert_eq!(device_name(&home, &[name]).unwrap(), line);
        assert_eq!(device_name(&home, &[]).unwrap(), line);
        send(&home, "s1", "Stop", json!({}));
        send_codex(&home, "Stop", json!({}));
    }
    let default = default_name(&home);
    let office = "Büro am Fenster";
    let expected = [default.as_str(), office, office, &longest, &longest];
    assert_eq!(labels(&home), expected);
    // What was written before stays as it is.
    assert!(log(&home).starts_with(&before));
    // The ID, the name, the logs, the folder of the session and the pane record of Codex, the last three with their locks,
    // without leftovers. The name is not among the logs.
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 8);
    assert_eq!(fs::read_dir(home.path().join("events")).unwrap().count(), 1);
}

#[test]
fn an_invalid_name_is_refused_and_changes_nothing() {
    let home = tempdir().unwrap();
    let long = "n".repeat(33);
    let invalid = ["", " \n", &long, "a\tb", "a\x1b[2Jb", "a\nb"];
    for name in invalid {
        assert!(device_name(&home, &[name]).is_err(), "{name:?}");
    }
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
    device_name(&home, &["desk"]).unwrap();
    for name in invalid {
        let errors = device_name(&home, &[name]).unwrap_err();
        assert!(errors.contains("character"), "{name:?}: {errors}");
        assert_eq!(device_name(&home, &[]).unwrap(), "desk\n");
    }
}

#[test]
fn a_broken_name_file_costs_neither_the_event_nor_a_word() {
    let long = "n".repeat(33);
    // Not read to its end, so the name at its start does not count either.
    let padded = format!("desk{}", " ".repeat(300));
    let contents = [
        &b""[..],
        b" \n",
        b"a\x1bb",
        b"\xff\xfe",
        long.as_bytes(),
        padded.as_bytes(),
    ];
    for content in contents {
        let home = tempdir().unwrap();
        fs::write(home.path().join("device-name"), content).unwrap();
        send(&home, "s1", "Stop", json!({}));
        assert_eq!(labels(&home), [default_name(&home)], "{content:?}");
    }
    let home = tempdir().unwrap();
    fs::create_dir(home.path().join("device-name")).unwrap();
    send(&home, "s1", "Stop", json!({}));
    assert_eq!(labels(&home), [default_name(&home)]);
    // Setting a name cannot replace a directory. It says so and leaves no draft behind.
    let before = fs::read_dir(home.path()).unwrap().count();
    let errors = device_name(&home, &["desk"]).unwrap_err();
    assert!(errors.starts_with("buddy device-name: "), "{errors}");
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), before);
}

#[test]
fn each_mapped_codex_event_appends_one_line_without_private_data() {
    for (event, extra, kind) in [
        ("UserPromptSubmit", json!({}), "working"),
        ("PostToolUse", json!({}), "working"),
        // Subagents report under the session of their parent.
        (
            "PostToolUse",
            json!({"agent_id": SECRET, "agent_type": SECRET}),
            "working",
        ),
        ("PermissionRequest", json!({}), "needs_you"),
        (
            "PreToolUse",
            json!({"tool_name": "request_user_input", "tool_input": {"questions": [SECRET]}}),
            "needs_you",
        ),
        ("Stop", json!({}), "finished"),
        ("Interrupt", json!({}), "ended"),
        ("SessionEnd", json!({"transcript_path": null}), "ended"),
    ] {
        let home = tempdir().unwrap();
        send_codex(&home, event, extra);
        assert_line_of(&home, "codex", CODEX_SESSION, kind);
        assert!(!log(&home).contains("request_user_input"));
    }
}

#[test]
fn unmapped_codex_events_record_nothing() {
    let home = tempdir().unwrap();
    for event in [
        "SessionStart",
        "PreToolUse",
        "SubagentStart",
        "SubagentStop",
        "PreCompact",
        "PostCompact",
        "PreModelRequest",
        "PostModelRequest",
        "SomethingNew",
    ] {
        send_codex(&home, event, json!({}));
    }
    // This one asks without waiting for an answer.
    let ask = json!({"tool_name": "request_user_input_async"});
    send_codex(&home, "PreToolUse", ask);
    assert!(!home.path().join("events").exists());
}

#[test]
fn hosts_do_not_share_events_or_sessions() {
    let home = tempdir().unwrap();
    // Names that only the other host uses.
    let ask = json!({"notification_type": "permission_prompt"});
    send_codex(&home, "Notification", ask);
    send(&home, "s1", "PermissionRequest", json!({}));
    send(&home, "s1", "Interrupt", json!({}));
    let ask = json!({"tool_name": "request_user_input"});
    send(&home, "s1", "PreToolUse", ask);
    assert!(!home.path().join("events").exists());
    // The same ID with another host is another session, so its first tool call is news.
    send(&home, CODEX_SESSION, "PostToolUse", json!({}));
    send_codex(&home, "PostToolUse", json!({}));
    send_codex(&home, "PostToolUse", json!({}));
    assert_eq!(kinds(&home), ["working"; 2]);
    send_codex(&home, "PermissionRequest", json!({}));
    send(&home, CODEX_SESSION, "PostToolUse", json!({}));
    send_codex(&home, "PostToolUse", json!({}));
    let expected = ["working", "working", "needs_you", "working"];
    assert_eq!(kinds(&home), expected);
}

#[test]
fn tool_calls_are_recorded_only_when_the_state_changes() {
    let home = tempdir().unwrap();
    let tool = |session| send(&home, session, "PostToolUse", json!({}));
    send(&home, "s1", "UserPromptSubmit", json!({}));
    tool("s1");
    tool("s1");
    assert_eq!(kinds(&home), ["working"]);
    tool("s2");
    assert_eq!(kinds(&home), ["working"; 2]);
    let ask = json!({"notification_type": "permission_prompt"});
    send(&home, "s1", "Notification", ask);
    tool("s1");
    tool("s1");
    tool("s2");
    let expected = ["working", "working", "needs_you", "working"];
    assert_eq!(kinds(&home), expected);
}

#[test]
fn a_long_running_session_leaves_a_heartbeat() {
    let home = tempdir().unwrap();
    send(&home, "s1", "UserPromptSubmit", json!({}));
    let device = fs::read_to_string(home.path().join("device-id")).unwrap();
    let mut line: Value = serde_json::from_str(&log(&home)).unwrap();
    line["at"] = json!(line["at"].as_u64().unwrap() - 61_000);
    let path = home.path().join(format!("events/{device}.jsonl"));
    fs::write(path, format!("{line}\n")).unwrap();
    send(&home, "s1", "PostToolUse", json!({}));
    assert_eq!(kinds(&home), ["working"; 2]);
}

#[test]
fn an_unfinished_line_does_not_count_as_the_last_state() {
    let home = tempdir().unwrap();
    let ask = json!({"notification_type": "permission_prompt"});
    send(&home, "s1", "Notification", ask);
    let device = fs::read_to_string(home.path().join("device-id")).unwrap();
    let mut line: Value = serde_json::from_str(&log(&home)).unwrap();
    line["id"] = json!("unfinished");
    line["kind"] = json!("working");
    let path = home.path().join(format!("events/{device}.jsonl"));
    // Everything but the line break arrived, so readers still see a session that waits.
    fs::write(path, format!("{}{line}", log(&home))).unwrap();
    send(&home, "s1", "PostToolUse", json!({}));
    assert_eq!(kinds(&home), ["needs_you", "working", "working"]);
    // The new event closed the unfinished line, so the next tool call is no news.
    send(&home, "s1", "PostToolUse", json!({}));
    assert_eq!(kinds(&home).len(), 3);
}

#[test]
fn unmapped_events_record_nothing() {
    let home = tempdir().unwrap();
    send(&home, "s1", "PreToolUse", json!({}));
    send(&home, "s1", "Notification", json!({}));
    // An idle prompt follows every finished turn, which already left its bottle.
    for other in ["auth_success", "idle_prompt"] {
        let other = json!({"notification_type": other});
        send(&home, "s1", "Notification", other);
    }
    assert!(!home.path().join("events").exists());
}

#[test]
fn bad_input_never_disturbs_the_host() {
    let home = tempdir().unwrap();
    for input in [&b""[..], b"garbage", b"[]", b"{}", b"\xff\xfe", b"{\"hook"] {
        for host in ["claude", "codex"] {
            assert_ne!(hook(home.path(), &[host], input), "");
        }
    }
    let stop = codex_payload("Stop").to_string();
    for args in [&[][..], &["other"], &["Codex"], &["--nonsense"]] {
        let errors = hook(home.path(), args, stop.as_bytes());
        assert!(errors.contains("unknown host"), "{errors}");
    }
    for args in [["claude", "--extra"], ["codex", "--extra"]] {
        hook(home.path(), &args, b"{}");
    }
    assert!(!home.path().join("events").exists());
}

#[test]
fn an_unwritable_data_directory_never_disturbs_the_host() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    let input = json!({"session_id": "s1", "hook_event_name": "Stop"}).to_string();
    let errors = hook(&file.join("home"), &["claude"], input.as_bytes());
    assert!(errors.starts_with("buddy hook: "), "{errors}");
}

const BLOCK: &str = "block:00000000-0000-7000-8000-000000000001";
const REX: [(&str, &str); 2] = [
    ("REX_BLOCK", BLOCK),
    ("REX_SERVER", "unix:///tmp/rex/server.sock"),
];
#[cfg(unix)]
const TMUX: [(&str, &str); 2] = [("TMUX_PANE", "%12"), ("TMUX", "/tmp/tmux/default,77,0")];
const SURFACE: &str = "00000000-0000-4000-8000-0000000000AB";
const CMUX: [(&str, &str); 2] = [
    ("CMUX_SURFACE_ID", SURFACE),
    ("CMUX_SOCKET_PATH", "/tmp/cmux/cmux.sock"),
];
#[cfg(unix)]
const IN_TMUX: [(&str, &str); 1] = [("TERM_PROGRAM", "tmux")];
#[cfg(unix)]
const IN_CMUX: [(&str, &str); 1] = [("TERM_PROGRAM", "ghostty")];

fn stop_in(terminal: &[(&str, &str)], home: &Path) -> String {
    let input = json!({"session_id": "s1", "cwd": "/tmp/buddy", "hook_event_name": "Stop"});
    hook_in(terminal, home, &["claude"], input.to_string().as_bytes())
}

// The sockets of tmux and cmux exist only there.
#[cfg(unix)]
#[test]
fn the_pane_is_recorded_outside_the_synced_log() {
    let rex = json!([{
        "host": "claude", "session": "s1",
        "terminal": "rex", "block": BLOCK, "server": "unix:///tmp/rex/server.sock",
    }]);
    let tmux = json!([{
        "host": "claude", "session": "s1",
        "terminal": "tmux", "pane": "%12", "socket": "/tmp/tmux/default",
    }]);
    let cmux = json!([{
        "host": "claude", "session": "s1",
        "terminal": "cmux", "surface": SURFACE, "socket": "/tmp/cmux/cmux.sock",
    }]);
    // Set in cmux too, and nobody's business.
    let others = [
        ("CMUX_WORKSPACE_ID", "00000000-0000-4000-8000-0000000000AC"),
        ("CMUX_SOCKET_PASSWORD", SECRET),
        ("CMUX_SOCKET_CAPABILITY", SECRET),
    ];
    for (terminal, expected) in [
        (REX.to_vec(), rex),
        (TMUX.to_vec(), tmux.clone()),
        ([&CMUX[..], &others].concat(), cmux.clone()),
        // tmux inside cmux.
        ([CMUX, TMUX].concat(), tmux.clone()),
        ([&IN_TMUX[..], &CMUX, &TMUX].concat(), tmux),
        // cmux, started from a Rex pane.
        ([&IN_CMUX[..], &REX, &CMUX].concat(), cmux),
    ] {
        let home = tempdir().unwrap();
        assert_eq!(stop_in(&terminal, home.path()), "");
        let panes = fs::read_to_string(home.path().join("panes.json")).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&panes).unwrap(), expected);
        assert_eq!(fs::read_dir(home.path().join("events")).unwrap().count(), 1);
        assert_line(&home, "finished");
        let log = log(&home);
        for local in [
            "block", "rex", "%12", "tmux", "pane", "cmux", SURFACE, SECRET,
        ] {
            assert!(!log.contains(local), "{local} in {log}");
        }
    }
}

#[test]
fn an_unknown_terminal_or_a_malformed_pane_records_no_pane() {
    for terminal in [
        &[][..],
        &[("TERM_PROGRAM", "other")],
        // An editor started from a Rex pane.
        &[REX[0], REX[1], ("TERM_PROGRAM", "vscode")],
        &[("REX_BLOCK", "--help")],
        &[("CMUX_SURFACE_ID", "surface:4")],
        &[CMUX[0], ("CMUX_SOCKET_PATH", "--help")],
        // cmux names the socket, but no surface.
        &CMUX[1..],
    ] {
        let home = tempdir().unwrap();
        assert_eq!(stop_in(terminal, home.path()), "");
        assert_eq!(kinds(&home), ["finished"]);
        // On Windows, the hook finds the console that this test was started in, if it has a window. On macOS, it
        // finds the app, and in Terminal and iTerm2 the tab.
        let panes = fs::read(home.path().join("panes.json")).unwrap_or(b"[]".into());
        let panes: Vec<Value> = serde_json::from_slice(&panes).unwrap();
        let is_real = |pane: &Value| {
            (cfg!(windows) && pane["terminal"] == "console")
                || (cfg!(target_os = "macos")
                    && ["app", "apple_terminal", "iterm2"]
                        .map(Value::from)
                        .contains(&pane["terminal"]))
        };
        assert!(panes.iter().all(is_real), "{panes:?}");
    }
}

/// The start of a process goes on record as `ps` writes it, and a jump compares it with what `ps` writes then.
#[cfg(target_os = "macos")]
#[test]
fn a_hook_without_a_pane_lists_the_processes_in_a_fixed_form() {
    let home = tempdir().unwrap();
    let bin = tempdir().unwrap();
    let calls = bin.path().join("calls");
    // It fails, so no app is looked for.
    let script = format!(
        "#!/bin/sh\necho \"$LC_ALL $TZ $*\" >>'{}'\nexit 1\n",
        calls.display()
    );
    write_script(&bin.path().join("ps"), &script);
    let path = [("PATH", bin.path().to_str().unwrap())];
    assert_eq!(stop_in(&path, home.path()), "");
    assert_eq!(kinds(&home), ["finished"]);
    assert_eq!(
        fs::read_to_string(calls).unwrap(),
        "C UTC0 -o pid= -o ppid= -o tty= -o lstart= -A\n"
    );
}

/// A session that ends gives its hook little time, so nothing looks at the processes then.
///
/// This covers macOS only. The search for the console on Windows is left out by the same rule, and no test holds that.
/// On Linux, the look for Ghostty runs all the same, which `tests/ghostty.rs` holds.
#[cfg(target_os = "macos")]
#[test]
fn at_the_end_of_a_session_no_hook_looks_at_the_processes() {
    let home = tempdir().unwrap();
    let bin = tempdir().unwrap();
    let calls = bin.path().join("calls");
    let script = format!("#!/bin/sh\necho called >>'{}'\nexit 1\n", calls.display());
    write_script(&bin.path().join("ps"), &script);
    let path = [("PATH", bin.path().to_str().unwrap())];
    let input = json!({"session_id": "s1", "cwd": "/tmp/buddy", "hook_event_name": "SessionEnd"});
    let errors = hook_in(
        &path,
        home.path(),
        &["claude"],
        input.to_string().as_bytes(),
    );
    assert_eq!(errors, "");
    assert_eq!(kinds(&home), ["ended"]);
    assert!(!calls.exists());
    // Any other event does call it, so the stand-in is the one that would have been called.
    assert_eq!(stop_in(&path, home.path()), "");
    assert!(calls.exists());
}

#[test]
fn a_hook_writes_its_event_at_once_and_its_pane_when_the_record_is_free() {
    let home = tempdir().unwrap();
    let lock = File::create(home.path().join("panes.lock")).unwrap();
    // On a busy machine, this test may take so long to let go that the hook gives up. So it may try again. A
    // hook that waits before it writes the event would give up every time.
    let is_recorded = (0..10).any(|n| {
        let session = format!("s{n}");
        let payload = json!({"session_id": session, "hook_event_name": "Stop"}).to_string();
        lock.lock().unwrap();
        let hook = start_in(&REX, home.path(), &["claude"], payload.as_bytes());
        let start = Instant::now();
        while !logs(&home).contains(&format!("\"{session}\"")) {
            assert!(start.elapsed() < Duration::from_secs(60), "no event");
            thread::sleep(Duration::from_millis(5));
        }
        lock.unlock().unwrap();
        let has_waited = finish(hook).is_empty();
        let panes = fs::read_to_string(home.path().join("panes.json")).unwrap_or_default();
        assert_eq!(panes.contains(&format!("\"{session}\"")), has_waited);
        has_waited
    });
    assert!(is_recorded);
}

#[test]
fn a_record_that_stays_busy_costs_the_pane_but_not_the_event_and_holds_nobody_up() {
    let home = tempdir().unwrap();
    let lock = File::create(home.path().join("panes.lock")).unwrap();
    lock.lock().unwrap();
    for host in ["claude", "codex"] {
        let payload = json!({"session_id": host, "hook_event_name": "Stop"}).to_string();
        let start = Instant::now();
        let errors = hook_in(&REX, home.path(), &[host], payload.as_bytes());
        // The hosts stop a hook after five seconds.
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(errors, "buddy hook: panes.lock is busy\n");
        assert!(logs(&home).contains(&format!("\"{host}\"")));
    }
    assert!(!home.path().join("panes.json").exists());
}

#[test]
fn a_pane_that_cannot_be_recorded_does_not_cost_the_event() {
    let home = tempdir().unwrap();
    fs::create_dir(home.path().join("panes.json")).unwrap();
    let errors = stop_in(&REX, home.path());
    assert!(errors.starts_with("buddy hook: "), "{errors}");
    assert_eq!(kinds(&home), ["finished"]);
}

/// Runs a Codex hook as the leader of its own process group, like Codex does, with a `ps` that
/// reports `terminal` for the process that started it.
#[cfg(unix)]
fn codex_stop_below(terminal: &str, vars: &[(&str, &str)], home: &TempDir) {
    use std::os::unix::process::CommandExt;

    let bin = tempdir().unwrap();
    let ps = bin.path().join("ps");
    // The hook started `ps`, so it is the parent. Its own parent is made up.
    let script =
        format!("#!/bin/sh\necho \"1 0 ??\"\necho \"$PPID 4242 ??\"\necho \"4242 1 {terminal}\"\n");
    write_script(&ps, &script);
    // macOS takes up to half a second for the first start of a new script, which is all the time the
    // hook gives `ps`. The second start takes a hundredth of a second.
    Command::new(&ps).output().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    for name in TERMINALS {
        command.env_remove(name);
    }
    let mut child = command
        .args(["hook", "codex"])
        .envs(vars.iter().copied())
        .env("BUDDY_HOME", home.path())
        .env("HOME", home.path())
        .env("PATH", bin.path())
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let input = codex_payload("Stop").to_string();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(output.stdout.is_empty() && output.stderr.is_empty());
}

#[cfg(unix)]
#[test]
fn a_codex_pane_counts_only_if_codex_itself_has_a_terminal() {
    let panes = |home: &TempDir| -> Value {
        let panes = fs::read_to_string(home.path().join("panes.json")).unwrap();
        serde_json::from_str(&panes).unwrap()
    };
    let rex = json!([{
        "host": "codex", "session": CODEX_SESSION,
        "terminal": "rex", "block": BLOCK, "server": "unix:///tmp/rex/server.sock",
    }]);
    let cmux = json!([{
        "host": "codex", "session": CODEX_SESSION,
        "terminal": "cmux", "surface": SURFACE, "socket": "/tmp/cmux/cmux.sock",
    }]);
    for (vars, expected) in [
        (REX.to_vec(), rex),
        (CMUX.to_vec(), cmux.clone()),
        ([&IN_CMUX[..], &REX, &CMUX].concat(), cmux),
        (
            [&REX[..], &[("TERM_PROGRAM", "vscode")]].concat(),
            json!([]),
        ),
    ] {
        let home = tempdir().unwrap();
        codex_stop_below("ttys001", &vars, &home);
        assert_line_of(&home, "codex", CODEX_SESSION, "finished");
        assert_eq!(panes(&home), expected, "{vars:?}");
        // Resumed through the shared server, whose variables belong to some other terminal.
        codex_stop_below("??", &vars, &home);
        assert_eq!(panes(&home), json!([]));
        assert_eq!(kinds(&home), ["finished"; 2]);
    }
}

/// Where Buddy's data is without `BUDDY_HOME`. That folder is Buddy's own.
#[cfg(unix)]
#[test]
fn a_hook_closes_the_usual_data_directory_and_leaves_one_that_the_user_named() {
    use std::os::unix::fs::PermissionsExt;

    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let input = json!({"hook_event_name": "Stop", "session_id": "s", "cwd": "/a/web"}).to_string();
    for is_named in [false, true] {
        let person = tempdir().unwrap();
        let home = person.path().join(if cfg!(target_os = "macos") {
            "Library/Application Support/buddy"
        } else {
            ".local/share/buddy"
        });
        let run = || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
            for name in TERMINALS {
                command.env_remove(name);
            }
            command.args(["hook", "claude"]).env("HOME", person.path());
            command.env_remove("XDG_DATA_HOME").env_remove("BUDDY_HOME");
            if is_named {
                command.env("BUDDY_HOME", &home);
            }
            let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
            let mut stdin = child.stdin.take().unwrap();
            stdin.write_all(input.as_bytes()).unwrap();
            drop(stdin);
            assert!(child.wait().unwrap().success());
        };
        run();
        assert_eq!(mode(&home), 0o700);
        let above = home.parent().unwrap();
        for folder in [above, &home] {
            fs::set_permissions(folder, fs::Permissions::from_mode(0o755)).unwrap();
        }
        run();
        assert_eq!(mode(&home), if is_named { 0o755 } else { 0o700 });
        assert_eq!(mode(above), 0o755);
        assert_eq!(mode(&home.join("events")), 0o700);
    }
}

/// By a recording of two subagents, one started by the other. Only the first one's parent is the session.
#[test]
fn a_subagent_of_copilot_counts_as_work_of_a_session_that_is_known_and_never_as_a_session() {
    let home = tempdir().unwrap();
    let send = |event: &str, session: &str, parent: Option<&str>| {
        let mut payload = json!({
            "hook_event_name": event,
            "session_id": session,
            "cwd": "/Users/someone/secret-client/buddy",
        });
        if let Some(parent) = parent {
            payload["agent_id"] = session.into();
            payload["parent_agent_id"] = parent.into();
        }
        let errors = hook(home.path(), &["copilot"], payload.to_string().as_bytes());
        assert_eq!(errors, "", "{event}");
    };
    send("PostToolUse", "outer", Some("session"));
    assert_eq!(logs(&home), "");
    send("Stop", "session", None);
    for (session, parent) in [("outer", "session"), ("inner", "outer")] {
        send("UserPromptSubmit", session, Some(parent));
        send("Stop", session, Some(parent));
    }
    send("PostToolUse", "inner", Some("outer"));
    assert_eq!(kinds(&home), ["finished"]);
    send("PostToolUseFailure", "outer", Some("session"));
    assert_eq!(kinds(&home), ["finished", "working"]);
    // One that is left over does not bring back a session that has ended.
    send("SessionEnd", "session", None);
    send("PostToolUse", "outer", Some("session"));
    assert_eq!(kinds(&home), ["finished", "working", "ended"]);
    let sessions = log(&home).matches("\"session\":\"session\"").count();
    assert_eq!(sessions, 3);
}

/// A session that waits says nothing, while others can add any number of events.
#[test]
fn a_subagent_of_copilot_ends_the_waiting_however_much_others_did_meanwhile() {
    let home = tempdir().unwrap();
    let send = |mut payload: Value| {
        payload["cwd"] = "/a/web".into();
        let errors = hook(home.path(), &["copilot"], payload.to_string().as_bytes());
        assert_eq!(errors, "");
    };
    let waits = json!({"hook_event_name": "Notification", "session_id": "session",
        "notification_type": "permission_prompt"});
    let goes_on = |parent: &str| {
        json!({"hook_event_name": "PostToolUse", "session_id": "sub", "agent_id": "sub",
            "parent_agent_id": parent})
    };
    send(waits);
    // More than the end of the log that Buddy looks at first.
    let device = fs::read_to_string(home.path().join("device-id")).unwrap();
    let path = home.path().join(format!("events/{device}.jsonl"));
    let line = fs::read_to_string(&path).unwrap();
    let mut others = String::new();
    for n in 0.. {
        if others.len() > 200 * 1024 {
            break;
        }
        let mut event: Value = serde_json::from_str(&line).unwrap();
        event["id"] = format!("other-{n}").into();
        event["session"] = "other".into();
        others += &format!("{event}\n");
    }
    fs::write(&path, format!("{line}{others}")).unwrap();
    send(goes_on("nobody"));
    let added = || fs::read_to_string(&path).unwrap()[line.len() + others.len()..].to_owned();
    assert_eq!(added(), "");
    send(goes_on("session"));
    let event: Value = serde_json::from_str(&added()).unwrap();
    assert_eq!(event["session"], "session");
    assert_eq!(event["kind"], "working");
}

/// As seen in the real program, whose recordings hold only turns that went well.
#[test]
fn a_turn_of_codebuddy_code_that_the_user_stopped_leaves_no_bottle() {
    for agent in ["codebuddy", "workbuddy"] {
        for (reason, kind) in [
            (json!("completed"), "finished"),
            (json!("failed"), "finished"),
            (json!("cancelled"), "ended"),
            (json!("interrupted"), "ended"),
            (json!({"new": 1}), "finished"),
            (json!(null), "finished"),
        ] {
            let home = tempdir().unwrap();
            let payload = json!({"hook_event_name": "Stop", "session_id": "s1", "cwd": "/a/web",
                "stop_reason": reason});
            let errors = hook(home.path(), &[agent], payload.to_string().as_bytes());
            assert_eq!(errors, "");
            assert_eq!(kinds(&home), [kind], "{agent} {reason}");
        }
    }
}

/// By its page about hooks. Nobody has recorded it.
#[test]
fn qwenwork_waits_for_a_permission_and_not_for_a_result() {
    for (event, about, expected) in [
        ("Notification", "permission", vec!["needs_you"]),
        ("Notification", "permission_prompt", vec!["needs_you"]),
        ("Notification", "elicitation_dialog", vec!["needs_you"]),
        ("Notification", "result", vec![]),
        ("PermissionRequest", "", vec!["needs_you"]),
        ("Stop", "", vec!["finished"]),
    ] {
        let home = tempdir().unwrap();
        let payload = json!({"hook_event_name": event, "session_id": "s1", "cwd": "/a/web",
            "notification_type": about});
        let errors = hook(home.path(), &["qwenwork"], payload.to_string().as_bytes());
        assert_eq!(errors, "");
        let told = if logs(&home).is_empty() {
            vec![]
        } else {
            kinds(&home)
        };
        assert_eq!(told, expected, "{event} {about}");
    }
}

/// The recordings in `payloads` are of the terminal, where the user decides. The rest is by its page about hooks and its
/// code.
#[test]
fn hermes_tells_only_of_those_who_sit_at_this_computer() {
    let prompt = |platform: &str| {
        json!({"hook_event_name": "pre_llm_call", "session_id": "s1", "cwd": "/a/web",
            "extra": {"turn_id": "s1:s1:1", "platform": platform}})
    };
    let approval = |event: &str, surface: &str, session: &str| {
        json!({"hook_event_name": event, "session_id": "", "cwd": "/a/web",
            "extra": {"turn_id": format!("{session}:{session}:1"), "surface": surface}})
    };
    let end = |session: &str, interrupted: bool| {
        json!({"hook_event_name": "on_session_end", "session_id": session, "cwd": "/a/web",
            "extra": {"interrupted": interrupted}})
    };
    let told = |payloads: &[Value]| {
        let home = tempdir().unwrap();
        for payload in payloads {
            let errors = hook(home.path(), &["hermes"], payload.to_string().as_bytes());
            assert_eq!(errors, "");
        }
        if logs(&home).is_empty() {
            return vec![];
        }
        kinds(&home)
    };
    for platform in ["cli", "tui", "desktop", "acp"] {
        assert_eq!(told(&[prompt(platform)]), ["working"], "{platform}");
    }
    let ask = "pre_approval_request";
    let answered = "post_approval_response";
    for platform in ["telegram", "cron", "subagent", ""] {
        let session = [
            prompt(platform),
            approval(ask, "gateway", "s1"),
            approval(answered, "gateway", "s1"),
            end("s1", false),
        ];
        assert!(told(&session).is_empty(), "{platform}");
    }
    // A model decides about the first one, and the second one belongs to somebody else.
    let session = [
        prompt("cli"),
        approval(ask, "smart", "s1"),
        approval(ask, "cli", "s2"),
        approval(ask, "cli", "s1"),
        approval(answered, "smart", "s1"),
        end("s1", true),
    ];
    assert_eq!(told(&session), ["working", "needs_you", "ended"]);
    // That it goes on is only news after a request. In an editor, the task has the ID of the session, which is random.
    let id = "5f0c1f0e-8d0b-4a53-9c39-0f5a5b6c7d8e";
    let mut asked = prompt("acp");
    asked["session_id"] = id.into();
    asked["extra"]["turn_id"] = format!("{id}:{id}:1").into();
    let session = [
        asked.clone(),
        approval(answered, "gateway", id),
        approval(ask, "gateway", id),
        approval(answered, "gateway", id),
        approval(answered, "gateway", id),
    ];
    assert_eq!(told(&session), ["working", "needs_you", "working"]);
    // Nobody asked for a turn whose task alone is random.
    asked["session_id"] = "s1".into();
    asked["extra"]["turn_id"] = format!("s1:{id}:1").into();
    assert!(told(&[asked]).is_empty());
    // Hermes gave the session another ID in the middle of the turn.
    let mut renamed = end("s2", false);
    renamed["extra"]["turn_id"] = "s1:s1:1".into();
    assert_eq!(told(&[prompt("desktop"), renamed]), ["working", "finished"]);
}

/// The process that runs all sessions of Hermes 1.1 has a folder and a terminal of its own, which are not theirs.
#[cfg(unix)]
#[test]
fn in_the_gateway_of_hermes_the_project_comes_from_its_notes() {
    let home = tempdir().unwrap();
    let hermes = home.path().join("hermes");
    fs::create_dir_all(hermes.join("terminal-sessions")).unwrap();
    let programs = |lines: &str| {
        let user = rustix::process::geteuid().as_raw();
        let lines = lines.replace("USER", &user.to_string());
        fs::write(home.path().join("table"), lines).unwrap();
    };
    let table = home.path().join("table");
    write_script(
        &home.path().join("ps"),
        &format!("#!/bin/sh\nexec /bin/cat '{}'\n", table.display()),
    );
    programs("1 0 ? 0 01:00 init\n");
    let note = |session: &str, folder: &str| {
        let note = json!({"session_id": session, "cwd": folder, "ts": 1.5});
        let file = hermes.join("terminal-sessions/tty-dev-pts-1");
        fs::write(file, note.to_string()).unwrap();
    };
    let send = |event: &str, session: &str, platform: &str| {
        let payload = json!({
            "hook_event_name": event, "session_id": session, "cwd": "/opt/hermes-agent",
            "extra": {"turn_id": format!("{session}:{session}:1"), "platform": platform},
        });
        let terminal = [
            ("_HERMES_GATEWAY", "1"),
            ("HERMES_HOME", hermes.to_str().unwrap()),
            ("PATH", home.path().to_str().unwrap()),
            ("TMUX_PANE", "%9"),
            ("TMUX", "/tmp/tmux/default,7,0"),
        ];
        let input = payload.to_string();
        let errors = hook_in(&terminal, home.path(), &["hermes"], input.as_bytes());
        assert_eq!(errors, "", "{event}");
    };
    let told = || {
        let log = logs(&home);
        let events = log.lines().map(|line| {
            let event: Value = serde_json::from_str(line).unwrap();
            let text = |name: &str| event[name].as_str().unwrap().to_string();
            (text("session"), text("project"), text("kind"))
        });
        events.collect::<Vec<_>>()
    };
    let expect = |expected: &[(&str, &str, &str)]| {
        let told = told();
        let told: Vec<_> = told
            .iter()
            .map(|(session, project, kind)| (&**session, &**project, &**kind))
            .collect();
        assert_eq!(told, expected);
    };
    note("s1", "/a/web");
    send("pre_llm_call", "s1", "cli");
    send("pre_approval_request", "s1", "");
    // The terminal shows another session by now.
    note("s2", "/a/api");
    send("on_session_end", "s1", "cli");
    let mut expected = vec![
        ("s1", "web", "working"),
        ("s1", "web", "needs_you"),
        ("s1", "web", "finished"),
    ];
    expect(&expected);
    // `/resume` shows it again and leaves the note as it was. It keeps its project also if it goes on from another folder.
    send("on_session_finalize", "s1", "local");
    send("pre_llm_call", "s1", "cli");
    note("s1", "/a");
    send("pre_llm_call", "s1", "cli");
    for kind in ["ended", "working", "working"] {
        expected.push(("s1", "web", kind));
    }
    expect(&expected);
    // So does `/branch`, with a session that nobody knows yet.
    send("pre_llm_call", "s4", "cli");
    send("pre_approval_request", "s4", "");
    expected.push(("s4", "unknown", "working"));
    expected.push(("s4", "unknown", "needs_you"));
    // Once its folder is known, it has a project.
    note("s4", "/a/api");
    send("pre_llm_call", "s4", "cli");
    expected.push(("s4", "api", "working"));
    expect(&expected);
    // A script asks once. Nobody sits there, and nothing that follows counts either.
    programs("7 1 ? USER 00:01 /bin/python3 /bin/hermes -z hello\n");
    for event in ["pre_llm_call", "pre_approval_request", "on_session_end"] {
        send(event, "s3", "cli");
    }
    expect(&expected);
    // The session of a terminal that is open on record is none of that script.
    note("s2", "/a/api");
    send("pre_llm_call", "s4", "cli");
    expected.push(("s4", "api", "working"));
    expect(&expected);
    // Without a list of programs, nobody can tell, and the event counts.
    write_script(&home.path().join("ps"), "#!/bin/sh\nexit 1\n");
    send("pre_llm_call", "s5", "cli");
    expected.push(("s5", "unknown", "working"));
    expect(&expected);
    // The apps have no terminal, and nothing tells their folder.
    for platform in ["desktop", "acp"] {
        send("pre_llm_call", platform, platform);
        expected.push((platform, "unknown", "working"));
    }
    expect(&expected);
    // The variables are those of the terminal that happened to start the process.
    let panes = fs::read_to_string(home.path().join("panes.json")).unwrap();
    assert_eq!(panes, "[]");
}

/// The server behind the desktop app of Qwen Code ends with a session of its own, which never began.
#[test]
fn the_end_of_a_session_of_qwen_counts_only_if_the_session_is_known() {
    let home = tempdir().unwrap();
    let send = |event: &str, session: &str| {
        let payload = json!({"hook_event_name": event, "session_id": session, "cwd": "/a/web"});
        let errors = hook(home.path(), &["qwen"], payload.to_string().as_bytes());
        assert_eq!(errors, "", "{event}");
    };
    send("SessionEnd", "server");
    assert_eq!(logs(&home), "");
    send("UserPromptSubmit", "session");
    send("PostToolUse", "session");
    send("Stop", "session");
    send("SessionEnd", "server");
    send("SessionEnd", "session");
    assert_eq!(kinds(&home), ["working", "finished", "ended"]);
}

/// Copilot runs the hooks in `.claude/settings.json` of a project too, and gives them the names of Claude Code. A
/// session of Claude Code that a hook of Copilot started inherits the variable, and counts.
#[test]
fn a_hook_for_claude_code_that_copilot_runs_records_nothing() {
    let of_copilot = [("COPILOT_HOOK_DEPTH", "1")];
    let run = |agent: &str, input: Value| {
        let home = tempdir().unwrap();
        let input = input.to_string();
        assert_eq!(
            hook_in(&of_copilot, home.path(), &[agent], input.as_bytes()),
            ""
        );
        logs(&home).lines().count()
    };
    let inherits = json!({"hook_event_name": "Stop", "session_id": "s1", "cwd": "/a/web"});
    let mut by_copilot = inherits.clone();
    by_copilot["timestamp"] = "2026-01-01T00:00:00.000Z".into();
    assert_eq!(run("claude", by_copilot.clone()), 0);
    assert_eq!(run("copilot", by_copilot), 1);
    assert_eq!(run("claude", inherits), 1);
}

/// Copilot shows a plan and runs other tools at the same time. Only an approval is over once any tool has ended.
#[test]
fn a_plan_of_copilot_waits_until_the_user_has_decided_about_it() {
    let tool = |event: &str, tool: &str| json!({"hook_event_name": event, "session_id": "s1", "cwd": "/a/web", "tool_name": tool});
    let plan = || tool("PreToolUse", "exit_plan_mode");
    let other = || tool("PostToolUse", "create");
    let mut of_subagent = other();
    of_subagent["session_id"] = "sub".into();
    of_subagent["parent_agent_id"] = "s1".into();
    let mut asks = tool("Notification", "");
    asks["notification_type"] = "permission_prompt".into();
    let failed = || tool("PostToolUseFailure", "view");
    let decided = || tool("PostToolUse", "exit_plan_mode");
    let prompt = || tool("UserPromptSubmit", "");
    let stop = || tool("Stop", "");
    for (payloads, expected) in [
        (vec![plan(), other(), failed(), of_subagent], "needs_you"),
        (vec![plan(), other(), decided()], "needs_you working"),
        // After the plan was put away with Esc, nothing comes before the next prompt.
        (vec![plan(), prompt(), other()], "needs_you working"),
        (
            vec![plan(), decided(), stop(), other()],
            "needs_you working finished working",
        ),
        (
            vec![plan(), decided(), asks.clone(), other()],
            "needs_you working needs_you working",
        ),
        // The other tool asks for an approval of its own.
        (
            vec![plan(), asks.clone(), other(), decided()],
            "needs_you working",
        ),
        (
            vec![asks.clone(), plan(), other(), decided()],
            "needs_you needs_you working",
        ),
        (vec![asks, other()], "needs_you working"),
    ] {
        let home = tempdir().unwrap();
        for payload in payloads {
            let payload = payload.to_string();
            assert_eq!(hook(home.path(), &["copilot"], payload.as_bytes()), "");
        }
        assert_eq!(kinds(&home).join(" "), expected);
        // Which tool it was stays on the device, and there it is only an ID.
        assert!(!logs(&home).contains("plan"));
    }
}

#[test]
fn a_plan_of_copilot_is_told_even_if_it_cannot_be_remembered() {
    let home = tempdir().unwrap();
    let send = |event: &str, tool: &str| {
        let payload = json!({"hook_event_name": event, "session_id": "s1", "cwd": "/a/web",
            "tool_name": tool});
        hook(home.path(), &["copilot"], payload.to_string().as_bytes())
    };
    let file = home.path().join("waiting-plans.json");
    // A damaged file counts as empty and is filled again.
    fs::write(&file, "[\"cut").unwrap();
    assert_eq!(send("PostToolUse", "create"), "");
    assert_eq!(send("PreToolUse", "exit_plan_mode"), "");
    assert_eq!(send("PostToolUse", "create"), "");
    assert_eq!(kinds(&home), ["working", "needs_you"]);
    assert_eq!(send("PostToolUse", "exit_plan_mode"), "");
    let lock = File::create(home.path().join("waiting-plans.lock")).unwrap();
    lock.lock().unwrap();
    let busy = "buddy hook: waiting-plans.lock is busy\n";
    assert_eq!(send("PreToolUse", "exit_plan_mode"), busy);
    // Then it waits like any approval.
    assert_eq!(send("PostToolUse", "create"), "");
    let expected = ["working", "needs_you", "working", "needs_you", "working"];
    assert_eq!(kinds(&home), expected);
}

/// The matchers keep the others out, but entries by hand may have none.
#[test]
fn copilot_waits_for_the_user_only_when_it_says_so() {
    let session = json!({"sessionId": "s1", "cwd": "/a/web", "hook_event_name": "Notification"});
    let tool = json!({"session_id": "s1", "cwd": "/a/web", "hook_event_name": "PreToolUse"});
    let of_subagent = json!({"parent_agent_id": "s1", "agent_id": "s2"});
    for (payload, extra, expected) in [
        (
            &session,
            json!({"notification_type": "permission_prompt"}),
            1,
        ),
        (
            &session,
            json!({"notification_type": "elicitation_dialog"}),
            1,
        ),
        (&session, json!({"notification_type": "agent_idle"}), 0),
        (&session, json!({"notification_type": "shell_completed"}), 0),
        (&session, json!({}), 0),
        (&tool, json!({"tool_name": "exit_plan_mode"}), 1),
        (&tool, json!({"tool_name": "Bash"}), 0),
    ] {
        let mut payload = payload.clone();
        payload
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let home = tempdir().unwrap();
        assert_eq!(
            hook(home.path(), &["copilot"], payload.to_string().as_bytes()),
            ""
        );
        assert_eq!(logs(&home).lines().count(), expected, "{payload}");
        // `copilot help hooks` says that a notification may name a subagent.
        if payload["notification_type"] == "permission_prompt" {
            payload
                .as_object_mut()
                .unwrap()
                .extend(of_subagent.as_object().unwrap().clone());
            hook(home.path(), &["copilot"], payload.to_string().as_bytes());
            assert_eq!(kinds(&home), ["needs_you"; 2]);
            assert_eq!(log(&home).matches("\"session\":\"s1\"").count(), 2);
        }
    }
}

/// What a command shows of the sessions.
fn shown(home: &TempDir, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .args(args)
        .env("BUDDY_HOME", home.path())
        .env("HOME", home.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

const NAMES: &str = "session-names.json";

#[test]
fn two_sessions_in_one_folder_are_told_apart_by_the_names_their_user_gave_them() {
    let home = tempdir().unwrap();
    assert_eq!(shown(&home, &["device-name", "desk"]).lines().count(), 1);
    let prompt = |session: &str, extra: Value| {
        send(&home, session, "UserPromptSubmit", extra);
        send(&home, session, "Stop", json!({}));
    };
    let bottles = || {
        let text = shown(&home, &["watch"]);
        let places = text.lines().map(|line| line.split(" — ").next().unwrap());
        places.map(String::from).collect::<Vec<_>>()
    };
    // The latest first. Who names nothing gets no file.
    prompt("s1", json!({"prompt": SECRET}));
    prompt("s2", json!({"prompt": SECRET}));
    assert_eq!(bottles(), ["claude · buddy · desk"; 2]);
    assert!(!home.path().join(NAMES).exists());
    assert!(!home.path().join("session-names.lock").exists());

    prompt("s1", json!({"session_title": "login"}));
    prompt("s2", json!({"session_title": " the search page "}));
    let named = [
        "claude · buddy · the search page · desk",
        "claude · buddy · login · desk",
    ];
    assert_eq!(bottles(), named);
    // Only a prompt tells the name. All else leaves it alone.
    let title = json!({"session_title": "other", "notification_type": "permission_prompt"});
    send(&home, "s2", "Notification", title);
    assert_eq!(bottles(), named);
    let opened: Value = serde_json::from_str(&shown(&home, &["open"])).unwrap();
    let line = opened["lines"][2].as_str().unwrap();
    assert_eq!(line, "buddy · the search page — waiting for you · just now");

    // Renamed, and without a name again.
    prompt("s1", json!({"session_title": "sign up"}));
    prompt("s2", json!({}));
    let changed = ["claude · buddy · desk", "claude · buddy · sign up · desk"];
    assert_eq!(bottles(), changed);

    // `/branch` without a name makes one from the first prompt, and nothing of a prompt is kept.
    prompt(
        "s3",
        json!({"session_title": format!("{SECRET} (Branch 2)")}),
    );
    assert_eq!(bottles()[0], "claude · buddy · desk");
    let names = fs::read_to_string(home.path().join(NAMES)).unwrap();
    assert!(!names.contains(SECRET), "{names}");

    // They may say what the user works on, so they stay here, for this user only.
    for private in ["login", "search page", "sign up", "session_title", SECRET] {
        assert!(!logs(&home).contains(private), "{private}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = fs::metadata(home.path().join(NAMES)).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
    }
}

#[test]
fn a_name_that_cannot_be_recorded_costs_neither_the_event_nor_the_pane() {
    let payload = json!({
        "session_id": "s1", "hook_event_name": "UserPromptSubmit", "session_title": "login",
    });
    let prompt = |home: &TempDir| {
        let start = Instant::now();
        let errors = hook_in(
            &REX,
            home.path(),
            &["claude"],
            payload.to_string().as_bytes(),
        );
        // Claude Code stops a hook after five seconds.
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(kinds(home), ["working"]);
        let panes = fs::read_to_string(home.path().join("panes.json")).unwrap();
        assert!(panes.contains("\"s1\""), "{panes}");
        errors
    };
    let home = tempdir().unwrap();
    let lock = File::create(home.path().join("session-names.lock")).unwrap();
    lock.lock().unwrap();
    assert_eq!(prompt(&home), "buddy hook: session-names.lock is busy\n");

    let home = tempdir().unwrap();
    fs::create_dir(home.path().join(NAMES)).unwrap();
    assert!(prompt(&home).starts_with("buddy hook: "));
    assert!(shown(&home, &["watch"]).contains("enjoying"));

    // An entry that this version cannot read costs only itself.
    let home = tempdir().unwrap();
    let known = json!({"host": "claude", "session": "s0", "name": "old"});
    let names = json!([known, {"host": "claude", "session": "s9", "names": []}]);
    fs::write(home.path().join(NAMES), names.to_string()).unwrap();
    assert_eq!(prompt(&home), "");
    let names = fs::read_to_string(home.path().join(NAMES)).unwrap();
    assert!(names.contains("old") && names.contains("login"), "{names}");

    // One that is damaged is written anew.
    let home = tempdir().unwrap();
    fs::write(home.path().join(NAMES), "[{").unwrap();
    assert_eq!(prompt(&home), "");
    let names = fs::read_to_string(home.path().join(NAMES)).unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&names).unwrap(),
        json!([{"host": "claude", "session": "s1", "name": "login"}])
    );
}

#[test]
fn a_title_that_cannot_be_read_costs_no_event_and_leaves_the_name_alone() {
    let home = tempdir().unwrap();
    send(
        &home,
        "s1",
        "UserPromptSubmit",
        json!({"session_title": "login"}),
    );
    // A title that a script cut in the middle of an emoji, and what is no text at all.
    for title in [r#""fix \ud83d""#, "7", r#"{"a":1}"#] {
        for (event, kind) in [("Stop", "finished"), ("UserPromptSubmit", "working")] {
            let payload = format!(
                r#"{{"session_id":"s1","cwd":"/x/buddy","hook_event_name":"{event}","session_title":{title}}}"#
            );
            assert_eq!(hook(home.path(), &["claude"], payload.as_bytes()), "");
            assert_eq!(kinds(&home).last().unwrap(), kind, "{title}");
        }
    }
    send(&home, "s1", "Stop", json!({}));
    assert!(shown(&home, &["watch"]).starts_with("claude · buddy · login · "));
}

const FOLDERS: &str = "session-folders.json";

/// Absolute on every system.
fn full(path: &str) -> String {
    let root = if cfg!(windows) { "C:/" } else { "/" };
    format!("{root}{path}")
}

fn in_folder(session: &str, event: &str, cwd: &str) -> Vec<u8> {
    let payload = json!({"session_id": session, "hook_event_name": event, "cwd": full(cwd)});
    payload.to_string().into_bytes()
}

/// The sessions on record with their folders.
fn started(home: &TempDir) -> Vec<(String, String)> {
    let folders = fs::read(home.path().join(FOLDERS)).unwrap();
    let folders: Vec<Value> = serde_json::from_slice(&folders).unwrap();
    let text = |entry: &Value, field: &str| entry[field].as_str().unwrap().to_string();
    let one = |entry: &Value| {
        assert_eq!(entry["host"], "claude");
        (text(entry, "session"), text(entry, "folder"))
    };
    folders.iter().map(one).collect()
}

#[test]
fn the_folder_a_session_was_started_in_stays_on_this_device() {
    let home = tempdir().unwrap();
    let run = |session: &str, event: &str, cwd: &str, project: Option<&str>| {
        let project = project.map(full);
        let variables: Vec<_> = project.iter().map(|p| (PROJECT, &**p)).collect();
        let input = in_folder(session, event, cwd);
        assert_eq!(hook_in(&variables, home.path(), &["claude"], &input), "");
    };
    let pair = |session: &str, folder: &str| (session.to_string(), full(folder));
    // It has moved already when it is first heard of.
    let (shop, deep) = ("secret-client/shop", "secret-client/shop/src/deep");
    run("s1", "UserPromptSubmit", deep, Some(shop));
    assert_eq!(started(&home), [pair("s1", shop)]);
    // Nobody tells where this one was started, so its first event counts, and no later one.
    run("s2", "UserPromptSubmit", shop, None);
    run("s2", "Stop", deep, None);
    let both = [pair("s1", shop), pair("s2", shop)];
    assert_eq!(started(&home), both);
    let file = home.path().join(FOLDERS);
    let changed = || fs::metadata(&file).unwrap().modified().unwrap();
    let before = changed();
    run("s1", "Stop", deep, Some(shop));
    // The end of a session has no time for it, and needs none.
    run("s3", "SessionEnd", shop, Some(shop));
    assert_eq!((started(&home), changed()), (both.into(), before));
    // It was resumed somewhere else.
    run("s1", "UserPromptSubmit", "other", Some("other"));
    assert_eq!(started(&home), [pair("s2", shop), pair("s1", "other")]);

    // The events only have the last part of where the session was.
    let logs = logs(&home);
    for private in ["secret-client", "shop/", FOLDERS, PROJECT] {
        assert!(!logs.contains(private), "{private}");
    }
    assert!(logs.contains("\"deep\"") && logs.contains("\"shop\""));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_variable_that_names_no_full_path_is_not_taken_for_the_folder() {
    for strange in ["", "web", "./web"] {
        let home = tempdir().unwrap();
        let input = in_folder("s1", "UserPromptSubmit", "web");
        let errors = hook_in(&[(PROJECT, strange)], home.path(), &["claude"], &input);
        assert_eq!(errors, "");
        assert_eq!(started(&home), [("s1".into(), full("web"))], "{strange:?}");
    }
}

#[test]
fn only_claude_code_has_its_folder_kept() {
    let home = tempdir().unwrap();
    for host in ["codex", "copilot", "qwen", "codebuddy"] {
        let input = in_folder("s1", "UserPromptSubmit", "web");
        hook_in(&[(PROJECT, &full("web"))], home.path(), &[host], &input);
    }
    assert!(!logs(&home).is_empty());
    assert!(!home.path().join(FOLDERS).exists());
}

#[test]
fn a_folder_that_cannot_be_recorded_costs_neither_the_event_nor_the_pane() {
    let prompt = |home: &TempDir| {
        let start = Instant::now();
        let input = in_folder("s1", "UserPromptSubmit", "secret-client/web");
        let errors = hook_in(&REX, home.path(), &["claude"], &input);
        // Claude Code stops a hook after five seconds.
        assert!(start.elapsed() < Duration::from_secs(5));
        assert_eq!(kinds(home), ["working"]);
        let panes = fs::read_to_string(home.path().join("panes.json")).unwrap();
        assert!(panes.contains("\"s1\""), "{panes}");
        assert!(!errors.contains("secret-client"), "{errors}");
        errors
    };
    let home = tempdir().unwrap();
    let lock = File::create(home.path().join("session-folders.lock")).unwrap();
    lock.lock().unwrap();
    assert_eq!(prompt(&home), "buddy hook: session-folders.lock is busy\n");

    let home = tempdir().unwrap();
    fs::create_dir(home.path().join(FOLDERS)).unwrap();
    assert!(prompt(&home).starts_with("buddy hook: "));

    // One that is damaged is written anew.
    let home = tempdir().unwrap();
    fs::write(home.path().join(FOLDERS), "[{").unwrap();
    assert_eq!(prompt(&home), "");
    assert_eq!(started(&home), [("s1".into(), full("secret-client/web"))]);
}
