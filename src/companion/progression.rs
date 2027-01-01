//! What the user did with Buddy so far, counted from the event logs, and the level that follows.
//!
//! Nothing here is stored. The same logs give the same result on every device, whatever its clock says.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::mem;

use serde::Serialize;

use crate::base::time::DAY;
use crate::events::{Kind, Logs, ends_turn, in_order};

use super::form::Milestone;

// Rule set 2. All numbers of the rules are here. A change gives everyone another total, so it needs
// another number.
pub const RULES: u32 = 2;
const XP_PER_TURN: u64 = 10;
const XP_PER_ANSWER: u64 = 15;
const XP_PER_BOTTLE: u64 = 5;
/// Going from level n to the next one costs n times this.
const XP_PER_LEVEL: u64 = 100;
/// A turn that took less earns nothing.
pub const SHORTEST_TURN_SECONDS: u64 = 5;
/// How much counts in one day of UTC. With local days, devices in two time zones would not agree.
const TURNS_PER_SESSION: u64 = 100;
const TURNS_PER_DEVICE: u64 = 300;
const ANSWERS_PER_DEVICE: u64 = 100;

/// What earns XP.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    /// Turns that finished. An end that was reported twice counts once.
    pub finished: u64,
    /// Times a session needed the user and then went on.
    pub answered: u64,
    /// Bottles that someone opened, on whichever device. At most one for each turn or answer that counts.
    pub opened: u64,
}

/// What happened but earns nothing, by the first rule that it fails.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct NotCounted {
    pub turns_without_start: u64,
    pub turns_too_short: u64,
    pub turns_over_session_limit: u64,
    pub turns_over_device_limit: u64,
    pub answers_over_device_limit: u64,
    /// Opened bottles whose turn or answer did not count, or of which another bottle did.
    pub bottles: u64,
}

/// What is known of a session while its events are read.
#[derive(Default)]
struct Session<'a> {
    last: Option<&'a Kind>,
    /// When the turn began that has not ended yet.
    began: Option<u64>,
    /// What a bottle of the latest request or end stands for, as an index.
    stands_for: usize,
    /// How many turns counted on each day.
    turns: BTreeMap<u64, u64>,
}

/// How much of a device counted on one day.
#[derive(Default)]
struct Today {
    turns: u64,
    answers: u64,
}

/// Uses up one of a limit, if there is one left.
fn take(used: &mut u64, limit: u64) -> bool {
    let is_left = *used < limit;
    *used += u64::from(is_left);
    is_left
}

/// How much XP it earns to open these bottles, which `logs` does not hold as opened. The rules are those for every
/// bottle, so it is nothing for one whose turn or answer does not count, or not yet.
pub fn earned_by_opening(logs: &Logs, bottles: &[&str]) -> u64 {
    let xp = |bottles| count_with(logs, bottles).0.xp();
    xp(bottles).saturating_sub(xp(&[]))
}

fn count(logs: &Logs) -> (Counts, NotCounted) {
    count_with(logs, &[])
}

