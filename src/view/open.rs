//! Opens the next bottle and finds its session's pane, or opens all finished ones. `buddy watch` and `buddy open` share
//! this.

use std::io::{self, ErrorKind, Write};
use std::ops::Not;
use std::process;

use serde::Serialize;

use crate::agent::Agent;
use crate::base::background::cancelled_by_signals;
use crate::base::names::{is_id, new_id};
use crate::base::time;
use crate::companion::progression::earned_by_opening;
use crate::events::{Event, Kind, Logs, Next, Notes, SCHEMA, State};
use crate::store::{self, Reader, Store};
use crate::sync;
use crate::terminal::{self, Pane};

use super::session::state_for;

/// Version of the answer. A reader refuses one it does not know.
const VERSION: u32 = 1;

/// The event whose text to show, and where its session lives.
pub struct Opened {
    pub event: Event,
    /// Its text from complete to shortest.
    pub lines: Vec<String>,
    /// The notes that show with it, the oldest first.
    pub notes: Vec<String>,
    /// Whether this opened a bottle. Otherwise the session still waits after its bottle was opened.
    pub is_new: bool,
    pub place: Place,
}

pub enum Place {
    /// Another device wrote the event.
    Elsewhere,
    /// The session is on this device, in a terminal Buddy does not know.
    Unknown,
    Pane {
        pane: Pane,
        /// Whether it was found by the session's working directory and could be another session's.
        inferred: bool,
    },
}

/// Opens the bottle that `next` names. For a session that only waits, it records nothing. `logs` tell which notes have
/// ended.
pub fn open(
    store: &Store,
    logs: &Logs,
    next: Option<Next>,
    now: u64,
) -> io::Result<Option<Opened>> {
    let (event, is_new) = match next {
        Some(Next::Bottle(bottle)) => {
            record(store, &[bottle], now)?;
            (bottle, true)
        }
        Some(Next::Waiting(event)) => (event, false),
        None => return Ok(None),
    };
    let own = store.own_device();
    Ok(Some(Opened {
        event: event.clone(),
        lines: event.lines(now, own.as_ref()),
        notes: own.map_or_else(Vec::new, |own| {
            Notes::fold(store.session_notes(), logs, &own.id).with_bottle(event, now)
        }),
        is_new,
        place: place(store, event),
    }))
}

/// Opens every finished bottle and goes nowhere. Those that wait for the user stay, so that none of them is missed.
/// Returns those it opened.
pub fn open_finished<'a>(store: &Store, state: &'a State, now: u64) -> io::Result<Vec<&'a Event>> {
    let bottles = state.finished_bottles(now);
    if !bottles.is_empty() {
        record(store, &bottles, now)?;
    }
    Ok(bottles)
}

/// Writes an event for each of these bottles, all at once, and asks for one sync.
fn record(store: &Store, bottles: &[&Event], now: u64) -> io::Result<()> {
    let device = store.device()?;
    let device_label = store.device_name(&device);
    let opened = |bottle: &&Event| Event {
        schema: SCHEMA,
        id: new_id(),
        device: device.clone(),
        device_label: device_label.clone(),
        at: now,
        host: bottle.host.clone(),
        session: bottle.session.clone(),
        project: bottle.project.clone(),
        kind: Kind::Opened {
            bottle: bottle.id.clone(),
        },
    };
    let events: Vec<Event> = bottles.iter().map(opened).collect();
    store.append_all(&device, &events)?;
    sync::request(store);
    Ok(())
}

/// Events may come from other devices. Nothing in them reaches a command, they only select one of the
/// panes this device recorded itself.
fn place(store: &Store, event: &Event) -> Place {
    if !is_local(store, event) {
        return Place::Elsewhere;
    }
    store
        .pane(&event.host, &event.session)
        .map_or(Place::Unknown, |known| Place::Pane {
            pane: known.pane,
            inferred: known.inferred,
        })
}

fn is_local(store: &Store, event: &Event) -> bool {
    store.device().is_ok_and(|device| device == event.device)
}

#[derive(Serialize)]
struct Line {
    v: u32,
    #[serde(flatten)]
    answer: Answer,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Answer {
    /// A bottle was opened.
    Opened(Shown),
    /// This session still waits after its bottle was opened. No bottle was left, or `--id` named it.
    Waiting(Shown),
    Nothing {
        working: usize,
    },
    /// Only with `--finished`.
    OpenedFinished {
        /// How many bottles. It can be none.
        opened: usize,
        /// Sessions that still wait.
        waiting: usize,
        /// What they earned together. Left out if that is nothing.
        #[serde(skip_serializing_if = "is_nothing")]
        xp: u64,
    },
}

#[derive(Serialize)]
struct Shown {
    /// For `--after`. Left out if it has another shape than the IDs Buddy makes.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    /// The text from complete to shortest.
    lines: Vec<String>,
    /// The notes of the session that show with it, the oldest first. Left out if there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
    jump: Jump,
    /// Where the pane is, if it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    terminal: Option<&'static str>,
    /// Whether the pane was found by the session's working directory and could be another session's.
    #[serde(skip_serializing_if = "Not::not")]
    inferred: bool,
    /// Whether the terminal's app came to the front. Only with `--raise` and a known pane or app.
    #[serde(skip_serializing_if = "Option::is_none")]
    raised: Option<bool>,
    /// The name of the app the session runs in, if that is all Buddy knows. Then the user looks for it there.
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<String>,
    /// What this opening earned. Left out if that is nothing.
    #[serde(skip_serializing_if = "is_nothing")]
    xp: u64,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "`serde` calls it so")]
