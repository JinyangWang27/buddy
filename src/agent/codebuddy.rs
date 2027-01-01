//! CodeBuddy Code, the program of Tencent in a terminal.

use serde::Deserialize;

use super::document::Format;
use super::entries::{Entry, Layout, NotEvents};
use super::like_claude::Payload;
use super::{Adapter, NotOnWindows, PaneOf, Report, Settings, entry};
use crate::events::Kind;

pub const ADAPTER: Adapter = Adapter {
    name: "codebuddy",
    title: "CodeBuddy Code",
    read,
    tells_when_it_waits: true,
    is_recorded: true,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: Some("CODEBUDDY_CONFIG_DIR"),
        knows_tilde: false,
        folder: ".codebuddy",
        file: "settings.json",
        format: Format::Json,
        layout: Layout::Grouped,
        not_events: NotEvents::These(&[]),
        entries: &[
            entry("UserPromptSubmit"),
            entry("PostToolUse"),
            entry("PostToolUseFailure"),
            WAITS,
            entry("Stop"),
            entry("SessionEnd"),
        ],
        // By its page about hooks, it runs them in Git Bash there, so these entries may work as they are.
        not_on_windows: Some(NotOnWindows::Untried),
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

/// Read apart from the rest, because one that cannot be read must not cost the event.
#[derive(Deserialize)]
struct Reason {
    stop_reason: String,
}

/// Whether the user stopped the turn that this `Stop` is about.
fn was_stopped(input: &[u8]) -> bool {
    serde_json::from_slice(input)
        .is_ok_and(|Reason { stop_reason }| ["cancelled", "interrupted"].contains(&&*stop_reason))
}

/// Also what WorkBuddy passes on.
pub fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    let kind = match payload.hook_event_name.as_str() {
        // Only the entries of WorkBuddy ask for it.
        "PermissionRequest" => Some(Kind::NeedsYou),
        // The user stopped the turn, so it neither works nor waits, and there is no news to read.
        "Stop" if was_stopped(input) => Some(Kind::Ended),
        _ => payload.kind(),
    };
    Ok(payload.report_as(kind))
}