/// Reads all events once. Only the order within a device's log and the times in it play a part. `also_opened` are bottles
/// that count as opened too.
fn count_with(logs: &Logs, also_opened: &[&str]) -> (Counts, NotCounted) {
    let (mut counts, mut not) = (Counts::default(), NotCounted::default());
    let mut sessions: HashMap<_, Session> = HashMap::new();
    let mut devices: HashMap<_, Today> = HashMap::new();
    // Whether each request and each turn counts, and which of them a bottle stands for.
    let mut counting = Vec::new();
    let mut bottles = HashMap::new();
    let mut opened: HashSet<_> = also_opened.iter().copied().collect();
    for event in in_order(logs) {
        if let Kind::Opened { bottle } = &event.kind {
            // It may come before its bottle.
            opened.insert(bottle.as_str());
        }
        if !event.kind.is_of_session() {
            continue;
        }
        let session = sessions
            .entry((&event.device, &event.host, &event.session))
            .or_default();
        let previous = session.last.replace(&event.kind);
        let day = event.at / DAY;
        if matches!(event.kind, Kind::Working | Kind::Finished) && previous == Some(&Kind::NeedsYou)
        {
            let today = devices.entry((&event.device, day)).or_default();
            if take(&mut today.answers, ANSWERS_PER_DEVICE) {
                counts.answered += 1;
                counting[session.stands_for] = true;
            } else {
                not.answers_over_device_limit += 1;
            }
        }
        match event.kind {
            Kind::NeedsYou if previous != Some(&Kind::NeedsYou) => {
                session.stands_for = counting.len();
                // Until it is answered.
                counting.push(false);
            }
            Kind::Finished if ends_turn(previous, &event.kind) => {
                let today = devices.entry((&event.device, day)).or_default();
                let of_session = session.turns.entry(day).or_default();
                // A clock that was set back leaves the length unknown.
                let is_short = |began| {
                    let length = event.at.checked_sub(began);
                    length.is_some_and(|length| length < SHORTEST_TURN_SECONDS * 1000)
                };
                let reason = match session.began {
                    None => Some(&mut not.turns_without_start),
                    Some(began) if is_short(began) => Some(&mut not.turns_too_short),
                    _ if *of_session >= TURNS_PER_SESSION => {
                        Some(&mut not.turns_over_session_limit)
                    }
                    _ if !take(&mut today.turns, TURNS_PER_DEVICE) => {
                        Some(&mut not.turns_over_device_limit)
                    }
                    _ => None,
                };
                session.stands_for = counting.len();
                counting.push(reason.is_none());
                if let Some(reason) = reason {
                    *reason += 1;
                } else {
                    *of_session += 1;
                    counts.finished += 1;
                }
            }
            _ => {}
        }
        if matches!(event.kind, Kind::NeedsYou | Kind::Finished) {
            bottles.insert(event.id.as_str(), session.stands_for);
        }
        session.began = match event.kind {
            Kind::Finished | Kind::Ended => None,
            _ => session.began.or(Some(event.at)),
        };
    }
    for bottle in opened {
        // An ID without a bottle is nothing at all. Its log may still arrive.
        if let Some(stands_for) = bottles.get(bottle) {
            if mem::take(&mut counting[*stands_for]) {
                counts.opened += 1;
            } else {
                not.bottles += 1;
            }
        }
    }
    (counts, not)
}

impl Counts {
    fn xp(&self) -> u64 {
        let turns = self.finished.saturating_mul(XP_PER_TURN);
        let answers = self.answered.saturating_mul(XP_PER_ANSWER);
        let bottles = self.opened.saturating_mul(XP_PER_BOTTLE);
        turns.saturating_add(answers).saturating_add(bottles)
    }
}

/// The highest level that a total reaches. The first one is 1, and there is no last one.
fn level(xp: u64) -> u64 {
    // The largest n for which `start(n)` is at most `xp`, solved for n.
    (8 * (xp / XP_PER_LEVEL) + 1).isqrt().div_ceil(2)
}

/// The total at which a level starts.
pub fn start(level: u64) -> u64 {
    (level * (level - 1) / 2).saturating_mul(XP_PER_LEVEL)
}

/// Everything a view may want to show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub counts: Counts,
    pub not_counted: NotCounted,
    pub xp: u64,
    pub level: u64,
    /// The total at which this level started.
    pub level_xp: u64,
    /// The total at which the next one starts.
    pub next_level_xp: u64,
}

impl Default for Progress {
    /// Where everyone starts.
    fn default() -> Self {
        Self::from_counts(Counts::default())
    }
}

impl Progress {
    /// From this level on, the species can change once. That earns nothing, so it is none of the rules above.
    pub const LEVEL_FOR_SPECIES: u64 = 10;

    /// Reads all logs once. A view only needs to ask again when they changed.
    pub fn fold(logs: &Logs) -> Self {
        let (counts, not_counted) = count(logs);
        Self {
            not_counted,
            ..Self::from_counts(counts)
        }
    }

    /// How many of `parts` equal steps to the next level are done. All of them would be that level.
    pub fn steps(&self, parts: u64) -> u64 {
        let way = (self.next_level_xp - self.level_xp).max(1);
        (self.xp - self.level_xp).saturating_mul(parts) / way
    }

    fn from_counts(counts: Counts) -> Self {
        let xp = counts.xp();
        let level = level(xp);
        Self {
            counts,
            not_counted: NotCounted::default(),
            xp,
            level,
            level_xp: start(level),
            next_level_xp: start(level + 1),
        }
    }
}

/// A level that a running view has not seen before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rise {
    pub level: u64,
    /// The newest milestone that was crossed.
    pub milestone: Option<&'static Milestone>,
}

/// Tells when the level rose while a view runs, so that the view can say so for a moment.
#[derive(Default)]
pub struct Rises {
    /// The highest level so far. A level that was lost and comes back is no news.
    highest: Option<u64>,
}

