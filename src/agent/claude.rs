//! Claude Code.

use std::env;

use super::like_claude::Payload;
use super::{Adapter, PaneOf, Report, Settings, entry, only_removes};
use crate::entries::{Change, Entry, Layout};

pub const ADAPTER: Adapter = Adapter {
    name: "claude",
    title: "Claude Code",
    read,
    tells_when_it_waits: true,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: "CLAUDE_CONFIG_DIR",
        knows_tilde: false,
        folder: ".claude",
        file: "settings.json",
        layout: Layout::Grouped,
        not_events: &[],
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

/// Copilot CLI sets it for every hook it runs, and it also runs those in `.claude/settings.json` of a project.
/// A session of Claude Code that such a hook starts inherits it, so a payload has to look like Copilot's too.
const OF_COPILOT: &str = "COPILOT_HOOK_DEPTH";

fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    // A session of Copilot is none of Claude Code. Its own entries tell about it.
    if payload.timestamp.is_some() && env::var_os(OF_COPILOT).is_some() {
        return Ok(None);
    }
    Ok(payload.report())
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
