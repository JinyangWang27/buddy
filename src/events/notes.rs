//! Notes that belong to a session: with which of its bottles they show, and when they end. `docs/notes.md` describes it.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::base::text::{clean, cut};
use crate::base::time::DAY;

use super::{Event, Kind, Logs, in_order};

/// A note ends after this long.
const LONGEST_KEPT: u64 = 7 * DAY;
/// Notes that are kept for one session, and for all of them. The oldest go first.
const OF_SESSION: usize = 5;
pub const MOST_NOTES: usize = 200;
/// Longest text of a note in characters.
const LONGEST_TEXT: usize = 120;

/// What is kept of a note that was taken for a session of this device. It is never part of an event, because it says
/// what the user thinks about their work, and events leave the device.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionNote {
    pub host: String,
    pub session: String,
    /// When it was taken, in milliseconds since the Unix epoch.
    pub at: u64,
    /// Its first line. The whole text is only in the Markdown file.
    pub text: String,
}

impl SessionNote {
    pub fn new(host: &str, session: &str, at: u64, text: &str) -> Self {
        let first = text.lines().next().unwrap_or_default();
        Self {
            host: host.into(),
            session: session.into(),
            at,
            text: cut(first.trim_end(), LONGEST_TEXT),
        }
    }

    pub fn is_of(&self, host: &str, session: &str) -> bool {
        self.host == host && self.session == session
    }

    fn key(&self) -> (&str, &str) {
        (&self.host, &self.session)
    }

    fn is_old(&self, now: u64) -> bool {
        now.saturating_sub(self.at) >= LONGEST_KEPT
    }
}

/// Adds a note as the latest. Those that are too old go, and so do those that it pushes out.
pub fn keep(notes: &mut Vec<SessionNote>, note: SessionNote, now: u64) {
    notes.retain(|note| !note.is_old(now));
    let is_of_session = |other: &SessionNote| other.is_of(&note.host, &note.session);
    let count = notes.iter().filter(|other| is_of_session(other)).count();
    let mut too_many = (count + 1).saturating_sub(OF_SESSION);
    notes.retain(|other| {
        let goes = too_many > 0 && is_of_session(other);
        too_many -= usize::from(goes);
        !goes
    });
    notes.push(note);
    notes.drain(..notes.len().saturating_sub(MOST_NOTES));
}

/// The notes of the sessions of this device that no bottle has ended. One walk of the logs serves all of them, so a view
/// works this out once for all its bottles, and again only when the logs or the notes have changed.
#[derive(Default)]
pub struct Notes {
    device: String,
    /// In the order in which they were taken.
    lasting: Vec<SessionNote>,
}

impl Notes {
    /// Leaves out what has ended of the notes that are kept: those from before a finished bottle that somebody opened,
    /// on any device, and after which the session worked again. The user was told, and the session has gone on. The times
    /// are all by the clock of this device, and the place in its log says what came after what.
    pub fn fold(kept: Vec<SessionNote>, logs: &Logs, device: &str) -> Self {
        let mut notes = Self {
            device: device.into(),
            lasting: kept,
        };
        // Without any, the logs do not matter.
        if notes.lasting.is_empty() {
            return notes;
        }
        let sessions: HashSet<_> = notes.lasting.iter().map(SessionNote::key).collect();
        let (mut opened, mut own) = (HashSet::new(), Vec::new());
        for event in in_order(logs) {
            match &event.kind {
                Kind::Opened { bottle } => {
                    opened.insert(bottle.as_str());
                }
                Kind::Finished | Kind::Working
                    if event.device == device && sessions.contains(&key(event)) =>
                {
                    own.push(event);
                }
                _ => {}
            }
        }
        // Of each session, when the latest such bottle was left, before and after the session went on.
        let mut left: HashMap<_, (Option<u64>, Option<u64>)> = HashMap::new();
        for event in own {
            let (told, answered) = left.entry(key(event)).or_default();
            if event.kind == Kind::Working {
                *answered = *told;
            } else if opened.contains(event.id.as_str()) {
                *told = (*told).max(Some(event.at));
            }
        }
        notes.lasting.retain(|note| {
            let answered = left.get(&note.key()).and_then(|(_, answered)| *answered);
            answered.is_none_or(|at| at <= note.at)
        });
        notes
    }

