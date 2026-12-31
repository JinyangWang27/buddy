//! The command `buddy level`: XP and level for a person or a program.

use std::io;

use serde::Serialize;

use crate::base::stdio::say;
use crate::companion::Facts;
use crate::companion::evolution::{Evolution, Step, ready_line};
use crate::companion::form::Milestone;
use crate::companion::identity::Buddy;
use crate::companion::progression::{NotCounted, Progress, RULES, SHORTEST_TURN_SECONDS, start};
use crate::store::{Gap, Store, tell_gaps};

/// The answer with `--json`.
#[derive(Serialize)]
struct Answer<'a> {
    /// Number of the rule set that gave these totals.
    rules: u32,
    level: u64,
    xp: u64,
    level_xp: u64,
    next_level_xp: u64,
    /// The key of the form that the Buddy has.
    form: &'static str,
    /// The evolutions that are ready, the next one first.
    ready: Vec<Step>,
    /// `null` once the last one is reached.
    next_milestone: Option<Next>,
    finished: u64,
    answered: u64,
    opened: u64,
    not_counted: NotCounted,
    /// What could not be read. Left out if that is nothing.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    gaps: &'a [Gap],
}

#[derive(Serialize)]
struct Next {
    name: &'static str,
    level: u64,
    /// The total at which that level starts.
    xp: u64,
}

impl Next {
    fn after(level: u64) -> Option<Self> {
        Milestone::after(level).map(|next| Self {
            name: next.name,
            level: next.level,
            xp: start(next.level),
        })
    }
}

impl<'a> Answer<'a> {
    fn new(progress: &Progress, evolution: &Evolution, gaps: &'a [Gap]) -> Self {
        Self {
            rules: RULES,
            level: progress.level,
            xp: progress.xp,
            level_xp: progress.level_xp,
            next_level_xp: progress.next_level_xp,
            form: evolution.form().key,
            ready: evolution.ready(),
            next_milestone: Next::after(progress.level),
            finished: progress.counts.finished,
            answered: progress.counts.answered,
            opened: progress.counts.opened,
            not_counted: progress.not_counted,
            gaps,
        }
    }
}

/// Reads the logs once and writes nothing but the answer.
pub fn run(json: bool) -> io::Result<()> {
    let store = Store::open()?;
    let mut reader = store.reader();
    reader.poll();
    if !json {
        tell_gaps("level", reader.gaps());
    }
    let progress = Progress::fold(reader.logs());
    let evolution = Facts::of(Buddy::find(reader.logs()).as_ref(), &progress).evolution;
    let text = if json {
        serde_json::to_string(&Answer::new(&progress, &evolution, reader.gaps()))?
    } else {
        describe(&progress, &evolution)
    };
    say(&text)
}

fn describe(progress: &Progress, evolution: &Evolution) -> String {
    let count = |n: u64, thing: &str| format!("{n} {thing}{}", if n == 1 { "" } else { "s" });
    let Progress {
        counts, xp, level, ..
    } = progress;
    let milestone = Next::after(*level).map(|next| {
        let (more, name, level) = (next.xp - xp, next.name, next.level);
        format!("{more} more for {name} at level {level}\n")
    });
    let ready = ready_line(&evolution.ready()).map(|line| line + "\n");
    let text = format!(
        "Level {level} · {}\n{}{xp} XP, {} more for level {}\n{}{} finished, {} answered, {} opened",
        evolution.form().title,
        ready.unwrap_or_default(),
        progress.next_level_xp - xp,
        level + 1,
        milestone.unwrap_or_default(),
        count(counts.finished, "turn"),
        count(counts.answered, "request"),
        count(counts.opened, "bottle"),
    );
    let not = &progress.not_counted;
    let limit = |thing| format!("over the limit of a {thing} for one day");
    let left_out = [
        (
            not.turns_without_start,
            "turn",
            "without a beginning".into(),
        ),
        (
            not.turns_too_short,
            "turn",
            format!("under {SHORTEST_TURN_SECONDS} seconds"),
        ),
        (not.turns_over_session_limit, "turn", limit("session")),
        (not.turns_over_device_limit, "turn", limit("device")),
        (not.answers_over_device_limit, "answer", limit("device")),
        (not.bottles, "bottle", "opened".into()),
    ];
    let left_out: Vec<_> = left_out
        .iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, thing, why)| format!("{} {why}", count(*n, thing)))
        .collect();
    if left_out.is_empty() {
        text
    } else {
        format!("{text}\nNot counted: {}", left_out.join(", "))
    }
}
