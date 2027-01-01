//! The boats at sea, one for each session that works, and the number of those without one.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;

use crate::view::daylight::Rgb;

use super::bottles::bottle;
use super::scenery::horizon;
use super::{PALE, View, color, drawn, key_at, pixels, stance, subdue};

/// Boats drawn at most, in panes wide enough.
const FLEET: usize = 5;
/// S is the sail, H the hull, which stands in the sea. Four rows high, so that it fits between the horizon
/// and the foam of a strip, with its sail in the sky.
const BOAT: [&str; 4] = ["..S..", "..SS.", ".SSS.", "HHHHH"];
/// Columns per step in size that a boat needs at least, with the gap to the next one.
const BERTH: f32 = 6.0;
/// Columns kept free at the right edge for the number of boats that are not drawn.
const MORE: f32 = 4.0;
/// The lowest picture with boats, in pixels. Below that, the sea is no higher than the foam.
const LOWEST_SEA: f32 = 14.0;

/// The sessions that work, out at sea.
#[derive(Default)]
pub struct Boats {
    /// Their places, all below `boat_room`.
    pub slots: Vec<usize>,
    /// Sessions that work and have no boat, told as a number.
    pub more: usize,
}

/// How many boats a pane has room for.
pub fn boat_room(area: Rect) -> usize {
    let (w, h) = pixels(drawn(area));
    sea_room(w, h).count
}

/// Where boats lie: to the right of the room for the Buddy, up to that for the number.
pub(super) struct Sea {
    /// Boats there is room for.
    count: usize,
    /// The left edge of the first place, and the width of each.
    start: f32,
    width: f32,
    pub(super) scale: f32,
}

pub(super) fn sea_room(w: f32, h: f32) -> Sea {
    let (mut scale, buddy) = stance(w, h);
    let start = buddy + 20.0 * scale;
    let free = w - MORE - start;
    // A Buddy that has just grown leaves little sea. Then boats are smaller than it, so that one fits.
    while scale > 1.0 && free < BERTH * scale {
        scale -= 1.0;
    }
    // A negative number becomes 0.
    let count = match h >= LOWEST_SEA {
        true => ((free / (BERTH * scale)) as usize).min(FLEET),
        false => 0,
    };
    Sea {
        count,
        start,
        width: (free / count.max(1) as f32).floor(),
        scale,
    }
}

/// Puts the boats just behind the horizon in a quiet pane, else at different distances. There they also bob,
/// each at its own pace.
pub(super) fn sail(slots: &[usize], w: f32, h: f32, t: f32, quiet: bool) -> Vec<(f32, f32)> {
    let Sea {
        count,
        start,
        width,
        scale,
    } = sea_room(w, h);
    let place = |&slot: &usize| {
        let left = start + slot as f32 * width + ((width - 5.0 * scale) / 2.0).floor();
        let near = horizon(h) + 1.0;
        if quiet {
            // In the lowest sea, bottles lie one row below the horizon.
            let up = if h == LOWEST_SEA { 1.0 } else { 0.0 };
            return (left, near - up);
        }
        let away = [2.0, 0.0, 3.0, 1.0, 2.0][slot % FLEET] * scale;
        let bob = (t * (0.5 + 0.07 * slot as f32)).sin().round();
        (left, near + 1.0 + away + bob)
    };
    slots
        .iter()
        .filter(|slot| **slot < count)
        .map(place)
        .collect()
}

pub(super) fn boat(x: f32, y: f32, view: View) -> Option<Rgb> {
    let scale = view.boat_scale;
    view.boats.iter().find_map(|(left, hull)| {
        let row = ((y - hull) / scale).floor() + 3.0;
        let row = BOAT.get(usize::try_from(row as i32).ok()?)?;
        match key_at(row, ((x - left) / scale).floor())? {
            b'S' => Some([255.0, 250.0, 240.0]),
            b'H' => Some([120.0, 72.0, 52.0]),
            _ => None,
        }
    })
}

/// Tells how many sessions work beyond those with a boat, in the first whole row of the sea. It waits while
/// a bottle floats by there.
pub(super) fn write_more(area: Rect, buf: &mut Buffer, more: usize, view: View) {
    if more == 0 || sea_room(view.w, view.h).count == 0 {
        return;
    }
    let style = Style::new()
        .fg(color(PALE))
        .bg(color(subdue(view.light.sea[0], view.quiet)))
        .bold();
    let text = format!("+{}", more.min(99));
    let left = area.width - 1 - text.len() as u16;
    let row = (horizon(view.h) / 2.0).ceil() as u16;
    let mut pixels = (left..area.width - 1).flat_map(|x| [(x, row * 2), (x, row * 2 + 1)]);
    if pixels.any(|(x, y)| bottle(f32::from(x), f32::from(y), view).is_some()) {
        return;
    }
    buf.set_string(area.x + left, area.y + row, text, style);
}