    /// Those of a session that have not ended, in the order in which they were taken.
    pub fn of(&self, host: &str, session: &str, now: u64) -> impl Iterator<Item = &SessionNote> {
        let lasting = self.lasting.iter();
        lasting.filter(move |note| note.is_of(host, session) && !note.is_old(now))
    }

    /// The texts of those that show with a bottle, the oldest first. Only one of this device has any. Something else than
    /// Buddy may have written the file, so the limits are checked again.
    pub fn with_bottle(&self, bottle: &Event, now: u64) -> Vec<String> {
        if bottle.device != self.device {
            return Vec::new();
        }
        let notes = self.of(&bottle.host, &bottle.session, now);
        let mut texts: Vec<String> = notes
            .filter(|note| note.at < bottle.at)
            .map(|note| clean(&cut(&note.text, LONGEST_TEXT)))
            .collect();
        texts.drain(..texts.len().saturating_sub(OF_SESSION));
        texts
    }
}

/// The agent and the session of an event.
fn key(event: &Event) -> (&str, &str) {
    (&event.host, &event.session)
}

#[cfg(test)]
mod tests {
    use super::super::{EXPIRY, SCHEMA, State};
    use super::*;

    /// How many notes of a session have not ended.
    fn lasting(notes: &[SessionNote], logs: &Logs, session: &str, now: u64) -> usize {
        let notes = Notes::fold(notes.to_vec(), logs, OWN);
        notes.of("claude", session, now).count()
    }

    fn with_bottle(notes: &[SessionNote], logs: &Logs, bottle: &Event, now: u64) -> Vec<String> {
        Notes::fold(notes.to_vec(), logs, OWN).with_bottle(bottle, now)
    }

    const NOW: u64 = 1_800_000_000_000;
    const OWN: &str = "own";

    /// What happens one after the other, a second apart. `s` is the session with the notes.
    #[derive(Clone, Copy, Debug)]
    enum Step {
        Works,
        Asks,
        Finishes,
        Ends,
        /// A note with this text is taken.
        Note(&'static str),
        /// The bottle that the session has left last is opened here.
        Open,
        /// The same on another device, whose clock is wrong by this many milliseconds.
        OpenElsewhere(i64),
        Wait(u64),
    }
    use Step::*;

    struct Told {
        logs: Vec<Logs>,
        notes: Vec<SessionNote>,
        now: u64,
    }

    impl Told {
        /// The same history in several read orders: the logs are read by their names, and a sync tool may have left an
        /// old copy of one.
        fn new(steps: &[Step]) -> Self {
            let (mut own, mut other, mut notes) = (Vec::new(), Vec::new(), Vec::new());
            let (mut now, mut bottle) = (NOW, String::new());
            for (number, step) in steps.iter().enumerate() {
                now += 1000;
                let id = number.to_string();
                let of_session = |kind| event(OWN, "s", &id, now, kind);
                let opened = |device, at| {
                    let bottle = bottle.clone();
                    event(device, "s", &id, at, Kind::Opened { bottle })
                };
                match *step {
                    Works => own.push(of_session(Kind::Working)),
                    Asks => own.push(of_session(Kind::NeedsYou)),
                    Finishes => own.push(of_session(Kind::Finished)),
                    Ends => own.push(of_session(Kind::Ended)),
                    Note(text) => {
                        keep(&mut notes, SessionNote::new("claude", "s", now, text), now);
                    }
                    Open => own.push(opened(OWN, now)),
                    OpenElsewhere(wrong) => {
                        other.push(opened("other", now.saturating_add_signed(wrong)));
                    }
                    Wait(time) => now += time,
                }
                if matches!(step, Asks | Finishes) {
                    bottle = id;
                }
            }
            let half = own[..own.len() / 2].to_vec();
            let named = |names: [&str; 3]| {
                let logs = [own.clone(), other.clone(), half.clone()];
                names.map(String::from).into_iter().zip(logs).collect()
            };
            // The own log is known by its name.
            let logs = ["a", "z"]
                .into_iter()
                .flat_map(|other| ["a copy", "z copy"].map(|copy| named([OWN, other, copy])));
            let logs = logs.collect();
            Self { logs, notes, now }
        }

        /// The notes of each bottle that is there, which has to be the same in every read order.
        fn bottles(&self) -> Vec<Vec<String>> {
            self.same(|logs| {
                let state = State::fold(logs);
                let bottles = state.bottles(self.now).into_iter();
                bottles
                    .map(|bottle| with_bottle(&self.notes, logs, bottle, self.now))
                    .collect()
            })
        }

