//! `buddy tokens on` and `off`, and the days that are stored: which ones are due, and what goes into the event log.

use std::collections::BTreeMap;
use std::io::{self, ErrorKind};
use std::time::Duration;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::agent::ccusage::{self, AgentUse, Ccusage, Count, Day, DayCount, ModelUse, Parts};
use crate::base::names::new_id;
use crate::base::stdio::{confirm, say};
use crate::base::time;
use crate::events::tokens::{Change, MOST_NAMED, OwnDays, SessionUse, key, used};
use crate::events::{Event, Kind, Logs, SCHEMA};
use crate::store::{Gap, Reader, Store};
use crate::sync;

/// How long to wait while another call writes a day, which takes some milliseconds.
const PATIENCE: Duration = Duration::from_secs(5);

/// What the user agrees to.
const TERMS: &str = "\
Buddy will store how many tokens your agents use each day, so that the totals stay when they delete their sessions.

- Read: ccusage reads the sessions of your agents, as `buddy tokens` already has it do. They hold your prompts and your \
code. Buddy gets only the counts.
- Stored: for each day that is over and each agent, the tokens of each model, and for each session a short hash of its ID, \
its tokens and when it was last active that day. No prompt and no price. If Buddy is connected to that agent, its log \
already has the ID with the name of the project, so the two can be matched.
- Synced: this goes into the event log of this device. If you have set up `buddy sync`, it goes to your repository with \
the rest of the log, and what was sent stays there.

Nothing runs by itself. Days are stored when you type `buddy tokens`, so do that before your agents delete their \
sessions. Claude Code does so after 30 days. `buddy tokens off` stops it.";

/// The file that is there while days are stored.
#[derive(Default, Serialize, Deserialize)]
struct Switch {
    /// The version with which all days were last compared. Most days that it counts lower lack a part of their
    /// transcripts, so it is asked about them only once.
    compared: Option<String>,
}

pub fn is_on(store: &Store) -> io::Result<bool> {
    Ok(store.tokens_switch()?.is_some())
}

/// Turns it on if the user agrees or `is_agreed` already, and stores the days that are there.
pub fn on(is_agreed: bool) -> io::Result<()> {
    let store = Store::open()?;
    if is_on(&store)? {
        return say("Buddy already stores the tokens of each day. Nothing was changed.");
    }
    say(TERMS)?;
    if !(is_agreed || confirm("Store them?")?) {
        return say("Nothing was changed.");
    }
    let ccusage = ccusage::find(&store)?;
    // Held while ccusage counts, so that a `buddy tokens off` that comes meanwhile waits and then has the last word. Without
    // any patience, because this could otherwise turn it on after an `off` that waited too.
    let lock = store.lock_tokens(Duration::ZERO)?;
    // Without an answer of ccusage, it stays off.
    let count = ccusage.count()?;
    store.turn_tokens_on(&serde_json::to_vec(&Switch::default())?)?;
    drop(lock);
    say("\nBuddy stores the tokens of each day from now on.")?;
    let today = super::today(time::now());
    let stored = store_days(&store, &ccusage, &count, today, |days| {
        say(&format!("Asking ccusage about {}.", in_days(days)))
    })?;
    if !is_on(&store)? {
        return say("It was turned off meanwhile.");
    }
    say(&match stored {
        0 => "No day was new.".into(),
        days => format!("{} stored. `buddy tokens` shows the total.", in_days(days)),
    })
}

fn in_days(days: usize) -> String {
    format!("{days} {}", if days == 1 { "day" } else { "days" })
}

pub fn off() -> io::Result<()> {
    let store = Store::open()?;
    // `buddy tokens on` holds it until ccusage has answered.
    let _lock = store.lock_tokens(ccusage::PATIENCE + PATIENCE)?;
    if !is_on(&store)? {
        return say("Buddy does not store tokens. Nothing was changed.");
    }
    store.turn_tokens_off()?;
    say("Buddy stores no more tokens. What is stored stays.")
}

