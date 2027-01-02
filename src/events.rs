//! What happened in agent sessions, and the shared state that follows from it.
//!
//! Everything here is deterministic. Time and identifiers come from the caller.

mod folders;
mod line_fields;
mod notes;
mod sessions;
pub mod tokens;

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::base::text::{ago, clean};
use crate::base::time::MINUTE;

pub use folders::{
    Added, MOST_FOLDERS, NoteFolder, SessionFolder, add_folder, called_folders, find_folder,
    folder_of, remove_folder,
};
pub use notes::{MOST_NOTES, Notes, SessionNote, keep};
pub use sessions::SessionNow;

pub const SCHEMA: u32 = 1;

/// A session that keeps working records it again after this long.
pub const HEARTBEAT: u64 = MINUTE;
/// Without an event for this long, a working session no longer counts as working.
pub const WORKING_STALE: u64 = 10 * MINUTE;
/// After this long without an event of any kind, nothing is happening.
pub const NAP_AFTER: u64 = 10 * MINUTE;
/// Bottles and waving stop after this long, in case a session never reported its end.
pub const EXPIRY: u64 = 12 * 60 * MINUTE;

/// One line in a device's log. Add nothing private here, these files leave the device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    #[serde(rename = "v")]
    pub schema: u32,
    pub id: String,
    pub device: String,
    /// The name the device had when it wrote the event. Older lines may hold the host name.
    pub device_label: String,
    /// Milliseconds since the Unix epoch, by the clock of the device that wrote it.
    pub at: u64,
    pub host: String,
    pub session: String,
    pub project: String,
    #[serde(flatten)]
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    Working,
    NeedsYou,
    Finished,
    Ended,
    /// Someone read the bottle left by the event with this ID.
    Opened {
        bottle: String,
    },
    /// A Buddy came into being. It belongs to no session, so host, session and project are empty. The
    /// values are as they were written, `identity` checks them.
    Hatched {
        /// The ID of the Buddy.
        buddy: String,
        name: String,
        species: String,
    },
    /// The Buddy with this ID got another name. Otherwise like `Hatched`.
    Renamed {
        buddy: String,
        name: String,
    },
    /// The Buddy with this ID became another species. Otherwise like `Hatched`.
    Transformed {
        buddy: String,
        species: String,
    },
    /// The user evolved the Buddy with this ID to the form with this key. Otherwise like `Hatched`.
    Evolved {
        buddy: String,
        form: String,
    },
    /// What the agent in `host` used in one day, as the program in `by` counted it. Always the whole of it and never what was
    /// added since an earlier one. It belongs to no session, so session and project are empty. `tokens` adds them up.
    Used {
        /// In UTC, such as `2026-12-31`.
        day: String,
        /// With its version, such as `ccusage 20.1.8`.
        by: String,
        models: BTreeMap<String, tokens::Parts>,
        /// By a key that is made from the ID of each.
        sessions: BTreeMap<String, tokens::SessionUse>,
    },
}

impl Kind {
    /// Whether it says what a session does.
    pub fn is_of_session(&self) -> bool {
        matches!(
            self,
            Self::Working | Self::NeedsYou | Self::Finished | Self::Ended
        )
    }
}

/// The device that shows the events, as it is called now.
pub struct OwnDevice {
    pub id: String,
    pub name: String,
    /// Of its sessions, those that the user gave a name.
    pub sessions: Vec<SessionName>,
}

/// What the user calls a session of this device. It is never part of an event, because it may say what the user works
/// on, and events leave the device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionName {
    pub host: String,
    pub session: String,
    pub name: String,
}

impl SessionName {
    pub fn is_of(&self, event: &Event) -> bool {
        self.host == event.host && self.session == event.session
    }
}

impl Event {
    /// Reads one complete line. Anything this version does not understand is `None`.
    pub fn parse(line: &[u8]) -> Option<Self> {
        line_fields::read(line)
            .ok()
            .filter(|event: &Self| event.schema == SCHEMA)
    }

