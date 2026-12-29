//! CodeBuddy Code, the program of Tencent in a terminal.

use super::like_claude::Payload;
use super::{Adapter, PaneOf, Report, Settings, entry};
use crate::entries::{Entry, Layout};
use crate::events::Kind;

pub const ADAPTER: Adapter = Adapter {
    name: "codebuddy",
    title: "CodeBuddy Code",
    read,
    tells_when_it_waits: true,
    is_recorded: true,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: "CODEBUDDY_CONFIG_DIR",
        knows_tilde: false,
        folder: ".codebuddy",
        file: "settings.json",
        layout: Layout::Grouped,
        not_events: &[],
        entries: &[
            entry("UserPromptSubmit"),
            entry("PostToolUse"),
            entry("PostToolUseFailure"),
            WAITS,
            entry("Stop"),
            entry("SessionEnd"),
        ],
        not_on_windows: Some(
            "Buddy has no entries for CodeBuddy Code on Windows yet. Its own are for a Unix shell",
        ),
        cautions: |_, _| Vec::new(),
        reminder: None,
        next_steps: |_| {
            vec![
                "CodeBuddy Code sessions that are already open may keep their old hooks until you restart them.",
            ]
        },
    },
};

/// Also for a question. The notification of the sign-in has no session, and `idle_prompt` follows a finished turn.
pub const WAITS: Entry = Entry {
    matcher: Some("permission_prompt"),
    ..entry("Notification")
};

/// Also what WorkBuddy passes on.
pub fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    let kind = match payload.hook_event_name.as_str() {
        // Only the entries of WorkBuddy ask for it.
        "PermissionRequest" => Some(Kind::NeedsYou),
        // The user stopped the turn, so it neither works nor waits, and there is no news to read.
        "Stop" => match payload.stop_reason.as_deref() {
            Some("cancelled" | "interrupted") => Some(Kind::Ended),
            _ => Some(Kind::Finished),
        },
        _ => payload.kind(),
    };
    Ok(payload.report_as(kind))
}
