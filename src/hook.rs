//! Turns one hook payload from an agent host into at most one event.

use std::error::Error;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

use crate::agent::{Agent, PaneOf, Report};
use crate::base::names::new_id;
use crate::base::time;
use crate::events::{Event, Kind, SCHEMA, work_is_news};
use crate::store::{KnownPane, Store};
use crate::sync;
use crate::terminal;

/// How long a hook waits for its turn to record the pane, each time, and for that to record the name of the session or
/// that a plan waits. Except for the plan, the event is written by then. Hooks that run at once queue up, and each
/// needs a few milliseconds, or some ten on a slow machine. The agent waits for the hook, so this must end. A Codex
/// hook may wait twice, search for a second and, on macOS, look for its app for another. A Claude Code hook may wait
/// twice at a prompt, and one of Copilot at a plan, and look for its app. It has to stay below the timeout in its
/// entry, which is five seconds, or three for hooks that need neither.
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
    let now = time::now();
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
    // The agent runs other tools at the same time as it shows a plan. Neither their end nor their own question is news
    // then: the session waits already, and only the plan's own answer may end that.
    // shortcut: a plan goes unnoticed if others wrote 64 KB to the log since, or if it came between this look and the
    // event below. Looking at all of the log, under a lock, would mend both, if it is ever seen.
    if (report.is_tool_call || kind == Kind::NeedsYou)
        && !report.is_about_plan
        && store
            .last_state(&device, agent.name, &session)
            .is_some_and(|last| last.kind == Kind::NeedsYou && store.is_waiting_plan(&last.id))
    {
        return Ok(());
    }
    let is_over = kind == Kind::Ended;
    let id = new_id();
    // Before the event, so that the hook of another tool, which can run right now, never finds the event alone.
    if report.is_about_plan
        && kind == Kind::NeedsYou
        && let Err(e) = store.record_waiting_plan(&id, PATIENCE)
    {
        tell(&e);
    }
    // The event comes next and waits for nothing about the pane. Its place in the log also decides which of
    // several hooks of the session has the last word about the pane, so no hook can bring back an older one,
    // however long it waits for the record.
    let event = Event {
        schema: SCHEMA,
        id,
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
    let pane = terminal::own(is_over);
    // Some agents need a look at the processes to know the pane, which takes time. Until then no pane is on record,
    // only the ID of this search. What it finds counts only if no later hook has decided about the session.
    // An ended session needs no pane.
    match agent.pane {
        PaneOf::Hook => {
            store.record_pane(&written, pane, PATIENCE)?;
        }
        PaneOf::Search(_) if is_over => {
            store.record_pane(&written, None, PATIENCE)?;
        }
        PaneOf::Search(find) => {
            let search = new_id();
            // Else a later hook of the session sees to the pane.
            if store.begin_search(&written, &search, PATIENCE)? {
                let found = find(pane.map(KnownPane::certain), folder);
                store.end_search(&written, &search, found, PATIENCE)?;
            }
        }
    }
    Ok(())
}

/// The last part of the working directory. The rest of the path stays on the device.
fn project(folder: Option<&Path>) -> String {
    folder
        .and_then(Path::file_name)
        .map_or("unknown".into(), |name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use clap::ValueEnum;
    use serde_json::json;

    use crate::agent::LONGEST_SEARCH;
    use crate::store::LONGEST_APPEND;
    use crate::terminal::LONGEST_LOOK;

    use super::*;

    /// Everything a hook can wait for, in its order.
    fn longest(report: &Report, pane: &PaneOf) -> Duration {
        let is_over = report.kind == Kind::Ended;
        let waits_for_plan = report.is_about_plan && report.kind == Kind::NeedsYou;
        let waits = [
            (waits_for_plan, PATIENCE),
            (true, LONGEST_APPEND),
            (report.title.is_some(), PATIENCE),
            (!is_over, LONGEST_LOOK),
            // The pane, or that a search for it begins.
            (true, PATIENCE),
            // The search, and what it found.
            (
                matches!(pane, PaneOf::Search(_)) && !is_over,
                LONGEST_SEARCH + PATIENCE,
            ),
        ];
        waits
            .iter()
            .filter(|(is_there, _)| *is_there)
            .map(|(_, wait)| *wait)
            .sum()
    }

    /// The agent stops a hook after that, and what it had not recorded yet is lost.
    #[test]
    fn the_waits_of_a_hook_end_before_the_timeout_of_its_entry() {
        for agent in Agent::value_variants() {
            let adapter = agent.adapter();
            for entry in adapter.settings.entries {
                // The matcher of a tool is its name, and that of a notification a list of types.
                let about = entry.matcher.unwrap_or("Bash");
                let payload = json!({
                    "hook_event_name": entry.event,
                    "session_id": "s1",
                    "session_title": "a name",
                    "cwd": "/a/web",
                    "tool_name": about.trim_start_matches('^').trim_end_matches('$'),
                    "notification_type": about.split('|').next(),
                });
                let what = format!("{} {}", adapter.name, entry.event);
                let report = (adapter.read)(payload.to_string().as_bytes()).unwrap();
                let report = report.unwrap_or_else(|| panic!("{what} records nothing"));
                let timeout = match entry.timeout {
                    Some(seconds) => Duration::from_secs(seconds.into()),
                    None => {
                        assert_eq!(what, "claude SessionEnd", "how long does it get?");
                        Duration::from_millis(1500)
                    }
                };
                let longest = longest(&report, &adapter.pane);
                assert!(longest < timeout, "{what}: {longest:?} of {timeout:?}");
            }
        }
    }
}