impl Rises {
    /// Takes the level of now, and tells if it is a new one. The first one never is.
    pub fn see(&mut self, level: u64) -> Option<Rise> {
        let before = self.highest;
        self.highest = before.max(Some(level));
        let before = before.filter(|before| level > *before)?;
        let milestone = Milestone::crossed(before, level);
        Some(Rise { level, milestone })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Event, SCHEMA, finishes};

    fn event(device: &str, id: &str, kind: Kind) -> Event {
        Event {
            schema: SCHEMA,
            id: id.into(),
            device: device.into(),
            device_label: "test".into(),
            at: 0,
            host: "claude".into(),
            session: "s".into(),
            project: "buddy".into(),
            kind,
        }
    }

    const SECOND: u64 = 1_000;
    /// Midnight in UTC.
    const MIDNIGHT: u64 = 20_000 * DAY;

    fn at(mut event: Event, at: u64) -> Event {
        event.at = at;
        event
    }

    /// Events of one session, each 20 seconds after the one before. The IDs count from 0.
    fn steps(kinds: &[Kind]) -> Vec<Event> {
        let events = (0..).zip(kinds);
        let events =
            events.map(|(i, kind)| at(event("a", &i.to_string(), kind.clone()), i * 20 * SECOND));
        events.collect()
    }

    /// `count` turns of a session that take this many seconds, one right after the other.
    fn turns(session: &str, count: u64, start: u64, seconds: u64) -> Vec<Event> {
        let turn = |n| {
            let began = start + n * seconds * SECOND;
            [
                (Kind::Working, began),
                (Kind::Finished, began + seconds * SECOND),
            ]
            .map(|(kind, time)| {
                let mut event = event("a", &format!("{session} {start} {n} {kind:?}"), kind);
                event.session = session.into();
                at(event, time)
            })
        };
        (0..count).flat_map(turn).collect()
    }

    /// `count` requests of a session, each answered after a second.
    fn answers(count: u64, start: u64) -> Vec<Event> {
        let answer = |n| {
            let asked = start + n * 2 * SECOND;
            [(Kind::NeedsYou, asked), (Kind::Working, asked + SECOND)]
                .map(|(kind, time)| at(event("a", &format!("{start} {n} {kind:?}"), kind), time))
        };
        (0..count).flat_map(answer).collect()
    }

    fn fold(events: Vec<Event>) -> (Counts, NotCounted) {
        count(&Logs::from([("a".into(), events)]))
    }

    fn three(counts: Counts) -> (u64, u64, u64) {
        (counts.finished, counts.answered, counts.opened)
    }

    fn counts(kinds: &[Kind]) -> (u64, u64, u64) {
        three(fold(steps(kinds)).0)
    }

    fn opened(bottle: &str) -> Kind {
        let bottle = bottle.into();
        Kind::Opened { bottle }
    }

    #[test]
    fn a_turn_counts_once_and_only_with_its_beginning() {
        use Kind::{Ended, Finished, NeedsYou, Working};
        assert_eq!(counts(&[]), (0, 0, 0));
        assert_eq!(counts(&[Working, Working, Ended]), (0, 0, 0));
        assert_eq!(counts(&[Working, Finished, Finished, Finished]), (1, 0, 0));
        assert_eq!(counts(&[Working, Finished, Working, Finished]), (2, 0, 0));
        // A request can be the first thing of a turn.
        assert_eq!(counts(&[NeedsYou, Finished]), (1, 1, 0));
        // Reading a bottle is no step of the session.
        assert_eq!(
            counts(&[Working, Finished, opened("1"), Finished]),
            (1, 0, 1)
        );
        assert_eq!(counts(&[opened("0"), Finished]), (0, 0, 0));
        for (kinds, finished, without_start) in [
            (&[Finished][..], 0, 1),
            // Reported twice, but it is one turn.
            (&[Finished, Finished], 0, 1),
            (&[Finished, Working, Finished], 1, 1),
            (&[Working, Ended, Finished], 0, 1),
            (&[Working, Finished, Ended, Finished], 1, 1),
        ] {
            let (counts, not) = fold(steps(kinds));
            assert_eq!(three(counts), (finished, 0, 0), "{kinds:?}");
            let expected = NotCounted {
                turns_without_start: without_start,
                ..NotCounted::default()
            };
            assert_eq!(not, expected, "{kinds:?}");
        }
    }