    /// Whether a line cannot be an event of any version, or the beginning of one.
    ///
    /// A JSON object that `parse` does not understand is no reason to worry: a newer Buddy wrote it, here or
    /// on another device, or it breaks a rule and counts for nothing on every device. An object that stops
    /// before its end is a write that was interrupted. That event was never recorded, and it makes no
    /// difference whether its line is still the last one or was closed so that others could follow.
    pub fn is_damaged(line: &[u8]) -> bool {
        let line = line.trim_ascii();
        if line.is_empty() {
            return false;
        }
        /// Checks the fields and keeps none.
        #[derive(Deserialize)]
        struct Object {}

        // Such a struct could also be read from a list.
        let is_object = line.starts_with(b"{");
        let is_cut = match serde_json::from_slice::<Object>(line) {
            Ok(Object {}) if is_object => false,
            Err(e) if e.is_eof() && is_object => true,
            _ => return true,
        };
        // What is ignored was not checked for UTF-8. The cut may go through a character.
        str::from_utf8(line).is_err_and(|e| !is_cut || e.error_len().is_some())
    }

    /// A clock that runs ahead makes an event look new, never negative.
    fn age(&self, now: u64) -> u64 {
        now.saturating_sub(self.at)
    }

    pub fn needs_you(&self) -> bool {
        self.kind == Kind::NeedsYou
    }

    /// What a bottle says of its session.
    fn news(&self) -> &'static str {
        if self.needs_you() {
            "waiting for you"
        } else {
            "finished"
        }
    }

    /// The name to show for the device that wrote it. This device appears under its current one, whatever
    /// it was called when it wrote the event.
    pub fn device_name(&self, own: Option<&OwnDevice>) -> String {
        clean(match own {
            Some(own) if own.id == self.device => &own.name,
            _ => &self.device_label,
        })
    }

    /// What the user calls its session, if that is one of this device.
    fn session_name(&self, own: Option<&OwnDevice>) -> Option<String> {
        let own = own.filter(|own| own.id == self.device)?;
        let known = own.sessions.iter().find(|known| known.is_of(self))?;
        Some(clean(&known.name))
    }

    /// The bottle's text from complete to shortest, so narrow panes can pick one that fits. Of a
    /// session with a name, the name stays the longest, since it tells two in one folder apart. Only if it is too long
    /// by itself, the project stands alone.
    pub fn lines(&self, now: u64, own: Option<&OwnDevice>) -> Vec<String> {
        let (host, project) = (clean(&self.host), clean(&self.project));
        let device = self.device_name(own);
        let news = self.news();
        let ago = ago(self.age(now));
        let name = self.session_name(own);
        let place = match &name {
            Some(name) => format!("{project} · {name}"),
            None => project.clone(),
        };
        let mut lines = vec![
            format!("{host} · {place} · {device} — {news} · {ago}"),
            format!("{place} · {device} — {news} · {ago}"),
            format!("{place} — {news} · {ago}"),
            format!("{place} — {news}"),
        ];
        if let Some(name) = name {
            lines.push(format!("{name} — {news}"));
            lines.push(format!("{project} — {news}"));
        }
        lines
    }
}

/// Which of two sessions the user should look at first. The only rule about this, for every list and
/// choice. Whoever waits goes first, and the longest wait before the others. Of what has finished, the
/// latest goes first, because old news is stale. The ID decides between equal times, so that the order in
/// which logs are read never does.
fn by_urgency(a: &Event, b: &Event) -> Ordering {
    let order = match (a.needs_you(), b.needs_you()) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (true, true) => a.at.cmp(&b.at),
        (false, false) => b.at.cmp(&a.at),
    };
    order.then_with(|| a.id.cmp(&b.id))
}

/// Whether a tool call says something new, given the session's last recorded state.
pub fn work_is_news(last: Option<&Event>, now: u64) -> bool {
    last.is_none_or(|last| last.kind != Kind::Working || now.abs_diff(last.at) >= HEARTBEAT)
}

/// Events by log file name without its extension, each in file order.
pub type Logs = BTreeMap<String, Vec<Event>>;

/// The union of all logs, each event once. Every fold reads it through this. Events of a session keep
/// the order of its device's log, and nothing else about the order means anything.
pub fn in_order(logs: &Logs) -> impl Iterator<Item = &Event> {
    let mut seen = HashSet::new();
    // A device's own file comes first. Copies left by sync tools can then only add
    // what that file is still missing, which is always newer.
    [true, false]
        .into_iter()
        .flat_map(move |own| {
            logs.iter()
                .flat_map(|(name, events)| events.iter().map(move |event| (name, event)))
                .filter(move |(name, event)| (event.device == **name) == own)
        })
        .map(|(_, event)| event)
        .filter(move |event| seen.insert(event.id.as_str()))
}

