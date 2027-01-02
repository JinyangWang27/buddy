//! The sessions of an agent that the user may have something to say to, for a list to choose from, and what each does now.

use std::collections::BTreeSet;

use super::{Event, Kind, State};
use crate::base::text::{ago, span};
use crate::base::time::DAY;

/// An idle session is listed for less than this after its last event. That is long enough for a weekend. Without a limit,
/// one that was killed would stay for ever, because it never reports its end.
const LONGEST_IDLE: u64 = 3 * DAY;

/// A session and what it does now.
pub struct SessionNow<'a> {
    /// The event that says so.
    pub event: &'a Event,
    /// Its folder now: that of its last event, also if that came after its bottle. `buddy note` names the same one.
    pub folder: &'a str,
    activity: Activity,
}

enum Activity {
    /// It waits, or has finished and nobody has opened its bottle. The event says which.
    Bottle,
    /// Without a break since this time.
    Works { since: u64 },
    /// It has not ended, and there is nothing to tell of it.
    Idle,
}

impl SessionNow<'_> {
    /// What it does now and since when, which also tells two sessions in one folder apart. Of a session that waits or has
    /// finished, in the words of its bottle.
    pub fn doing(&self, now: u64) -> String {
        let lasting = |what: &str, since: u64| match span(now.saturating_sub(since)) {
            Some(span) => format!("{what} for {span}"),
            None => what.into(),
        };
        match self.activity {
            Activity::Bottle => format!("{} · {}", self.event.news(), ago(self.event.age(now))),
            Activity::Works { since } => lasting("working", since),
            Activity::Idle => lasting("idle", self.event.at),
        }
    }
}

impl State {
    /// Those of this agent on this device, each once. Whoever waits goes first, then whoever works, then the finished
    /// bottles, and then whoever is idle. Within the first and the third, the order is that of `by_urgency`. Of those that
    /// work, the one that began last goes first, because it is the one that the user has just talked to. It keeps its
    /// place while it works on. Of the idle ones, the one that was heard of last goes first.
    pub fn sessions_now(&self, now: u64, device: &str, host: &str) -> Vec<SessionNow<'_>> {
        let with_bottle = |event| SessionNow {
            event,
            folder: self.folder(event),
            activity: Activity::Bottle,
        };
        let is_own = |event: &Event| event.device == device && event.host == host;
        let own = || self.sessions.values().filter(|s| is_own(&s.last));

        let mut working: Vec<_> = own().filter(|session| session.works(now)).collect();
        working.sort_by(|a, b| {
            let by_start = b.since.cmp(&a.since);
            by_start.then_with(|| a.last.session.cmp(&b.last.session))
        });
        let working = working.into_iter().map(|session| SessionNow {
            event: &session.last,
            folder: &session.last.project,
            activity: Activity::Works {
                since: session.since,
            },
        });
        let waiting = self.waiting(now).into_iter().filter(|e| is_own(e));
        let finished = self.finished_bottles(now).into_iter().filter(|e| is_own(e));
        let mut sessions: Vec<SessionNow> = waiting.map(with_bottle).collect();
        sessions.extend(working);
        sessions.extend(finished.map(with_bottle));

