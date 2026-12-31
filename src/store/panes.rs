//! The record of where the sessions of this device live. Hooks that run at once agree on it by the order of their
//! events.

use std::fs::File;
use std::io;
use std::ops::Not;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::events::Event;
use crate::terminal::Pane;

use super::log::Written;
use super::{LONGEST_SESSION, Store};

/// Sessions whose pane is remembered. The one without an event for the longest goes first.
const PANES: usize = 200;

/// Where a session of this device lives. It stays on the device.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Place {
    host: String,
    session: String,
    #[serde(flatten)]
    seat: Seat,
}

impl Place {
    fn is_of(&self, event: &Event) -> bool {
        self.host == event.host && self.session == event.session
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum Seat {
    Known(KnownPane),
    /// No pane is known yet, and the hook that wrote this ID looks for one. Whatever a later hook decides
    /// replaces the ID, and then the search is out of date. Older versions skip such an entry. It stays
    /// only if the hook was stopped.
    Searched {
        search: String,
    },
}

impl Seat {
    fn known(self) -> Option<KnownPane> {
        match self {
            Self::Known(known) => Some(known),
            Self::Searched { .. } => None,
        }
    }
}

/// A pane on record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnownPane {
    #[serde(flatten)]
    pub pane: Pane,
    /// Whether it was found by the working directory of the session and could be another one's. Older
    /// versions ignore this field.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub inferred: bool,
}

impl KnownPane {
    /// The pane that the session's own terminal names.
    pub fn certain(pane: Pane) -> Self {
        let inferred = false;
        Self { pane, inferred }
    }

    /// A pane that was found by the session's working directory.
    pub fn inferred(pane: Pane) -> Self {
        let inferred = true;
        Self { pane, inferred }
    }
}

/// Keeps the latest panes, and as many searches. They are counted apart, so that a search never pushes
/// out a pane, and a full record of panes no search.
fn drop_oldest(places: &mut Vec<Place>) {
    for is_known in [true, false] {
        let is_such = |p: &Place| matches!(p.seat, Seat::Known(_)) == is_known;
        let count = places.iter().filter(|p| is_such(p)).count();
        let mut excess = count.saturating_sub(PANES);
        places.retain(|p| {
            let is_excess = excess > 0 && is_such(p);
            excess -= usize::from(is_excess);
            !is_excess
        });
    }
}

impl Store {
    fn panes(&self) -> PathBuf {
        self.home.join("panes.json")
    }

    /// Latest last. A terminal that only a newer version knows costs just its own panes.
    fn places(&self) -> io::Result<Vec<Place>> {
        self.kept_list(&self.panes())
    }

    /// The pane this device recorded for one of its own sessions.
    ///
    /// The caller checks that the session belongs to this device. The names are only compared,
    /// because they may come from a synced log.
    pub fn pane(&self, host: &str, session: &str) -> Option<KnownPane> {
        let places = self.places().ok()?;
        let place = places
            .into_iter()
            .find(|p| p.host == host && p.session == session)?;
        place.seat.known().filter(|known| known.pane.is_valid())
    }

    /// Remembers where the session of this event lives now, or forgets it when that is unknown. Returns whether
    /// the record says so now. It does not if the session has a later event, because the hook of that one
    /// decides. So the order of the events counts, however long each hook waits.
    pub fn record_pane(
        &self,
        written: &Written,
        pane: Option<Pane>,
        patience: Duration,
    ) -> io::Result<bool> {
        let seat = pane.map(|pane| Seat::Known(KnownPane::certain(pane)));
        self.record(written, seat, patience)
    }

    /// Forgets the pane of a session until a hook has found it, under the same rule as `record_pane`. The
    /// search is named by this ID, which has to be new.
    pub fn begin_search(
        &self,
        written: &Written,
        search: &str,
        patience: Duration,
    ) -> io::Result<bool> {
        let search = search.into();
        self.record(written, Some(Seat::Searched { search }), patience)
    }

    fn record(
        &self,
        written: &Written,
        seat: Option<Seat>,
        patience: Duration,
    ) -> io::Result<bool> {
        let _lock = self.lock_panes(patience)?;
        let places = self.places()?;
        if !self.is_latest(written)? {
            return Ok(false);
        }
        self.set_seat(places, written.event, seat)?;
        Ok(true)
    }

