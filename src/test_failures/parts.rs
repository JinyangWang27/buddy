//! What a test said before it failed, taken apart into what went wrong and what else it printed. Each format fills
//! this in its own way, and all share how much of it a report holds.

use super::answer::share_of;
use super::{CAUSES, Cause, Cut, Failure, MESSAGE_LINES, Message, Name, OUTPUT_LINES, shown};

/// One thing that went wrong, with all of its lines.
#[derive(Default)]
pub(super) struct Block<'a> {
    pub(super) place: Option<&'a str>,
    pub(super) thread: Option<&'a str>,
    pub(super) message: Vec<&'a str>,
}

/// The section of a test, taken apart.
#[derive(Default)]
pub(super) struct Parts<'a> {
    pub(super) causes: Vec<Block<'a>>,
    pub(super) output: Vec<&'a str>,
    /// Lines of backtraces.
    pub(super) skipped: usize,
}

impl Parts<'_> {
    pub(super) fn within_limits(mut self, name: &str) -> Failure {
        let mut lines_cut = self.skipped;
        if self.causes.len() > CAUSES {
            // The first ones say how it began, and the last one ended the test.
            let more = self.causes.drain(CAUSES - 1..self.causes.len() - 1);
            lines_cut += more
                .map(|cause| 1 + trimmed(&cause.message).len())
                .sum::<usize>();
        }
        let mut left = MESSAGE_LINES;
        let count = self.causes.len();
        let mut causes = Vec::new();
        for (i, cause) in self.causes.iter().enumerate() {
            let limit = share_of(left, MESSAGE_LINES, count, i);
            let message = Message::of(trimmed(&cause.message), limit);
            left = left.saturating_sub(message.lines().len());
            lines_cut += message.left_out;
            causes.push(Cause {
                place: cause.place.map(shown),
                thread: cause.thread.map(shown),
                message,
            });
        }
        let output = trimmed(&self.output);
        let from = output.len().saturating_sub(OUTPUT_LINES);
        lines_cut += from;
        let output: Vec<_> = output[from..].iter().map(|line| Cut::of(line)).collect();
        let messages = causes.iter().map(|cause| &cause.message);
        let messages = messages.flat_map(|message| message.start.iter().chain(&message.end));
        let characters_cut = messages.chain(&output).map(|line| line.more).sum();
        Failure {
            name: Name {
                name: shown(name),
                binary: None,
                rerun: None,
                phase: None,
            },
            causes,
            output,
            reason_lost: false,
            lines_cut,
            characters_cut,
        }
    }
}

pub(super) fn trimmed<'a, 'b>(lines: &'b [&'a str]) -> &'b [&'a str] {
    let is_text = |line: &&str| !line.trim().is_empty();
    let Some(from) = lines.iter().position(is_text) else {
        return &[];
    };
    let to = lines.iter().rposition(is_text).unwrap_or(from);
    &lines[from..=to]
}
