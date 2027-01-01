//! The sessions in which something goes on, for a list to choose from, and what each does now.

use super::{Event, State};
use crate::base::text::{ago, span};

/// A session that waits or works, or that has finished and whose bottle nobody has opened.
pub struct Active<'a> {
    /// The event that says so.
    pub event: &'a Event,
    /// Its folder now: that of its last event, also if that came after its bottle. `buddy note` names the same one.
    pub folder: &'a str,
    /// Since when it works without a break, if it works.
    began: Option<u64>,
}

impl Active<'_> {
    /// What it does now and since when, which also tells two sessions in one folder apart. Of a session that waits or has
    /// finished, in the words of its bottle.
    pub fn doing(&self, now: u64) -> String {
        match self.began {
            Some(began) => match span(now.saturating_sub(began)) {
                Some(span) => format!("working for {span}"),
                None => "working".into(),
            },
            None => format!("{} · {}", self.event.news(), ago(self.event.age(now))),
        }
    }
}

impl State {
    /// Those of this agent on this device. Whoever waits goes first, then whoever works, and then the finished bottles.
    /// Within the first and the last, the order is that of `by_urgency`. Of those that work, the one that began last
    /// goes first, because it is the one that the user has just talked to. It keeps its place while it works on.
    pub fn active(&self, now: u64, device: &str, host: &str) -> Vec<Active<'_>> {
        let without_work = |event| Active {
            event,
            folder: self.folder(event),
            began: None,
        };
        let working = self.sessions.values().filter(|s| s.works(now));
        let mut working: Vec<Active> = working
            .map(|session| Active {
                event: &session.last,
                folder: &session.last.project,
                began: Some(session.since),
            })
            .collect();
        working.sort_by(|a, b| {
            let by_start = b.began.cmp(&a.began);
            by_start.then_with(|| a.event.session.cmp(&b.event.session))
        });
        let mut active: Vec<Active> = self.waiting(now).into_iter().map(without_work).collect();
        active.extend(working);
        active.extend(self.finished_bottles(now).into_iter().map(without_work));
        active.retain(|active| active.event.device == device && active.event.host == host);
        active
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
    fn active(state: &State) -> Vec<(String, String)> {
        let active = state.active(NOW, "a", "claude");
        let shown = active
            .iter()
            .map(|active| (active.event.session.clone(), active.doing(NOW)));
        shown.collect()
    }

    fn pairs(expected: &[(&str, &str)]) -> Vec<(String, String)> {
        let own = |(session, doing): &(&str, &str)| (session.to_string(), doing.to_string());
        expected.iter().map(own).collect()
    }

    #[test]
    fn whoever_waits_goes_first_then_whoever_works_and_then_what_has_finished() {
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
            // Nobody knows what these do.
            event("gone", 11, Working),
            event("ended", 1, Ended),
            event("expired", 12 * 60, NeedsYou),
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
        ]);
        assert_eq!(active(&state(events.clone())), expected);
        // The order of the sessions in the log makes no difference.
        events.sort_by_key(|event| std::cmp::Reverse(event.session.clone()));
        assert_eq!(active(&state(events.clone())), expected);

        // A bottle that was opened is read. Who waits goes on to do so.
        for bottle in ["done-3", "waits-1"] {
            let bottle = bottle.into();
            events.push(event("", 0, Kind::Opened { bottle }));
        }
        let left = active(&state(events));
        assert_eq!(left.len(), expected.len() - 1);
        assert!(left.iter().all(|(session, _)| session != "done"));
    }

    #[test]
    fn only_sessions_of_this_agent_on_this_device_count() {
        let mut elsewhere = event("elsewhere", 1, Kind::NeedsYou);
        elsewhere.device = "b".into();
        let mut codex = event("codex", 1, Kind::Working);
        codex.host = "codex".into();
        let own = event("own", 0, Kind::Working);
        let state = state(vec![elsewhere, codex, own]);
        assert_eq!(active(&state), pairs(&[("own", "working")]));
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
            assert_eq!(active(&state(events)), pairs(&[("s", doing)]));
        }
    }
}
