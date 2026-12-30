//! WorkBuddy, the desktop app of Tencent. It runs the program of CodeBuddy Code with a folder of its own.

use super::{Adapter, PaneOf, Settings, codebuddy, entry};
use crate::document::Format;
use crate::entries::Layout;

pub const ADAPTER: Adapter = Adapter {
    name: "workbuddy",
    title: "WorkBuddy",
    read: codebuddy::read,
    tells_when_it_waits: true,
    is_recorded: false,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: Some("WORKBUDDY_CONFIG_DIR"),
        knows_tilde: false,
        folder: ".workbuddy",
        file: "settings.json",
        format: Format::Json,
        layout: Layout::Grouped,
        not_events: &[],
        entries: &[
            entry("UserPromptSubmit"),
            entry("PostToolUse"),
            entry("PostToolUseFailure"),
            codebuddy::WAITS,
            // If the app shows the request itself, the program sends no notification.
            entry("PermissionRequest"),
            entry("Stop"),
            entry("SessionEnd"),
        ],
        not_on_windows: Some(
            "Buddy has no entries for WorkBuddy on Windows yet. Its own are for a Unix shell",
        ),
        cautions: |_, _| Vec::new(),
        reminder: None,
        next_steps: |_| vec!["Quit WorkBuddy and open it again. Closing its window is not enough."],
    },
};
