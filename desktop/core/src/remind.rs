//! When to remind the user of a session that waits and that nobody has looked after: once, after some minutes, and by
//! one device only.
//!
//! A session counts as looked after once its bottle was opened, on whatever device. Each device reminds of its own
//! sessions, so that one that several devices know is told once, without a word between them.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::stream::{Bottle, State};
use crate::switch::Switch;

/// Whether the app can show a notification. Windows shows none of an app that is not registered there.
pub const CAN_REMIND: bool = cfg!(not(windows));

/// What the menu offers, in minutes, with how it calls them.
pub const TIMES: [(u64, &str); 4] = [
    (0, "Never"),
    (2, "After 2 minutes"),
    (5, "After 5 minutes"),
    (15, "After 15 minutes"),
];

/// Most sessions that one notification names.
const MOST_LINES: usize = 3;
/// In milliseconds. The text of the stream tells the age of a bottle, and follows the clock a moment later.
const SLACK: u64 = 1_000;

/// How many minutes a session waits before the user is reminded. 0 means never.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct After(pub u64);

impl Default for After {
    fn default() -> Self {
        Self(5)
    }
}

/// The text of a notification.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub title: String,
    pub body: String,
    /// The bottle that a click opens: the one that has waited longest of those it names.
    pub id: String,
}

/// Whether the pet reminds of nothing for now: while it is hidden for a while, or turned off.
pub fn is_quiet(is_hidden: bool, switch: Switch) -> bool {
    is_hidden || !switch.is_on()
}

/// Whom the user was reminded of. It lasts as long as the app, also over a stream that starts anew.
#[derive(Debug, Default)]
pub struct Reminders {
    /// The time that held at the last look. `None` before the first one.
    after: Option<After>,
    /// The bottles that need no reminder any more, by their IDs. None is ever taken out: one can leave the stream and come
    /// back, as while the disk with the logs is away.
    told: Vec<String>,
}

impl Reminders {
    /// The notification that is due at `now`, in milliseconds since the Unix epoch, if there is one. Whatever becomes
    /// due at once goes into one.
    ///
    /// What was already due at the first look, or when the user chose another time, never is: the user is at the
    /// computer then, and the pet waves. So a restart does not remind of the same session again either.
    ///
    /// What comes due while the pet `is_quiet` is made up for later, if the session still waits.
    pub fn due(&mut self, state: &State, after: After, now: u64, is_quiet: bool) -> Option<Notice> {
        let is_new = self.after.replace(after) != Some(after);
        if after.0 == 0 || (is_quiet && !is_new) {
            return None;
        }
        let wait = after.0.saturating_mul(60_000).saturating_add(SLACK);
        let own = state.bottles.iter().filter(|b| b.urgent && b.here);
        let due: Vec<_> = own
            .filter_map(|b| Some((b.id.as_ref()?, b)))
            .filter(|(id, b)| now.saturating_sub(b.at) >= wait && !self.told.contains(id))
            .collect();
        self.told.extend(due.iter().map(|(id, _)| (*id).clone()));
        notice(&due).filter(|_| !is_new)
    }
}

/// The last click on a notification. macOS may tell of it twice: it hands over the click, and it also opens the app, or
/// another copy of it, as if the user had done that.
#[derive(Debug, Default)]
pub struct Clicked(Option<Instant>);

impl Clicked {
    /// A start or a click may come first. So whoever hears of a start waits this long before it counts.
    pub const LAG: Duration = Duration::from_secs(1);
    /// How long after the click a start still belongs to it.
    const LASTS: Duration = Duration::from_secs(5);

    pub fn note(&mut self, now: Instant) {
        self.0 = Some(now);
    }

    /// Whether the app was opened for the click, and not by the user to see the pet.
    pub fn explains_start(&self, now: Instant) -> bool {
        self.0
            .is_some_and(|at| now.saturating_duration_since(at) < Self::LASTS)
    }
}

