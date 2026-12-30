//! Claude Code.

use std::env;

use serde::Deserialize;
use serde::de::IgnoredAny;

use super::{Adapter, PaneOf, Report, Settings, entry, only_removes};
use crate::entries::{Change, Entry, Layout};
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
        layout: Layout::Grouped,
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

/// The only fields Buddy reads.
#[derive(Deserialize)]
struct Payload {
    hook_event_name: String,
    session_id: String,
    cwd: Option<String>,
    notification_type: Option<String>,
    /// Only Copilot sends it.
    timestamp: Option<IgnoredAny>,
}

/// Read apart from the rest, and only from a prompt. Anybody may give a session its title, also a script that cuts it in
/// the middle of a character, and one that cannot be read must not cost the event.
#[derive(Deserialize)]
struct Titled {
    session_title: Option<String>,
}

/// What the user calls the session. Claude Code itself leaves out a title that it made up, but not that of a branch.
fn title(input: &[u8]) -> Option<String> {
    let titled: Titled = serde_json::from_slice(input).ok()?;
    let title = titled.session_title.filter(|title| !is_of_a_branch(title));
    Some(title.unwrap_or_default())
}

/// Whether it is the title that `/branch` gives a session without a name: the first prompt, and then `(Branch)` or
/// `(Branch 2)`. Buddy keeps nothing of a prompt.
fn is_of_a_branch(title: &str) -> bool {
    let number = title
        .strip_suffix(')')
        .and_then(|title| title.rsplit_once(" (Branch"))
        .map(|(_, number)| number.strip_prefix(' ').unwrap_or(number));
    number.is_some_and(|number| number.bytes().all(|b| b.is_ascii_digit()))
}

fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    // A session of Copilot is none of Claude Code. Its own entries tell about it.
    if payload.timestamp.is_some() && env::var_os(OF_COPILOT).is_some() {
        return Ok(None);
    }
    Ok(payload.kind().map(|kind| Report {
        kind,
        is_tool_call: payload.hook_event_name.starts_with("PostToolUse"),
        is_about_plan: false,
        may_be_unknown: false,
        // Of the events Buddy asks for, only this one has the title. Without one, the session has no name.
        title: (payload.hook_event_name == "UserPromptSubmit")
            .then(|| title(input))
            .flatten(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_that_repeats_the_first_prompt_is_no_name() {
        for (title, is_it) in [
            // As recorded from Claude Code 2.1.358.
            ("the very first prompt (Branch)", true),
            ("the very first prompt (Branch 2)", true),
            ("the very first prompt (Branch 13)", true),
            ("login", false),
            ("(Branch)", false),
            ("login (Branch of main)", false),
            ("login (Branch) again", false),
        ] {
            assert_eq!(is_of_a_branch(title), is_it, "{title}");
        }
    }
}
