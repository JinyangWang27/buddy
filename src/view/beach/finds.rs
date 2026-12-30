//! The sandcastle and the shells of the journal.

use crate::companion::journal::{Journal, PAST, STAGES, Shell};
use crate::view::daylight::{DAYLIGHT, Rgb};

use super::buddy::{feet, own_room};
use super::scenery::{reach, waterline_limit};
use super::{View, key_at, stance};

/// The sandcastle from its first stage to the last. L is the side in the sun, S the front, D the shade, K an
/// opening, P the pole and F the flag. All have the same width, so that it grows in its place.
const CASTLES: [&[&str]; STAGES] = [
    &[
        ".....LLS.....", //
        "...LLSSSDD...",
    ],
    &[
        "....L.S.D....", //
        "....LSKSD....",
        "....LSSSD....",
        "..LLSSSSSDD..",
    ],
    &[
        "....L.S.D....", //
        "L.S.LSKSD.S.D",
        "LSSSSSSSSSSSD",
        "LSSSSSKSSSSSD",
    ],
    &[
        "....L.S.D....", //
        "L.D.LSKSD.L.D",
        "LSD.LSSSD.LSD",
        "LKDSSSSSSSLKD",
        "LSDSSSKSSSLSD",
    ],
    &[
        "....L.S.D....", //
        "L.D.LSSSD.L.D",
        "LSD.LSKSD.LSD",
        "LKD.LSSSD.LKD",
        "LSDSSSKSSSLSD",
        "LSDSSSKSSSLSD",
    ],
    &[
        "......PFFF...", //
        "......PFF....",
        "....L.P.D....",
        "L.D.LSSSD.L.D",
        "LSD.LSKSD.LSD",
        "LKD.LSSSD.LKD",
        "LSDSSSKSSSLSD",
        "LSDSSSKSSSLSD",
    ],
];
/// Columns and rows of the largest castle.
const CASTLE: (f32, f32) = (13.0, 8.0);
/// A scallop from the front, W with the ribs T and the hinge R, and the starfish of a big day, N with the light M on it.
const SCALLOP: [&str; 4] = [
    ".TWT.", //
    "WTWTW", ".WTW.", "..R..",
];
const STARFISH: [&str; 4] = [
    "..N..", //
    "NNMNN", ".NNN.", ".N.N.",
];
/// Columns and rows of both.
const SHELL: (f32, f32) = (5.0, 4.0);

/// Something made of sand or washed ashore, placed in the picture.
pub(super) struct Find {
    art: &'static [&'static str],
    left: f32,
    top: f32,
    scale: f32,
}

/// Places the castle at the right end of the sand, below the bottles, where no water gets. The shells lie in one
/// row beside it, yesterday first. The row goes on beyond the Buddy, or in front of its feet where there is room.
pub(super) fn lay_out(journal: &Journal, w: f32, h: f32) -> Vec<Find> {
    let (size, buddy) = stance(w, h);
    // No wave reaches further up, and a bottle lies one row below its wave.
    let dry = (waterline_limit(h) + reach(h, size, false) + 1.0).ceil();
    let sizes = || (1..=size as usize).rev().map(|scale| scale as f32);
    let (width, height) = (w - (buddy + 20.0 * size), h - dry);
    let fits =
        |scale: &f32| (CASTLE.0 + 1.0) * scale <= width && (CASTLE.1 + 1.0) * scale <= height;
    let Some(castle) = sizes().find(fits) else {
        return Vec::new();
    };
    let left = w - (CASTLE.0 + 1.0) * castle;
    let spare = height - (CASTLE.1 + 1.0) * castle;
    let ground = h - castle - (spare / 2.0).floor();
    let mut finds = Vec::new();
    if let Some(stage) = journal.castle().checked_sub(1) {
        let art = CASTLES[stage];
        finds.push(Find {
            art,
            left,
            top: ground - art.len() as f32 * castle,
            scale: castle,
        });
    }

    let Some((places, ground, scale)) = sizes().find_map(|scale| {
        let (places, ground) = shell_places(left, ground, scale, w, h)?;
        Some((places, ground, scale))
    }) else {
        return finds;
    };
    for (shell, left) in journal.shells().into_iter().rev().zip(places) {
        let art: &[&str] = match shell {
            None => continue,
            Some(Shell::Scallop) => &SCALLOP,
            Some(Shell::Starfish) => &STARFISH,
        };
        finds.push(Find {
            art,
            left,
            top: ground - SHELL.1 * scale,
            scale,
        });
    }
    finds
}