    #[test]
    fn opening_earns_only_what_the_rules_give_for_it() {
        use Kind::{Finished, NeedsYou, Working};
        let kinds = [
            Working,
            Finished,
            Finished,
            NeedsYou,
            Working,
            NeedsYou,
            opened("1"),
        ];
        let logs = Logs::from([("a".into(), steps(&kinds))]);
        let earned = |bottles: &[&str]| earned_by_opening(&logs, bottles);
        // It is opened already, and the second one stands for the same turn.
        assert_eq!((earned(&["1"]), earned(&["2"])), (0, 0));
        // An answered request earns at once, one that still waits only with its answer.
        assert_eq!((earned(&["3"]), earned(&["5"])), (5, 0));
        assert_eq!(
            (earned(&["2", "3", "5"]), earned(&["gone"]), earned(&[])),
            (5, 0, 0)
        );
        // It is what the total grows by.
        let after = steps(&[&kinds[..], &[opened("3")]].concat());
        let xp = |events| Progress::fold(&Logs::from([("a".into(), events)])).xp;
        assert_eq!(xp(after) - xp(steps(&kinds)), 5);
        // Of several bottles of one turn, one earns.
        let logs = Logs::from([("a".into(), steps(&kinds[..3]))]);
        assert_eq!(earned_by_opening(&logs, &["1", "2"]), 5);
    }

    #[test]
    fn a_turn_counts_from_five_seconds_on() {
        let start = MIDNIGHT + 12 * 60 * 60 * SECOND;
        for (length, counted) in [(0, 0), (2_000, 0), (4_999, 0), (5_000, 1), (20_000, 1)] {
            let events = vec![
                at(event("a", "1", Kind::Working), start),
                at(event("a", "2", Kind::Finished), start + length),
                event("a", "3", opened("2")),
            ];
            let (counts, not) = fold(events);
            assert_eq!(three(counts), (counted, 0, counted), "{length}");
            let short = 1 - counted;
            assert_eq!((not.turns_too_short, not.bottles), (short, short));
        }
        // It goes from the first event of the turn, not the one before the end.
        let events = [
            (Kind::Working, 0),
            (Kind::Working, 9_000),
            (Kind::Finished, 9_001),
        ];
        let events = (0..).zip(events);
        let events = events.map(|(i, (kind, time))| at(event("a", &format!("{i}"), kind), time));
        assert_eq!(fold(events.collect()).0.finished, 1);
    }

    #[test]
    fn a_turn_that_seems_to_end_before_it_began_counts_on_the_day_of_its_end() {
        let back = vec![
            at(event("a", "1", Kind::Working), MIDNIGHT + SECOND),
            at(event("a", "2", Kind::Finished), MIDNIGHT - SECOND),
        ];
        assert_eq!(fold(back.clone()).0.finished, 1);
        // The day before is used up, so it is that one.
        let full = |start| (0..3).flat_map(move |i| turns(&format!("{i}"), 100, start, 20));
        let on = |start| fold(full(start).chain(back.clone()).collect());
        assert_eq!(on(MIDNIGHT - DAY).1.turns_over_device_limit, 1);
        assert_eq!(on(MIDNIGHT).1, NotCounted::default());
    }

    #[test]
    fn a_session_has_a_limit_for_each_day() {
        let start = MIDNIGHT + 60 * SECOND;
        let day = |n: u64, session, count, seconds| turns(session, count, start + n * DAY, seconds);
        for (count, seconds, finished) in [(100, 20, 100), (101, 20, 100), (500, 15, 100)] {
            let (counts, not) = fold(day(0, "s", count, seconds));
            assert_eq!(counts.finished, finished);
            assert_eq!(not.turns_over_session_limit, count - finished);
        }
        // What is too short, or has no beginning, uses up nothing.
        let mut events = day(0, "s", 100, 2);
        events.insert(0, event("a", "end", Kind::Finished));
        events.extend(turns("s", 100, start + 1_000 * SECOND, 20));
        let (counts, not) = fold(events);
        assert_eq!((counts.finished, not.turns_too_short), (100, 100));
        assert_eq!(
            (not.turns_without_start, not.turns_over_session_limit),
            (1, 0)
        );
        // One that is too short is told as that, also when the limit is reached.
        let mut events = day(0, "s", 100, 20);
        events.extend(turns("s", 1, start + 3_000 * SECOND, 2));
        let (counts, not) = fold(events);
        let expected = NotCounted {
            turns_too_short: 1,
            ..NotCounted::default()
        };
        assert_eq!((counts.finished, not), (100, expected));
        // Another session and another day start again, also if the clock then goes back.
        let mut events = day(0, "s", 60, 20);
        events.extend(day(0, "t", 100, 20));
        let mut later = day(1, "s", 100, 20);
        let mut again = day(0, "s", 50, 20);
        for (n, event) in later.iter_mut().chain(&mut again).enumerate() {
            event.id = format!("later {n}");
        }
        events.extend(later);
        events.extend(again);
        let (counts, not) = fold(events);
        assert_eq!((counts.finished, not.turns_over_session_limit), (300, 10));
    }