fn is_nothing(xp: &u64) -> bool {
    *xp == 0
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Jump {
    Done,
    Failed,
    /// It is the session the command was called from.
    Here,
    Elsewhere,
    Unknown,
}

/// Does what Enter does in `buddy watch`, once, and writes one JSON object about it.
pub fn run(from: Option<&str>, after: Option<&str>, id: Option<&str>, raise: bool) {
    tell(answer(from, after, id, raise));
}

/// Does what `A` does in `buddy watch`, and writes one JSON object about it.
pub fn run_finished(from: Option<&str>) {
    tell(answer_finished(from));
}

fn tell(answer: io::Result<Answer>) {
    let result = answer.and_then(|answer| {
        let mut line = serde_json::to_vec(&Line { v: VERSION, answer })?;
        line.push(b'\n');
        io::stdout().write_all(&line)
    });
    match result {
        // The reader left early, which is fine.
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            let _ = writeln!(io::stderr(), "buddy open: {e}");
            process::exit(1);
        }
        _ => {}
    }
}

fn answer_finished(from: Option<&str>) -> io::Result<Answer> {
    let Some((store, reader, state)) = look(from) else {
        return Ok(Answer::OpenedFinished {
            opened: 0,
            waiting: 0,
            xp: 0,
        });
    };
    let now = time::now();
    let opened = open_finished(&store, &state, now)?;
    let bottles: Vec<&str> = opened.iter().map(|bottle| bottle.id.as_str()).collect();
    Ok(Answer::OpenedFinished {
        opened: opened.len(),
        waiting: state.waiting(now).len(),
        xp: earned_by_opening(reader.logs(), &bottles),
    })
}

/// Reads the logs, for the user of this Claude Code session. `None` without a place for them.
fn look(from: Option<&str>) -> Option<(Store, Reader, State)> {
    let store = Store::from_env()?;
    let mut reader = store.reader();
    reader.poll();
    store::tell_gaps("open", reader.gaps());
    let state = state_for(&store, reader.logs(), from);
    Some((store, reader, state))
}

/// Jumps to a pane, and with `raise` also brings its app to the front with `bring`. Whether the app came, if asked.
fn go(
    pane: &Pane,
    raise: bool,
    focus: impl FnOnce() -> Option<()>,
    bring: impl FnOnce() -> bool,
) -> (Jump, Option<bool>) {
    let jump = || match focus() {
        Some(()) => Jump::Done,
        None => Jump::Failed,
    };
    if !raise {
        return (jump(), None);
    }
    // Rex goes back to the tab it showed last when it comes to the front, so the jump has to come after that.
    if matches!(pane, Pane::Rex { .. }) {
        let raised = bring();
        return (jump(), Some(raised));
    }
    let jump = jump();
    // Also after a failed jump. A cmux that refused a program from outside its terminals, or whose surface is gone, did
    // nothing and shows what it showed before. Only `jump` tells whether the pane is there.
    let raised = match pane {
        // The jump itself ends with the window in front, or fails.
        Pane::Ghostty { .. } => matches!(jump, Jump::Done),
        // So does this one. To iTerm2, `raise` would look like a click on its icon in the Dock, which hides a hotkey
        // window that the jump has just shown.
        Pane::AppleTerminal { .. } | Pane::Iterm2 { .. } if matches!(jump, Jump::Done) => true,
        _ => bring(),
    };
    (jump, Some(raised))
}