        let listed: BTreeSet<&str> = sessions.iter().map(|s| &*s.event.session).collect();
        let mut idle: Vec<&Event> = own()
            .map(|session| &session.last)
            .filter(|last| last.kind != Kind::Ended && last.age(now) < LONGEST_IDLE)
            .filter(|last| !listed.contains(&*last.session))
            .collect();
        idle.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.session.cmp(&b.session)));
        sessions.extend(idle.into_iter().map(|event| SessionNow {
            event,
            folder: &event.project,
            activity: Activity::Idle,
        }));
        sessions
    }

    /// The folder that the session of this event was in last.
    fn folder<'a>(&'a self, event: &'a Event) -> &'a str {
        let key = (
            event.device.clone(),
            event.host.clone(),
            event.session.clone(),
        );
        let last = self.sessions.get(&key).map_or(event, |s| &s.last);
        &last.project
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::LONGEST_IDLE;

    const NOW: u64 = 1_800_000_000_000;

    fn event(session: &str, minutes: u64, kind: Kind) -> Event {
        Event {
            schema: SCHEMA,
            id: format!("{session}-{minutes}"),
            device: "a".into(),
            device_label: "desk".into(),
            at: NOW - minutes * MINUTE,
            host: "claude".into(),
            session: session.into(),
            project: "web".into(),
            kind,
        }
    }

    fn state(events: Vec<Event>) -> State {
        State::fold(&Logs::from([("a".into(), events)]))
    }

    /// Each session with what it does.
    fn listed(state: &State) -> Vec<(String, String)> {
        let sessions = state.sessions_now(NOW, "a", "claude");
        let shown = sessions
            .iter()
            .map(|one| (one.event.session.clone(), one.doing(NOW)));
        shown.collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        let own = |(session, doing): &(&str, &str)| (session.to_string(), doing.to_string());
        expected.iter().map(own).collect()
    }

    #[test]
    fn who_waits_goes_first_then_who_works_what_has_finished_and_who_is_idle() {
        use Kind::{Ended, Finished, NeedsYou, Working};
        let mut events = vec![
            event("done-long-ago", 90, Finished),
            event("done", 3, Finished),
            event("closed", 5, Finished),
            event("closed", 4, Ended),
            event("waits", 1, NeedsYou),
            event("waits-long", 70, NeedsYou),
            // It began first and was heard of last.
            event("works-long", 9, Working),
            event("works-long", 1, Working),
            event("works", 2, Working),
            event("works-too", 2, Working),
            event("ended", 1, Ended),
            // What these did is too long ago.
            event("expired", 12 * 60, NeedsYou),
            event("unread", 30 * 60, Finished),
            event("quiet", 10, Working),
            event("quiet-too", 10, Working),
        ];
        let expected = pairs(&[
            ("waits-long", "waiting for you · 1h ago"),
            ("waits", "waiting for you · 1m ago"),
            ("works", "working for 2m"),
            ("works-too", "working for 2m"),
            ("works-long", "working for 9m"),
            ("done", "finished · 3m ago"),
            ("closed", "finished · 5m ago"),
            ("done-long-ago", "finished · 1h ago"),
            ("quiet", "idle for 10m"),
            ("quiet-too", "idle for 10m"),
            ("expired", "idle for 12h"),
            ("unread", "idle for 30h"),
        ]);
        assert_eq!(listed(&state(events.clone())), expected);
        // The order of the sessions in the log makes no difference.
        events.sort_by_key(|event| std::cmp::Reverse(event.session.clone()));
        assert_eq!(listed(&state(events.clone())), expected);

        // A bottle that was opened is read. Who waits goes on to do so, and who has ended is gone.
        for bottle in ["done-3", "waits-1", "closed-5"] {
            let opened = Kind::Opened {
                bottle: bottle.into(),
            };
            events.push(event(&format!("opens-{bottle}"), 0, opened));
        }
        let mut left = expected;
        left.retain(|(session, _)| session != "done" && session != "closed");
        let place = left.iter().position(|(session, _)| session == "quiet");
        left.insert(place.unwrap(), ("done".into(), "idle for 3m".into()));
        assert_eq!(listed(&state(events)), left);
    }

    #[test]
    fn an_idle_session_is_listed_for_less_than_three_days() {
        use Kind::{Ended, Finished, NeedsYou, Working};
        for kind in [Working, NeedsYou, Finished] {
            let mut last = event("s", 0, kind);
            last.at = NOW - LONGEST_IDLE;
            assert_eq!(listed(&state(vec![last.clone()])), []);
            last.at += 1;
            let expected = pairs(&[("s", "idle for 71h")]);
            assert_eq!(listed(&state(vec![last.clone()])), expected);
            last.kind = Ended;
            assert_eq!(listed(&state(vec![last])), []);
        }
    }

    #[test]
    fn a_session_whose_bottle_was_just_opened_is_idle_and_has_no_time_yet() {
        let bottle = "s-0".into();
        let opened = event("", 0, Kind::Opened { bottle });
        let state = state(vec![event("s", 0, Kind::Finished), opened]);
        assert_eq!(listed(&state), pairs(&[("s", "idle")]));
    }

    #[test]
    fn only_sessions_of_this_agent_on_this_device_count() {
        let mut elsewhere = event("elsewhere", 1, Kind::NeedsYou);
        elsewhere.device = "b".into();
        let mut codex = event("codex", 1, Kind::Working);
        codex.host = "codex".into();
        // The same of sessions that are idle.
        let idle = |event: &Event| Event {
            id: format!("{}-idle", event.id),
            session: format!("{}-idle", event.session),
            at: NOW - 60 * MINUTE,
            kind: Kind::Working,
            ..event.clone()
        };
        let (elsewhere_idle, codex_idle) = (idle(&elsewhere), idle(&codex));
        // With the ID of one that is listed here.
        let mut same = idle(&codex);
        same.session = "own".into();
        let own = event("own", 60, Kind::Working);
        let events = vec![elsewhere, codex, elsewhere_idle, codex_idle, same, own];
        assert_eq!(listed(&state(events)), pairs(&[("own", "idle for 1h")]));
    }

    #[test]
    fn work_counts_from_its_start_until_there_is_a_break() {
        let works = |minutes| event("s", minutes, Kind::Working);
        for (events, doing) in [
            (
                vec![works(30), works(21), works(12), works(3)],
                "working for 30m",
            ),
            // Nothing was heard of it for ten minutes.
            (vec![works(30), works(13), works(4)], "working for 13m"),
            (vec![works(30), works(3), works(1)], "working for 3m"),
            (
                vec![works(9), event("s", 5, Kind::Finished), works(4)],
                "working for 4m",
            ),
            (
                vec![works(9), event("s", 5, Kind::NeedsYou), works(2)],
                "working for 2m",
            ),
            (vec![works(0)], "working"),
        ] {
            assert_eq!(listed(&state(events)), pairs(&[("s", doing)]));
        }
    }
}