    #[test]
    fn a_device_has_a_limit_for_each_day() {
        for (each, seconds) in [(76, 20), (90, 15)] {
            let events = (0..4).flat_map(|i| turns(&format!("{i}"), each, MIDNIGHT, seconds));
            let (counts, not) = fold(events.collect());
            let expected = NotCounted {
                turns_over_device_limit: 4 * each - 300,
                ..NotCounted::default()
            };
            assert_eq!((counts.finished, not), (300, expected));
        }
        // What is over the limit of its session takes nothing from the device.
        let events = ["r", "s", "t"].map(|session| turns(session, 120, MIDNIGHT, 20));
        let (counts, not) = fold(events.concat());
        assert_eq!((counts.finished, not.turns_over_session_limit), (300, 60));
        assert_eq!(not.turns_over_device_limit, 0);
        // Neither do answers, which have a limit of their own.
        for count in [101, 120] {
            let (counts, not) = fold(answers(count, MIDNIGHT));
            let expected = NotCounted {
                answers_over_device_limit: count - 100,
                ..NotCounted::default()
            };
            assert_eq!((counts.answered, not), (100, expected));
        }
        let mut events = turns("t", 100, MIDNIGHT, 20);
        events.extend(answers(100, MIDNIGHT));
        assert_eq!(three(fold(events).0), (100, 100, 0));
    }

    #[test]
    fn the_day_is_that_of_the_end_and_of_what_follows_a_request() {
        let around = |first: Kind, second: Kind| {
            vec![
                at(event("a", "1", first), MIDNIGHT - 60 * SECOND),
                at(event("a", "2", second), MIDNIGHT + 60 * SECOND),
            ]
        };
        let turn = around(Kind::Working, Kind::Finished);
        let answer = around(Kind::NeedsYou, Kind::Working);
        // One of the two days is used up already.
        for (day, is_over) in [(MIDNIGHT - DAY, 0), (MIDNIGHT, 1)] {
            let full = (0..3).flat_map(|i| turns(&format!("{i}"), 100, day, 20));
            let (_, not) = fold(full.chain(turn.clone()).collect());
            assert_eq!(not.turns_over_device_limit, is_over);
            let mut full = answers(100, day);
            for event in &mut full {
                event.session = "t".into();
            }
            full.extend(answer.clone());
            assert_eq!(fold(full).1.answers_over_device_limit, is_over);
        }
        // The last moment of a day and the first one of the next.
        let ends = |time| {
            let last = [(Kind::Working, time - 9 * SECOND), (Kind::Finished, time)];
            let last = last.map(|(kind, time)| at(event("a", &format!("{kind:?}"), kind), time));
            let full = (0..3).flat_map(|i| turns(&format!("{i}"), 100, MIDNIGHT, 20));
            fold(full.chain(last).collect()).1.turns_over_device_limit
        };
        assert_eq!([ends(MIDNIGHT - 1), ends(MIDNIGHT)], [0, 1]);
        assert_eq!([ends(MIDNIGHT + DAY - 1), ends(MIDNIGHT + DAY)], [1, 0]);
    }

    #[test]
    fn an_answer_counts_when_the_session_goes_on() {
        use Kind::{Ended, Finished, NeedsYou, Working};
        assert_eq!(counts(&[NeedsYou]), (0, 0, 0));
        assert_eq!(counts(&[NeedsYou, Ended]), (0, 0, 0));
        assert_eq!(counts(&[NeedsYou, Ended, Working]), (0, 0, 0));
        assert_eq!(counts(&[NeedsYou, Working, Working]), (0, 1, 0));
        assert_eq!(counts(&[NeedsYou, Finished]), (1, 1, 0));
        assert_eq!(counts(&[NeedsYou, NeedsYou, Working]), (0, 1, 0));
        assert_eq!(counts(&[NeedsYou, opened("0"), Working]), (0, 1, 1));
    }

