//! The command `buddy line`: how many sessions wait, have finished and work, for a status line.

use std::io;

use crate::base::stdio::say;
use crate::base::time;
use crate::events::State;
use crate::store::Store;

/// Reads the logs once and writes nothing but the line. A shell prompt captures only stdout, so what is
/// missing is said there and not on stderr. If nothing at all can be read, it fails without a line, because
/// an empty place always means a fault.
pub fn run() -> io::Result<()> {
    let store = Store::open()?;
    let mut reader = store.reader();
    reader.poll();
    let gaps = reader.gaps();
    if let Some(gap) = gaps.iter().find(|gap| gap.is_of_all_logs()) {
        return Err(io::Error::other(gap.to_string()));
    }
    let state = State::fold(reader.logs());
    say(&line(&state, time::now(), !gaps.is_empty()))
}

/// Holds nothing from a log but counts, so nothing in a log can reach the terminal.
fn line(state: &State, now: u64, is_incomplete: bool) -> String {
    let counts = [
        (state.waiting(now).len(), "waiting"),
        (state.finished(now), "finished"),
        (state.working(now), "working"),
    ];
    let counts = counts.iter().filter(|(count, _)| *count > 0);
    let mut parts: Vec<String> = counts
        .map(|(count, what)| format!("{count} {what}"))
        .collect();
    if parts.is_empty() {
        parts.push("nothing waiting".into());
    }
    if is_incomplete {
        parts.push("some logs unread".into());
    }
    parts.join(" · ")
}
