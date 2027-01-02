//! How many tokens the agents used, as the logs hold it, and the rules by which records of it add up.
//!
//! A record is the whole count of one agent's day on one device, and is never changed. `docs/tokens.md` has the rules and
//! how far off they can be.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{Event, Kind, Logs, in_order};

/// Most sessions, and most models, that a record can name. One with more could not be read again.
pub const MOST_NAMED: usize = 4096;

/// Input, output, cache writes and cache reads.
pub type Parts = [u64; 4];

/// That of a program that counts, such as 20.1.8.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// From `ccusage 20.1.8`. Version 18 only says `18.0.10`. What follows a `-` or a `+` makes no difference.
    pub fn parse(said: &str) -> Option<Self> {
        let said = said.trim();
        let number = said.strip_prefix("ccusage ").unwrap_or(said);
        let mut parts = number.split(['-', '+']).next()?.split('.');
        let mut part = || parts.next()?.parse().ok();
        let version = Self(part()?, part()?, part()?);
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// What one session used in one day. A list of two numbers in a log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "[u64; 2]", into = "[u64; 2]")]
pub struct SessionUse {
    pub tokens: u64,
    /// How complete its transcript was: the second of the day in which it was last active, counted from 1. 0 if the
    /// program does not say.
    pub reach: u64,
}

impl From<[u64; 2]> for SessionUse {
    fn from([tokens, reach]: [u64; 2]) -> Self {
        Self { tokens, reach }
    }
}

impl From<SessionUse> for [u64; 2] {
    fn from(used: SessionUse) -> Self {
        [used.tokens, used.reach]
    }
}

/// The name of a session in the event log: a fixed hash (FNV-1a) of its ID. An ID would fill the log, and no part of it
/// would do: those of Codex begin with the time, and those of some of Hermes end with it. For Codex, ccusage gives the path
/// of a file below its folder. Only the last part is the same on every device.
pub fn key(session: &str) -> String {
    let last = session.rsplit(['/', '\\']).next().unwrap_or(session);
    let hash = last.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// A count of one agent's day on one device, as its event holds it.
struct Record<'a> {
    event: &'a Event,
    day: Date,
    version: Version,
    models: &'a BTreeMap<String, Parts>,
    sessions: &'a BTreeMap<String, SessionUse>,
}

impl<'a> Record<'a> {
    fn of(event: &'a Event) -> Option<Self> {
        let Kind::Used {
            day,
            by,
            models,
            sessions,
        } = &event.kind
        else {
            return None;
        };
        // Only the form in which Buddy writes it, so that no day has two names.
        let date: Date = day.parse().ok()?;
        (date.to_string() == *day).then_some(Self {
            event,
            day: date,
            // One that cannot be read counts as the oldest.
            version: Version::parse(by).unwrap_or_default(),
            models,
            sessions,
        })
    }

    /// Whether the day stands as one session of its own, because nobody could tell its sessions.
    fn is_whole_day(&self) -> bool {
        self.sessions.len() == 1 && self.sessions.contains_key(&key(&self.event.device))
    }

    fn total(&self) -> u64 {
        add(self.sessions.values().map(|used| used.tokens))
    }

    /// Of the records of one device for one day, that with the highest rank counts: the newest version, because it may
    /// correct an older one, and of those the highest count. The ID decides between equals.
    fn rank(&self) -> (Version, u64, &str) {
        (self.version, self.total(), &self.event.id)
    }

    /// Of the copies of one session, that with the highest rank counts: the one that reaches furthest into the day, and
    /// only between equally complete ones the newest version, and then the highest count. Copies of which nobody knows how
    /// complete they are come last, and among them the version does not tell either, so only the highest count is left.
    fn rank_of(&self, used: &SessionUse) -> (u64, Version, u64) {
        let version = if used.reach == 0 {
            Version::default()
        } else {
            self.version
        };
        (used.reach, version, used.tokens)
    }
}

/// No count comes near the end of the numbers, but what another device sends may.
fn add(numbers: impl IntoIterator<Item = u64>) -> u64 {
    numbers.into_iter().fold(0, u64::saturating_add)
}

/// The record that counts, for each agent, day and device.
fn standing(logs: &Logs) -> BTreeMap<(&str, Date, &str), Record<'_>> {
    let mut standing = BTreeMap::new();
    for record in in_order(logs).filter_map(Record::of) {
        let event = record.event;
        match standing.entry((event.host.as_str(), record.day, event.device.as_str())) {
            Entry::Vacant(place) => {
                place.insert(record);
            }
            Entry::Occupied(mut place) => {
                if record.rank() > place.get().rank() {
                    place.insert(record);
                }
            }
        }
    }
    standing
}