    #[test]
    fn a_bottle_counts_only_with_what_it_stands_for_and_only_one_of_them() {
        use Kind::{Ended, Finished, NeedsYou, Working};
        let with_bottles = |kinds: &[Kind]| {
            let (counts, not) = fold(steps(kinds));
            (three(counts), not.bottles)
        };
        for (kinds, expected) in [
            // Until the request is answered, and never if it is not.
            (&[NeedsYou, opened("0"), opened("0")][..], ((0, 0, 0), 1)),
            (&[NeedsYou, opened("0"), Ended], ((0, 0, 0), 1)),
            (
                &[NeedsYou, opened("0"), opened("0"), Working],
                ((0, 1, 1), 0),
            ),
            // The opening may be read before the bottle.
            (&[opened("2"), Working, Finished], ((1, 0, 1), 0)),
            // Two requests in a row are one answer.
            (
                &[
                    Working,
                    NeedsYou,
                    NeedsYou,
                    Working,
                    opened("1"),
                    opened("2"),
                ],
                ((0, 1, 1), 1),
            ),
            (&[NeedsYou, NeedsYou, Working, opened("1")], ((0, 1, 1), 0)),
            // An end that was reported twice is one turn.
            (&[Working, Finished, Finished, opened("2")], ((1, 0, 1), 0)),
            (
                &[Working, Finished, Finished, opened("1"), opened("2")],
                ((1, 0, 1), 1),
            ),
            // A request and the end that follows it are two things.
            (
                &[NeedsYou, Finished, opened("0"), opened("1")],
                ((1, 1, 2), 0),
            ),
            (&[Finished, opened("0")], ((0, 0, 0), 1)),
            // What is no bottle is not one that earned nothing either.
            (&[Working, opened("0"), opened("nowhere")], ((0, 0, 0), 0)),
        ] {
            assert_eq!(with_bottles(kinds), expected, "{kinds:?}");
        }
        // The answer that is over the limit takes its bottle along.
        let mut events = answers(101, MIDNIGHT);
        for n in [0, 100] {
            let bottle = opened(&format!("{MIDNIGHT} {n} NeedsYou"));
            events.push(event("a", &format!("open {n}"), bottle));
        }
        let (counts, not) = fold(events);
        assert_eq!((counts.opened, not.bottles), (1, 1));
    }

    /// 3 sessions with 40 turns of 1 to 20 minutes and 10 answers.
    #[test]
    fn a_day_of_real_work_earns_what_it_did_before() {
        let mut events = Vec::new();
        for n in 0..40 {
            let session = format!("{}", n % 3);
            let (start, minutes) = (MIDNIGHT + n * 21 * 60 * SECOND, 1 + n % 20);
            let mut turn = turns(&session, 1, start, minutes * 60);
            if n < 10 {
                let mut ask = turn[0].clone();
                (ask.kind, ask.at) = (Kind::NeedsYou, ask.at + SECOND);
                let mut go = turn[0].clone();
                go.at += 30 * SECOND;
                turn.splice(1..1, [ask, go]);
            }
            for (i, event) in turn.iter_mut().enumerate() {
                event.id = format!("{n} {i}");
            }
            events.extend(turn);
        }
        let (counts, not) = fold(events);
        assert_eq!((three(counts), not), ((40, 10, 0), NotCounted::default()));
        assert_eq!(counts.xp(), 40 * 10 + 10 * 15);
    }

    /// If one device goes on with the session of another, each has a session of its own. No time of the one
    /// is compared with one of the other.
    #[test]
    fn a_session_on_two_devices_is_two() {
        let begins = event("a", "1", Kind::Working);
        let ends = at(event("b", "2", Kind::Finished), 60 * SECOND);
        for (one, other) in [("a", "b"), ("1", "0")] {
            let logs = Logs::from([
                (one.into(), vec![begins.clone()]),
                (other.into(), vec![ends.clone()]),
            ]);
            let (counts, not) = count(&logs);
            assert_eq!((counts.finished, not.turns_without_start), (0, 1));
        }
    }

