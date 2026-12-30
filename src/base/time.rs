//! What time it is, and how long a minute and a day are.

use std::time::{SystemTime, UNIX_EPOCH};

/// In milliseconds, like every time here.
pub const MINUTE: u64 = 60_000;
pub const DAY: u64 = 24 * 60 * MINUTE;

/// Milliseconds since the Unix epoch.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}
