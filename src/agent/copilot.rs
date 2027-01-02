//! GitHub Copilot CLI.

use serde::Deserialize;

use super::document::Format;
use super::entries::{Entry, Layout, NotEvents};
use super::{Adapter, NotOnWindows, PaneOf, Report, Settings, entry};
use crate::events::Kind;

/// The tool with which Copilot shows a plan. It returns once the user has decided about the plan.
const PLAN: &str = "exit_plan_mode";

pub const ADAPTER: Adapter = Adapter {
    name: "copilot",
    title: "GitHub Copilot CLI",
    read,
    tells_when_it_waits: true,
    is_recorded: true,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: Some("COPILOT_HOME"),
        knows_tilde: false,
        folder: ".copilot",
        // Copilot reads every file in that folder, so Buddy has one of its own.
        file: "hooks/buddy.json",
        format: Format::Json,
        layout: Layout::Flat,
        not_events: NotEvents::These(&[]),
        // Copilot also knows these events by names of its own, such as `agentStop`. With those, most payloads do not
        // say which event it is.
        entries: &[
            entry("UserPromptSubmit"),
            entry("PostToolUse"),
            entry("PostToolUseFailure"),
            Entry {
                matcher: Some("permission_prompt|elicitation_dialog"),
                ..entry("Notification")
            },
            // Nothing else tells that a plan waits. An approval of a tool always comes as a notification.
            Entry {
                matcher: Some(PLAN),
                ..entry("PreToolUse")
            },
            entry("Stop"),
            entry("SessionEnd"),
        ],
        // By its reference of hooks, `bash` is for Unix, and `powershell` has the command for Windows.
        not_on_windows: Some(NotOnWindows::AnotherShell),
        cautions: |_, _| Vec::new(),
        reminder: None,
        next_steps: |_| {
            vec![
                "Copilot sessions that are already open may keep their old hooks until you restart them.",
            ]
        },
    },
};

/// The only fields Buddy reads.
#[derive(Deserialize)]
struct Payload {
    hook_event_name: String,
    /// A notification has the second name, whatever the entry calls the event.
    #[serde(alias = "sessionId")]
    session_id: String,
    cwd: Option<String>,
    notification_type: Option<String>,
    /// Only compared with the one tool that shows a plan.
    tool_name: Option<String>,
    /// Only a subagent has it. Its `session_id` is then an ID of its own, which no user knows.
    parent_agent_id: Option<String>,
}

fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    let is_tool_call = payload.hook_event_name.starts_with("PostToolUse");
    let is_about_plan = payload.is_about_plan();
    let kind = payload.kind();
    let (session, is_of_subagent) = match payload.parent_agent_id {
        // It has the ID of the session, whoever needs the user.
        _ if payload.hook_event_name == "Notification" => (payload.session_id, false),
        None => (payload.session_id, false),
        // That a subagent goes on is news after an approval.
        Some(parent) if is_tool_call => (parent, true),
        // It starts and stops within a turn of its parent.
        Some(_) => return Ok(None),
    };
    Ok(kind.map(|kind| Report {
        session,
        kind,
        folder: payload.cwd,
        title: None,
        start: None,
        is_tool_call,
        is_about_plan,
        // The parent can be a subagent too, and nothing says of whom.
        may_be_unknown: is_of_subagent,
        is_folder_uncertain: false,
    }))
}

impl Payload {
    fn is_about_plan(&self) -> bool {
        self.tool_name.as_deref() == Some(PLAN)
    }

    fn kind(&self) -> Option<Kind> {
        match self.hook_event_name.as_str() {
            "UserPromptSubmit" | "PostToolUse" | "PostToolUseFailure" => Some(Kind::Working),
            "Notification" => match self.notification_type.as_deref()? {
                // The others tell that a subagent or a command in the background is done.
                "permission_prompt" | "elicitation_dialog" => Some(Kind::NeedsYou),
                _ => None,
            },
            "PreToolUse" if self.is_about_plan() => Some(Kind::NeedsYou),
            "Stop" => Some(Kind::Finished),
            "SessionEnd" => Some(Kind::Ended),
            _ => None,
        }
    }
}