/// `None` if nothing is due. The bottles come with the longest wait first.
fn notice(due: &[(&String, &Bottle)]) -> Option<Notice> {
    let (id, _) = due.first()?;
    let mut lines: Vec<_> = due
        .iter()
        .take(MOST_LINES)
        .filter_map(|(_, bottle)| bottle.lines.first().cloned())
        .collect();
    if due.len() > MOST_LINES {
        lines.push(format!("+{} more", due.len() - MOST_LINES));
    }
    Some(Notice {
        title: match due.len() {
            1 => "A session waits for you".into(),
            count => format!("{count} sessions wait for you"),
        },
        body: lines.join("\n"),
        id: (*id).clone(),
    })
}

#[cfg(test)]
mod tests {
    use std::slice;

    use super::*;

    const MINUTE: u64 = 60_000;
    const START: u64 = 1_000 * MINUTE;
    /// Just after five minutes.
    const DUE: u64 = 5 * MINUTE + 1_000;

    fn waits(at: u64) -> Bottle {
        Bottle {
            urgent: true,
            id: Some(format!("e{at}")),
            here: true,
            at,
            lines: vec![format!("web {at}"), "short".into()],
            notes: vec!["not in a reminder".into()],
        }
    }

    fn state(bottles: &[Bottle]) -> State {
        State {
            bottles: bottles.to_vec(),
            ..State::default()
        }
    }

    /// One that has looked already, when nobody waited.
    fn running() -> Reminders {
        let mut reminders = Reminders::default();
        assert_eq!(look(&mut reminders, &[], START), None);
        reminders
    }

    fn look(reminders: &mut Reminders, bottles: &[Bottle], now: u64) -> Option<Notice> {
        reminders.due(&state(bottles), After::default(), now, false)
    }

    #[test]
    fn a_session_that_nobody_looks_after_is_told_once() {
        let mut reminders = running();
        let one = [waits(START)];
        assert_eq!(look(&mut reminders, &one, START + DUE - 1), None);
        let notice = look(&mut reminders, &one, START + DUE).unwrap();
        assert_eq!(notice.title, "A session waits for you");
        assert_eq!(notice.body, format!("web {START}"));
        assert_eq!(notice.id, format!("e{START}"));
        for minutes in [6, 60, 600] {
            assert_eq!(look(&mut reminders, &one, START + minutes * MINUTE), None);
        }
        // It went on and asks again.
        assert_eq!(look(&mut reminders, &[], START + 601 * MINUTE), None);
        let again = [waits(START + 602 * MINUTE)];
        assert_eq!(look(&mut reminders, &again, again[0].at + MINUTE), None);
        assert!(look(&mut reminders, &again, again[0].at + DUE).is_some());
    }

    #[test]
    fn only_what_waits_on_this_device_and_is_unopened_is_told() {
        let mut reminders = running();
        let finished = Bottle {
            urgent: false,
            ..waits(START)
        };
        let elsewhere = Bottle {
            here: false,
            ..waits(START)
        };
        // As from an older `buddy`.
        let nameless = Bottle {
            id: None,
            ..waits(START)
        };
        // An opened bottle is not in the state, although the session still waits.
        let opened = State {
            waiting: 1,
            ..state(&[finished, elsewhere, nameless])
        };
        let late = START + 60 * MINUTE;
        assert_eq!(reminders.due(&opened, After::default(), late, false), None);
    }

    #[test]
    fn what_was_due_before_the_start_or_a_new_time_is_not_told() {
        let mut reminders = Reminders::default();
        let bottles = [waits(START), waits(START + 4 * MINUTE)];
        assert_eq!(look(&mut reminders, &bottles, START + 6 * MINUTE), None);
        // The second one was not due yet.
        let notice = look(&mut reminders, &bottles, START + 4 * MINUTE + DUE).unwrap();
        assert_eq!(notice.body, format!("web {}", START + 4 * MINUTE));

        let mut reminders = running();
        let one = state(&bottles[..1]);
        let mut at = |after, minutes| {
            let now = START + minutes * MINUTE;
            reminders.due(&one, After(after), now, false).is_some()
        };
        assert!(!at(5, 3));
        // Three minutes are more than two, but the user has just been here.
        assert!(!at(2, 3));
        assert!(!at(2, 4));
        assert!(!at(0, 20));
        assert!(!at(5, 21));
        assert!(!at(5, 22));
    }

