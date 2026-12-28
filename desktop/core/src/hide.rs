//! Hiding the pet for a while, from the menu. It comes back by itself.

use std::time::{Duration, Instant, SystemTime};

/// What the menu offers, in minutes, with how it calls them.
pub const TIMES: [(u64, &str); 3] = [
    (30, "For 30 minutes"),
    (60, "For 1 hour"),
    (120, "For 2 hours"),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hiding {
    pub minutes: u64,
    since: (Instant, SystemTime),
}

impl Hiding {
    pub fn new(minutes: u64, now: (Instant, SystemTime)) -> Self {
        Self {
            minutes,
            since: now,
        }
    }

    /// Whether the time is up, by either clock. The first stands still while a Mac sleeps, and the second may be set
    /// back.
    pub fn is_over(&self, now: (Instant, SystemTime)) -> bool {
        let time = Duration::from_secs(self.minutes * 60);
        let by_clock = now.1.duration_since(self.since.1).unwrap_or_default();
        now.0.duration_since(self.since.0) >= time || by_clock >= time
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ends_after_its_time_also_over_a_sleep_and_a_clock_that_is_set_back() {
        let start = (Instant::now(), SystemTime::now());
        let hiding = Hiding::new(30, start);
        let after = |running: u64, clock: i64| {
            let shift = Duration::from_secs(clock.unsigned_abs() * 60);
            let clock = if clock < 0 {
                start.1 - shift
            } else {
                start.1 + shift
            };
            hiding.is_over((start.0 + Duration::from_secs(running * 60), clock))
        };
        assert!(!after(29, 29));
        assert!(after(30, 30));
        // It slept for most of the time.
        assert!(after(2, 31));
        assert!(!after(29, -60));
        assert!(after(30, -30));
    }
}
