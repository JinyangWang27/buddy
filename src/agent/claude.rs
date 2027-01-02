//! Claude Code.

use std::env;
use std::path::Path;

use serde::Deserialize;

use super::document::Format;
use super::entries::{Change, Entry, Layout, NotEvents};
use super::like_claude::Payload;
use super::{Adapter, PaneOf, Report, Settings, Start, entry, only_removes};

pub const ADAPTER: Adapter = Adapter {
    name: "claude",
    title: "Claude Code",
    read,
    tells_when_it_waits: true,
    is_recorded: true,
    pane: PaneOf::Hook,
    settings: Settings {
        variable: Some("CLAUDE_CONFIG_DIR"),
        knows_tilde: false,
        folder: ".claude",
        file: "settings.json",
        format: Format::Json,
        layout: Layout::Grouped,
        not_events: NotEvents::These(&[]),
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

/// Claude Code sets it for its hooks: the directory the session started in. `cwd` follows the session instead.
const PROJECT: &str = "CLAUDE_PROJECT_DIR";

fn start(working: Option<&str>) -> Option<Start> {
    let start = |folder: String, is_certain| Start { folder, is_certain };
    let project = env::var(PROJECT).ok();
    let project = project.filter(|folder| Path::new(folder).is_absolute());
    let project = project.map(|folder| start(folder, true));
    project.or_else(|| working.map(|folder| start(folder.into(), false)))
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
    let of_prompt = payload.hook_event_name == "UserPromptSubmit";
    Ok(payload.report().map(|report| Report {
        // Of the events Buddy asks for, only this one has the title. Without one, the session has no name.
        title: of_prompt.then(|| title(input)).flatten(),
        start: start(report.folder.as_deref()),
        ..report
    }))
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
