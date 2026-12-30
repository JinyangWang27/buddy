//! QwenWork, the desktop app of Alibaba Cloud for office work. It is not Qwen Code, and has a settings file of its own.

use super::like_claude::Payload;
use super::{Adapter, PaneOf, Report, Settings, entry};
use crate::document::Format;
use crate::entries::{Entry, Layout};
use crate::events::Kind;

pub const ADAPTER: Adapter = Adapter {
    name: "qwenwork",
    title: "QwenWork",
    read,
    tells_when_it_waits: true,
    is_recorded: false,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: None,
        knows_tilde: false,
        folder: ".qwenwork",
        file: "settings.json",
        format: Format::Json,
        layout: Layout::Grouped,
        not_events: &[],
        entries: &[
            entry("UserPromptSubmit"),
            entry("PostToolUse"),
            entry("PostToolUseFailure"),
            // Its maker has two pages. One has `permission`, the other the names of Claude Code. The type `result`
            // comes with what the agent made, and is left out.
            Entry {
                matcher: Some("permission|permission_prompt|elicitation_dialog"),
                ..entry("Notification")
            },
            // Its page does not say whether one of the two can come alone.
            entry("PermissionRequest"),
            entry("Stop"),
            entry("SessionEnd"),
        ],
        not_on_windows: Some(
            "Buddy has no entries for QwenWork on Windows yet. Its own are for a Unix shell",
        ),
        cautions: |_, _| Vec::new(),
        reminder: None,
        next_steps: |_| {
            vec!["Quit QwenWork and open it again, because it reads the hooks when it starts."]
        },
    },
};

fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    let kind = match (
        payload.hook_event_name.as_str(),
        payload.notification_type.as_deref(),
    ) {
        ("PermissionRequest", _) | ("Notification", Some("permission")) => Some(Kind::NeedsYou),
        _ => payload.kind(),
    };
    Ok(payload.report_as(kind))
}
