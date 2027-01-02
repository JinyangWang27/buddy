//! Hermes Agent, of Nous Research.

mod seat;

use serde::Deserialize;
use uuid::Uuid;

use super::document::Format;
use super::entries::{Entry, Layout, NotEvents};
use super::{Adapter, NotOnWindows, PaneOf, Report, Settings, entry, only_removes};
use crate::events::Kind;
use seat::Seat;

#[cfg(test)]
pub use seat::LONGEST_AT_PROMPT;

/// The tool with which Hermes asks the user something. It returns once the user has answered.
const QUESTION: &str = "clarify";

/// Where the user sits at this computer: the terminal, with one interface or the other, the desktop app, and an editor.
/// The others are chat apps, scheduled jobs and subagents.
const TERMINAL: [&str; 2] = ["cli", "tui"];
const APPS: [&str; 2] = ["desktop", "acp"];

pub const ADAPTER: Adapter = Adapter {
    name: "hermes",
    title: "Hermes Agent",
    read,
    tells_when_it_waits: true,
    is_recorded: true,
    // Hermes 1.1 runs its hooks in a process that all terminals share.
    pane: PaneOf::Search(seat::find),
    settings: Settings {
        variable: Some("HERMES_HOME"),
        knows_tilde: false,
        folder: ".hermes",
        file: "config.yaml",
        format: Format::Yaml,
        layout: Layout::Plain,
        // Its own settings, such as `output_spill`. Each version has more of them.
        not_events: NotEvents::Any,
        entries: &[
            entry("pre_llm_call"),
            entry("post_tool_call"),
            entry("pre_approval_request"),
            entry("post_approval_response"),
            Entry {
                matcher: Some(QUESTION),
                ..entry("pre_tool_call")
            },
            entry("on_session_end"),
            entry("on_session_finalize"),
        ],
        not_on_windows: Some(NotOnWindows::Untried),
        cautions: |_, _| Vec::new(),
        reminder: Some(
            "Buddy cannot see whether you allowed these hooks in Hermes. If no events arrive, `hermes hooks list` \
             tells.",
        ),
        next_steps: |changes| {
            if only_removes(changes) {
                return vec!["Restart Hermes, because it reads its hooks when it starts."];
            }
            vec![
                "Now start `hermes` in a terminal. It asks once about each of these entries: answer y.",
                "Then restart whatever else of Hermes is open, such as its app. Hooks that you have not allowed yet \
                 are left out there without a word.",
            ]
        },
    },
};

/// The only fields Buddy reads.
#[derive(Deserialize)]
struct Payload {
    hook_event_name: String,
    /// Before Hermes 1.1, empty if the event is about an approval.
    session_id: String,
    /// Since Hermes 1.1, that of the process which runs the hooks, and not of the session.
    cwd: Option<String>,
    /// Only compared with the one tool that asks the user something.
    tool_name: Option<String>,
    extra: Extra,
}

#[derive(Deserialize)]
struct Extra {
    /// The ID of the session, that of a task and one of its own, with colons between them.
    turn_id: Option<String>,
    platform: Option<String>,
    /// Who decides about an approval.
    surface: Option<String>,
    interrupted: Option<bool>,
    is_first_turn: Option<bool>,
}

fn read(input: &[u8]) -> serde_json::Result<Option<Report>> {
    let payload: Payload = serde_json::from_slice(input)?;
    if payload.is_of_nobody() {
        return Ok(None);
    }
    let Some((kind, session)) = payload.kind().zip(payload.session()) else {
        return Ok(None);
    };
    let seat = payload.seat(&session);
    let is_script = seat == Some(Seat::Nowhere);
    let folder = match seat {
        None => payload.cwd,
        Some(Seat::In(folder)) => Some(folder.to_string_lossy().into_owned()),
        Some(Seat::Unclear | Seat::Nowhere) => None,
    };
    let event = payload.hook_event_name;
    Ok(Some(Report {
        session,
        kind,
        folder,
        title: None,
        start: None,
        is_tool_call: ["post_tool_call", "post_approval_response"].contains(&&*event),
        is_about_plan: false,
        // What tells of a tool or an approval does not say where the user is. So the rest counts if a prompt was
        // recorded.
        may_be_unknown: event != "pre_llm_call" || is_script,
        is_folder_uncertain: seat::is_apart(),
    }))
}

impl Payload {
    /// Whether nobody asked for the turn. After some turns, Hermes goes over the conversation once more to learn from it,
    /// as the same session. Only the task has an ID of its own then, a random one. In a session of an editor, that of
    /// the user is random too, but the same as that of the session. A script that asks once has no task either.
    ///
    /// That is so up to version 0.19. In 1.1 no hook runs for the first, and for a script, `seat` finds no terminal.
    fn is_of_nobody(&self) -> bool {
        let mut ids = self.extra.turn_id.as_deref().unwrap_or_default().split(':');
        let (session, task) = (ids.next(), ids.next());
        task != session && task.is_some_and(|task| Uuid::parse_str(task).is_ok())
    }

    fn kind(&self) -> Option<Kind> {
        match self.hook_event_name.as_str() {
            "pre_llm_call" if self.is_at(&TERMINAL) || self.is_at(&APPS) => Some(Kind::Working),
            "post_tool_call" => Some(Kind::Working),
            // Here a model decides, and nobody waits.
            "pre_approval_request" | "post_approval_response"
                if self.extra.surface.as_deref() == Some("smart") =>
            {
                None
            }
            "pre_approval_request" => Some(Kind::NeedsYou),
            // Also after a refusal, and once Hermes gives up waiting. The turn goes on.
            "post_approval_response" => Some(Kind::Working),
            "pre_tool_call" if self.tool_name.as_deref() == Some(QUESTION) => Some(Kind::NeedsYou),
            // It comes at the end of each turn, not of the session. If the user stopped the turn, there is no news.
            "on_session_end" if self.extra.interrupted == Some(true) => Some(Kind::Ended),
            "on_session_end" => Some(Kind::Finished),
            "on_session_finalize" => Some(Kind::Ended),
            _ => None,
        }
    }

    /// Where the session is, if the process that runs this hook is elsewhere. `None` if it is right there.
    fn seat(&self, session: &str) -> Option<Seat> {
        if !seat::is_apart() {
            return None;
        }
        // What comes after a prompt counts only for a session on record, which has its project there.
        let is_prompt = self.hook_event_name == "pre_llm_call";
        Some(if is_prompt && self.is_at(&TERMINAL) {
            seat::of(session, self.extra.is_first_turn == Some(true))
        } else {
            Seat::Unclear
        })
    }

    fn is_at(&self, places: &[&str]) -> bool {
        let platform = self.extra.platform.as_deref();
        platform.is_some_and(|platform| places.contains(&platform))
    }

    /// The turn comes first. Its session keeps the ID, also if Hermes gives it another one in the middle of the turn,
    /// to shorten a long conversation. Version 1.1 no longer does.
    fn session(&self) -> Option<String> {
        let turn = self.extra.turn_id.as_deref();
        let of_turn = turn.and_then(|turn| turn.split(':').next());
        [of_turn, Some(&self.session_id)]
            .into_iter()
            .flatten()
            .find(|id| !id.is_empty())
            .map(String::from)
    }
}