        /// How many have not ended.
        fn lasting(&self) -> usize {
            self.same(|logs| lasting(&self.notes, logs, "s", self.now))
        }

        fn same<T: PartialEq + std::fmt::Debug>(&self, tell: impl Fn(&Logs) -> T) -> T {
            let mut told = self.logs.iter().map(tell);
            let first = told.next().unwrap();
            assert!(told.all(|other| other == first));
            first
        }
    }

    fn event(device: &str, session: &str, id: &str, at: u64, kind: Kind) -> Event {
        Event {
            schema: SCHEMA,
            id: id.into(),
            device: device.into(),
            device_label: "desk".into(),
            at,
            host: "claude".into(),
            session: session.into(),
            project: "web".into(),
            kind,
        }
    }

    /// Checks the notes of the only bottle, `None` if there is none, and how many notes have not ended.
    fn check(case: &str, steps: &[Step], shown: Option<&[&str]>, lasting: usize) {
        let told = Told::new(steps);
        let expected: Vec<Vec<String>> = shown
            .iter()
            .map(|notes| notes.iter().map(|&note| note.into()).collect())
            .collect();
        assert_eq!(told.bottles(), expected, "{case}");
        assert_eq!(told.lasting(), lasting, "{case}");
    }

    const A: Step = Note("a");
    const SHOWN: Option<&[&str]> = Some(&["a"]);
    const BARE: Option<&[&str]> = Some(&[]);

    /// The rows of the table in `docs/notes.md#cases`, in their order. What they say of the band and of the files is
    /// tested there.
    #[test]
    fn every_case_of_the_table() {
        let approved = [Works, A, Asks, Open, Works];
        check("an approval", &approved[..3], SHOWN, 1);
        check("it is opened", &approved[..4], None, 1);
        check("and given", &approved, None, 1);
        let ends = [&approved[..], &[Asks, Works, Finishes]].concat();
        check("another one", &ends[..6], SHOWN, 1);
        check("the end of that turn", &ends, SHOWN, 1);

        let done = [Works, A, Finishes, Open, Works, Finishes];
        check("finished", &done[..3], SHOWN, 1);
        check("opened, and not gone on", &done[..4], None, 1);
        check("opened, and typed", &done[..5], None, 0);
        check("the bottle after that", &done, BARE, 0);
        let week = [&done[..4], &[Wait(LONGEST_KEPT)]].concat();
        check("opened, and never gone on", &week, None, 0);

        // Whoever or whatever sent the prompt, and also if the user was there.
        let unseen = [Works, A, Finishes, Works, Finishes, Open, Works, Finishes];
        check("a prompt before anybody looked", &unseen[..4], None, 1);
        check("the bottle after that", &unseen[..5], SHOWN, 1);
        check("opened at last", &unseen, BARE, 0);
        let queued = [Works, A, Works, Finishes];
        check("a prompt that went into the turn", &queued, SHOWN, 1);

        // Its clock is right, or wrong by a year.
        const YEAR: i64 = 365 * DAY.cast_signed();
        for wrong in [0, YEAR, -YEAR] {
            let elsewhere = [Works, A, Finishes, OpenElsewhere(wrong), Works, Finishes];
            check("opened elsewhere", &elsewhere[..4], None, 1);
            check("and gone on here", &elsewhere[..5], None, 0);
            check("and finished again", &elsewhere, BARE, 0);
            // It arrives with a sync after the session has gone on.
            let late = [Works, A, Finishes, Works, Ends];
            let mut told = Told::new(&late);
            assert_eq!(told.lasting(), 1);
            for logs in &mut told.logs {
                let at = NOW.saturating_add_signed(wrong);
                let kind = Kind::Opened { bottle: "2".into() };
                logs.insert("late".into(), vec![event("late", "s", "x", at, kind)]);
            }
            assert_eq!(told.lasting(), 0);
        }

        let expired = [Works, A, Finishes, Wait(EXPIRY), Works, Finishes];
        check("expired after 12 hours", &expired[..4], None, 1);
        check("the bottle after that", &expired, SHOWN, 1);
        for bottle in [Asks, Finishes] {
            let there = [Works, bottle, A, Works, Finishes];
            check("a bottle that was there already", &there[..3], BARE, 1);
            check("the one after it", &there, SHOWN, 1);
        }
        // Not even if that one was opened after the note.
        let there = [Works, Finishes, A, Open, Works, Finishes];
        check("opened after the note", &there, SHOWN, 1);

        let ended = [Works, A, Ends, Works, Finishes];
        check("it ended without a bottle", &ended[..3], None, 1);
        check("and was resumed", &ended, SHOWN, 1);
        check("finished and ended", &[Works, A, Finishes, Ends], SHOWN, 1);
        check("a note after that", &[Works, Finishes, A, Ends], BARE, 1);
        let resumed = [Works, A, Finishes, Ends, Open, Works, Finishes];
        check("opened and resumed", &resumed, BARE, 0);
        let resumed = [Works, A, Finishes, Ends, Works, Finishes];
        check("resumed without that", &resumed, SHOWN, 1);

        let several = [Note("b"), Works, Note("a"), Note("c"), Finishes];
        check("several", &several, Some(&["b", "a", "c"]), 3);
        // Only those from before the bottle that was opened end.
        let between = [
            Works,
            A,
            Finishes,
            Note("b"),
            Open,
            Works,
            Note("c"),
            Finishes,
        ];
        check("a note after it finished", &between, Some(&["b", "c"]), 2);
        let interrupted = [Works, A, Works, Finishes];
        check("a turn without an end", &interrupted[..2], None, 1);
        check("the one after it", &interrupted, SHOWN, 1);
    }