#[cfg(test)]
mod tests {
    use crate::appearance::art;
    use crate::appearance::mood::Mood;
    use crate::companion::form::ArtForm;
    use crate::companion::species::Species;
    use crate::view::clock::TimeOfDay;
    use crate::view::daylight::Light;

    use super::super::bottles::place;
    use super::super::buddy::buddy;
    use super::super::effects::Layer;
    use super::super::scenery::waterline;
    use super::super::tests::{
        at_sea, block, bottles, columns, find, frame, frame_with, row, with_level,
    };
    use super::super::{Body, DARK, Scene, is_quiet, render};
    use super::*;

    const HULL: Rgb = [120.0, 72.0, 52.0];

    /// The left ends of the hulls, each `length` pixels long, in any row.
    fn hulls(buf: &Buffer, length: u16) -> Vec<u16> {
        let mut found = find(buf, HULL);
        found.sort_by_key(|&(x, y)| (y, x));
        let starts = |&(x, y): &(u16, u16)| {
            !found.contains(&(x.wrapping_sub(1), y))
                && (0..length).all(|i| found.contains(&(x + i, y)))
        };
        let mut left: Vec<u16> = found.iter().filter(|p| starts(p)).map(|p| p.0).collect();
        left.sort_unstable();
        left.dedup();
        left
    }

    #[test]
    fn every_slot_has_a_boat_of_its_own_and_the_rest_is_a_number() {
        for (w, h, expected) in [
            (80, 24, 5),
            (120, 50, 4),
            (80, 8, 5),
            (60, 10, 4),
            (40, 10, 2),
            (40, 7, 2),
            (31, 8, 1),
            // Too narrow or too low.
            (30, 10, 0),
            (80, 6, 0),
            (0, 0, 0),
        ] {
            let area = Rect::new(0, 0, w, h);
            assert_eq!(boat_room(area), expected, "{w}x{h}");
            let scale = if (w, h) == (120, 50) { 2 } else { 1 };
            for count in 0..=expected {
                let scene = at_sea((0..count).collect(), 0);
                let buf = frame_with(Species::Sprout, w, h, 0.0, &scene);
                assert_eq!(hulls(&buf, 5 * scale).len(), count, "{count} in {w}x{h}");
            }
            // Beyond the room there is none, also right after the pane became smaller.
            let beyond = frame_with(Species::Sprout, w, h, 0.0, &at_sea(vec![expected], 0));
            assert_eq!(beyond, frame(w, h, 0.0), "{w}x{h}");
            for (more, text) in [(1, "+1"), (12, "+12"), (500, "+99")] {
                let buf = frame_with(Species::Sprout, w, h, 0.0, &at_sea(vec![], more));
                let shown = (0..h).any(|y| row(&buf, y).ends_with(&format!("▀{text}▀")));
                assert_eq!(shown, expected > 0, "{text} in {w}x{h}");
            }
        }
    }