/// Records every day before `today` that is not in the log of this device yet, and those of which ccusage now has a count
/// that is to take the place of the recorded one. Returns how many days got a record. Calls `tell` with how many it has to
/// ask for, if any.
///
/// Each day is written by itself, so what is done stays if this is stopped, and the next call goes on. One that ccusage
/// cannot answer keeps no other from being stored, because the sessions of those may be gone soon. While ccusage is asked,
/// another call may store days or turn this off, so each day is looked at again before it is written.
pub(super) fn store_days(
    store: &Store,
    ccusage: &Ccusage,
    count: &Count,
    today: Date,
    tell: impl FnOnce(usize) -> io::Result<()>,
) -> io::Result<usize> {
    // A day may be recorded already, from sessions that were still whole.
    if let Some(why) = sync::held_back(store).filter(|why| why.may_hide_events()) {
        let why = why.text(store.known_device().as_deref());
        return Err(io::Error::other(format!("no day was stored: {why}")));
    }
    let device = store.device()?;
    let mut reader = store.reader();
    let own = own_days(&mut reader, &device)?;
    let by = format!("ccusage {}", count.version);
    let switch = store.tokens_switch()?.unwrap_or_default();
    let switch: Switch = serde_json::from_slice(&switch).unwrap_or_default();
    let is_compared = switch.compared.as_ref() == Some(&by);

    let may_repeat = |used: &AgentUse| count.repeated.contains(&used.agent);
    let is_to_ask = |day: Date, used: &AgentUse| {
        let place = (used.agent.as_str(), day);
        match own.change(place, count.version, used.total, may_repeat(used)) {
            Some(Change::New) => used.total > 0,
            Some(Change::Higher) => true,
            Some(Change::Lower | Change::Same) => !is_compared,
            None => false,
        }
    };
    let days = count.days.iter().filter(|day| {
        let Day { date, agents } = day;
        *date < today && agents.iter().any(|used| is_to_ask(*date, used))
    });
    let days: Vec<_> = days.map(|day| day.date).collect();
    if !days.is_empty() {
        tell(days.len())?;
    }
    let name = store.device_name(&device);
    // Under one lock until the day is written. Nothing that takes long happens meanwhile.
    let mut write = |day: Date, count_of_day: DayCount| -> io::Result<Written> {
        let _lock = store.lock_tokens(PATIENCE)?;
        if !is_on(store)? {
            return Ok(Written::IsOff);
        }
        let own = own_days(&mut reader, &device)?;
        let DayCount { agents, repeated } = count_of_day;
        let events = agents.into_iter().filter(|used| used.total > 0);
        let events = events.filter_map(|used| {
            let may_repeat = may_repeat(&used) || repeated.contains(&used.agent);
            let event = Event {
                schema: SCHEMA,
                id: new_id(),
                device: device.clone(),
                device_label: name.clone(),
                at: time::now(),
                host: used.agent.clone(),
                session: String::new(),
                project: String::new(),
                kind: kind(used, day, &by, &device),
            };
            own.is_due(&event, may_repeat).then_some(event)
        });
        let events: Vec<_> = events.collect();
        if events.is_empty() {
            return Ok(Written::Nothing);
        }
        store.append_all(&device, &events)?;
        Ok(Written::Day)
    };
    let mut stored = 0;
    let mut failure = None;
    let mut was_off = false;
    for day in days {
        let count_of_day = match ccusage.day(count.version, day) {
            Ok(count) => count,
            // None of the others would do better.
            Err(e) if matches!(e.kind(), ErrorKind::Interrupted | ErrorKind::TimedOut) => {
                failure = Some(e);
                break;
            }
            Err(e) => {
                failure.get_or_insert(e);
                continue;
            }
        };
        match write(day, count_of_day) {
            Ok(Written::Day) => stored += 1,
            Ok(Written::Nothing) => {}
            Ok(Written::IsOff) => {
                was_off = true;
                break;
            }
            Err(e) => {
                failure = Some(e);
                break;
            }
        }
    }
    if stored > 0 {
        sync::request(store);
    }
    if let Some(e) = failure {
        return Err(e);
    }
    // It may be on again, but not all days were compared.
    if is_compared || was_off {
        return Ok(stored);
    }
    let _lock = store.lock_tokens(PATIENCE)?;
    if is_on(store)? {
        let switch = Switch { compared: Some(by) };
        store.turn_tokens_on(&serde_json::to_vec(&switch)?)?;
    }
    Ok(stored)
}