/// The events with which a turn ended, whether it earns XP or not. An end that was reported twice, with
/// nothing of its session in between, is there once, as the first of them.
pub fn finishes(logs: &Logs) -> impl Iterator<Item = &Event> {
    let mut last = BTreeMap::new();
    let events = in_order(logs).filter(|event| event.kind.is_of_session());
    events.filter(move |event| {
        let session = (&event.device, &event.host, &event.session);
        ends_turn(last.insert(session, &event.kind), &event.kind)
    })
}

/// Whether a turn ends with an event of this kind, given the one before it in its session. The only rule about
/// this, for everything that counts turns. Both are of the kinds that say what a session does.
pub fn ends_turn(previous: Option<&Kind>, kind: &Kind) -> bool {
    *kind == Kind::Finished && previous != Some(&Kind::Finished)
}

struct Session {
    last: Event,
    /// When the last stretch of events of the same kind began. Work that was not heard of for `WORKING_STALE` begins anew.
    since: u64,
    bottle: Option<Event>,
}

impl Session {
    fn works(&self, now: u64) -> bool {
        self.last.kind == Kind::Working && self.last.age(now) < WORKING_STALE
    }
}

/// What the user should look at next.
pub enum Next<'a> {
    /// An unopened bottle.
    Bottle(&'a Event),
    /// A session that waits although its bottle was opened.
    Waiting(&'a Event),
}

/// What every device agrees on once it holds the same logs.
#[derive(Default)]
pub struct State {
    sessions: BTreeMap<(String, String, String), Session>,
    opened: BTreeSet<String>,
    /// When something happened, whatever it was.
    times: BTreeSet<u64>,
    /// The bottle that `hide_finished` took away.
    hidden: Option<Event>,
}

impl State {
    /// Folds the union of all logs. Only the position within a device's log orders events.
    pub fn fold(logs: &Logs) -> Self {
        let mut state = Self::default();
        for event in in_order(logs) {
            state.apply(event);
        }
        state
    }

    fn apply(&mut self, event: &Event) {
        // That Buddy counts is nothing that happens in a session, and does not wake it.
        if !matches!(event.kind, Kind::Used { .. }) {
            self.times.insert(event.at);
        }
        if let Kind::Opened { bottle } = &event.kind {
            self.opened.insert(bottle.clone());
        }
        if !event.kind.is_of_session() {
            return;
        }
        let key = (
            event.device.clone(),
            event.host.clone(),
            event.session.clone(),
        );
        let previous = self.sessions.remove(&key);
        let since = match &previous {
            Some(Session { last, since, .. })
                if last.kind == event.kind && last.age(event.at) < WORKING_STALE =>
            {
                *since
            }
            _ => event.at,
        };
        let previous = previous.and_then(|s| s.bottle);
        let bottle = match event.kind {
            Kind::NeedsYou | Kind::Finished => Some(event.clone()),
            Kind::Ended => previous.filter(|bottle| !bottle.needs_you()),
            _ => None,
        };
        let last = event.clone();
        self.sessions.insert(
            key,
            Session {
                last,
                since,
                bottle,
            },
        );
    }

    /// Drops the finished bottle of a session, for a view inside that session: its user has just read the
    /// reply. A bottle that waits for them stays.
    pub fn hide_finished(&mut self, device: &str, host: &str, session: &str) {
        let key = (device.into(), host.into(), session.into());
        if let Some(session) = self.sessions.get_mut(&key) {
            self.hidden = session.bottle.take_if(|bottle| !bottle.needs_you());
        }
    }

    /// The finished bottle that a view inside its session leaves out, for as long as the session has not gone on. It
    /// may have been opened or have expired.
    pub fn hidden(&self) -> Option<&Event> {
        self.hidden.as_ref()
    }

    /// Unopened bottles in the order of `by_urgency`.
    pub fn bottles(&self, now: u64) -> Vec<&Event> {
        let mut bottles: Vec<&Event> = self
            .sessions
            .values()
            .filter_map(|s| s.bottle.as_ref())
            .filter(|b| b.age(now) < EXPIRY && !self.opened.contains(&b.id))
            .collect();
        bottles.sort_by(|a, b| by_urgency(a, b));
        bottles
    }

    /// Sessions that wait for the user, longest first, also after their bottles were opened.
    pub fn waiting(&self, now: u64) -> Vec<&Event> {
        let mut waiting: Vec<&Event> = self
            .sessions
            .values()
            .map(|s| &s.last)
            .filter(|last| last.needs_you() && last.age(now) < EXPIRY)
            .collect();
        waiting.sort_by(|a, b| by_urgency(a, b));
        waiting
    }

    /// One event of every session to go to, in the order of `by_urgency`: those that wait, also after their
    /// bottles were opened, and then the finished bottles.
    pub fn to_visit(&self, now: u64) -> Vec<&Event> {
        let mut events = self.waiting(now);
        events.extend(self.finished_bottles(now));
        events
    }

    /// The bottle or the session that waits with this event, if it is still there.
    pub fn chosen(&self, now: u64, id: &str) -> Option<Next<'_>> {
        let is_it = |event: &&Event| event.id == id;
        let bottle = self.bottles(now).into_iter().find(is_it);
        bottle.map(Next::Bottle).or_else(|| {
            let waiting = self.waiting(now).into_iter().find(is_it);
            waiting.map(Next::Waiting)
        })
    }

    /// The most urgent bottle. Without one, the session that has waited longest, or the one after
    /// `previous`, the event that was shown last, so that each of them can be reached.
    pub fn next(&self, now: u64, previous: Option<&str>) -> Option<Next<'_>> {
        if let Some(bottle) = self.bottles(now).first() {
            return Some(Next::Bottle(bottle));
        }
        let waiting = self.waiting(now);
        let next = previous
            .and_then(|id| waiting.iter().position(|event| event.id == id))
            .map_or(0, |i| (i + 1) % waiting.len());
        waiting.get(next).copied().map(Next::Waiting)
    }

    pub fn needs_you(&self, now: u64) -> bool {
        !self.waiting(now).is_empty()
    }

    /// Whether nothing is happening: no session waits or works, and the last event is long ago. Bottles
    /// may lie there. Before the first event there is nothing to rest from. One that is just as far ahead
    /// of the clock does not end the quiet either, or a wrong date would keep the Buddy awake until then.
    /// That is only about the quiet time. A session that the views count as waiting or working keeps it
    /// awake, also one from a device whose clock is ahead, because the pet must agree with what they say.
    pub fn is_napping(&self, now: u64) -> bool {
        let recent = now.saturating_sub(NAP_AFTER - 1)..now.saturating_add(NAP_AFTER);
        !self.times.is_empty()
            && self.times.range(recent).next().is_none()
            && !self.needs_you(now)
            && self.working(now) == 0
    }

    /// Sessions that have finished and whose bottle is unopened.
    pub fn finished(&self, now: u64) -> usize {
        self.finished_bottles(now).len()
    }

    /// Their bottles, the latest first.
    pub fn finished_bottles(&self, now: u64) -> Vec<&Event> {
        let mut bottles = self.bottles(now);
        bottles.retain(|bottle| !bottle.needs_you());
        bottles
    }

    pub fn working(&self, now: u64) -> usize {
        self.at_work(now).count()
    }

    /// The last event of each session that works.
    pub fn at_work(&self, now: u64) -> impl Iterator<Item = &Event> {
        let sessions = self.sessions.values().filter(move |s| s.works(now));
        sessions.map(|s| &s.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn event(device: &str, session: &str, id: &str, at: u64, kind: Kind) -> Event {
        Event {
            schema: SCHEMA,
            id: id.into(),
            device: device.into(),
            device_label: format!("{device}-label"),
            at,
            host: "claude".into(),
            session: session.into(),
            project: "buddy".into(),
            kind,
        }
    }

    fn opened(device: &str, id: &str, bottle: &str) -> Event {
        let bottle = bottle.into();
        event(device, "s", id, NOW, Kind::Opened { bottle })
    }

    fn fold(events: Vec<Event>) -> State {
        let mut logs = Logs::new();
        for event in events {
            logs.entry(event.device.clone()).or_default().push(event);
        }
        State::fold(&logs)
    }

    #[test]
    fn it_naps_once_nothing_has_happened_for_a_while() {
        let naps = |events: Vec<Event>, now| fold(events).is_napping(now);
        let at = |id: &str, at, kind| event("a", id, id, at, kind);
        // Before the first event there is nothing to rest from.
        assert!(!naps(vec![], NOW));
        // A finished bottle does not keep it awake, and neither does the end of a session.
        for kind in [Kind::Finished, Kind::Ended] {
            let last = || vec![at("s", NOW, kind.clone())];
            assert!(!naps(last(), NOW + NAP_AFTER - 1), "{kind:?}");
            assert!(naps(last(), NOW + NAP_AFTER), "{kind:?}");
        }
        assert_eq!(
            fold(vec![at("s", NOW, Kind::Finished)])
                .bottles(NOW + NAP_AFTER)
                .len(),
            1
        );
        // Who waits keeps it awake until that expires.
        let waits = || vec![at("s", NOW, Kind::NeedsYou)];
        assert!(!naps(waits(), NOW + EXPIRY - 1));
        assert!(naps(waits(), NOW + EXPIRY));
        // Work counts for as long as it is shown.
        let works = || fold(vec![at("s", NOW, Kind::Working)]);
        for now in [NOW + WORKING_STALE - 1, NOW + WORKING_STALE] {
            assert!(!(works().is_napping(now) && works().working(now) > 0));
        }
        // Whatever happens wakes it, also from another device and without a session.
        let later = NOW + NAP_AFTER;
        for kind in [
            Kind::Finished,
            Kind::Ended,
            Kind::Opened { bottle: "1".into() },
            Kind::Evolved {
                buddy: "b".into(),
                form: "evolved".into(),
            },
        ] {
            let news = event("b", "t", "2", later, kind.clone());
            assert!(
                !naps(vec![at("1", NOW, Kind::Finished), news], later),
                "{kind:?}"
            );
        }
        // A clock that is far ahead does not keep it awake until then.
        let ahead = at("t", later + EXPIRY, Kind::Finished);
        assert!(naps(vec![at("s", NOW, Kind::Finished), ahead], later));
    }

    #[test]
    fn a_count_of_tokens_neither_wakes_it_nor_leaves_a_bottle() {
        let finished = event("a", "1", "1", 0, Kind::Finished);
        let count = Kind::Used {
            day: "2026-12-31".into(),
            by: "ccusage 20.1.8".into(),
            models: BTreeMap::new(),
            sessions: BTreeMap::new(),
        };
        let mut count = event("a", "", "2", NAP_AFTER, count);
        count.host = "claude".into();
        let state = fold(vec![finished, count]);
        assert!(state.is_napping(NAP_AFTER));
        assert_eq!(state.bottles(NAP_AFTER).len(), 1);
        assert_eq!(state.to_visit(NAP_AFTER).len(), 1);
    }

    #[test]
    fn a_session_from_a_clock_that_is_ahead_counts_in_the_views_and_keeps_it_awake() {
        for ahead in [NAP_AFTER, 24 * 60 * MINUTE] {
            for (kind, waiting, working) in [(Kind::Working, 0, 1), (Kind::NeedsYou, 1, 0)] {
                let old = event("a", "s", "1", NOW - NAP_AFTER, Kind::Finished);
                let state = fold(vec![old, event("b", "t", "2", NOW + ahead, kind.clone())]);
                // The band, the boats and the pet.
                assert_eq!(state.waiting(NOW).len(), waiting, "{kind:?}");
                assert_eq!(state.working(NOW), working, "{kind:?}");
                assert_eq!(state.at_work(NOW).count(), working, "{kind:?}");
                assert_eq!(state.needs_you(NOW), waiting > 0, "{kind:?}");
                assert!(!state.is_napping(NOW), "{kind:?}");
            }
        }
    }

    fn ids(state: &State, now: u64) -> Vec<&str> {
        state.bottles(now).iter().map(|b| b.id.as_str()).collect()
    }

    #[test]
    fn needing_you_waves_and_leaves_a_bottle_until_work_resumes_or_ends() {
        let ask = event("a", "s", "1", NOW, Kind::NeedsYou);
        let state = fold(vec![ask.clone()]);
        assert!(state.needs_you(NOW));
        assert_eq!(ids(&state, NOW), ["1"]);
        for kind in [Kind::Working, Kind::Ended] {
            let state = fold(vec![ask.clone(), event("a", "s", "2", NOW, kind)]);
            assert!(!state.needs_you(NOW));
            assert!(ids(&state, NOW).is_empty());
        }
    }

    #[test]
    fn a_finished_bottle_outlives_its_session_until_opened_or_work_resumes() {
        let done = event("a", "s", "1", NOW, Kind::Finished);
        let ended = event("a", "s", "2", NOW, Kind::Ended);
        let state = fold(vec![done.clone(), ended.clone()]);
        assert!(!state.needs_you(NOW));
        assert_eq!(ids(&state, NOW), ["1"]);
        let state = fold(vec![done.clone(), ended, opened("b", "3", "1")]);
        assert!(ids(&state, NOW).is_empty());
        let state = fold(vec![done, event("a", "s", "4", NOW, Kind::Working)]);
        assert!(ids(&state, NOW).is_empty());
    }

    #[test]
    fn a_session_hides_its_own_finished_bottle_and_nothing_else() {
        let mut codex = event("a", "s1", "3", NOW, Kind::Finished);
        codex.host = "codex".into();
        let events = vec![
            event("a", "s1", "1", NOW, Kind::Finished),
            event("a", "s2", "2", NOW, Kind::Finished),
            codex,
            // A copy of the session that was resumed on another device.
            event("b", "s1", "4", NOW, Kind::Finished),
        ];
        let mut state = fold(events);
        state.hide_finished("a", "claude", "s1");
        assert_eq!(ids(&state, NOW), ["2", "3", "4"]);
        assert_eq!(state.hidden().unwrap().id, "1");

        let mut state = fold(vec![event("a", "s1", "1", NOW, Kind::NeedsYou)]);
        state.hide_finished("a", "claude", "s1");
        assert_eq!(ids(&state, NOW), ["1"]);
        assert!(state.needs_you(NOW));
        assert_eq!(state.hidden(), None);

        let mut state = fold(vec![event("a", "s1", "1", NOW, Kind::Working)]);
        state.hide_finished("a", "claude", "s1");
        assert_eq!(state.working(NOW), 1);
    }

    #[test]
    fn opening_removes_the_bottle_but_the_session_still_waits() {
        let ask = event("b", "s", "1", NOW, Kind::NeedsYou);
        // The opening device sorts first, so it is read before the bottle exists.
        let state = fold(vec![opened("a", "2", "1"), ask]);
        assert!(ids(&state, NOW).is_empty());
        assert!(state.needs_you(NOW));
    }

    #[test]
    fn sessions_that_wait_are_listed_longest_first_even_when_opened() {
        let state = fold(vec![
            event("a", "s1", "1", NOW - 1, Kind::NeedsYou),
            event("a", "s2", "2", NOW - 9, Kind::Finished),
            event("b", "s3", "3", NOW - 5, Kind::NeedsYou),
            opened("a", "4", "3"),
        ]);
        let waiting = state.waiting(NOW);
        let ids: Vec<&str> = waiting.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["3", "1"]);
    }

    #[test]
    fn a_session_leaves_one_bottle_for_its_latest_news() {
        let state = fold(vec![
            event("a", "s", "1", NOW, Kind::Finished),
            event("a", "s", "2", NOW, Kind::NeedsYou),
        ]);
        assert_eq!(ids(&state, NOW), ["2"]);
    }

    #[test]
    fn file_position_orders_a_session_even_when_its_clock_jumps_back() {
        let state = fold(vec![
            event("a", "s", "1", NOW, Kind::NeedsYou),
            event("a", "s", "2", NOW - 5000, Kind::Working),
        ]);
        assert!(!state.needs_you(NOW));
    }

    #[test]
    fn only_a_line_that_no_version_can_have_written_is_damaged() {
        for harmless in [
            "",
            " \r",
            "{}",
            r#"{"v":2}"#,
            r#"{"v":1,"kind":"danced"}"#,
            "{",
        ] {
            assert!(!Event::is_damaged(harmless.as_bytes()), "{harmless}");
            assert_eq!(Event::parse(harmless.as_bytes()), None);
        }
        for damaged in ["x", "[]", "1", "tru", r#"{"v":1,x"#, r#"{"v":1}{"v":1}"#] {
            assert!(Event::is_damaged(damaged.as_bytes()), "{damaged}");
        }
        assert!(Event::is_damaged(b"{\"v\":1,\"kind\":\"\xff\"}"));
        assert!(Event::is_damaged(b"{\"v\":1,\"kind\":\"\xff-"));
        // Wherever a write stops, and whether its line was closed or not.
        let mut event = event("a", "s", "1", NOW, Kind::NeedsYou);
        event.project = "海".into();
        let line = serde_json::to_vec(&event).unwrap();
        for end in 0..=line.len() {
            assert!(!Event::is_damaged(&line[..end]), "{end}");
            assert!(!Event::is_damaged(&[&line[..end], b"\n"].concat()), "{end}");
        }
    }

    #[test]
    fn duplicate_ids_count_once() {
        let ask = event("a", "s", "1", NOW, Kind::NeedsYou);
        let work = event("a", "s", "2", NOW, Kind::Working);
        let state = fold(vec![ask.clone(), work, ask]);
        assert!(!state.needs_you(NOW));
        assert!(ids(&state, NOW).is_empty());
    }

    #[test]
    fn copies_left_by_sync_tools_change_nothing_but_can_fill_a_gap() {
        let ask = event("b", "s", "1", NOW, Kind::NeedsYou);
        let work = event("b", "s", "2", NOW, Kind::Working);
        let full = vec![ask.clone(), work];
        let stale = vec![ask];
        for (own, copy) in [(&full, &stale), (&stale, &full)] {
            for name in ["a conflicted copy", "b conflicted copy"] {
                let logs = Logs::from([("b".into(), own.clone()), (name.into(), copy.clone())]);
                assert!(!State::fold(&logs).needs_you(NOW));
            }
        }
    }

    #[test]
    fn silence_goes_stale_and_old_news_expires() {
        let state = fold(vec![event("a", "s", "1", NOW, Kind::Working)]);
        assert_eq!(state.working(NOW + WORKING_STALE - 1), 1);
        assert_eq!(state.working(NOW + WORKING_STALE), 0);
        for kind in [Kind::NeedsYou, Kind::Finished] {
            let waits = kind == Kind::NeedsYou;
            let state = fold(vec![event("a", "s", "1", NOW, kind)]);
            assert_eq!(ids(&state, NOW + EXPIRY - 1), ["1"]);
            assert_eq!(state.needs_you(NOW + EXPIRY - 1), waits);
            assert!(ids(&state, NOW + EXPIRY).is_empty());
            assert!(!state.needs_you(NOW + EXPIRY));
            // Written by a device whose clock runs ahead.
            assert_eq!(ids(&state, NOW - 60_000), ["1"]);
        }
    }

    #[test]
    fn the_most_urgent_bottle_comes_first() {
        let state = fold(vec![
            event("a", "s1", "1", NOW - 9, Kind::Finished),
            event("a", "s2", "2", NOW - 1, Kind::NeedsYou),
            event("b", "s3", "3", NOW - 5, Kind::NeedsYou),
        ]);
        assert_eq!(ids(&state, NOW), ["3", "2", "1"]);
    }

    #[test]
    fn the_longest_wait_and_the_latest_finish_come_first_in_any_read_order() {
        for (one, other) in [("a", "b"), ("b", "a")] {
            let state = fold(vec![
                event(one, "s1", "old", NOW - 90, Kind::Finished),
                event(one, "s2", "new", NOW - 10, Kind::Finished),
                event(one, "s3", "short", NOW - 20, Kind::NeedsYou),
                event(other, "s1", "mid", NOW - 50, Kind::Finished),
                event(other, "s2", "long", NOW - 80, Kind::NeedsYou),
                // At the same moment, the ID decides.
                event(other, "s3", "new-2", NOW - 10, Kind::Finished),
                event(one, "s4", "short-2", NOW - 20, Kind::NeedsYou),
                // From a clock that runs ahead.
                event(other, "s5", "ahead", NOW + 5, Kind::Finished),
            ]);
            let expected = [
                "long", "short", "short-2", "ahead", "new", "new-2", "mid", "old",
            ];
            assert_eq!(ids(&state, NOW), expected);
            let waiting = state.waiting(NOW);
            let waiting: Vec<&str> = waiting.iter().map(|e| e.id.as_str()).collect();
            assert_eq!(waiting, expected[..3]);
        }
    }

    #[test]
    fn tool_calls_are_news_only_after_a_change_or_a_minute() {
        let work = event("a", "s", "1", NOW, Kind::Working);
        let ask = event("a", "s", "2", NOW, Kind::NeedsYou);
        assert!(work_is_news(None, NOW));
        assert!(work_is_news(Some(&ask), NOW));
        assert!(!work_is_news(Some(&work), NOW + HEARTBEAT - 1));
        assert!(work_is_news(Some(&work), NOW + HEARTBEAT));
    }

    #[test]
    fn bottle_text_names_the_session_and_drops_control_characters() {
        let mut ask = event("a", "s", "1", NOW - 2 * MINUTE, Kind::NeedsYou);
        ask.device_label = "mac-mini".into();
        let text = "claude · buddy · mac-mini — waiting for you · 2m ago";
        assert_eq!(ask.lines(NOW, None)[0], text);
        ask.project = "a\x1b[2J\nb".into();
        assert!(!ask.lines(NOW, None).concat().contains(char::is_control));
    }

    #[test]
    fn bottle_text_drops_what_changes_the_direction() {
        let directions = "\u{61c}\u{200e}\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}";
        for c in directions.chars() {
            let mut done = event("a", "s", "1", NOW, Kind::Finished);
            done.host = format!("h{c}");
            done.project = format!("a{c}gnp");
            done.device_label = format!("d{c}");
            let text = "h? · a?gnp · d? — finished · just now";
            assert_eq!(done.lines(NOW, None)[0], text, "{}", c.escape_unicode());
            assert!(!done.lines(NOW, None).concat().contains(c));
            let own = OwnDevice {
                id: "a".into(),
                name: format!("own{c}"),
                sessions: vec![],
            };
            assert_eq!(done.device_name(Some(&own)), "own?");
        }
    }

    #[test]
    fn only_an_event_of_this_device_shows_its_current_name() {
        let own = OwnDevice {
            id: "a".into(),
            name: "desk".into(),
            sessions: vec![],
        };
        let first_line = |device: &str| {
            let done = event(device, "s", "1", NOW, Kind::Finished);
            done.lines(NOW, Some(&own))[0].clone()
        };
        assert_eq!(
            first_line("a"),
            "claude · buddy · desk — finished · just now"
        );
        assert_eq!(
            first_line("b"),
            "claude · buddy · b-label — finished · just now"
        );
    }

    fn called(host: &str, session: &str, name: &str) -> SessionName {
        SessionName {
            host: host.into(),
            session: session.into(),
            name: name.into(),
        }
    }

    #[test]
    fn a_session_with_a_name_shows_it_until_only_the_project_fits() {
        let own = OwnDevice {
            id: "a".into(),
            name: "desk".into(),
            sessions: vec![called("claude", "s1", "login"), called("codex", "s2", "no")],
        };
        let lines = |device: &str, session: &str| {
            let ask = event(device, session, "1", NOW, Kind::NeedsYou);
            ask.lines(NOW, Some(&own))
        };
        assert_eq!(
            lines("a", "s1"),
            [
                "claude · buddy · login · desk — waiting for you · just now",
                "buddy · login · desk — waiting for you · just now",
                "buddy · login — waiting for you · just now",
                "buddy · login — waiting for you",
                "login — waiting for you",
                "buddy — waiting for you",
            ]
        );
        // One without a name, one whose ID belongs to another agent here, and one of another device.
        let plain = "claude · buddy · desk — waiting for you · just now";
        assert_eq!(lines("a", "s3")[0], plain);
        assert_eq!(lines("a", "s2")[0], plain);
        assert_eq!(lines("a", "s2").len(), 4);
        assert_eq!(lines("b", "s1")[0], plain.replace("desk", "b-label"));
    }

    #[test]
    fn the_name_of_a_session_controls_nothing() {
        let own = OwnDevice {
            id: "a".into(),
            name: "desk".into(),
            sessions: vec![called("claude", "s", "a\x1b[2J\nb\u{202e}c")],
        };
        let done = event("a", "s", "1", NOW, Kind::Finished);
        let line = &done.lines(NOW, Some(&own))[0];
        let text = "claude · buddy · a?[2J?b?c · desk — finished · just now";
        assert_eq!(line, text);
    }

    #[test]
    fn lines_survive_a_round_trip_and_unknown_ones_are_skipped() {
        for event in [
            event("a", "s", "1", NOW, Kind::NeedsYou),
            opened("a", "2", "1"),
            event(
                "a",
                "",
                "3",
                NOW,
                Kind::Renamed {
                    buddy: "b".into(),
                    name: "Momo".into(),
                },
            ),
            event(
                "a",
                "",
                "4",
                NOW,
                Kind::Transformed {
                    buddy: "b".into(),
                    species: "dragon".into(),
                },
            ),
            event(
                "a",
                "",
                "5",
                NOW,
                Kind::Evolved {
                    buddy: "b".into(),
                    form: "ascended-2".into(),
                },
            ),
        ] {
            let line = serde_json::to_string(&event).unwrap();
            assert_eq!(Event::parse(line.as_bytes()), Some(event));
            let newer = line.replace("\"v\":1", "\"v\":2");
            assert_eq!(Event::parse(newer.as_bytes()), None);
        }
        let line = serde_json::to_string(&event("a", "s", "1", NOW, Kind::Ended)).unwrap();
        let newer = line.replace("ended", "a_later_kind");
        assert_eq!(Event::parse(newer.as_bytes()), None);
        assert_eq!(Event::parse(b"{\"v\":1}"), None);
        assert_eq!(Event::parse(b"\xff"), None);
    }
}
