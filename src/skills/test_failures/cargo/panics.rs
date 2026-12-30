//! What a test said before it failed, in the words of Rust and libtest: panics, backtraces, errors of a doctest, and
//! full stacks.

use std::collections::HashMap;

use super::super::parts::{Block, Parts, trimmed};
use super::super::{Cut, OUTPUT_LINES};
use super::errors::{compile_error, place_below};
use super::gates;
use super::lines::started;

/// The thread in the line that Rust writes when a stack is full. libtest gives the name of a test to its thread.
pub(super) fn overflowed(line: &str) -> Option<&str> {
    let (thread, rest) = line.strip_prefix("thread '")?.split_once('\'')?;
    (rest.ends_with(" has overflowed its stack") && !matches!(thread, "main" | "<unknown>"))
        .then_some(thread)
}

/// The last of these lines without the empty ones, and how many come before them.
pub(super) fn last_lines<'a>(lines: impl Iterator<Item = &'a str>) -> (Vec<Cut>, usize) {
    let lines = lines.filter(|line| !line.trim().is_empty() && !is_advice(line));
    let lines: Vec<_> = lines.collect();
    let from = lines.len().saturating_sub(OUTPUT_LINES);
    (
        lines[from..].iter().map(|line| Cut::of(line)).collect(),
        from,
    )
}

/// The hint that libtest gives with the first panic of a process.
pub(super) fn is_advice(line: &str) -> bool {
    line.starts_with("note: run with `RUST_BACKTRACE=")
}

/// The thread and the place in the first line of a panic.
fn panic_of(line: &str) -> Option<(&str, &str)> {
    let (thread, place) = line
        .strip_prefix("thread '")?
        .rsplit_once(" panicked at ")?;
    let place = place.strip_suffix(':')?;
    // Newer versions name the number of the thread too.
    let thread = match thread.rsplit_once(" (") {
        Some((name, id)) if id.trim_end_matches(')').parse::<u64>().is_ok() => name,
        _ => thread,
    };
    Some((thread.strip_suffix('\'')?, place))
}

/// Whether this place is in the file into which rustdoc puts the doctests of an edition together, such as
/// `/tmp/rustdoctestZOLFS0/doctest_bundle_2024.rs:6:1`. The file is gone when they have run.
fn is_bundle(place: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let mut parts = place.rsplitn(3, ':');
    let is_place = parts.by_ref().take(2).all(is_number);
    let mut folders = parts.next().unwrap_or_default().rsplit(['/', '\\']);
    let edition = folders
        .next()
        .and_then(|file| file.strip_prefix("doctest_bundle_")?.strip_suffix(".rs"));
    let is_temporary = |folder: &str| folder.starts_with("rustdoctest");
    // It is in a folder of the system, and never right at the start of a path.
    is_place
        && edition.is_some_and(is_number)
        && folders.next().is_some_and(is_temporary)
        && folders.next().is_some()
}

/// Whether libtest wrote the start of a line, as it does when a test begins or ends: `test a::b ... ` and
/// whatever follows, or the notice after 60 seconds. A message can begin with `test ` too.
fn is_of_libtest(line: &str) -> bool {
    let slow = line.strip_prefix("test ");
    let slow = slow.and_then(|rest| rest.strip_suffix(" has been running for over 60 seconds"));
    // A line that was cut or trimmed has no space at the end.
    slow.or_else(|| started(line)).is_some_and(gates::is_name)
}

/// The lines of the panics among the results of a run, by the name of their thread. That is the name of the
/// test. Nothing tells where a message ends, so all that comes before the next line of libtest is part of it.
pub(super) fn panics_among<'a>(lines: &[&'a str]) -> HashMap<&'a str, Vec<&'a str>> {
    let mut panics: HashMap<_, Vec<_>> = HashMap::new();
    let mut thread = None;
    for line in lines.iter().copied() {
        if let Some((name, _)) = panic_of(line) {
            thread = Some(name);
        } else if is_advice(line) || is_of_libtest(line) || matches!(line, "ok" | "FAILED") {
            thread = None;
        }
        if let Some(thread) = thread {
            panics.entry(thread).or_default().push(line);
        }
    }
    panics
}

impl<'a> Parts<'a> {
    pub(super) fn of(section: &[&'a str], name: &str) -> Self {
        let mut parts = Self::default();
        let mut lines = trimmed(section);
        if let Some(("Couldn't compile the test.", rest)) =
            lines.split_last().map(|(last, rest)| (*last, rest))
        {
            parts.doctest_errors(rest);
            return parts;
        }
        let is_doctest = lines
            .first()
            .is_some_and(|line| line.starts_with("Test executable failed ("));
        let reason = lines.first().copied().filter(|_| is_doctest);
        if is_doctest {
            lines = &lines[1..];
        }
        let mut is_backtrace = false;
        for line in lines.iter().copied() {
            if is_backtrace {
                let frame = line.trim_start();
                let is_frame = frame.starts_with("at ")
                    || frame
                        .split_once(": ")
                        .is_some_and(|(n, _)| n.parse::<u32>().is_ok());
                is_backtrace = is_frame && line.starts_with(' ');
                if is_backtrace || line.starts_with("note: Some details are omitted") {
                    parts.skipped += 1;
                    continue;
                }
            }
            if line == "stack backtrace:" {
                is_backtrace = true;
                parts.skipped += 1;
            } else if let Some((thread, place)) = panic_of(line) {
                let is_own = thread == name || (is_doctest && thread == "main");
                let is_kept = !(is_doctest && is_bundle(place));
                parts.causes.push(Block {
                    place: is_kept.then_some(place),
                    thread: (!is_own).then_some(thread),
                    message: Vec::new(),
                });
            } else if is_advice(line) || (is_doctest && matches!(line, "stderr:" | "stdout:")) {
            } else if let Some(cause) = parts.causes.last_mut() {
                cause.message.push(line);
            } else {
                parts.output.push(line);
            }
        }
        if parts.causes.is_empty() {
            parts.end_without_panic();
        }
        if let (Some(reason), true) = (reason, parts.causes.is_empty()) {
            // Nothing else tells why, such as a signal.
            parts.causes.push(Block {
                message: vec![reason],
                ..Block::default()
            });
        }
        parts
    }

    /// A test can also fail because it did not panic, or because it returned an error.
    fn end_without_panic(&mut self) {
        let last = trimmed(&self.output).last().copied().unwrap_or_default();
        if let Some(place) = last.strip_prefix("note: test did not panic as expected at ") {
            self.causes.push(Block {
                place: Some(place),
                thread: None,
                message: vec!["test did not panic as expected"],
            });
            let end = self.output.iter().rposition(|line| *line == last);
            self.output.truncate(end.unwrap_or_default());
        } else if let Some(at) = self
            .output
            .iter()
            .rposition(|line| line.starts_with("Error: "))
        {
            let message = self.output.split_off(at);
            self.causes.push(Block {
                message,
                ..Block::default()
            });
        }
    }

    /// The errors of a doctest that did not compile. Its code and the help stay as output.
    fn doctest_errors(&mut self, lines: &[&'a str]) {
        for (at, line) in lines.iter().enumerate() {
            if compile_error(&lines[at..]).is_some() {
                self.causes.push(Block {
                    place: place_below(&lines[at..]),
                    thread: None,
                    message: vec![line],
                });
            } else if !line.starts_with("error: aborting due to ")
                && !line.starts_with("For more information about ")
                && !line.trim_start().starts_with("--> ")
            {
                self.output.push(line);
            }
        }
    }
}
