//! What Buddy records when an agent reports something, and in what order.
//!
//! The order is: that a plan waits, the event, the request for a sync, the name of the session, its folder, and its pane.
//! The event comes before everything that may take time, but for the plan. Nothing about the name or the folder costs the
//! event or the pane.

use std::error::Error;
use std::io;
use std::path::Path;
use std::time::Duration;

use crate::base::names::new_id;
use crate::base::time;
use crate::events::{Event, Kind, SCHEMA, work_is_news};
use crate::store::{KnownPane, Store};
use crate::sync;
use crate::terminal;

use super::{Adapter, PaneOf, Report};

/// How long a hook waits for its turn to record the pane, each time, and for that to record the name of the session or
/// that a plan waits. Except for the plan, the event is written by then. Hooks that run at once queue up, and each
/// needs a few milliseconds, or some ten on a slow machine. The agent waits for the hook, so this must end. A Codex
/// hook may wait twice, search for a second and, on macOS, look for its app for another. A Claude Code hook may wait
/// twice, or three times at a prompt, and one of Copilot twice at a plan, and look for its app. It has to stay below the
/// timeout in its entry, which is five seconds, or three for hooks that need neither.
const PATIENCE: Duration = Duration::from_secs(1);

/// Records at most one event, and what belongs to it. `tell` gets what went wrong without ending this.
pub fn record(
    store: &Store,
    agent: &Adapter,
    report: Report,
    tell: impl Fn(&dyn Error),
) -> io::Result<()> {
    let (session, kind) = (&report.session, &report.kind);
    let device = store.device()?;
    let now = time::now();
    // Without a recent state the work is news. But only all of the log can tell that nobody knows the session, or which
    // project it is about.
    let last = if report.may_be_unknown || report.folder.is_none() || report.is_folder_uncertain {
        store.last_state_ever(&device, agent.name, session)
    } else if report.is_tool_call {
        store.last_state(&device, agent.name, session)
    } else {
        None
    };
    let is_open = last.as_ref().is_some_and(|last| last.kind != Kind::Ended);
    let is_unknown = report.may_be_unknown && !is_open;
    if is_unknown || report.is_tool_call && !work_is_news(last.as_ref(), now) {
        return Ok(());
    }
    // The agent runs other tools at the same time as it shows a plan. Neither their end nor their own question is news
    // then: the session waits already, and only the plan's own answer may end that.
    // shortcut: a plan goes unnoticed if others wrote 64 KB to the log since, as `buddy tokens on` can for the days of a
    // month, or if it came between this look and the
    // event below. Looking at all of the log, under a lock, would mend both, if it is ever seen.
    if (report.is_tool_call || *kind == Kind::NeedsYou)
        && !report.is_about_plan
        && store
            .last_state(&device, agent.name, session)
            .is_some_and(|last| last.kind == Kind::NeedsYou && store.is_waiting_plan(&last.id))
    {
        return Ok(());
    }
    let is_over = *kind == Kind::Ended;
    let id = new_id();
    // Before the event, so that the hook of another tool, which can run right now, never finds the event alone.
    if report.is_about_plan
        && *kind == Kind::NeedsYou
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
        project: project(&report, last),
        session: session.clone(),
        kind: kind.clone(),
    };
    let written = store.append(&event)?;
    sync::request(store);
    // Not in the event, which leaves the device. Without the name, the session still has a pane.
    if let Some(title) = &report.title
        && let Err(e) = store.record_session_name(&event, title, PATIENCE)
    {
        tell(&e);
    }
    // The same of the folder. Of a session that has ended, nobody asks for it.
    if let Some(start) = report.start.as_ref().filter(|_| !is_over)
        && let Err(e) =
            store.record_session_folder(&event, &start.folder, start.is_certain, PATIENCE)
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
                let found = find(pane.map(KnownPane::certain), &report);
                store.end_search(&written, &search, found, PATIENCE)?;
            }
        }
    }
    Ok(())
}

/// The project of a session whose folder nobody knows.
const UNKNOWN: &str = "unknown";

/// The last part of the working directory. The rest of the path stays on the device. If the agent does not tell it, or not
/// for sure, the project is that of the last event of the session.
fn project(report: &Report, last: Option<Event>) -> String {
    let folder = report.folder.as_deref();
    let known = last
        .filter(|last| (folder.is_none() || report.is_folder_uncertain) && last.project != UNKNOWN);
    if let Some(known) = known {
        return known.project;
    }
    folder
        .and_then(|folder| Path::new(folder).file_name())
        .map_or(UNKNOWN.into(), |name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use clap::ValueEnum;
    use serde_json::json;

    use crate::store::LONGEST_APPEND;
    use crate::terminal::LONGEST_LOOK;

    use super::super::Agent;
    use super::super::hermes::LONGEST_AT_PROMPT;
    use super::super::processes::LONGEST_SEARCH;
    use super::*;

    /// Everything a hook can wait for, in its order.
    fn longest(report: &Report, pane: &PaneOf) -> Duration {
        let is_over = report.kind == Kind::Ended;
        let waits_for_plan = report.is_about_plan && report.kind == Kind::NeedsYou;
        let waits = [
            (waits_for_plan, PATIENCE),
            (true, LONGEST_APPEND),
            (report.title.is_some(), PATIENCE),
            (report.start.is_some() && !is_over, PATIENCE),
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
                    // What Hermes tells beside that.
                    "extra": {"platform": "cli"},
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
                let mut longest = longest(&report, &adapter.pane);
                // Hermes looks for the terminal before there is a report.
                if what == "hermes pre_llm_call" {
                    longest += LONGEST_AT_PROMPT;
                }
                assert!(longest < timeout, "{what}: {longest:?} of {timeout:?}");
            }
        }
    }
}