    /// Ends the search that this event began, and remembers the pane it found, if any. Returns whether it did.
    /// If the session has a later event, or if nobody can tell, the search only goes off the record. Nothing
    /// changes if a later hook has replaced it there.
    pub fn end_search(
        &self,
        written: &Written,
        search: &str,
        found: Option<KnownPane>,
        patience: Duration,
    ) -> io::Result<bool> {
        let event = written.event;
        let _lock = self.lock_panes(patience)?;
        let places = self.places()?;
        let is_it =
            |p: &Place| matches!(&p.seat, Seat::Searched { search: known } if known == search);
        if !places.iter().any(|p| p.is_of(event) && is_it(p)) {
            return Ok(false);
        }
        let is_latest = self.is_latest(written);
        let found = found.filter(|_| matches!(is_latest, Ok(true)));
        let is_found = found.is_some();
        self.set_seat(places, event, found.map(Seat::Known))?;
        is_latest?;
        Ok(is_found)
    }

    /// Held from reading the panes until they are replaced, so that hooks running at once do not undo each
    /// other. Whether an event is the latest is only certain under it, and it is taken even if there is nothing
    /// to change: an older hook may be about to replace the file, which does not show in it yet.
    fn lock_panes(&self, patience: Duration) -> io::Result<File> {
        // Only hooks wait for it. Whoever reads what they say looks for the cause, and the file is part of it.
        self.lock("panes.lock", "panes.lock is busy", patience)
    }

    /// Replaces what the record says about the session of this event. The caller has held the lock from
    /// `lock_panes` since before it read `places`.
    fn set_seat(
        &self,
        mut places: Vec<Place>,
        event: &Event,
        seat: Option<Seat>,
    ) -> io::Result<()> {
        let place = seat
            .filter(|_| event.session.len() <= LONGEST_SESSION)
            .map(|seat| Place {
                host: event.host.clone(),
                session: event.session.clone(),
                seat,
            });
        let is_current = match &place {
            Some(place) => places.last() == Some(place),
            None => !places.iter().any(|p| p.is_of(event)),
        };
        if is_current {
            return Ok(());
        }
        places.retain(|p| !p.is_of(event));
        places.extend(place);
        drop_oldest(&mut places);
        self.replace_private(&self.panes(), &serde_json::to_vec(&places)?)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::ErrorKind;
    use std::thread;

    use crate::base::names::new_id;
    use crate::events::Kind;

    use super::super::log::{TAIL, add_lines};
    use super::super::tests::{PATIENCE, event, line, of, store};
    use super::*;

    #[test]
    fn a_pane_of_an_unknown_terminal_does_not_cost_the_others() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let panes = r#"[
            {"host":"claude","session":"s1","terminal":"from-the-future","anything":1},
            {"host":"claude","session":"s2","terminal":"tmux","pane":"%3","socket":"SOCKET"},
            "not even an object"
        ]"#;
        fs::write(store.panes(), panes.replace("SOCKET", SOCKET)).unwrap();
        assert!(store.pane("claude", "s1").is_none());
        assert!(store.pane("claude", "s2").is_some());
    }

    /// Or the record would count as damaged, and every pane in it would be lost.
    #[test]
    fn a_full_record_of_the_longest_panes_can_still_be_read() {
        // Each of these takes the most room in JSON. No pane has a control character, but an ID could.
        let host = "copilot".to_string();
        let session = "\u{1}".repeat(LONGEST_SESSION);
        let pane = Pane::App {
            id: "a".repeat(1024),
            name: "\"".repeat(1024),
        };
        assert!(pane.is_valid());
        let known = Seat::Known(KnownPane::inferred(pane));
        let search = Seat::Searched { search: new_id() };
        let place = |seat: &Seat| Place {
            host: host.clone(),
            session: session.clone(),
            seat: seat.clone(),
        };
        let mut places: Vec<_> = (0..2 * PANES)
            .flat_map(|_| [place(&known), place(&search)])
            .collect();
        drop_oldest(&mut places);
        assert_eq!(places.len(), 2 * PANES);
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        fs::write(store.panes(), serde_json::to_vec(&places).unwrap()).unwrap();
        assert_eq!(store.places().unwrap().len(), 2 * PANES);
    }