/// What an agent used in one day by the record of one device, without the sessions that count with another device.
#[derive(Debug, PartialEq)]
pub struct Used<'a> {
    pub agent: &'a str,
    pub day: Date,
    pub models: BTreeMap<&'a str, Parts>,
    /// What belongs to no model and is none of the four parts, such as tokens of reasoning.
    pub other: u64,
}

/// Adds up the records of all devices. A session that several of them have counts once, and everything else is added:
/// equal numbers alone never make two sessions or two days one. The result does not depend on the order of the logs or of
/// the events, or on events that are there twice.
pub fn used(logs: &Logs) -> Vec<Used<'_>> {
    let standing = standing(logs);
    // Which device counts for a session: of equals, the one with the first ID.
    let mut best = BTreeMap::new();
    for ((agent, day, device), record) in &standing {
        for (session, used) in record.sessions {
            let (rank, place) = (record.rank_of(used), (*agent, *day, session.as_str()));
            let best = best.entry(place).or_insert((rank, *device));
            if rank > best.0 {
                *best = (rank, *device);
            }
        }
    }
    let counted = standing.iter().map(|((agent, day, device), record)| {
        let own = record.sessions.iter().filter(|(session, _)| {
            best.get(&(*agent, *day, session.as_str()))
                .is_some_and(|(_, best)| best == device)
        });
        share(record, add(own.map(|(_, used)| used.tokens)))
    });
    counted.collect()
}

/// This many tokens of a record, by model. Nobody knows which session used which model, so if some sessions count with
/// another device, every number gets smaller by the same factor.
fn share<'a>(record: &Record<'a>, counted: u64) -> Used<'a> {
    let models = add(record.models.values().flatten().copied());
    let numbers = record.models.values().flatten().copied();
    let other = record.total().saturating_sub(models);
    let mut numbers: Vec<u64> = numbers.chain([other]).collect();
    scale(&mut numbers, counted);
    let other = numbers.pop().unwrap_or_default();
    let (parts, _) = numbers.as_chunks();
    Used {
        agent: &record.event.host,
        day: record.day,
        models: record
            .models
            .keys()
            .map(String::as_str)
            .zip(parts.iter().copied())
            .collect(),
        other,
    }
}

/// Makes numbers add up to `sum`, each rounded down. What that leaves goes to the largest, the first one of equals.
fn scale(numbers: &mut [u64], sum: u64) {
    let was: u128 = numbers.iter().map(|&number| u128::from(number)).sum();
    if was == u128::from(sum) || was == 0 {
        return;
    }
    for number in &mut *numbers {
        let scaled = u128::from(*number) * u128::from(sum) / was;
        *number = u64::try_from(scaled).unwrap_or(u64::MAX);
    }
    let left = sum.saturating_sub(add(numbers.iter().copied()));
    let largest = numbers.iter_mut().rev().max_by_key(|number| **number);
    if let Some(largest) = largest {
        *largest = largest.saturating_add(left);
    }
}

/// The last day that any device has recorded.
pub fn last_day(logs: &Logs) -> Option<Date> {
    let records = in_order(logs).filter_map(Record::of);
    records.map(|record| record.day).max()
}

