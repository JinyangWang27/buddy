//! The bottles, and the waves that carry them in.

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::view::daylight::Rgb;

use super::scenery::{reach, waterline};
use super::{View, key_at, stance};

/// Seconds a wave needs to carry a bottle in, unless one is about to arrive anyway.
const DRIFT: f32 = 3.0;
/// Bottles drawn at most, in panes wide enough.
const BERTHS: usize = 5;

/// N is the note inside, see `glass` for the other keys.
const BOTTLE: [&str; 4] = [
    ".GGGG..", //
    "GLNNGGK", "GNNNGGK", ".GGGG..",
];

pub struct Bottle {
    pub urgent: bool,
    /// Its place in the row, unique among the bottles.
    pub slot: usize,
    /// When it drifted into view, or `None` when it already lay there.
    pub arrival: Option<f32>,
}

/// A bottle placed in the picture. `rows` counts what sticks out of the water.
pub(super) struct Placed {
    left: f32,
    bottom: f32,
    rows: f32,
    urgent: bool,
}

/// When a bottle seen at `arrival` comes to rest: with the next high water if that is near,
/// otherwise with a wave of its own.
fn landing(arrival: f32, quiet: bool) -> f32 {
    let (high, period) = if quiet {
        (21.0, 24.0)
    } else {
        (FRAC_PI_2 / 0.45, TAU / 0.45)
    };
    let wait = (high - arrival).rem_euclid(period);
    arrival
        + if (1.5..4.5).contains(&wait) {
            wait
        } else {
            DRIFT
        }
}

/// How far a bottle has drifted in, from 0 to 1.
fn drifted(t: f32, arrival: f32, quiet: bool) -> f32 {
    let progress = (t - arrival) / (landing(arrival, quiet) - arrival);
    (progress.clamp(0.0, 1.0) * FRAC_PI_2).sin()
}

/// The wave that carries a bottle: up until it lands, then back out.
pub(super) fn surge(t: f32, arrival: f32, quiet: bool) -> f32 {
    let since = ((t - landing(arrival, quiet)) / DRIFT).clamp(0.0, 1.0);
    drifted(t, arrival, quiet) * (since * FRAC_PI_2).cos()
}

/// Lines the bottles up on the sand to the right of the Buddy.
pub(super) fn place(bottles: &[Bottle], w: f32, h: f32, t: f32, quiet: bool) -> Vec<Placed> {
    let (scale, buddy) = stance(w, h);
    let (width, step) = (7.0 * scale, 8.0 * scale);
    // Narrow panes have no free sand, so the bottle lies in front of the Buddy.
    let start = (buddy + 20.0 * scale).min(w - width).max(0.0);
    let room = (((w - start + scale) / step) as usize).clamp(1, BERTHS);
    let shown = &bottles[..bottles.len().min(room)];
    let mut free = (0..room).filter(|slot| shown.iter().all(|b| b.slot != *slot));
    let mut placed = Vec::new();
    for bottle in shown {
        let slot = if bottle.slot < room {
            bottle.slot
        } else {
            free.next().unwrap_or_default()
        };
        let left = start + slot as f32 * step;
        let (progress, landed) = match bottle.arrival {
            Some(arrival) => (drifted(t, arrival, quiet), landing(arrival, quiet)),
            None => (1.0, 0.0),
        };
        let landed = if quiet { 0.0 } else { landed };
        // It stays where its wave reached, until then it floats further out.
        let high = waterline(left + width / 2.0, h, landed, reach(h, scale, quiet));
        let rest = (high + 1.0).min(h);
        placed.push(Placed {
            left,
            bottom: (rest - (1.0 - progress) * h * 0.22).floor(),
            rows: (progress * 8.0).ceil().min(4.0),
            urgent: bottle.urgent,
        });
    }
    placed
}

pub(super) fn bottle(x: f32, y: f32, view: View) -> Option<Rgb> {
    let (scale, _) = stance(view.w, view.h);
    view.bottles.iter().find_map(|bottle| {
        let row = ((y - bottle.bottom) / scale).floor() + bottle.rows;
        if row < 0.0 || row >= bottle.rows {
            return None;
        }
        let px = ((x - bottle.left) / scale).floor();
        glass(key_at(BOTTLE[row as usize], px)?, bottle.urgent)
    })
}

pub(super) fn glass(key: u8, urgent: bool) -> Option<Rgb> {
    match key {
        b'G' => Some([92.0, 168.0, 146.0]),
        b'L' => Some([224.0, 248.0, 238.0]),
        b'K' => Some([150.0, 92.0, 56.0]),
        b'N' if urgent => Some([240.0, 104.0, 88.0]),
        b'N' => Some([255.0, 250.0, 230.0]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use ratatui::layout::Rect;

    use crate::companion::species::Species;

    use super::super::is_quiet;
    use super::super::tests::{bottles, corks, find, frame_with};
    use super::*;

    #[test]
    fn bottles_lie_side_by_side_in_both_layouts() {
        for (w, h, room) in [(80, 24, 5), (40, 10, 2), (27, 10, 1), (12, 6, 1)] {
            for count in [1, 9] {
                let buf = frame_with(Species::Sprout, w, h, 0.0, &bottles(count, None));
                let shown = corks(&buf).len() / 2;
                assert_eq!(shown, count.min(room), "{count} bottles in {w}x{h}");
            }
        }
    }

    #[test]
    fn a_bottle_without_room_for_its_slot_still_shows_when_urgent() {
        let mut scene = bottles(2, None);
        scene.bottles[0].slot = 4;
        let buf = frame_with(Species::Sprout, 40, 10, 0.0, &scene);
        assert_eq!(corks(&buf).len(), 4);
        assert!(!find(&buf, glass(b'N', true).unwrap()).is_empty());
    }

    #[test]
    fn a_new_bottle_drifts_in_with_the_water_and_stays() {
        for (w, h) in [(80, 24), (40, 10)] {
            for arrival in 0..48 {
                let arrival = arrival as f32 / 2.0;
                let scene = bottles(1, Some(arrival));
                let at = |t| corks(&frame_with(Species::Sprout, w, h, t, &scene));
                assert!(at(arrival).is_empty(), "popped in at {arrival}");
                let landed = landing(arrival, is_quiet(Rect::new(0, 0, w, h)));
                assert!(landed - arrival <= 4.5);
                let (halfway, rest) = (at(arrival + 0.7), at(landed));
                assert!(halfway[0].1 < rest[0].1, "did not drift at {arrival}");
                for later in 1..30 {
                    assert_eq!(at(landed + later as f32), rest);
                }
            }
        }
    }

    #[test]
    fn a_resting_bottle_keeps_small_panes_quiet() {
        let scene = bottles(2, None);
        for second in 0..17 {
            let at = |t| frame_with(Species::Sprout, 40, 10, t, &scene);
            let t = second as f32;
            assert!(at(t).diff(&at(t + 0.25)).len() < 80);
        }
    }
}
