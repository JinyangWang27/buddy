//! What is written over the picture: the message, the level, and the inks that can be read on it.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;

use crate::appearance::nap;
use crate::view::daylight::{Rgb, contrast};

use super::scenery::open_sky;
use super::{DARK, PALE, STRIP, View, backdrop, color};

/// Less contrast than this makes a letter hard to read.
const LEGIBLE: f32 = 3.0;

/// The smallest pane with room for the level: the whole quiet strip, and the sky right of the Buddy.
pub(super) const LEVEL_ROOM: (u16, u16) = (40, STRIP);
/// Fits into `LEVEL_COLUMNS` above the level.
pub(super) const INCOMPLETE: &str = "some logs unread";
/// Steps of the bar beside the level.
pub const LEVEL_STEPS: u64 = 8;
/// Columns at the right end that the level may take, with a gap.
pub(super) const LEVEL_COLUMNS: f32 = 17.0;

pub struct Level {
    pub number: u64,
    /// How many of `LEVEL_STEPS` are done.
    pub steps: u64,
    /// It was reached a moment ago.
    pub is_new: bool,
}

/// Writes the level into the right end of the sky, below the row of the message. Neither the Buddy nor a
/// bottle ever gets there.
pub(super) fn write_level(area: Rect, buf: &mut Buffer, level: &Level, view: View) {
    if !has_sky(area) {
        return;
    }
    if level.is_new {
        let style = Style::new()
            .fg(color(PALE))
            .bg(color([176.0, 38.0, 120.0]))
            .bold();
        let text = format!(" Level {}! ", level.number);
        write_right(area, buf, 1, &text, style);
        return;
    }
    let steps: String = (0..LEVEL_STEPS)
        .map(|step| if step < level.steps { '▰' } else { '▱' })
        .collect();
    write_in_sky(area, buf, 1, &format!("Lv {} {steps}", level.number), view);
}

/// Whether there is room for text in the right end of the sky.
pub(super) fn has_sky(area: Rect) -> bool {
    area.width >= LEVEL_ROOM.0 && area.height >= LEVEL_ROOM.1
}

/// Writes a text that ends one column before the right end. Returns where it starts.
fn write_right(area: Rect, buf: &mut Buffer, row: u16, text: &str, style: Style) -> u16 {
    let room = usize::from(area.width) - 1;
    let left = area.x + room.saturating_sub(Span::raw(text).width()) as u16;
    buf.set_stringn(left, area.y + row, text, room, style);
    left
}

/// Writes a text without a background of its own. The sky shows behind it. Where the sun, the moon, a star or
/// a cloud there hides the text, the sky is drawn without them.
pub(super) fn write_in_sky(area: Rect, buf: &mut Buffer, row: u16, text: &str, view: View) {
    let left = write_right(area, buf, row, text, Style::new());
    let clear = open_sky(f32::from(row) * 2.0 + 1.0, view);
    let ink = better_ink([clear]);
    for x in left..area.right() - 1 {
        let cell = &mut buf[(x, area.y + row)];
        let behind = match cell.bg {
            Color::Rgb(r, g, b) => [r, g, b].map(f32::from),
            _ => clear,
        };
        if contrast(ink, behind) < LEGIBLE.min(contrast(ink, clear)) {
            cell.bg = color(clear);
        }
        cell.fg = color(ink);
    }
}

/// The dark or the pale ink, whichever stands out more from all of these together.
fn better_ink(behind: impl IntoIterator<Item = Rgb>) -> Rgb {
    let gain = |c: Rgb| contrast(DARK, c).ln() - contrast(PALE, c).ln();
    if behind.into_iter().map(gain).sum::<f32>() >= 0.0 {
        DARK
    } else {
        PALE
    }
}

/// The color for the "z"s of a nap. It is chosen by the beach at rest, so that no wave changes it.
pub(super) fn nap_ink(nap: nap::Place, view: View) -> Rgb {
    let still = View {
        t: 0.0,
        surge: 0.0,
        ..view
    };
    let pixels = (0..view.h as i32).flat_map(|y| (0..view.w as i32).map(move |x| (x, y)));
    let covered = pixels.filter(|&(x, y)| nap.is_drawn(x, y, 0));
    better_ink(covered.map(|(x, y)| backdrop(x as f32, y as f32, still)))
}

/// Writes the longest version that fits into the sky.
pub(super) fn write_message(area: Rect, buf: &mut Buffer, lines: &[String]) {
    let room = usize::from(area.width);
    let mut padded = lines.iter().map(|line| format!(" {line} "));
    let fits = |line: &String| Span::raw(line).width() <= room;
    let Some(line) = padded.clone().find(fits).or(padded.next_back()) else {
        return;
    };
    if area.is_empty() {
        return;
    }
    let style = Style::new()
        .fg(color(DARK))
        .bg(color([250.0, 244.0, 226.0]));
    let margin = room.saturating_sub(Span::raw(&line).width()) / 2;
    buf.set_stringn(area.x + margin as u16, area.y, line, room, style);
}

#[cfg(test)]
mod tests {
    use clap::ValueEnum;

    use crate::appearance::art;
    use crate::appearance::mood::Mood;
    use crate::companion::species::Species;
    use crate::view::clock::TimeOfDay;
    use crate::view::daylight::Light;

    use super::super::bottles::{bottle, place};
    use super::super::buddy::buddy;
    use super::super::tests::{
        at_minute, bottles, frame, frame_with, minutes, rgb, row, with_level,
    };
    use super::super::{Body, Scene, is_quiet};
    use super::*;

