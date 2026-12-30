//! Turns one hook payload from an agent host into at most one event.

use std::env;
use std::error::Error;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

use crate::agent::{Agent, Found, PaneOf, Report};
use crate::events::{Event, Kind, SCHEMA, work_is_news};
use crate::pane::{Pane, WORKSPACE};
use crate::store::{self, KnownPane, Store};
use crate::{strip, sync};

/// How long a hook waits for its turn to record the pane, each time, and for that to record the name of the session.
/// The event is written by then. Hooks that run at once queue up, and each needs a few milliseconds, or some ten on a
/// slow machine. The agent waits for the hook, so this must end. A Codex hook may wait twice, search for a second and,
/// on macOS, look for its app for another. A Claude Code hook may wait twice at a prompt, and look for its app. It has
/// to stay below the timeout in its entry, which is five seconds, or three for hooks that need neither.
const PATIENCE: Duration = Duration::from_secs(1);

/// Never fails and never writes to stdout, because the host reacts to both.
pub fn run(agent: Option<&str>) {
    if let Err(e) = record(agent) {
        tell(&*e);
    }
}

fn tell(e: &dyn Error) {
    let _ = writeln!(io::stderr(), "buddy hook: {e}");
}

fn record(agent: Option<&str>) -> Result<(), Box<dyn Error>> {
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input)?;
    let name = agent.unwrap_or_default();
    let agent = Agent::from_name(name)
        .ok_or_else(|| format!("unknown host {name:?}, expected {}", Agent::names()))?
        .adapter();
    let Some(report) = (agent.read)(&input)? else {
        return Ok(());
    };
    let Report { session, kind, .. } = report;
    let folder = report.folder.as_deref().map(Path::new);
    let store = Store::open()?;
    let device = store.device()?;
    let now = store::now();
    if report.is_tool_call || report.may_be_unknown {
        // Without a recent state the work is news, but only all of the log can tell that nobody knows the session.
        let last = if report.may_be_unknown {
            store.last_state_ever(&device, agent.name, &session)
        } else {
            store.last_state(&device, agent.name, &session)
        };
        let is_open = last.as_ref().is_some_and(|last| last.kind != Kind::Ended);
        let is_unknown = report.may_be_unknown && !is_open;
        if is_unknown || report.is_tool_call && !work_is_news(last.as_ref(), now) {
            return Ok(());
        }
    }
    let is_over = kind == Kind::Ended;
    // The event comes first and waits for nothing about the pane. Its place in the log also decides which of
    // several hooks of the session has the last word about the pane, so no hook can bring back an older one,
    // however long it waits for the record.
    let event = Event {
        schema: SCHEMA,
        id: store::new_id(),
        device_label: store.device_name(&device),
        device,
        at: now,
        host: agent.name.into(),
        project: project(folder),
        session,
        kind,
    };
    let written = store.append(&event)?;
    sync::request(&store);
    // Not in the event, which leaves the device. Without the name, the session still has a pane.
    if let Some(title) = report.title
        && let Err(e) = store.record_session_name(&event, &title, PATIENCE)
    {
        tell(&e);
    }
    let pane = Pane::from_env();
    // Not in `from_env`, since it leaves the console of this process. Claude Code gives the last hook little time.
    #[cfg(windows)]
    let pane = pane.or_else(|| (!is_over).then(crate::console::own)?);
    // Not in `from_env` either, which a strip asks too: it takes a look at the processes.
    #[cfg(target_os = "macos")]
    let pane = pane.or_else(|| (!is_over).then(crate::app::own)?);
    let mut found = pane.map(|pane| Found {
        known: KnownPane::certain(pane),
        workspace: env::var(WORKSPACE).ok(),
    });
    // Some agents need a look at the processes to know the pane, which takes time. Until then no pane is on record,
    // only the ID of this search. What it finds counts only if no later hook has decided about the session.
    // An ended session needs no pane.
    let mut search = None;
    let is_recorded = match agent.pane {
        PaneOf::Hook => {
            let pane = found.as_ref().map(|found| found.known.pane.clone());
            store.record_pane(&written, pane, PATIENCE)?
        }
        PaneOf::Search(_) if is_over => store.record_pane(&written, None, PATIENCE)?,
        PaneOf::Search(find) => {
            let (id, _) = search.insert((store::new_id(), find));
            store.begin_search(&written, id, PATIENCE)?
        }
    };
    // A later hook of the session sees to the pane and the strip.
    if !is_recorded {
        return Ok(());
    }
    if let Some((id, find)) = search {
        found = find(found, folder);
        let known = found.as_ref().map(|found| found.known.clone());
        let is_recorded = store.end_search(&written, &id, known, PATIENCE)?;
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

/// The last part of the working directory. The rest of the path stays on the device.
fn project(folder: Option<&Path>) -> String {
    folder
        .and_then(Path::file_name)
        .map_or("unknown".into(), |name| name.to_string_lossy().into_owned())
}