    #[test]
    fn only_the_own_session_of_this_device_shows_a_note() {
        let note = SessionNote::new("claude", "s", NOW, "a");
        let after = |device: &str, session: &str, host: &str| {
            let mut bottle = event(device, session, "1", NOW + 1, Kind::Finished);
            bottle.host = host.into();
            let logs = Logs::from([(device.into(), vec![bottle.clone()])]);
            with_bottle(std::slice::from_ref(&note), &logs, &bottle, NOW + 1)
        };
        assert_eq!(after(OWN, "s", "claude"), ["a"]);
        // After `/clear`, the session has another ID.
        assert!(after(OWN, "t", "claude").is_empty());
        assert!(after(OWN, "s", "codex").is_empty());
        assert!(after("other", "s", "claude").is_empty());
    }

    #[test]
    fn what_happens_in_another_session_ends_nothing() {
        let note = SessionNote::new("claude", "s", NOW, "a");
        let opened = |bottle: &str| Kind::Opened {
            bottle: bottle.into(),
        };
        for (device, session) in [(OWN, "t"), ("other", "s")] {
            let events = vec![
                event(device, session, "1", NOW + 1, Kind::Finished),
                event(device, session, "2", NOW + 2, opened("1")),
                event(device, session, "3", NOW + 3, Kind::Working),
            ];
            let logs = Logs::from([(device.into(), events)]);
            let notes = std::slice::from_ref(&note);
            assert_eq!(lasting(notes, &logs, "s", NOW + 3), 1);
        }
    }

    /// One walk of the logs serves all sessions, and what ends the notes of one says nothing about the others.
    #[test]
    fn every_session_has_its_own_end() {
        let notes =
            ["s", "t", "u"].map(|session| SessionNote::new("claude", session, NOW, session));
        let opened = |bottle: &str| Kind::Opened {
            bottle: bottle.into(),
        };
        let events = vec![
            event(OWN, "s", "1", NOW + 1, Kind::Finished),
            event(OWN, "t", "2", NOW + 2, Kind::Finished),
            event(OWN, "s", "3", NOW + 3, opened("1")),
            event(OWN, "s", "4", NOW + 4, Kind::Working),
            event(OWN, "t", "5", NOW + 5, Kind::Working),
        ];
        let logs = Logs::from([(OWN.into(), events)]);
        let counts = ["s", "t", "u"].map(|session| lasting(&notes, &logs, session, NOW + 6));
        assert_eq!(counts, [0, 1, 1]);
    }

    #[test]
    fn a_bottle_has_at_most_five_notes_whoever_wrote_the_file() {
        let notes: Vec<_> = (0..7)
            .map(|n| SessionNote::new("claude", "s", NOW + n, &n.to_string()))
            .collect();
        let bottle = event(OWN, "s", "1", NOW + 9, Kind::Finished);
        let logs = Logs::from([(OWN.into(), vec![bottle.clone()])]);
        let shown = with_bottle(&notes, &logs, &bottle, NOW + 9);
        assert_eq!(shown, ["2", "3", "4", "5", "6"]);
    }