/// The left edge of each shell from yesterday back, starting left of `end`, and the row they stand on.
/// `None` if they are too large for that.
fn shell_places(end: f32, ground: f32, scale: f32, w: f32, h: f32) -> Option<([f32; PAST], f32)> {
    let (size, _) = stance(w, h);
    let (room, room_width, _) = own_room(w, h, false);
    // In front of the feet and the shadow, with a row of sand below.
    let front = feet(h) + 1.0 + size + SHELL.1 * scale;
    let has_front = front < h;
    let ground = if has_front { ground.max(front) } else { ground };
    let mut next = end;
    let places = std::array::from_fn(|_| {
        next -= (SHELL.0 + 1.0) * scale;
        let is_behind = next < room + room_width && next + SHELL.0 * scale > room;
        if is_behind && !has_front {
            next = room - SHELL.0 * scale;
        }
        next
    });
    (next >= 0.0).then_some((places, ground))
}

/// A pixel of the castle or a shell, in the light of the hour.
pub(super) fn found(x: f32, y: f32, view: View) -> Option<Rgb> {
    let (c, own_light) = view.finds.iter().find_map(|find| {
        let row = ((y - find.top) / find.scale).floor();
        let row = find.art.get(usize::try_from(row as i32).ok()?)?;
        let px = ((x - find.left) / find.scale).floor();
        let key = key_at(row, px)?;
        let c = match key {
            b'L' => [228.0, 190.0, 130.0],
            b'S' => [204.0, 162.0, 104.0],
            b'D' => [166.0, 122.0, 76.0],
            b'K' => [104.0, 74.0, 52.0],
            b'P' => [120.0, 84.0, 60.0],
            b'F' => [226.0, 74.0, 66.0],
            b'W' => [255.0, 250.0, 240.0],
            b'T' => [222.0, 158.0, 130.0],
            b'R' => [186.0, 112.0, 92.0],
            b'M' => [255.0, 190.0, 110.0],
            b'N' => [236.0, 112.0, 40.0],
            _ => return None,
        };
        // All dim less than the sand, so that they can still be made out at night. Shells are small and need more.
        let own_light = if matches!(key, b'W' | b'T' | b'R' | b'M' | b'N') {
            0.75
        } else {
            0.4
        };
        Some((c, own_light))
    })?;
    let (now, noon) = (view.light.sand, DAYLIGHT.sand);
    Some(std::array::from_fn(|i| {
        c[i] * (own_light + (1.0 - own_light) * now[i] / noon[i])
    }))
}

#[cfg(test)]
mod tests {
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    use crate::companion::species::Species;
    use crate::view::clock::TimeOfDay;
    use crate::view::daylight::Light;

    use super::super::tests::{
        at_minute, at_sea, block, bottles, frame, frame_with, minutes, rgb, with_level,
    };
    use super::super::{Body, Scene, render};
    use super::*;

    /// A castle of the last stage and a big shell for each day.
    fn remembering(minute: u16) -> Scene {
        let journal = Journal::of([500; PAST + 1]);
        Scene {
            journal,
            ..at_minute(minute)
        }
    }

    /// Every pixel in which two pictures differ.
    fn difference(a: &Buffer, b: &Buffer) -> Vec<(u16, u16)> {
        let cells = (0..a.area.height).flat_map(|y| (0..a.area.width).map(move |x| (x, y)));
        cells
            .flat_map(|at| {
                let (a, b) = (&a[at], &b[at]);
                let upper = (a.fg != b.fg).then_some((at.0, at.1 * 2));
                let lower = (a.bg != b.bg).then_some((at.0, at.1 * 2 + 1));
                upper.into_iter().chain(lower)
            })
            .collect()
    }