/// What came of one day.
enum Written {
    Day,
    /// Another call has stored it, or it may not take the place of what is there.
    Nothing,
    /// The user has turned it off meanwhile.
    IsOff,
}

/// What this device has recorded so far. Only that tells what is due, so a log of another device may be unreadable.
fn own_days<'a>(reader: &'a mut Reader, device: &str) -> io::Result<OwnDays<'a>> {
    reader.poll();
    let is_own = |gap: &&Gap| gap.is_of_all_logs() || gap.is_of_whole_log(device);
    if let Some(gap) = reader.gaps().iter().find(is_own) {
        return Err(io::Error::other(format!("no day was stored: {gap}")));
    }
    Ok(OwnDays::of(reader.logs(), device))
}

fn kind(used: AgentUse, day: Date, by: &str, device: &str) -> Kind {
    let mut models = BTreeMap::new();
    for ModelUse { model, parts } in used.models {
        let all: &mut [u64; 4] = models.entry(model).or_default();
        let parts = [
            parts.input,
            parts.output,
            parts.cache_write,
            parts.cache_read,
        ];
        for (all, more) in all.iter_mut().zip(parts) {
            *all = all.saturating_add(more);
        }
    }
    if models.len() > MOST_NAMED {
        // Then all of it belongs to no model.
        models.clear();
    }
    let mut sessions = used.sessions;
    if sessions.is_empty() || sessions.len() > MOST_NAMED {
        // The day stands as one session that no other device has, and nobody knows how complete it is.
        let all = SessionUse {
            tokens: used.total,
            reach: 0,
        };
        sessions = [(key(device), all)].into();
    }
    Kind::Used {
        day: day.to_string(),
        by: by.into(),
        models,
        sessions,
    }
}

/// What all devices have stored, as if one ccusage had counted it.
pub(super) fn days(logs: &Logs) -> Vec<Day> {
    let days = used(logs).into_iter().map(|used| {
        let models = used.models.into_iter();
        let models = models.map(
            |(model, [input, output, cache_write, cache_read])| ModelUse {
                model: model.into(),
                parts: Parts {
                    input,
                    output,
                    cache_write,
                    cache_read,
                },
            },
        );
        let models: Vec<_> = models.collect();
        let parts = models
            .iter()
            .map(|used| used.parts)
            .fold(Parts::default(), Parts::plus);
        let agent = AgentUse {
            agent: used.agent.into(),
            parts,
            total: parts.sum().unwrap_or(u64::MAX).saturating_add(used.other),
            models,
            sessions: BTreeMap::new(),
        };
        Day {
            date: used.day,
            agents: vec![agent],
        }
    });
    days.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_without_usable_sessions_stands_for_itself_and_is_like_that_of_no_other_device() {
        let used = |sessions: usize, models: usize| {
            let parts = Parts {
                input: 1,
                ..Parts::default()
            };
            AgentUse {
                agent: "qwen".into(),
                parts,
                total: 7,
                models: (0..models)
                    .map(|n| ModelUse {
                        model: n.to_string(),
                        parts,
                    })
                    .collect(),
                sessions: (0..sessions)
                    .map(|n| (n.to_string(), [1, 1].into()))
                    .collect(),
            }
        };
        let of = |used: AgentUse, device: &str| {
            let day = "2026-12-31".parse().unwrap();
            let Kind::Used {
                models, sessions, ..
            } = kind(used, day, "ccusage 20.1.8", device)
            else {
                unreachable!()
            };
            (models, sessions)
        };
        let whole = |device| [(key(device), SessionUse::from([7, 0]))].into();
        let (models, sessions) = of(used(0, 1), "a");
        assert_eq!((models.len(), &sessions), (1, &whole("a")));
        assert_ne!(sessions, of(used(0, 1), "b").1);
        // With more names, no reader would understand the event, and the day would be recorded again each time.
        let (models, sessions) = of(used(MOST_NAMED, MOST_NAMED), "a");
        assert_eq!((models.len(), sessions.len()), (MOST_NAMED, MOST_NAMED));
        let (models, sessions) = of(used(MOST_NAMED + 1, MOST_NAMED + 1), "a");
        assert_eq!((models.len(), sessions), (0, whole("a")));
    }
}
