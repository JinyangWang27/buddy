//! Qwen Code, in a terminal and as the desktop app, which runs the same program.

use super::like_claude::Payload;
use super::{Adapter, PaneOf, Report, Settings, entry};
use crate::document::Format;
use crate::entries::{Entry, Layout};
use crate::events::Kind;

pub const ADAPTER: Adapter = Adapter {
    name: "qwen",
    title: "Qwen Code",
    read,
    tells_when_it_waits: true,
    is_recorded: true,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: Some("QWEN_HOME"),
        knows_tilde: true,
        folder: ".qwen",
        file: "settings.json",
        format: Format::Json,
        layout: Layout::Grouped,
        // Switches for all hooks. `disabled` is a list of names.
        not_events: &["enabled", "disabled", "notifications"],
        entries: &[
            entry("UserPromptSubmit"),
            entry("PostToolUse"),
            entry("PostToolUseFailure"),
            // Also for a question and for a plan.
            Entry {
                matcher: Some("permission_prompt"),
                ..entry("Notification")
            },
            entry("Stop"),
            entry("SessionEnd"),
        ],
        not_on_windows: Some(
            "Buddy has no entries for Qwen Code on Windows yet. Its own are for a Unix shell",
        ),
        cautions: |_, _| Vec::new(),
        reminder: None,
        next_steps: |_| {
            vec![
                "Qwen Code sessions that are already open may keep their old hooks until you restart them, and so \
                 does the desktop app.",
            ]
        },
    },
};

fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    Ok(payload.report().map(|report| Report {
        // The server of the desktop app also ends a session of its own, which never began.
        may_be_unknown: matches!(report.kind, Kind::Ended),
        ..report
    }))
}