    #[test]
    fn a_time_that_comes_back_or_a_bottle_that_does_repeats_nothing() {
        let mut reminders = running();
        let one = [waits(START)];
        assert!(look(&mut reminders, &one, START + DUE).is_some());
        // As while `device-id` or the disk cannot be read.
        let elsewhere = Bottle {
            here: false,
            ..waits(START)
        };
        for bottles in [&[elsewhere][..], &[], &one] {
            assert_eq!(look(&mut reminders, bottles, START + 2 * DUE), None);
        }

        let mut reminders = running();
        let state = state(&one);
        let mut at = |after, minutes| {
            let now = START + minutes * MINUTE;
            reminders.due(&state, After(after), now, false).is_some()
        };
        assert!(!at(2, 1));
        assert!(at(2, 3));
        assert!(!at(0, 3));
        assert!(!at(5, 4));
        assert!(!at(5, 6));
    }

    #[test]
    fn a_first_look_or_a_new_time_counts_also_while_the_pet_is_quiet() {
        // Off since the start, or hidden when the user chose another time.
        for mut reminders in [Reminders::default(), running()] {
            let before = waits(START);
            let mut at = |bottles: &[Bottle], minutes, is_quiet| {
                let now = START + minutes * MINUTE;
                reminders.due(&state(bottles), After(2), now, is_quiet)
            };
            assert_eq!(at(slice::from_ref(&before), 3, true), None);
            let both = [before, waits(START + 4 * MINUTE)];
            assert_eq!(at(&both, 10, true), None);
            let notice = at(&both, 11, false).unwrap();
            assert_eq!(notice.id, format!("e{}", START + 4 * MINUTE));
        }
    }

    #[test]
    fn a_pet_that_is_hidden_or_off_is_quiet() {
        let unknown = Switch::default();
        let (mut on, mut off) = (unknown, unknown);
        on.set(true);
        off.set(false);
        for (is_hidden, switch, expected) in [
            // Before anything was heard of the switch, the pet counts as on.
            (false, unknown, false),
            (false, on, false),
            (false, off, true),
            (true, unknown, true),
            (true, on, true),
            (true, off, true),
        ] {
            assert_eq!(is_quiet(is_hidden, switch), expected, "{switch:?}");
        }
    }

    #[test]
    fn a_quiet_pet_makes_up_for_it_if_the_session_still_waits() {
        let mut reminders = running();
        let bottles = [waits(START), waits(START + 1)];
        let both = state(&bottles);
        let late = START + 30 * MINUTE;
        assert_eq!(reminders.due(&both, After::default(), late, true), None);
        let notice = look(&mut reminders, &bottles[1..], late + MINUTE).unwrap();
        assert_eq!(notice.body, format!("web {}", START + 1));
    }

    #[test]
    fn a_start_right_after_a_click_belongs_to_it() {
        let now = Instant::now();
        let mut clicked = Clicked::default();
        assert!(!clicked.explains_start(now));
        clicked.note(now);
        assert!(clicked.explains_start(now + Clicked::LAG));
        assert!(!clicked.explains_start(now + Clicked::LASTS));
    }

    #[test]
    fn those_due_at_once_share_one_notification() {
        let mut reminders = running();
        // As after a sleep of the computer.
        let bottles: Vec<_> = (0..5).map(|n| waits(START + n)).collect();
        let notice = look(&mut reminders, &bottles, START + 60 * MINUTE).unwrap();
        assert_eq!(notice.title, "5 sessions wait for you");
        let first = format!("web {START}\nweb {}\nweb {}", START + 1, START + 2);
        assert_eq!(notice.body, format!("{first}\n+2 more"));
        assert_eq!(notice.id, format!("e{START}"));
    }

    #[test]
    fn a_clock_that_is_set_back_or_a_huge_time_does_no_harm() {
        let mut reminders = running();
        let one = [waits(START)];
        assert!(look(&mut reminders, &one, START + DUE).is_some());
        assert_eq!(look(&mut reminders, &one, START - DUE), None);
        assert_eq!(look(&mut reminders, &one, START + 2 * DUE), None);
        let forever = After(u64::MAX);
        assert_eq!(reminders.due(&state(&one), forever, u64::MAX, false), None);
    }
}