    #[test]
    fn the_castle_grows_in_its_place_and_a_day_without_work_leaves_a_gap() {
        for (w, h, scale) in [(80, 24, 1), (100, 44, 2)] {
            let empty = frame(w, h, 0.0);
            let drawn = |counts| {
                let journal = Journal::of(counts);
                let scene = Scene {
                    journal,
                    ..Scene::default()
                };
                difference(&frame_with(Species::Sprout, w, h, 0.0, &scene), &empty)
            };
            assert_eq!(drawn([0; 8]), []);
            let mut size = 0;
            for today in [1, 3, 10, 30, 60, 120] {
                let castle = drawn([0, 0, 0, 0, 0, 0, 0, today]);
                assert!(castle.len() > size, "{today} in {w}x{h}");
                assert!(castle.iter().all(|(x, _)| *x >= w - 14 * scale));
                size = castle.len();
            }
            // Each day has its place, whatever the others are.
            let day = |day: usize, count| {
                let mut counts = [0; 8];
                counts[day] = count;
                drawn(counts)
            };
            let left = |shell: &[(u16, u16)]| shell.iter().map(|p| p.0).min().unwrap();
            for of_day in 0..PAST {
                let (small, big) = (day(of_day, 1), day(of_day, 100));
                assert_ne!(big, small);
                assert_eq!(left(&big), left(&small));
                // They do not touch, and stand on the same row.
                let end = big.iter().map(|p| p.0).max().unwrap();
                let next = if of_day + 1 < PAST {
                    day(of_day + 1, 100)
                } else {
                    drawn([0, 0, 0, 0, 0, 0, 0, 120])
                };
                assert!(left(&next) > end + 1, "{of_day} in {w}x{h}");
                let ground = |shell: &[(u16, u16)]| shell.iter().map(|p| p.1).max();
                assert_eq!(ground(&big), ground(&small));
                assert_eq!(ground(&big), ground(&day(0, 1)));
            }
            let mut week: Vec<_> = [day(0, 5), day(3, 130), day(6, 14)].concat();
            week.sort_by_key(|(x, y)| (y / 2, *x, *y));
            assert_eq!(drawn([5, 0, 0, 130, 0, 0, 14, 0]), week);
        }
    }

    #[test]
    fn the_journal_lies_on_dry_sand_and_hides_nothing_at_any_time() {
        let sizes = [
            (80, 24),
            (100, 44),
            (80, 60),
            (120, 40),
            (200, 60),
            (300, 24),
        ];
        for (w, h) in sizes {
            let pet = block(w, h, [255, 0, 200, 255]);
            for minute in [390, 720, 1140, 1380] {
                for step in 0..16 {
                    let t = step as f32 * 1.7;
                    let with = |journal| {
                        let mut scene = bottles(9, Some(3.0));
                        scene.time = TimeOfDay::from_minutes(minute);
                        scene.level = with_level(false).level;
                        scene.boats = at_sea(vec![0, 1], 3).boats;
                        scene.message = vec!["m".repeat(usize::from(w) - 2)];
                        scene.journal = journal;
                        let area = Rect::new(0, 0, w, h);
                        let mut buf = Buffer::empty(area);
                        render(area, &mut buf, t, Body::Own(&pet), &scene);
                        buf
                    };
                    let (full, bare) = (with(remembering(0).journal), with(Journal::default()));
                    // All of it is there, so nothing hides it either.
                    let quiet_beach = frame_with(Species::Sprout, w, h, 0.0, &at_minute(minute));
                    let alone = frame_with(Species::Sprout, w, h, 0.0, &remembering(minute));
                    let shown = difference(&full, &bare);
                    let expected = difference(&alone, &quiet_beach);
                    assert_eq!(shown, expected, "{w}x{h} at {minute}, {t}");
                    // On the sand, with sand below.
                    let sand = f32::from(h) * 2.0 * 0.7;
                    for (x, y) in &shown {
                        assert!(f32::from(*y) > sand && *y < h * 2 - 1, "{w}x{h}: {x} {y}");
                    }
                    assert!(shown.len() > 100, "{w}x{h}");
                }
            }
        }
    }

    #[test]
    fn shells_and_starfish_stand_out_at_any_time() {
        for minute in minutes() {
            let sand = Light::at(TimeOfDay::from_minutes(minute)).sand;
            let empty = frame_with(Species::Sprout, 80, 24, 0.0, &at_minute(minute));
            for count in [1, 100] {
                let mut scene = at_minute(minute);
                scene.journal = Journal::of([0, 0, 0, 0, 0, 0, count, 0]);
                let buf = frame_with(Species::Sprout, 80, 24, 0.0, &scene);
                let clear = difference(&buf, &empty).into_iter().filter(|(x, y)| {
                    let cell = &buf[(*x, y / 2)];
                    let c = rgb(if y % 2 == 0 { cell.fg } else { cell.bg });
                    (0..3).any(|i| (c[i] - sand[i]).abs() >= 60.0)
                });
                let clear = clear.count();
                assert!(clear >= 4, "{count} at {minute}: {clear}");
            }
        }
    }

    #[test]
    fn small_panes_leave_the_journal_out() {
        for (w, h) in [(80, 8), (80, 10), (60, 10), (40, 8), (79, 44), (200, 23)] {
            for minute in [390, 720, 1140, 1380] {
                let full = frame_with(Species::Sprout, w, h, 1.0, &remembering(minute));
                let bare = frame_with(Species::Sprout, w, h, 1.0, &at_minute(minute));
                assert_eq!(full, bare, "{w}x{h}");
            }
        }
    }
}