/// How a count differs from what is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Nothing is recorded.
    New,
    Higher,
    /// A newer version counts less. That is a correction, or a part of the transcripts is gone.
    Lower,
    /// A newer version counts the same, and only the total of the day was recorded. It may know the sessions.
    Same,
}

/// What one device has recorded, to tell what it should record next.
pub struct OwnDays<'a>(BTreeMap<(&'a str, Date), Record<'a>>);

impl<'a> OwnDays<'a> {
    pub fn of(logs: &'a Logs, own: &str) -> Self {
        let standing = standing(logs).into_iter();
        let own = standing.filter(|((_, _, device), _)| *device == own);
        Self(
            own.map(|((agent, day, _), record)| ((agent, day), record))
                .collect(),
        )
    }

    /// Whether a count with this version and total could take the place of what is recorded, and `None` if not. Only its
    /// sessions can then tell whether it does. `may_repeat` says that the program warns that it may count usage of this
    /// agent twice.
    pub fn change(
        &self,
        (agent, day): (&str, Date),
        version: Version,
        total: u64,
        may_repeat: bool,
    ) -> Option<Change> {
        let Some(old) = self.0.get(&(agent, day)) else {
            return Some(Change::New);
        };
        let was = old.total();
        // It has to win by the same rank that whoever reads the log goes by. So a count that is lower counts only if a newer
        // version says so, and no rule ever asks for one that another rule passes over.
        if version >= old.version && total > was && !may_repeat {
            Some(Change::Higher)
        } else if version > old.version && total < was {
            Some(Change::Lower)
        } else if version > old.version && total == was && old.is_whole_day() {
            Some(Change::Same)
        } else {
            None
        }
    }

