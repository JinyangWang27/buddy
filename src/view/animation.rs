//! The time that moves what a view draws.
//!
//! A view measures everything that lasts, such as how long a text stays, as a `Duration` since it began, which never
//! starts over. Only what is drawn gets the seconds from here.

use std::time::Duration;

/// The animation starts over after a day, before `f32` gets too coarse for it.
const LOOP: Duration = Duration::from_secs(24 * 60 * 60);

/// How far the animation is, in seconds, this long after the view began.
pub fn seconds(since_start: Duration) -> f32 {
    (since_start.as_secs_f64() % LOOP.as_secs_f64()) as f32
}

/// How far it was at `then`, or `None` if it has started over between that and `now`.
pub fn seconds_at(then: Duration, now: Duration) -> Option<f32> {
    let round = |time: Duration| time.as_secs() / LOOP.as_secs();
    (round(then) == round(now)).then(|| seconds(then))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_animation_is_as_fine_after_weeks_as_at_the_start() {
        let frame = Duration::from_millis(100);
        for days in [0, 1, 12, 400] {
            let begun = LOOP * days;
            assert_eq!(seconds(begun), 0.0);
            // The last moment before it starts over is the coarsest one.
            for time in [begun, begun + LOOP - 2 * frame] {
                let step = seconds(time + frame) - seconds(time);
                assert!((step - 0.1).abs() < 0.01, "{step} after {time:?}");
            }
        }
    }

    #[test]
    fn what_was_before_the_animation_started_over_has_no_place_in_it() {
        let second = Duration::from_secs(1);
        assert_eq!(seconds_at(second, 5 * second), Some(1.0));
        assert_eq!(seconds_at(LOOP - second, LOOP - second), Some(86_399.0));
        assert_eq!(seconds_at(LOOP - second, LOOP), None);
        assert_eq!(seconds_at(LOOP + second, LOOP + 5 * second), Some(1.0));
    }
}
