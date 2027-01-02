//! Codex.

mod pane;

use serde::Deserialize;

use super::document::Format;
use super::entries::{Change, Entry, Layout, NotEvents};
use super::{Adapter, NotOnWindows, PaneOf, Report, Settings, entry, only_removes};
use crate::events::Kind;

pub const ADAPTER: Adapter = Adapter {
    name: "codex",
    title: "Codex",
    read,
    tells_when_it_waits: true,
    is_recorded: true,
    // Its hooks often run in a server that several terminals share.
    pane: PaneOf::Search(pane::find),
    settings: Settings {
        variable: Some("CODEX_HOME"),
        knows_tilde: false,
        folder: ".codex",
        // Codex also reads hooks from its `config.toml`, which Buddy leaves alone.
        file: "hooks.json",
        format: Format::Json,
        layout: Layout::Grouped,
        not_events: NotEvents::These(&[]),
        entries: &[
            entry("UserPromptSubmit"),
            entry("PostToolUse"),
            entry("PermissionRequest"),
            Entry {
                matcher: Some("^request_user_input$"),
                ..entry("PreToolUse")
            },
            entry("Stop"),
            // Codex allows these two 3 seconds at most.
            Entry {
                timeout: Some(3),
                ..entry("Interrupt")
            },
            Entry {
                timeout: Some(3),
                ..entry("SessionEnd")
            },
        ],
        // By its source, it runs them with `cmd.exe` there. Its page about hooks has `commandWindows` for a command of
        // their own.
        not_on_windows: Some(NotOnWindows::AnotherShell),
        cautions,
        reminder: Some(
            "Buddy cannot see whether Codex trusts these hooks. If no events arrive, open /hooks in Codex and \
             trust them.",
        ),
        next_steps,
    },
};

/// The only fields Buddy reads.
#[derive(Deserialize)]
struct Payload {
    hook_event_name: String,
    session_id: String,
    cwd: Option<String>,
    /// Only compared with the one tool that asks the user something.
    tool_name: Option<String>,
}

fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    Ok(payload.kind().map(|kind| Report {
        kind,
        is_tool_call: payload.hook_event_name == "PostToolUse",
        is_about_plan: false,
        may_be_unknown: false,
        is_folder_uncertain: false,
        session: payload.session_id,
        folder: payload.cwd,
        title: None,
        start: None,
    }))
}

impl Payload {
    fn kind(&self) -> Option<Kind> {
        match self.hook_event_name.as_str() {
            "UserPromptSubmit" | "PostToolUse" => Some(Kind::Working),
            "PermissionRequest" => Some(Kind::NeedsYou),
            // Codex waits for the answers before this tool returns.
            "PreToolUse" if self.tool_name.as_deref() == Some("request_user_input") => {
                Some(Kind::NeedsYou)
            }
            "Stop" => Some(Kind::Finished),
            // The user stopped the turn, so it neither works nor waits, and there is no news to read.
            "Interrupt" | "SessionEnd" => Some(Kind::Ended),
            _ => None,
        }
    }
}

/// Codex stores a hash of each trusted hook under its file, event and place in the list.
fn cautions(changes: &[Change], moved: &[String]) -> Vec<String> {
    let mut cautions = Vec::new();
    if changes.iter().any(|c| matches!(c, Change::Update { .. })) {
        cautions.push("Codex skips a changed hook until you trust it again in /hooks.".into());
    }
    if !moved.is_empty() {
        cautions.push(format!(
            "Hooks of others move up in {}. Codex remembers trust by place, so it may skip them until you trust \
             them again in /hooks.",
            moved.join(", ")
        ));
    }
    cautions
}

fn next_steps(changes: &[Change]) -> Vec<&'static str> {
    let mut steps = Vec::new();
    if !only_removes(changes) {
        steps.push(
            "Codex skips new and changed hooks until you trust them. It asks at its next start (\"Hooks need \
             review\"), or open /hooks. Buddy cannot do this for you.",
        );
    }
    steps.push(
        "Codex sessions that are already open may keep their old hooks until you restart them.",
    );
    steps
}