    /// How many notes taken at `at` show with a bottle left at `NOW`.
    fn shown_at_now(at: u64) -> usize {
        let bottle = event(OWN, "s", "1", NOW, Kind::Finished);
        let logs = Logs::from([(OWN.into(), vec![bottle.clone()])]);
        let notes = [SessionNote::new("claude", "s", at, "a")];
        with_bottle(&notes, &logs, &bottle, NOW).len()
    }

    #[test]
    fn a_note_as_old_as_the_bottle_waits_for_the_next_one() {
        assert_eq!([shown_at_now(NOW - 1), shown_at_now(NOW)], [1, 0]);
    }

    /// How many notes taken at `at` last after bottles were left at these times and opened, and the session went on.
    fn lasting_after(bottles: &[u64], at: u64) -> usize {
        let mut events = Vec::new();
        for (number, &left) in bottles.iter().enumerate() {
            let bottle = number.to_string();
            events.push(event(OWN, "s", &bottle, left, Kind::Finished));
            let id = format!("opened {number}");
            events.push(event(OWN, "s", &id, left, Kind::Opened { bottle }));
        }
        events.push(event(OWN, "s", "on", NOW, Kind::Working));
        let logs = Logs::from([(OWN.into(), events)]);
        let notes = [SessionNote::new("claude", "s", at, "a")];
        lasting(&notes, &logs, "s", NOW)
    }

    #[test]
    fn a_note_as_old_as_the_answered_bottle_lasts() {
        let counts = [NOW - 1, NOW].map(|at| lasting_after(&[NOW], at));
        assert_eq!(counts, [0, 1]);
    }

    #[test]
    fn the_latest_answered_bottle_counts_when_the_clock_goes_back() {
        let bottles = [NOW + 10, NOW + 5];
        let counts = [NOW + 7, NOW + 10].map(|at| lasting_after(&bottles, at));
        assert_eq!(counts, [0, 1]);
    }

    #[test]
    fn a_note_ends_when_it_is_seven_days_old() {
        let notes = [SessionNote::new("claude", "s", NOW, "a")];
        let count = |now| lasting(&notes, &Logs::new(), "s", now);
        let week = 7 * 24 * 60 * 60 * 1000;
        assert_eq!([count(NOW), count(NOW + week - 1)], [1, 1]);
        assert_eq!(count(NOW + week), 0);
        // The clock was set back.
        assert_eq!(count(NOW - week), 1);
        // The next one takes it out of the list.
        for (now, left) in [(NOW + week - 1, 2), (NOW + week, 1)] {
            let mut notes = notes.to_vec();
            keep(&mut notes, SessionNote::new("claude", "t", now, "b"), now);
            assert_eq!(notes.len(), left);
        }
    }

    #[test]
    fn later_notes_push_the_oldest_out() {
        let mut notes = Vec::new();
        let mut take = |session: &str, text: &str| {
            keep(
                &mut notes,
                SessionNote::new("claude", session, NOW, text),
                NOW,
            );
            notes.clone()
        };
        let texts = |notes: Vec<SessionNote>| -> Vec<String> {
            notes.into_iter().map(|note| note.text).collect()
        };
        take("other", "0");
        for n in 1..5 {
            take("s", &n.to_string());
        }
        assert_eq!(texts(take("s", "5")), ["0", "1", "2", "3", "4", "5"]);
        assert_eq!(texts(take("s", "6")), ["0", "2", "3", "4", "5", "6"]);
        for n in 7..201 {
            take(&format!("s{n}"), &n.to_string());
        }
        let full = take("last", "201");
        assert_eq!((full.len(), full[0].text.as_str()), (200, "2"));
        assert_eq!(take("one more", "202")[0].text, "3");
    }

    #[test]
    fn only_the_first_line_is_kept_and_it_controls_nothing() {
        let text = |text: &str| SessionNote::new("claude", "s", NOW, text).text;
        assert_eq!(text("a  \n\nb"), "a");
        assert_eq!(text(&"海".repeat(120)), "海".repeat(120));
        assert_eq!(text(&"海".repeat(121)), "海".repeat(119) + "…");
        let mut told = Told::new(&[Works, A, Finishes]);
        told.notes[0].text = "a\u{1b}[2J\u{202e}\nb".into();
        assert_eq!(told.bottles(), [["a?[2J??b"]]);
    }
}
