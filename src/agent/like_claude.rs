//! What the hooks of Claude Code pass on. Other agents took its events and fields over, and share this with it.
//!
//! Which of these events an agent has, and what it does differently, is in the agent's own file.

use serde::Deserialize;
use serde::de::IgnoredAny;

use super::Report;
use crate::events::Kind;

/// The only fields Buddy reads.
#[derive(Deserialize)]
pub struct Payload {
    pub hook_event_name: String,
    session_id: String,
    cwd: Option<String>,
    pub notification_type: Option<String>,
    /// Claude Code does not send it.
    pub timestamp: Option<IgnoredAny>,
}

impl Payload {
    pub fn report(self) -> Option<Report> {
        let kind = self.kind();
        self.report_as(kind)
    }

    /// The report of an agent that means something else by an event.
    pub fn report_as(self, kind: Option<Kind>) -> Option<Report> {
        kind.map(|kind| Report {
            kind,
            is_tool_call: self.hook_event_name.starts_with("PostToolUse"),
            is_about_plan: false,
            may_be_unknown: false,
            is_folder_uncertain: false,
            session: self.session_id,
            folder: self.cwd,
            // Only Claude Code was seen to tell these, so they are in its own file.
            title: None,
            start: None,
        })
    }

    pub fn kind(&self) -> Option<Kind> {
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
