//! Turns one hook payload from an agent host into at most one event.

use std::env;
use std::error::Error;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::codex::{self, Found};
use crate::events::{Event, Kind, SCHEMA, work_is_news};
use crate::pane::{Pane, WORKSPACE};
use crate::store::{self, KnownPane, Store};
use crate::{strip, sync};

/// How long a hook waits for its turn to record the pane, each time. The event is written by then. Hooks that
/// run at once queue up, and each needs a few milliseconds, or some ten on a slow machine. The agent waits for
/// the hook, so this must end. A Codex hook may wait twice and search for a second, and has to stay below the
/// timeout in its entry, which is five seconds, or three for hooks that need no search.
const PATIENCE: Duration = Duration::from_secs(1);

/// The only fields Buddy reads. Prompts, messages and tool input are never kept.
#[derive(Deserialize)]
struct Payload {
    hook_event_name: String,
    session_id: String,
    cwd: Option<String>,
    /// Only Claude Code sends it.
    notification_type: Option<String>,
    /// Only compared with the one tool that asks the user something.
    tool_name: Option<String>,
}

/// An agent program that runs `buddy hook`.
#[derive(Clone, Copy)]
enum Host {
    Claude,
    Codex,
}

impl Host {
    fn from_name(name: &str) -> Option<Self> {
        [Self::Claude, Self::Codex]
            .into_iter()
            .find(|host| host.name() == name)
    }

    /// Part of a session's identity, in the log and in the pane record.
    fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }

    fn kind(self, payload: &Payload) -> Option<Kind> {
        match self {
            Self::Claude => payload.claude_kind(),
            Self::Codex => payload.codex_kind(),
        }
    }
}

impl Payload {
    fn claude_kind(&self) -> Option<Kind> {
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

    fn codex_kind(&self) -> Option<Kind> {
        match self.hook_event_name.as_str() {
            "UserPromptSubmit" | "PostToolUse" => Some(Kind::Working),
            "PermissionRequest" => Some(Kind::NeedsYou),
            // Codex waits for the answers before this tool returns.
            "PreToolUse" if self.tool_name.as_deref() == Some("request_user_input") => {
                Some(Kind::NeedsYou)
            }
            "Stop" => Some(Kind::Finished),
            // The user stopped the turn, so it neither works nor waits, and there is no news to read.
            "Interrupt" | "SessionEnd" => Some(Kind::Ended),
            _ => None,
        }
    }

    fn is_tool_call(&self) -> bool {
        self.hook_event_name.starts_with("PostToolUse")
    }

    /// The last part of the working directory. The rest of the path stays on the device.
    fn project(&self) -> String {
        self.cwd
            .as_deref()
            .and_then(|cwd| Path::new(cwd).file_name())
            .map_or("unknown".into(), |name| name.to_string_lossy().into_owned())
    }
}

/// Never fails and never writes to stdout, because the host reacts to both.
pub fn run(host: Option<&str>) {
    if let Err(e) = record(host) {
        let _ = writeln!(io::stderr(), "buddy hook: {e}");
    }
}

fn record(host: Option<&str>) -> Result<(), Box<dyn Error>> {
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input)?;
    let name = host.unwrap_or_default();
    let host = Host::from_name(name)
        .ok_or_else(|| format!("unknown host {name:?}, expected claude or codex"))?;
    let payload: Payload = serde_json::from_slice(&input)?;
    let Some(kind) = host.kind(&payload) else {
        return Ok(());
    };
    let store = Store::from_env().ok_or("no home directory")?;
    let device = store.device()?;
    let now = store::now();
    if payload.is_tool_call() {
        let last = store.last_state(&device, host.name(), &payload.session_id);
        if !work_is_news(last.as_ref(), now) {
            return Ok(());
        }
    }
    let is_over = kind == Kind::Ended;
    let mut found = Pane::from_env().map(|pane| Found {
        known: KnownPane::certain(pane),
        workspace: env::var(WORKSPACE).ok(),
    });
    // The event comes first and waits for nothing about the pane. Its place in the log also decides which of
    // several hooks of the session has the last word about the pane, so no hook can bring back an older one,
    // however long it waits for the record.
    let event = Event {
        schema: SCHEMA,
        id: store::new_id(),
        device_label: store.device_name(&device),
        device,
        at: now,
        host: host.name().into(),
        project: payload.project(),
        session: payload.session_id,
        kind,
    };
    store.append(&event)?;
    sync::request(&store);
    // Codex needs a look at the processes to know its pane, which takes time. Until then no pane is on record,
    // only the ID of this search. What it finds counts only if no later hook has decided about the session.
    // An ended session needs no pane.
    let mut search = None;
    let is_recorded = match host {
        Host::Claude => {
            let pane = found.as_ref().map(|found| found.known.pane.clone());
            store.record_pane(&event, pane, PATIENCE)?
        }
        Host::Codex if is_over => store.record_pane(&event, None, PATIENCE)?,
        Host::Codex => {
            let id = search.insert(store::new_id());
            store.begin_search(&event, id, PATIENCE)?
        }
    };
    // A later hook of the session sees to the pane and the strip.
    if !is_recorded {
        return Ok(());
    }
    if let Some(id) = search {
        let (name, session) = (host.name(), event.session.as_str());
        let cwd = payload.cwd.as_deref().map(Path::new);
        found = codex::find(found, cwd);
        // The hook that ended the session may still wait for the record, or have given up.
        let last = store.last_state(&event.device, name, session);
        if last.is_some_and(|last| last.kind == Kind::Ended) {
            found = None;
        }
        let is_recorded = match &found {
            Some(found) => store.end_search(name, session, &id, found.known.clone(), PATIENCE)?,
            None => store
                .cancel_search(name, session, &id, PATIENCE)
                .map(|()| false)?,
        };
        if !is_recorded {
            return Ok(());
        }
    }
    // A strip that does not find the session on record would close again.
    if let Some(found) = found.filter(|_| !is_over) {
        strip::request(&store, &found.known.pane, found.workspace.as_deref());
    }
    Ok(())
}