fn answer(
    from: Option<&str>,
    after: Option<&str>,
    id: Option<&str>,
    raise: bool,
) -> io::Result<Answer> {
    // A signal gives up the jump, so that the terminal's command never outlives this one.
    let cancelled = cancelled_by_signals()?;
    let Some((store, reader, state)) = look(from) else {
        return Ok(Answer::Nothing { working: 0 });
    };
    let now = time::now();
    let is_here = |event: &Event| {
        // Another agent's session may have the same ID.
        event.host == Agent::WITH_MOD.name()
            && from.is_some_and(|session| session == event.session)
            && is_local(&store, event)
    };
    // The user is looking at the session they call from, so others that wait come first.
    let waiting = state.waiting(now);
    let here = waiting.iter().find(|event| is_here(event));
    // What was shown last may wait no longer, as a finished session's bottle. Then it says nothing.
    let after = after.filter(|id| waiting.iter().any(|event| event.id == *id));
    let previous = after.or(here.map(|event| event.id.as_str()));
    let next = match id {
        // Never another one in its place, which the user did not choose.
        Some(id) => state.chosen(now, id),
        None => state.next(now, previous),
    };
    let Some(opened) = open(&store, reader.logs(), next, now)? else {
        let working = state.working(now);
        return Ok(Answer::Nothing { working });
    };
    let event = &opened.event;
    let (jump, terminal, raised, app) = match &opened.place {
        _ if is_here(event) => (Jump::Here, None, None, None),
        Place::Elsewhere => (Jump::Elsewhere, None, None, None),
        Place::Unknown => (Jump::Unknown, None, None, None),
        // The app is known and the pane is not, so this is no jump, whether or not the app comes.
        Place::Pane {
            pane: pane @ Pane::App { name, .. },
            ..
        } => {
            let raised = raise.then(|| terminal::raise(pane, &cancelled));
            (Jump::Unknown, None, raised, Some(name.clone()))
        }
        Place::Pane { pane, .. } => {
            let bring = || terminal::raise(pane, &cancelled);
            let (jump, raised) = go(pane, raise, || terminal::focus(pane, &cancelled), bring);
            (jump, Some(pane.terminal()), raised, None)
        }
    };
    let shown = Shown {
        id: Some(event.id.clone()).filter(|id| is_id(id)),
        lines: opened.lines,
        notes: opened.notes,
        jump,
        terminal,
        // Without a jump, it does not matter which pane it would have been.
        inferred: terminal.is_some() && matches!(opened.place, Place::Pane { inferred: true, .. }),
        raised,
        app,
        // Only now, so that the jump does not wait for it.
        xp: match opened.is_new {
            true => earned_by_opening(reader.logs(), &[&event.id]),
            false => 0,
        },
    };
    Ok(if opened.is_new {
        Answer::Opened(shown)
    } else {
        Answer::Waiting(shown)
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn rex_comes_to_the_front_before_the_jump_and_cmux_after_it() {
        let rex = Pane::Rex {
            block: "block:00000000-0000-7000-8000-000000000001".into(),
            server: None,
        };
        let cmux = Pane::Cmux {
            surface: "00000000-0000-4000-8000-000000000001".into(),
            socket: None,
        };
        for (pane, order) in [(&rex, ["raise", "jump"]), (&cmux, ["jump", "raise"])] {
            for works in [true, false] {
                let ran = RefCell::new(Vec::new());
                let focus = || {
                    ran.borrow_mut().push("jump");
                    works.then_some(())
                };
                let bring = || {
                    ran.borrow_mut().push("raise");
                    true
                };
                let (jump, raised) = go(pane, true, focus, bring);
                assert_eq!(matches!(jump, Jump::Done), works);
                assert_eq!(raised, Some(true));
                assert_eq!(ran.into_inner(), order);
            }
            let (_, raised) = go(pane, false, || Some(()), || panic!("nobody asked for it"));
            assert_eq!(raised, None);
        }
    }

    /// Their jump ends with the window in front, so the app is raised only if that of Terminal or iTerm2 failed.
    #[test]
    fn ghostty_terminal_and_iterm2_come_to_the_front_by_their_jump() {
        let born = "Tue Dec 29 18:01:02 2026";
        let ghostty = Pane::Ghostty {
            surface: "0x00000000000000ab".into(),
            shell: 420,
        };
        let terminal = Pane::AppleTerminal {
            device: "/dev/ttys003".into(),
            process: 420,
            born: born.into(),
            app: 400,
        };
        let iterm2 = Pane::Iterm2 {
            place: "w0t1p0:00000000-0000-4000-8000-0000000000AB".into(),
            process: 420,
            born: born.into(),
            app: 400,
        };
        let (jump, both) = (&["jump"][..], &["jump", "raise"][..]);
        for (pane, name, after_a_failure) in [
            (&ghostty, "ghostty", jump),
            (&terminal, "apple_terminal", both),
            (&iterm2, "iterm2", both),
        ] {
            // What the answer carries as `terminal`.
            assert_eq!(pane.terminal(), name);
            for works in [true, false] {
                for comes in [true, false] {
                    let ran = RefCell::new(Vec::new());
                    let focus = || {
                        ran.borrow_mut().push("jump");
                        works.then_some(())
                    };
                    let bring = || {
                        ran.borrow_mut().push("raise");
                        comes
                    };
                    let (jump, raised) = go(pane, true, focus, bring);
                    let order = if works { &["jump"] } else { after_a_failure };
                    assert_eq!(ran.into_inner(), order, "{name} {works}");
                    assert_eq!(matches!(jump, Jump::Done), works, "{name}");
                    // Without a raise of its own, it is as much in front as the jump brought it.
                    let is_in_front = works || (order.contains(&"raise") && comes);
                    assert_eq!(raised, Some(is_in_front), "{name} {works} {comes}");
                }
            }
            for works in [Some(()), None] {
                let (jump, raised) = go(pane, false, || works, || panic!("nobody asked for it"));
                assert_eq!(matches!(jump, Jump::Done), works.is_some(), "{name}");
                assert_eq!(raised, None, "{name}");
            }
        }
    }
}