    /// Every version reads what another one wrote, so the text is written out here.
    #[test]
    fn the_record_stays_as_it_is() {
        const RECORD: &str = concat!(
            r#"[{"host":"claude","session":"s1","terminal":"rex","#,
            r#""block":"block:00000000-0000-7000-8000-000000000001","server":null},"#,
            r#"{"host":"claude","session":"s2","terminal":"console","process":4242,"born":134113860000000001},"#,
            r#"{"host":"codex","session":"s3","terminal":"apple_terminal","device":"/dev/ttys003","#,
            r#""process":420,"born":"Tue Dec 29 18:01:02 2026","app":400,"inferred":true},"#,
            r#"{"host":"codex","session":"s4","search":"00000000-0000-4000-8000-000000000001"}]"#,
        );
        let rex = Pane::Rex {
            block: "block:00000000-0000-7000-8000-000000000001".into(),
            server: None,
        };
        let console = Pane::Console {
            process: 4242,
            born: 134_113_860_000_000_001,
        };
        let tab = Pane::AppleTerminal {
            device: "/dev/ttys003".into(),
            process: 420,
            born: "Tue Dec 29 18:01:02 2026".into(),
            app: 400,
        };
        let (_dir, written) = store();
        assert!(Hook::new(&written, "claude", "s1").record(Some(rex.clone())));
        assert!(Hook::new(&written, "claude", "s2").record(Some(console.clone())));
        let found = Some(KnownPane::inferred(tab.clone()));
        assert!(Hook::searching(&written, "s3").end(found).unwrap());
        let last = Hook::new(&written, "codex", "s4");
        let search = "00000000-0000-4000-8000-000000000001";
        let has_begun = written.begin_search(&last.written(), search, PATIENCE);
        assert!(has_begun.unwrap());
        assert_eq!(fs::read_to_string(written.panes()).unwrap(), RECORD);

        // A store that did not write it reads the same from it.
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        fs::write(store.panes(), RECORD).unwrap();
        let known = |host, session| store.pane(host, session);
        assert_eq!(known("claude", "s1"), Some(KnownPane::certain(rex)));
        assert_eq!(known("claude", "s2"), Some(KnownPane::certain(console)));
        assert_eq!(known("codex", "s3"), Some(KnownPane::inferred(tab)));
        let places = store.places().unwrap();
        assert_eq!(places.len(), 4);
        assert!(matches!(&places[3].seat, Seat::Searched { search: known } if known == search));
    }