    #[test]
    fn boats_hide_nothing_and_swim() {
        for (w, h) in [
            (80, 24),
            (100, 44),
            (81, 66),
            (200, 60),
            (80, 8),
            (80, 10),
            (40, 10),
            (40, 7),
        ] {
            let area = Rect::new(0, 0, w, h);
            let own = block(w, h, [255, 0, 200, 255]);
            for step in 0..40 {
                let t = step as f32 * 1.1;
                // With both arrivals, the waves carry the bottles over the place of the boats.
                for (arrival, own) in [None, Some(3.0)]
                    .into_iter()
                    .flat_map(|a| [(a, None), (a, Some(&own))])
                {
                    let mut scene = bottles(9, arrival);
                    scene.mood = Mood::Waiting;
                    scene.level = with_level(step % 2 == 0).level;
                    let draw = |scene: &Scene| {
                        let mut buf = Buffer::empty(area);
                        let body = own.map_or(
                            Body::Species(art::of(Species::Sprout, ArtForm::Evolved)),
                            Body::Own,
                        );
                        render(area, &mut buf, t, body, scene);
                        buf
                    };
                    let bare = draw(&scene);
                    scene.boats = at_sea((0..boat_room(area)).collect(), 12).boats;
                    let with = draw(&scene);
                    let quiet = is_quiet(area);
                    let (pw, ph) = pixels(drawn(area));
                    let placed = place(&scene.bottles, pw, ph, t, quiet);
                    let view = View {
                        w: pw,
                        h: ph,
                        t,
                        quiet,
                        body: own.map_or(
                            Body::Species(art::of(Species::Sprout, ArtForm::Evolved)),
                            Body::Own,
                        ),
                        mood: Mood::Waiting,
                        nap: None,
                        ink: DARK,
                        light: &Light::at(TimeOfDay::NOON),
                        bottles: &placed,
                        finds: &[],
                        boats: &[],
                        boat_scale: 1.0,
                        surge: 0.0,
                        around: &Layer::default(),
                    };
                    for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                        let (new, old) = (&with[(x, y)], &bare[(x, y)]);
                        if new == old {
                            continue;
                        }
                        // Not the level.
                        assert_eq!(old.symbol(), "▀", "{w}x{h} at {t}: {x} {y}");
                        for (drawn, was, y) in
                            [(new.fg, old.fg, y * 2), (new.bg, old.bg, y * 2 + 1)]
                        {
                            let (x, y) = (f32::from(x), f32::from(y));
                            let hidden =
                                bottle(x, y, view).is_some() || buddy(x, y, view).is_some();
                            assert!(!hidden || drawn == was, "{w}x{h} at {t}: {x} {y}");
                        }
                    }
                    // Under each hull there is water at any tide, not foam or sand.
                    let boats = sail(&scene.boats.slots, pw, ph, t, quiet);
                    let scale = sea_room(pw, ph).scale;
                    for (left, hull) in boats {
                        for x in 0..(5.0 * scale) as u16 {
                            let x = left + f32::from(x);
                            let shore = waterline(
                                x,
                                ph,
                                if quiet { 0.0 } else { t },
                                -ph * if quiet { 0.0 } else { 0.025 },
                            );
                            assert!(hull + scale - 1.0 < shore, "{w}x{h} at {t}");
                            assert!(hull >= horizon(ph), "{w}x{h} at {t}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn boats_bob_on_the_full_beach_and_lie_still_in_small_panes() {
        let scene = at_sea((0..5).collect(), 0);
        let hull = |w, h, t| find(&frame_with(Species::Sprout, w, h, t, &scene), HULL);
        for (w, h) in [(80, 8), (40, 10), (79, 24)] {
            for step in 1..100 {
                assert_eq!(hull(w, h, step as f32), hull(w, h, 0.0), "{w}x{h}");
            }
        }
        let rows: Vec<_> = (0..40).map(|t| hull(80, 24, t as f32)).collect();
        assert!(rows.iter().any(|row| *row != rows[0]));
        for (one, next) in rows.iter().zip(&rows[1..]) {
            // By a pixel at a time, and never sideways.
            for ((x, y), (next_x, next_y)) in columns(one).into_iter().zip(columns(next)) {
                assert_eq!(x, next_x);
                assert!(y.abs_diff(next_y) <= 1);
            }
        }
    }

    #[test]
    fn who_works_is_seen_in_every_pane_that_is_large_enough() {
        for w in 31..=200 {
            for h in 7..=80 {
                assert!(boat_room(Rect::new(0, 0, w, h)) > 0, "{w}x{h}");
            }
            for h in [7, 8, 10, 24, 44, 66] {
                let room = boat_room(Rect::new(0, 0, w, h));
                for working in [1, 9] {
                    // Bottles that lie there must not hide it.
                    let mut scene = bottles(9, None);
                    let boats = working.min(room);
                    scene.boats = at_sea((0..boats).collect(), working - boats).boats;
                    let buf = frame_with(Species::Sprout, w, h, 0.0, &scene);
                    // Every hull is whole.
                    let area = Rect::new(0, 0, w, h);
                    let (top, (pw, ph)) = ((h - drawn(area).height) * 2, pixels(drawn(area)));
                    let scale = sea_room(pw, ph).scale;
                    let hulls = find(&buf, HULL);
                    for (left, hull) in sail(&scene.boats.slots, pw, ph, 0.0, is_quiet(area)) {
                        let x = left as u16..(left + 5.0 * scale) as u16;
                        let y = top + hull as u16..top + (hull + scale) as u16;
                        let seen = hulls
                            .iter()
                            .filter(|p| x.contains(&p.0) && y.contains(&p.1));
                        let (seen, whole) = (seen.count(), x.len() * y.len());
                        assert_eq!(seen, whole, "{w}x{h}");
                    }
                    let number = format!("▀+{}▀", working - boats);
                    let is_told = (0..h).any(|y| row(&buf, y).ends_with(&number));
                    assert_eq!(is_told, working > boats, "{working} in {w}x{h}");
                }
            }
        }
    }
}
