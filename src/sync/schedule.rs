//! When a sync runs by itself: after something was recorded, while a view runs, and again after a failure.

use std::io::{self, ErrorKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::base::background::{self, cancelled_by_signals, leave_terminal};
use crate::base::time::{self, Pace};
use crate::store::Store;

use super::record::Status;
use super::{Asker, Incoming, attempt};

/// How old the last sync may get while a view runs.
const INTERVAL: Duration = Duration::from_secs(30);
/// The pause between a sync and the next one that something recorded here asks for.
const GAP: Duration = Duration::from_secs(3);
/// The pause after a failure. It doubles with each further one.
const FIRST_PAUSE: Duration = Duration::from_secs(30);
/// The longest pause after failures. No process stays for this one.
const LONGEST_PAUSE: Duration = Duration::from_secs(600);
/// How often a view looks at the record, and a background process that waits looks around.
const LOOK: Duration = Duration::from_millis(500);

/// What to do about syncing without being told by the user.
#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    Wait(Duration),
    Run,
}

impl Status {
    /// `is_requested` tells whether something recorded here waits to be sent.
    fn step(&self, is_requested: bool, now: u64) -> Step {
        let pause = match self.failures {
            0 if is_requested => GAP,
            0 => INTERVAL,
            failures => FIRST_PAUSE
                .saturating_mul(2_u32.saturating_pow(failures - 1))
                .min(LONGEST_PAUSE),
        };
        let left = self
            .attempt
            // The clock may have been set back.
            .and_then(|attempt| now.checked_sub(attempt))
            .and_then(|age| pause.checked_sub(Duration::from_millis(age)))
            .filter(|left| !left.is_zero());
        match left {
            None => Step::Run,
            Some(left) if is_requested && pause < LONGEST_PAUSE => Step::Wait(left),
            Some(_) => Step::Nothing,
        }
    }
}

fn next_step(store: &Store) -> Step {
    if !store.has_sync_setup() {
        return Step::Nothing;
    }
    Status::load(store).step(store.is_sync_requested(), time::now())
}

/// Asks for a sync because this device recorded an event. Does nothing if sync is not set up. Never
/// waits and never fails, because hooks call this.
pub fn request(store: &Store) {
    if store.has_sync_setup() && store.request_sync().is_ok() {
        start(store);
    }
}

/// Keeps the logs of other devices fresh while a view runs.
pub struct Receiving {
    looks: Pace,
    /// When it last started a sync.
    asked: Option<Instant>,
}

impl Default for Receiving {
    fn default() -> Self {
        Self {
            looks: Pace::every(LOOK),
            asked: None,
        }
    }
}

impl Receiving {
    /// Starts a sync if the last one is too old. All views share its record, so they do not add up.
    /// Call this as often as you like. It never waits and never fails.
    pub fn keep_up(&mut self, store: &Store) {
        self.keep_up_at(Instant::now(), || next_step(store), || start(store));
    }

    /// `look` reads the record, and `start` begins a sync.
    fn keep_up_at(&mut self, now: Instant, look: impl FnOnce() -> Step, start: impl FnOnce()) {
        // One that takes long is not asked for again and again.
        let may_ask = |asked| now.duration_since(asked) >= INTERVAL;
        if self.looks.is_due(now) && self.asked.is_none_or(may_ask) && look() == Step::Run {
            self.asked = Some(now);
            start();
        }
    }
}

/// The hidden command that `start` runs. It calls `background`.
pub const BACKGROUND: &str = "background";

pub(super) fn start(store: &Store) {
    // Without an absolute path, nothing starts.
    if let Ok(home) = store.absolute_home() {
        background::start(&home, &["sync", BACKGROUND]);
    }
}

/// Syncs for as long as there is a reason to. At most one such process does so, and it prints nothing.
pub fn background(store: &Store) {
    if !leave_terminal() {
        return;
    }
    let Ok(cancelled) = cancelled_by_signals() else {
        return;
    };
    // A request that comes while this process lets go of the lock finds it taken, and its own process
    // ends. So look once more after that.
    while next_step(store) != Step::Nothing {
        let Ok(Some(_lock)) = store.lock_background_sync() else {
            return;
        };
        if work(store, &cancelled).is_err() {
            return;
        }
    }
}