    /// A hook that has written its event and may take its time with the pane.
    struct Hook<'a> {
        store: &'a Store,
        event: Event,
        start: u64,
    }

    impl<'a> Hook<'a> {
        fn new(store: &'a Store, host: &str, session: &str) -> Self {
            let event = of(host, session);
            let start = store.append(&event).unwrap().start;
            Self {
                store,
                event,
                start,
            }
        }

        /// With a search under way, named like the event.
        fn searching(store: &'a Store, session: &str) -> Self {
            let hook = Self::new(store, "codex", session);
            let has_begun = store.begin_search(&hook.written(), &hook.event.id, PATIENCE);
            assert!(has_begun.unwrap());
            hook
        }

        fn written(&self) -> Written<'_> {
            Written {
                event: &self.event,
                start: self.start,
            }
        }

        fn record(&self, pane: Option<Pane>) -> bool {
            let is_recorded = self.store.record_pane(&self.written(), pane, PATIENCE);
            is_recorded.unwrap()
        }

        fn end(&self, found: Option<KnownPane>) -> io::Result<bool> {
            let id = &self.event.id;
            self.store.end_search(&self.written(), id, found, PATIENCE)
        }

        fn finds(&self, number: usize) -> bool {
            self.end(Some(KnownPane::inferred(found(number)))).unwrap()
        }
    }

    /// Of tmux. It has to be absolute, also on Windows.
    const SOCKET: &str = if cfg!(windows) {
        "C:/tmp/tmux/default"
    } else {
        "/tmp/tmux/default"
    };

    fn tmux(number: usize) -> Option<Pane> {
        Some(Pane::Tmux {
            pane: format!("%{number}"),
            socket: SOCKET.into(),
        })
    }

    fn pane_of(store: &Store, host: &str, session: &str) -> Option<Pane> {
        store.pane(host, session).map(|known| known.pane)
    }

    fn found(number: usize) -> Pane {
        tmux(number).unwrap()
    }

    #[test]
    fn a_search_that_a_later_hook_overtook_changes_nothing() {
        let (_dir, store) = store();
        let text = || fs::read_to_string(store.panes()).unwrap();
        let search = || Hook::searching(&store, "s");
        // The later hook ended the session.
        let old = search();
        Hook::new(&store, "codex", "s").record(None);
        assert!(!old.finds(1));
        assert_eq!(text(), "[]");
        // It still searches, or searched and found nothing.
        let (old, new) = (search(), search());
        assert!(!old.finds(1));
        assert_eq!(pane_of(&store, "codex", "s"), None);
        // It found another pane, before the older one is done and after.
        assert!(new.finds(2));
        assert!(!old.finds(1));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(2));
        // It ran in a terminal and needed no search.
        let old = search();
        Hook::new(&store, "codex", "s").record(tmux(3));
        assert!(!old.finds(1));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(3));
        // A search belongs to one session, and ends once.
        let old = search();
        let other = Hook::new(&store, "codex", "other");
        let known = Some(KnownPane::inferred(found(1)));
        let is_found = store.end_search(&other.written(), &old.event.id, known, PATIENCE);
        assert!(!is_found.unwrap());
        assert!(old.finds(1));
        assert!(!old.finds(2));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(1));
    }

    /// The later hook has only written its event. It waits for the record, or has given up on it.
    #[test]
    fn a_search_finds_nothing_after_a_later_event_even_if_it_is_still_on_record() {
        let (_dir, store) = store();
        let old = Hook::searching(&store, "s");
        let _later = Hook::new(&store, "codex", "s");
        assert!(store.places().unwrap().iter().any(|p| p.is_of(&old.event)));
        assert!(!old.finds(1));
        assert_eq!(fs::read_to_string(store.panes()).unwrap(), "[]");
    }

    #[test]
    fn a_search_that_cannot_tell_what_came_later_says_so_and_leaves_nothing() {
        let (_dir, store) = store();
        let log = store.log("a");
        for is_there in [true, false] {
            for known in [Some(KnownPane::inferred(found(1))), None] {
                let search = Hook::searching(&store, "s");
                fs::remove_file(&log).unwrap();
                if is_there {
                    // It lost the event.
                    fs::write(&log, line(&event("a", "other", Kind::Working))).unwrap();
                }
                let error = search.end(known).unwrap_err().to_string();
                assert!(error.contains("log"), "{error}");
                assert_eq!(fs::read_to_string(store.panes()).unwrap(), "[]");
            }
        }
    }

    #[test]
    fn a_search_without_a_result_leaves_nothing_and_erases_no_later_decision() {
        let (_dir, store) = store();
        let search = || Hook::searching(&store, "s");
        let gives_up = |hook: &Hook| assert!(!hook.end(None).unwrap());
        gives_up(&search());
        assert_eq!(fs::read_to_string(store.panes()).unwrap(), "[]");
        // The later hook still searches when the older one gives up, and then finds a pane.
        let (old, new) = (search(), search());
        gives_up(&old);
        assert!(new.finds(2));
        gives_up(&old);
        gives_up(&new);
        assert_eq!(pane_of(&store, "codex", "s"), tmux(2));
    }

    #[test]
    fn searches_push_out_no_panes_and_panes_no_searches() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        // Hooks that were stopped leave these behind.
        let first = Hook::searching(&store, "first");
        for n in 0..PANES {
            Hook::new(&store, "claude", &n.to_string()).record(tmux(n));
        }
        let searches: Vec<_> = (0..PANES)
            .map(|n| Hook::searching(&store, &n.to_string()))
            .collect();
        let count = |is_known| {
            let is_such = |p: &&Place| matches!(p.seat, Seat::Known(_)) == is_known;
            store.places().unwrap().iter().filter(is_such).count()
        };
        assert_eq!((count(true), count(false)), (PANES, PANES));
        assert_eq!(pane_of(&store, "claude", "0"), tmux(0));
        assert!(!first.finds(1));
        // Only a pane takes the place of the oldest pane.
        assert!(searches[0].finds(1));
        assert_eq!(pane_of(&store, "claude", "0"), None);
        assert_eq!(pane_of(&store, "claude", "1"), tmux(1));
        assert_eq!((count(true), count(false)), (PANES, PANES - 1));
    }

    #[test]
    fn a_search_forgets_the_pane_and_leaves_other_records_alone() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        // Written before there were searches.
        let before = r#"[{"host":"claude","session":"c","terminal":"tmux","pane":"%1","socket":"SOCKET"},{"host":"codex","session":"s","terminal":"tmux","pane":"%2","socket":"SOCKET","inferred":true}]"#;
        fs::write(store.panes(), before.replace("SOCKET", SOCKET)).unwrap();
        assert_eq!(pane_of(&store, "codex", "s"), tmux(2));
        let search = Hook::searching(&store, "s");
        assert_eq!(pane_of(&store, "codex", "s"), None);
        assert_eq!(pane_of(&store, "claude", "c"), tmux(1));
        // An older version drops the entry when it writes the file. Then the search is refused.
        fs::write(store.panes(), "[]").unwrap();
        assert!(!search.finds(2));
    }

    #[test]
    fn an_inferred_pane_says_so_until_a_certain_one_replaces_it() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let is_inferred = || store.pane("codex", "s").unwrap().inferred;
        assert!(Hook::searching(&store, "s").finds(1));
        assert!(is_inferred());
        assert_eq!(pane_of(&store, "codex", "s"), tmux(1));
        let text = fs::read_to_string(store.panes()).unwrap();
        assert!(text.contains(r#""inferred":true"#), "{text}");
        Hook::new(&store, "codex", "s").record(tmux(1));
        assert!(!is_inferred());
        let text = fs::read_to_string(store.panes()).unwrap();
        assert!(!text.contains("inferred"), "{text}");
    }

    #[test]
    fn a_pane_follows_its_session_and_is_forgotten_when_unknown() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        Hook::new(&store, "claude", "s").record(None);
        assert!(!store.panes().exists());
        for number in [1, 2] {
            Hook::new(&store, "claude", "s").record(tmux(number));
            assert_eq!(pane_of(&store, "claude", "s"), tmux(number));
        }
        assert_eq!(pane_of(&store, "codex", "s"), None);
        assert_eq!(pane_of(&store, "claude", "../s"), None);
        Hook::new(&store, "claude", "s").record(None);
        assert_eq!(pane_of(&store, "claude", "s"), None);
    }

    #[test]
    fn a_damaged_record_is_replaced() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        fs::write(store.panes(), "[{").unwrap();
        assert_eq!(pane_of(&store, "claude", "s"), None);
        Hook::new(&store, "claude", "s").record(tmux(1));
        assert_eq!(pane_of(&store, "claude", "s"), tmux(1));
    }

    #[test]
    fn only_the_latest_sessions_keep_their_pane() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let record = |session: &str, n| Hook::new(&store, "claude", session).record(tmux(n));
        for n in 0..PANES {
            record(&n.to_string(), n);
        }
        // An event in the oldest session keeps it.
        record("0", 0);
        record("new", 7);
        assert_eq!(store.places().unwrap().len(), PANES);
        assert_eq!(pane_of(&store, "claude", "0"), tmux(0));
        assert_eq!(pane_of(&store, "claude", "1"), None);
        assert_eq!(pane_of(&store, "claude", "new"), tmux(7));
        let endless = "s".repeat(LONGEST_SESSION + 1);
        record(&endless, 1);
        assert_eq!(pane_of(&store, "claude", &endless), None);
    }

    #[test]
    fn concurrent_hooks_keep_each_others_panes() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        thread::scope(|scope| {
            for n in 0..8 {
                let store = &store;
                scope.spawn(move || {
                    let event = of("claude", &n.to_string());
                    let written = store.append(&event).unwrap();
                    assert!(store.record_pane(&written, tmux(n), PATIENCE).unwrap());
                });
            }
        });
        for n in 0..8 {
            assert_eq!(pane_of(&store, "claude", &n.to_string()), tmux(n));
        }
    }

    #[test]
    fn a_hook_that_waited_changes_nothing_after_a_later_event_of_its_session() {
        let (_dir, store) = store();
        let state = |id: &str, kind| Event {
            host: "codex".into(),
            ..event("a", id, kind)
        };
        let (first, last) = (state("1", Kind::Finished), state("2", Kind::Ended));
        let first = store.append(&first).unwrap();
        assert!(store.record_pane(&first, tmux(1), PATIENCE).unwrap());
        // Events of other sessions, and those that say nothing about where a session is, do not matter.
        store.append(&event("a", "other", Kind::Working)).unwrap();
        let bottle = "1".into();
        store
            .append(&state("opened", Kind::Opened { bottle }))
            .unwrap();
        assert!(store.record_pane(&first, tmux(2), PATIENCE).unwrap());

        // The later event is in the log. Whichever hook comes first, the later one decides, however much
        // follows.
        let last = store.append(&last).unwrap();
        let refuses = || {
            assert!(!store.record_pane(&first, tmux(3), PATIENCE).unwrap());
            assert!(!store.begin_search(&first, "old", PATIENCE).unwrap());
        };
        refuses();
        assert_eq!(pane_of(&store, "codex", "a"), tmux(2));
        assert!(store.record_pane(&last, None, PATIENCE).unwrap());
        let other = line(&event("a", "other", Kind::Working));
        let many = other.repeat(2 * TAIL as usize / other.len());
        add_lines(&mut store.open_log("a").unwrap(), many.as_bytes()).unwrap();
        refuses();
        assert!(store.is_latest(&last).unwrap());

        // A restore replaced the log by a shorter one.
        let log = fs::read_to_string(store.log("a")).unwrap();
        let of_session: Vec<_> = log.lines().filter(|l| l.contains("codex")).collect();
        fs::write(store.log("a"), of_session.join("\n") + "\n").unwrap();
        assert!(last.start > 0);
        refuses();
        assert!(store.is_latest(&last).unwrap());

        // Nobody knows any more.
        fs::write(store.log("a"), &other).unwrap();
        assert!(store.record_pane(&first, tmux(3), PATIENCE).is_err());
        fs::remove_file(store.log("a")).unwrap();
        fs::create_dir(store.log("a")).unwrap();
        assert!(store.record_pane(&first, tmux(3), PATIENCE).is_err());
        assert_eq!(fs::read_to_string(store.panes()).unwrap(), "[]");
    }

    /// Such a line comes from a hook that could not tell whether its event survived a restore.
    #[test]
    fn an_event_that_is_there_twice_is_no_later_one() {
        let (_dir, store) = store();
        let first = Hook::new(&store, "codex", "s");
        // More than the end of the log that other questions look at.
        let other = line(&event("a", "other", Kind::Working));
        let many = other.repeat(2 * TAIL as usize / other.len());
        add_lines(&mut store.open_log("a").unwrap(), many.as_bytes()).unwrap();
        let second = Hook::searching(&store, "s");
        store.append(&first.event).unwrap();
        assert!(store.is_latest(&second.written()).unwrap());
        assert!(!store.is_latest(&first.written()).unwrap());
        assert!(second.finds(2));
        assert!(!first.record(tmux(1)));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(2));

        // The own line twice, and then really a later event.
        store.append(&second.event).unwrap();
        assert!(second.record(tmux(3)));
        let third = Hook::new(&store, "codex", "s");
        store.append(&first.event).unwrap();
        assert!(!second.record(tmux(2)));
        assert!(third.record(tmux(4)));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(4));
    }

    /// An older hook that has the lock may be about to replace the file, which does not show in it yet.
    #[test]
    fn a_pane_that_is_on_record_already_waits_for_its_turn_too() {
        let (_dir, store) = store();
        for pane in [None, tmux(1)] {
            let event = of("claude", "s");
            let written = store.append(&event).unwrap();
            store.record_pane(&written, pane.clone(), PATIENCE).unwrap();
            let lock = store.lock("panes.lock", "", PATIENCE).unwrap();
            let again = store.record_pane(&written, pane.clone(), Duration::ZERO);
            assert_eq!(again.unwrap_err().kind(), ErrorKind::TimedOut);
            drop(lock);
            assert!(store.record_pane(&written, pane, PATIENCE).unwrap());
        }
    }
}