    #[test]
    fn a_log_that_grows_never_earns_less() {
        let mut events = turns("s", 110, MIDNIGHT, 20);
        events.extend(answers(105, MIDNIGHT));
        events.extend(turns("t", 9, MIDNIGHT, 2));
        let mut last = 0;
        for end in 0..=events.len() {
            let xp = fold(events[..end].to_vec()).0.xp();
            assert!(xp >= last);
            last = xp;
        }
    }

    #[test]
    fn an_event_that_is_there_twice_in_one_log_earns_once() {
        let kinds = [
            Kind::Working,
            Kind::Finished,
            Kind::Working,
            Kind::NeedsYou,
            Kind::Working,
            opened("1"),
        ];
        let events = kinds.into_iter().enumerate();
        let events: Vec<_> = events
            .map(|(id, kind)| at(event("a", &id.to_string(), kind), id as u64 * 20 * SECOND))
            .collect();
        let progress = |events: Vec<Event>| Progress::fold(&Logs::from([("a".into(), events)])).xp;
        let once = progress(events.clone());
        assert!(once > 0);
        for event in &events {
            assert_eq!(
                progress([events.clone(), vec![event.clone()]].concat()),
                once
            );
        }
    }

    /// The journal counts all turns. Here, each of them counts or has a reason not to.
    #[test]
    fn no_turn_is_lost_between_what_counts_and_what_does_not() {
        use Kind::{Ended, Finished, NeedsYou, Working};
        let mut random = 1_u64;
        // Always the same numbers, by a linear congruential generator.
        let mut below = |n: u64| {
            random = random.wrapping_mul(6_364_136_223_846_793_005);
            random = random.wrapping_add(1_442_695_040_888_963_407);
            (random >> 33) % n
        };
        let mut seen = (0, 0);
        for _ in 0..200 {
            let mut logs = Logs::new();
            for _ in 0..below(80) {
                let kind = match below(6) {
                    0 => Working,
                    1 => NeedsYou,
                    2 | 3 => Finished,
                    4 => Ended,
                    _ => opened(&below(60).to_string()),
                };
                // Some IDs come twice, and some events lie in a copy of another log.
                let device = ["a", "b"][below(2) as usize];
                let mut event = event(device, &below(60).to_string(), kind);
                event.session = below(3).to_string();
                event.at = below(40) * SECOND;
                let log = ["a", "b", "b copy"][below(3) as usize];
                logs.entry(log.into()).or_default().push(event);
            }
            let finished = finishes(&logs).count() as u64;
            let (counts, not) = count(&logs);
            let left_out = not.turns_without_start + not.turns_too_short;
            assert_eq!(counts.finished + left_out, finished);
            seen = (seen.0 + counts.finished, seen.1 + left_out);
        }
        assert!(seen.0 > 100 && seen.1 > 100, "{seen:?}");
    }

    #[test]
    fn what_happens_to_the_buddy_earns_nothing_and_stands_between_no_events() {
        use Kind::{Finished, NeedsYou, Working};
        let hatched = Kind::Hatched {
            buddy: "b".into(),
            name: "Levey".into(),
            species: "sprout".into(),
        };
        let renamed = Kind::Renamed {
            buddy: "b".into(),
            name: "Momo".into(),
        };
        let transformed = Kind::Transformed {
            buddy: "b".into(),
            species: "dragon".into(),
        };
        let evolved = Kind::Evolved {
            buddy: "b".into(),
            form: "ascended".into(),
        };
        for kind in [hatched, renamed, transformed, evolved] {
            assert_eq!(counts(std::slice::from_ref(&kind)), (0, 0, 0));
            let kinds = [Working, kind.clone(), Finished, opened("1")];
            assert_eq!(counts(&kinds), (1, 0, 0));
            assert_eq!(counts(&[NeedsYou, kind, Working]), (0, 1, 0));
        }
    }

    #[test]
    fn sessions_are_told_apart_by_device_host_and_id() {
        let turn = |device: &str, host: &str, session: &str| {
            let mut turn = turns(session, 1, 0, 20);
            for event in &mut turn {
                event.id = format!("{device} {host} {}", event.id);
                (event.device, event.host) = (device.into(), host.into());
            }
            turn
        };
        let own = [
            turn("a", "claude", "s"),
            turn("a", "codex", "s"),
            turn("a", "claude", "t"),
        ];
        // One after the other and mixed, so that each needs the beginning that is its own.
        let mut mixed = own.concat();
        mixed.sort_by_key(|event| event.at);
        for own in [own.concat(), mixed] {
            let logs = Logs::from([("a".into(), own), ("b".into(), turn("b", "claude", "s"))]);
            assert_eq!(count(&logs).0.finished, 4);
        }
    }