/// Returns once there is nothing left to do. The errors are those that would only come again.
fn work(store: &Store, cancelled: &Arc<AtomicBool>) -> io::Result<()> {
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(ErrorKind::Interrupted.into());
        }
        match next_step(store) {
            Step::Nothing => return Ok(()),
            Step::Wait(left) => thread::sleep(left.min(LOOK)),
            Step::Run => {
                let _lock = match store.lock_sync() {
                    Err(e) if e.kind() == ErrorKind::TimedOut => continue,
                    lock => lock?,
                };
                // The user may just have done it, or turned sync off.
                if next_step(store) == Step::Run {
                    // The record holds why it failed.
                    let _ = attempt(
                        store,
                        Asker::Background,
                        cancelled,
                        &mut Incoming::default(),
                    )?;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn after(failures: u32, seconds: u64) -> Status {
        Status {
            attempt: Some(NOW - seconds * 1000),
            failures,
            ..Status::default()
        }
    }

    #[test]
    fn something_to_send_waits_briefly_and_a_view_for_the_interval() {
        let wait = |seconds| Step::Wait(Duration::from_secs(seconds));
        for (status, requested, expected) in [
            (Status::default(), true, Step::Run),
            (Status::default(), false, Step::Run),
            (after(0, 1), true, wait(2)),
            (after(0, 3), true, Step::Run),
            (after(0, 29), false, Step::Nothing),
            (after(0, 30), false, Step::Run),
        ] {
            assert_eq!(status.step(requested, NOW), expected, "{status:?}");
        }
        // The clock was set back since.
        assert_eq!(after(0, 0).step(false, NOW - 1), Step::Run);
    }

    /// Calls it as a view does, every 50 ms within these times. Says when it looked at the record, which finds a sync due
    /// or not, and when it started one, in milliseconds.
    fn kept_up(
        view: &mut Receiving,
        start: Instant,
        times: Range<u64>,
        is_due: bool,
    ) -> [Vec<u64>; 2] {
        let (mut looked, mut started) = (Vec::new(), Vec::new());
        for at in times.step_by(50) {
            let look = || {
                looked.push(at);
                if is_due { Step::Run } else { Step::Nothing }
            };
            view.keep_up_at(start + Duration::from_millis(at), look, || started.push(at));
        }
        [looked, started]
    }

    #[test]
    fn a_view_looks_every_500_ms_whether_a_sync_is_due_and_not_while_one_may_run() {
        let (mut view, start) = (Receiving::default(), Instant::now());
        let quiet = kept_up(&mut view, start, 0..1600, false);
        assert_eq!(quiet, [vec![0, 500, 1000, 1500], vec![]]);
        // Once it has started one, it leaves that one its time. Then it goes on, for as long as the view runs.
        let due = kept_up(&mut view, start, 1600..63_000, true);
        let every_30_s = vec![2000, 32_000, 62_000];
        assert_eq!(due, [every_30_s.clone(), every_30_s]);
    }

    #[test]
    fn pauses_after_failures_double_up_to_a_limit_at_which_nobody_waits() {
        for (failures, pause) in [(1, 30), (2, 60), (3, 120), (4, 240), (5, 480), (6, 600)] {
            for requested in [true, false] {
                let expected = if requested && pause < 600 {
                    Step::Wait(Duration::from_secs(1))
                } else {
                    Step::Nothing
                };
                assert_eq!(after(failures, pause - 1).step(requested, NOW), expected);
                assert_eq!(after(failures, pause).step(requested, NOW), Step::Run);
            }
        }
        assert_eq!(after(u32::MAX, 599).step(true, NOW), Step::Nothing);
        assert_eq!(after(u32::MAX, 600).step(true, NOW), Step::Run);
    }
}