    /// Whether this event is to be recorded: if nothing is there, or if it wins and is at least as complete as what is
    /// there. With a part of the transcripts gone, a lower count would look like a correction.
    pub fn is_due(&self, event: &Event, may_repeat: bool) -> bool {
        let Some(new) = Record::of(event) else {
            return false;
        };
        let place = (event.host.as_str(), new.day);
        let change = self.change(place, new.version, new.total(), may_repeat);
        let Some(change) = change else {
            return false;
        };
        self.0.get(&place).is_none_or(|old| {
            if old.is_whole_day() {
                // It names no session that could be missing now. So a count that is not lower loses nothing, and of a lower
                // one, nobody can tell why it is.
                return change == Change::Higher || change == Change::Same && !new.is_whole_day();
            }
            // Nothing shows that a lower count is complete if the program does not say how far a session reaches.
            let needed = u64::from(change == Change::Lower);
            old.sessions.iter().all(|(session, old)| {
                let new = new.sessions.get(session);
                new.is_some_and(|new| new.reach >= old.reach.max(needed))
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::SCHEMA;

    const DAY: &str = "2026-12-31";
    const OLD: &str = "ccusage 20.1.0";
    const NEW: &str = "ccusage 20.1.8";

    /// A record of Claude Code whose sessions have one model, with the tokens and the reach of each session.
    fn record(device: &str, id: &str, by: &str, sessions: &[(&str, u64, u64)]) -> Event {
        let total = sessions.iter().map(|(_, tokens, _)| tokens).sum();
        let sessions = sessions.iter().map(|(session, tokens, reach)| {
            let used = SessionUse::from([*tokens, *reach]);
            (session.to_string(), used)
        });
        Event {
            schema: SCHEMA,
            id: id.into(),
            device: device.into(),
            device_label: device.into(),
            at: 0,
            host: "claude".into(),
            session: String::new(),
            project: String::new(),
            kind: Kind::Used {
                day: DAY.into(),
                by: by.into(),
                models: [("opus".into(), [total, 0, 0, 0])].into(),
                sessions: sessions.collect(),
            },
        }
    }

    /// The day, the models and the sessions of a record.
    fn parts_of(
        event: &mut Event,
    ) -> (
        &mut String,
        &mut BTreeMap<String, Parts>,
        &mut BTreeMap<String, SessionUse>,
    ) {
        match &mut event.kind {
            Kind::Used {
                day,
                models,
                sessions,
                ..
            } => (day, models, sessions),
            kind => unreachable!("{kind:?}"),
        }
    }

    fn logs(events: &[Event]) -> Logs {
        let mut logs = Logs::new();
        for event in events {
            let log = logs.entry(event.device.clone()).or_default();
            log.push(event.clone());
        }
        logs
    }

    fn total(events: &[Event]) -> u64 {
        let logs = logs(events);
        let numbers = used(&logs).into_iter().map(|used| {
            let parts = used.models.into_values().flatten();
            add(parts.chain([used.other]))
        });
        add(numbers)
    }

    #[test]
    fn a_version_is_read_from_every_form_that_ccusage_had() {
        for (said, version) in [
            ("ccusage 20.1.8\n", Some(Version(20, 1, 8))),
            ("18.0.10\r\n", Some(Version(18, 0, 10))),
            ("ccusage 21.0.0-beta.1", Some(Version(21, 0, 0))),
            ("", None),
            ("ccusage", None),
            ("ccusage 20.1", None),
            ("ccusage 20.1.8.1", None),
            ("ccusage 20.1.8 is out\nccusage 20.1.7", None),
        ] {
            assert_eq!(Version::parse(said), version, "{said:?}");
        }
        assert!(Version(20, 0, 46) < Version(20, 1, 0) && Version(20, 1, 9) < Version(20, 1, 10));
    }

    /// The key is in the logs of all devices, so it may never change.
    #[test]
    fn the_key_of_a_session_is_the_same_on_every_device() {
        assert_eq!(key(""), "cbf29ce484222325");
        assert_eq!(key("a"), "af63dc4c8601ec8c");
        for path in ["2026/12/31/a", r"2026\12\31\a"] {
            assert_eq!(key(path), key("a"));
        }
    }

    #[test]
    fn equal_totals_alone_never_make_two_days_one() {
        // Two devices ask the same of the same model, and nothing but the sessions tells them apart.
        let a = record("a", "1", NEW, &[("x", 500, 100), ("y", 700, 200)]);
        let b = record("b", "2", NEW, &[("z", 500, 100), ("w", 700, 200)]);
        assert_eq!(total(&[a.clone(), b]), 2_400);
        // One session in common makes that one the same, and not the day.
        let b = record("b", "2", NEW, &[("x", 500, 100), ("w", 700, 200)]);
        assert_eq!(total(&[a.clone(), b]), 1_900);
        // All in common is a copied history.
        let b = record("b", "2", NEW, &[("x", 500, 100), ("y", 700, 200)]);
        assert_eq!(total(&[a.clone(), b]), 1_200);
        // The same session on two days, or of two agents, is none in common.
        for change in [
            (|event: &mut Event| event.host = "codex".into()) as fn(&mut Event),
            |event| *parts_of(event).0 = "2026-12-30".into(),
        ] {
            let mut b = record("b", "2", NEW, &[("x", 500, 100), ("y", 700, 200)]);
            change(&mut b);
            assert_eq!(total(&[a.clone(), b]), 2_400);
        }
    }

    #[test]
    fn a_more_complete_copy_counts_before_one_of_a_newer_version() {
        // The session went on on `a` after it was copied to `b`, which has the newer version.
        let a = record("a", "1", OLD, &[("x", 900, 80_000)]);
        let b = record("b", "2", NEW, &[("x", 300, 40_000)]);
        assert_eq!(total(&[a.clone(), b]), 900);
        // Equally complete, so only the version differs, and the newer one may correct the older one.
        let b = record("b", "2", NEW, &[("x", 500, 80_000)]);
        assert_eq!(total(&[a.clone(), b]), 500);
        // Each session by itself: here `a` has more of `x`, and `b` more of `y`.
        let a = record("a", "1", OLD, &[("x", 900, 80_000), ("y", 10, 100)]);
        let b = record("b", "2", NEW, &[("x", 300, 40_000), ("y", 20, 200)]);
        assert_eq!(total(&[a, b]), 920);
        // Nobody knows which one is more complete, so the version does not decide either way.
        for (first, second) in [(900, 300), (300, 900)] {
            let a = record("a", "1", OLD, &[("x", first, 0)]);
            let b = record("b", "2", NEW, &[("x", second, 0)]);
            assert_eq!(total(&[a, b]), 900);
        }
        // One that says how complete it is counts before one that does not.
        let a = record("a", "1", NEW, &[("x", 900, 0)]);
        let b = record("b", "2", OLD, &[("x", 300, 10)]);
        assert_eq!(total(&[a, b]), 300);
    }

    /// The rule for recording and the one for reading agree: whatever is recorded counts, a warning only ever stops a
    /// higher count, and a lower one comes from a newer version alone.
    #[test]
    fn a_warning_and_the_highest_total_never_ask_for_opposite_things() {
        let mut due = 0;
        for (old_by, new_by) in [(OLD, OLD), (OLD, NEW), (NEW, OLD), (NEW, NEW), ("?", OLD)] {
            for (tokens, reach) in [
                (400, 0),
                (400, 50),
                (500, 0),
                (500, 50),
                (600, 50),
                (600, 90),
            ] {
                for (old_reach, may_repeat) in [(0, false), (0, true), (50, false), (50, true)] {
                    let old = record("a", "1", old_by, &[("x", 500, old_reach)]);
                    let new = record("a", "2", new_by, &[("x", tokens, reach)]);
                    let before = logs(std::slice::from_ref(&old));
                    let own = OwnDays::of(&before, "a");
                    let case =
                        format!("{old_by} {old_reach} -> {new_by} {tokens} {reach} {may_repeat}");
                    if !own.is_due(&new, may_repeat) {
                        continue;
                    }
                    due += 1;
                    assert_eq!(total(&[old, new]), tokens, "{case}");
                    assert!(tokens < 500 || !may_repeat, "{case}");
                    assert!(tokens > 500 || new_by > old_by || old_by == "?", "{case}");
                    assert_ne!(tokens, 500, "{case}");
                    assert!(reach >= old_reach, "{case}");
                }
            }
        }
        assert!(due > 10, "{due}");

        let old = [record("a", "1", OLD, &[("x", 500, 50)])];
        let logs = logs(&old);
        let own = OwnDays::of(&logs, "a");
        let lower = record("a", "2", NEW, &[("x", 400, 50)]);
        let higher = record("a", "2", NEW, &[("x", 600, 50)]);
        // While it warns, a newer version still corrects, and nothing raises.
        assert!(own.is_due(&lower, true) && own.is_due(&lower, false));
        assert!(!own.is_due(&higher, true) && own.is_due(&higher, false));
        // A day without a record is recorded all the same. Else one orphaned fork would stop an agent for good.
        let other = OwnDays::of(&logs, "b");
        assert!(other.is_due(&higher, true));
    }

    #[test]
    fn deleted_transcripts_are_no_correction() {
        let old = [record("a", "1", OLD, &[("x", 500, 50), ("y", 700, 60)])];
        let logs = logs(&old);
        let own = OwnDays::of(&logs, "a");
        for (sessions, is_due, why) in [
            (&[("x", 500, 50)][..], false, "one is gone"),
            (
                &[("x", 500, 50), ("z", 100, 60)],
                false,
                "another one is there",
            ),
            (
                &[("x", 500, 50), ("z", 1_700, 60)],
                false,
                "more, and one is gone",
            ),
            (
                &[("x", 500, 50), ("y", 600, 50)],
                false,
                "the end of one is gone",
            ),
            (&[("x", 400, 50), ("y", 600, 60)], true, "both are there"),
            (
                &[("x", 500, 50), ("y", 700, 60), ("z", 1, 1)],
                true,
                "one more",
            ),
            (&[("x", 500, 50), ("y", 700, 60)], false, "nothing is new"),
        ] {
            let new = record("a", "2", NEW, sessions);
            assert_eq!(own.is_due(&new, false), is_due, "{why}");
        }
        // Nobody knows whether the transcript is still whole, so the count only ever gets higher.
        let old = [record("a", "1", OLD, &[("x", 500, 0)])];
        let logs = self::logs(&old);
        let own = OwnDays::of(&logs, "a");
        assert!(!own.is_due(&record("a", "2", NEW, &[("x", 400, 0)]), false));
        assert!(own.is_due(&record("a", "2", NEW, &[("x", 600, 0)]), false));
    }

    /// Such as one with a session of Qwen Code that went on for days. A later version may tell the sessions apart.
    #[test]
    fn a_day_without_its_sessions_gets_them_later_and_is_never_frozen_by_that() {
        let whole =
            |device: &str, id, by, tokens| record(device, id, by, &[(&key(device), tokens, 0)]);
        let named = |id, by, x, y| record("a", id, by, &[("x", x, 50), ("y", y, 60)]);
        let is_due = |old: &Event, new: &Event, may_repeat| {
            OwnDays::of(&logs(std::slice::from_ref(old)), "a").is_due(new, may_repeat)
        };
        let old = whole("a", "1", OLD, 500);
        for (new, due, due_if_warned, why) in [
            (
                named("2", NEW, 200, 300),
                true,
                true,
                "the same, now with its sessions",
            ),
            (
                named("2", NEW, 200, 400),
                true,
                false,
                "more, with its sessions",
            ),
            (
                named("2", OLD, 200, 400),
                true,
                false,
                "more by the same version",
            ),
            (
                whole("a", "2", NEW, 600),
                true,
                false,
                "more, still without them",
            ),
            (
                named("2", NEW, 200, 200),
                false,
                false,
                "less, and a session may be gone",
            ),
            (
                whole("a", "2", NEW, 400),
                false,
                false,
                "less, and nobody knows why",
            ),
            (whole("a", "2", NEW, 500), false, false, "nothing is new"),
            (
                named("2", OLD, 200, 300),
                false,
                false,
                "the ID would decide",
            ),
        ] {
            assert_eq!(is_due(&old, &new, false), due, "{why}");
            assert_eq!(
                is_due(&old, &new, true),
                due_if_warned,
                "{why}, with a warning"
            );
            if due {
                let counted = total(std::slice::from_ref(&new));
                assert_eq!(total(&[new.clone(), old.clone()]), counted, "{why}");
                assert_eq!(total(&[old.clone(), new]), counted, "{why}");
            }
        }
        // From then on, it is corrected like any other day.
        let known = named("2", NEW, 200, 300);
        assert!(is_due(
            &known,
            &named("3", "ccusage 20.2.0", 200, 250),
            false
        ));
        // The other way round, nobody can tell whether every session is still there. The day keeps what it has.
        for tokens in [400, 500, 600] {
            assert!(!is_due(
                &known,
                &whole("a", "3", "ccusage 20.2.0", tokens),
                false
            ));
        }

        // Another device has the same two sessions. They count twice only until both have told them apart.
        let other = whole("b", "4", OLD, 500);
        let mut other_known = known.clone();
        (other_known.id, other_known.device) = ("5".into(), "b".into());
        for (events, sum) in [
            (vec![&old, &other], 1_000),
            (vec![&old, &known, &other], 1_000),
            (vec![&old, &other, &other_known], 1_000),
            (vec![&old, &known, &other, &other_known], 500),
        ] {
            let mut events: Vec<_> = events.into_iter().cloned().collect();
            assert_eq!(total(&events), sum);
            events.reverse();
            assert_eq!(total(&events), sum);
        }
    }

    #[test]
    fn neither_the_order_nor_what_is_there_twice_makes_a_difference() {
        let events = [
            record("a", "1", OLD, &[("x", 900, 800), ("y", 31, 0)]),
            record("a", "2", NEW, &[("x", 500, 800), ("y", 31, 0)]),
            // As high as the one before, so the ID decides.
            record("a", "3", NEW, &[("x", 503, 800), ("y", 28, 0)]),
            record(
                "b",
                "4",
                NEW,
                &[("x", 470, 700), ("y", 37, 0), ("z", 13, 5)],
            ),
            record("c", "5", OLD, &[("x", 500, 800), ("w", 7, 9)]),
        ];
        let expected = 503 + 37 + 13 + 7;
        let all = |logs: &Logs| {
            let days = used(logs).into_iter().map(|used| format!("{used:?}"));
            days.collect::<Vec<_>>()
        };
        let first = all(&logs(&events));
        // Every order of five.
        for mut number in 0..120 {
            let mut left = events.to_vec();
            let mut turned = Vec::new();
            for choices in (1..=events.len()).rev() {
                turned.push(left.remove(number % choices));
                number /= choices;
            }
            assert_eq!(total(&turned), expected);
            assert_eq!(all(&logs(&turned)), first);
            // Some of them again, and the whole log of a device under another name too, as sync tools leave it.
            let mut logs = logs(&[&turned[..], &turned[..3]].concat());
            let copy = logs["a"].clone();
            logs.insert("a (copy)".into(), copy);
            assert_eq!(all(&logs), first);
        }
        // What a shorter log would keep: of each device, the one that counts.
        let kept = [&events[2..3], &events[3..]].concat();
        assert_eq!(all(&logs(&kept)), first);
    }

    #[test]
    fn a_day_that_is_shared_in_part_is_split_by_the_models_of_each_device() {
        let mut a = record("a", "1", NEW, &[("x", 600, 9), ("y", 400, 9)]);
        // 100 belong to no model.
        *parts_of(&mut a).1 = [
            ("big".into(), [1, 2, 3, 593]),
            ("small".into(), [0, 301, 0, 0]),
        ]
        .into();
        let alone = [a.clone()];
        let alone = logs(&alone);
        assert_eq!(
            used(&alone),
            [Used {
                agent: "claude",
                day: DAY.parse().unwrap(),
                models: [("big", [1, 2, 3, 593]), ("small", [0, 301, 0, 0])].into(),
                other: 100,
            }]
        );
        let b = record("b", "2", NEW, &[("x", 600, 10)]);
        let logs = logs(&[a, b]);
        let used = used(&logs);
        // Two fifths of each are left, rounded down, and the largest gets the rest.
        let expected = [("big", [0, 0, 1, 239]), ("small", [0, 120, 0, 0])];
        assert_eq!((&used[0].models, used[0].other), (&expected.into(), 40));
        assert_eq!(used[1].models, [("opus", [600, 0, 0, 0])].into());
    }

    #[test]
    fn a_record_that_no_buddy_writes_does_no_harm() {
        let good = record("a", "1", NEW, &[("x", 5, 9)]);
        let mut events = vec![good];
        for day in [
            "",
            "2026-12-31T00:00",
            "20261231",
            "2026-02-30",
            "yesterday",
        ] {
            let mut event = record("b", day, NEW, &[("y", 7, 9)]);
            *parts_of(&mut event).0 = day.into();
            // Nor would one be recorded.
            let none = Logs::new();
            assert!(!OwnDays::of(&none, "b").is_due(&event, false));
            events.push(event);
        }
        events.push(record("c", "3", "", &[]));
        assert_eq!(total(&events), 5);
        // A version that cannot be read is the oldest, and numbers end at their end.
        events.push(record("a", "4", "ccusage next", &[("x", 9, 9)]));
        assert_eq!(total(&events), 5);
        for session in ["x", "z"] {
            parts_of(&mut events[0])
                .2
                .insert(session.into(), [u64::MAX, 9].into());
        }
        assert_eq!(total(&events), u64::MAX);
        let mut numbers = [u64::MAX, u64::MAX, 1];
        scale(&mut numbers, 10);
        assert_eq!(numbers, [6, 4, 0]);
    }
}