    #[test]
    fn copies_left_by_sync_tools_change_nothing_wherever_they_sort() {
        let full = vec![
            event("b", "1", Kind::NeedsYou),
            event("b", "2", Kind::Working),
            at(event("b", "3", Kind::Finished), 20 * SECOND),
        ];
        let stale = full[..1].to_vec();
        let expected = count(&Logs::from([("b".into(), full.clone())]));
        assert_eq!((expected.0.finished, expected.0.answered), (1, 1));
        for (own, copy) in [(&full, &stale), (&stale, &full), (&full, &full)] {
            for name in ["a copy", "c copy"] {
                let logs = Logs::from([("b".into(), own.clone()), (name.into(), copy.clone())]);
                assert_eq!(count(&logs), expected);
            }
        }
    }

    #[test]
    fn each_count_has_its_worth_and_a_huge_one_saturates() {
        let xp = |finished, answered, opened| {
            let counts = Counts {
                finished,
                answered,
                opened,
            };
            counts.xp()
        };
        assert_eq!([xp(1, 0, 0), xp(0, 1, 0), xp(0, 0, 1)], [10, 15, 5]);
        assert_eq!(xp(155, 1, 1), 1570);
        assert_eq!(xp(u64::MAX, 0, 0), u64::MAX);
        assert_eq!(xp(u64::MAX / 10, u64::MAX / 15, 1), u64::MAX);
    }

    #[test]
    fn a_level_starts_exactly_at_its_threshold() {
        assert_eq!(
            [1, 2, 3, 4, 5, 6].map(start),
            [0, 100, 300, 600, 1000, 1500]
        );
        assert_eq!(level(0), 1);
        for n in (2..2_000).chain([1_000_000, 600_000_000]) {
            assert_eq!(start(n), 50 * n * (n - 1));
            assert_eq!(level(start(n) - 1), n - 1);
            assert_eq!(level(start(n)), n);
        }
    }

    #[test]
    fn the_way_to_the_next_level_is_cut_into_steps() {
        let steps = |finished| {
            let counts = Counts {
                finished,
                ..Counts::default()
            };
            Progress::from_counts(counts).steps(8)
        };
        // Level 2 goes from 100 to 300 XP, so a step is 25.
        assert_eq!([0, 9, 10, 12, 13, 29, 30].map(steps), [0, 7, 0, 0, 1, 7, 0]);
        // There, the next level is out of reach of the numbers.
        assert_eq!(steps(u64::MAX), 8);
        assert_eq!(Progress::default().level, 1);
    }

    #[test]
    fn only_a_level_above_all_before_it_is_a_rise() {
        let mut rises = Rises::default();
        let seen = [6, 6, 7, 7, 10, 9, 10, 11].map(|level| rises.see(level).is_some());
        assert_eq!(seen, [false, false, true, false, true, false, false, true]);
    }

    #[test]
    fn a_rise_names_the_newest_milestone_that_it_crossed() {
        let named = |levels: &[u64]| {
            let mut rises = Rises::default();
            let seen = levels.iter().map(|level| rises.see(*level));
            let seen: Vec<_> = seen
                .map(|rise| rise.map(|rise| rise.milestone.map(|milestone| milestone.name)))
                .collect();
            seen
        };
        // Where a view starts is no news, also right at a milestone.
        assert_eq!(named(&[30, 31]), [None, Some(None)]);
        let ascended = Some(Some("First Ascension"));
        assert_eq!(named(&[29, 30, 30]), [None, ascended, None]);
        // Several at once.
        assert_eq!(named(&[4, 34]), [None, ascended]);
        // One that was lost and comes back, also with a level more than before.
        assert_eq!(
            named(&[29, 30, 28, 30, 28, 31]),
            [None, ascended, None, None, None, Some(None)]
        );
    }

    #[test]
    fn the_largest_total_still_has_a_level() {
        let finished = u64::MAX;
        let progress = Progress::from_counts(Counts {
            finished,
            ..Counts::default()
        });
        assert_eq!(progress.xp, u64::MAX);
        let n = u128::from(progress.level);
        let xp = u128::from(progress.xp);
        assert!(50 * n * (n - 1) <= xp && xp < 50 * n * (n + 1));
        assert!(progress.level_xp <= progress.xp);
        assert_eq!(progress.next_level_xp, u64::MAX);
    }
}
