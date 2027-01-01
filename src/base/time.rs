//! What time it is, how long a minute and a day are, and when something is due that is done again and again.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// In milliseconds, like every time here.
pub const MINUTE: u64 = 60_000;
pub const DAY: u64 = 24 * 60 * MINUTE;

/// Milliseconds since the Unix epoch.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

/// Something that is done at once and then again and again, with at least this long between two times. The time comes
/// from outside.
#[derive(Debug)]
pub struct Pace {
    pause: Duration,
    last: Option<Instant>,
}

impl Pace {
    pub const fn every(pause: Duration) -> Self {
        Self { pause, last: None }
    }

    /// Whether it is due. If so, it counts as done now.
    pub fn is_due(&mut self, now: Instant) -> bool {
        let is_due = self
            .last
            .is_none_or(|last| now.duration_since(last) >= self.pause);
        if is_due {
            self.last = Some(now);
        }
        is_due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_has_a_pace_is_done_at_once_and_then_after_each_pause() {
        let start = Instant::now();
        let mut pace = Pace::every(Duration::from_millis(250));
        let mut done = |at| pace.is_due(start + Duration::from_millis(at));
        // One that comes late moves the next one, so that there are never two within one pause.
        for (at, is_due) in [
            (0, true),
            (0, false),
            (249, false),
            (250, true),
            (499, false),
            (900, true),
            (1000, false),
            (1149, false),
            (1150, true),
        ] {
            assert_eq!(done(at), is_due, "{at} ms");
        }
    }
}