    #[test]
    fn what_is_written_can_be_read_at_any_time() {
        for (w, h) in [(40, 10), (60, 10), (80, 24), (100, 44)] {
            for minute in minutes() {
                for t in [0.0, 60.0, 90.0] {
                    let mut scene = at_minute(minute);
                    scene.level = with_level(false).level;
                    scene.boats.more = 3;
                    let buf = frame_with(Species::Sprout, w, h, t, &scene);
                    let written = buf.content.iter().filter(|c| c.symbol().trim() != "▀");
                    let written: Vec<_> = written.filter(|c| c.symbol() != " ").collect();
                    assert_eq!(written.len(), "Lv6▰▰▱▱▱▱▱▱+3".chars().count());
                    for cell in written {
                        let contrast = contrast(rgb(cell.fg), rgb(cell.bg));
                        assert!(contrast >= LEGIBLE, "{contrast} at {minute} in {w}x{h}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_level_stands_in_the_sky_where_there_is_room() {
        for (is_new, text) in [(false, "Lv 6 ▰▰▱▱▱▱▱▱"), (true, " Level 6! ")] {
            for (w, h, y) in [(80, 24, 1), (40, 10, 1), (40, 50, 41), (200, 10, 1)] {
                let buf = frame_with(Species::Sprout, w, h, 0.0, &with_level(is_new));
                let row = row(&buf, y);
                assert!(row.ends_with(&format!("▀{text}▀")), "{w}x{h}: {row}");
            }
            // As low as the strip, or too narrow.
            for (w, h) in [(200, 8), (200, 9), (39, 10), (39, 50), (12, 6)] {
                let buf = frame_with(Species::Sprout, w, h, 0.0, &with_level(is_new));
                assert_eq!(buf, frame(w, h, 0.0), "{w}x{h}");
            }
        }
    }

    #[test]
    fn what_could_not_be_read_is_told_above_the_level_until_there_is_a_message() {
        for (w, h) in [(80, 24), (40, 10), (200, 10)] {
            let scene = |is_incomplete| Scene {
                is_incomplete,
                ..with_level(false)
            };
            let bare = frame_with(Species::Sprout, w, h, 0.0, &scene(false));
            let buf = frame_with(Species::Sprout, w, h, 0.0, &scene(true));
            assert!(
                row(&buf, 0).ends_with(&format!("▀{INCOMPLETE}▀")),
                "{w}x{h}"
            );
            for y in 0..h {
                // As far from the Buddy as the level.
                let left = if y == 0 { w - LEVEL_COLUMNS as u16 } else { w };
                assert!((0..left).all(|x| buf[(x, y)] == bare[(x, y)]), "{w}x{h}");
            }
            let mut told = scene(true);
            told.message = vec!["m".repeat(9)];
            let buf = frame_with(Species::Sprout, w, h, 0.0, &told);
            assert!(!row(&buf, 0).contains(INCOMPLETE));
        }
        // Too small, like for the level.
        let scene = Scene {
            is_incomplete: true,
            ..Scene::default()
        };
        assert_eq!(
            frame_with(Species::Sprout, 39, 10, 0.0, &scene),
            frame(39, 10, 0.0)
        );
    }

    #[test]
    fn the_level_covers_neither_the_buddy_nor_bottles_nor_the_message() {
        for &species in Species::value_variants() {
            for (w, h) in [(40, 10), (80, 10), (80, 24), (100, 60)] {
                for step in 0..20 {
                    let t = step as f32 * 1.7;
                    let mut scene = bottles(9, Some(3.0));
                    scene.mood = Mood::Waiting;
                    let bare = frame_with(species, w, h, t, &scene);
                    let message = "m".repeat(usize::from(w) - 2);
                    scene.message = vec![message.clone()];
                    // The longest text it can have for a long time.
                    let number = 999;
                    scene.level = Some(Level {
                        number,
                        steps: 0,
                        is_new: step % 2 == 0,
                    });
                    let buf = frame_with(species, w, h, t, &scene);
                    assert_eq!(row(&buf, 0), format!(" {message} "));
                    let view = View {
                        w: f32::from(w),
                        h: f32::from(h) * 2.0,
                        t,
                        quiet: is_quiet(buf.area),
                        body: Body::Species(art::of(species)),
                        mood: Mood::Waiting,
                        nap: None,
                        ink: DARK,
                        light: &Light::at(TimeOfDay::NOON),
                        bottles: &place(
                            &scene.bottles,
                            f32::from(w),
                            f32::from(h) * 2.0,
                            t,
                            is_quiet(buf.area),
                        ),
                        finds: &[],
                        boats: &[],
                        boat_scale: 1.0,
                        surge: 0.0,
                    };
                    for (x, y) in (1..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
                        if buf[(x, y)] == bare[(x, y)] {
                            continue;
                        }
                        for y in [f32::from(y) * 2.0, f32::from(y) * 2.0 + 1.0] {
                            let x = f32::from(x);
                            let hidden = bottle(x, y, view).or(buddy(x, y, view).map(|(c, _)| c));
                            assert!(hidden.is_none(), "{species:?} {w}x{h} at {t}: {x} {y}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_message_uses_the_longest_version_that_fits() {
        let scene = Scene {
            message: vec!["claude · buddy — finished".into(), "finished".into()],
            ..Scene::default()
        };
        for (w, wanted) in [(80, " claude · buddy — finished "), (20, " finished ")] {
            let buf = frame_with(Species::Sprout, w, 10, 0.0, &scene);
            let row: String = (0..w).map(|x| buf[(x, 0)].symbol()).collect();
            assert_eq!(row.trim_matches('▀'), wanted);
        }
    }
}
