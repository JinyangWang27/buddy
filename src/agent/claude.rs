//! Claude Code.

use serde::Deserialize;

use super::{Adapter, PaneOf, Report, Settings, entry, only_removes};
use crate::entries::{Change, Entry};
use crate::events::Kind;

pub const ADAPTER: Adapter = Adapter {
    name: "claude",
    title: "Claude Code",
    read,
    tells_when_it_waits: true,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: "CLAUDE_CONFIG_DIR",
        folder: ".claude",
        file: "settings.json",
        entries: &[
            entry("UserPromptSubmit"),
            entry("PostToolUse"),
            entry("PostToolUseFailure"),
            Entry {
                matcher: Some("permission_prompt|elicitation_dialog|elicitation_url_dialog"),
                ..entry("Notification")
            },
            entry("Stop"),
            // Claude Code gives it 1.5 seconds.
            Entry {
                timeout: None,
                ..entry("SessionEnd")
            },
        ],
        not_on_windows: None,
        cautions: |_, _| Vec::new(),
        reminder: None,
        next_steps,
    },
};

/// The only fields Buddy reads.
#[derive(Deserialize)]
struct Payload {
    hook_event_name: String,
    session_id: String,
    cwd: Option<String>,
    notification_type: Option<String>,
}

fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    Ok(payload.kind().map(|kind| Report {
        kind,
        is_tool_call: payload.hook_event_name.starts_with("PostToolUse"),
        session: payload.session_id,
        folder: payload.cwd,
    }))
}

impl Payload {
    fn kind(&self) -> Option<Kind> {
        match self.hook_event_name.as_str() {
            "UserPromptSubmit" | "PostToolUse" | "PostToolUseFailure" => Some(Kind::Working),
            "Notification" => match self.notification_type.as_deref()? {
                // Not `idle_prompt`. It follows every finished turn and would make all of them wave.
                "permission_prompt" | "elicitation_dialog" | "elicitation_url_dialog" => {
                    Some(Kind::NeedsYou)
                }
                _ => None,
            },
            "Stop" => Some(Kind::Finished),
            "SessionEnd" => Some(Kind::Ended),
            _ => None,
        }
    }
}

fn next_steps(changes: &[Change]) -> Vec<&'static str> {
    let mut steps = vec![
        "Claude Code sessions that are already open may keep their old hooks until you restart them or open \
         /hooks in them once.",
    ];
    if cfg!(windows) && !only_removes(changes) {
        steps.push(
            "These entries need Git Bash, which Claude Code uses for hooks if Git for Windows is installed. \
             They do not work in PowerShell.",
        );
    }
    steps
}
