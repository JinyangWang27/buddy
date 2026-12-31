//! What is written over the picture: the message, the level, and the inks that can be read on it.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;

use crate::appearance::nap;
use crate::view::daylight::{Rgb, contrast};

use super::buddy::right_end;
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
    /// An evolution is ready.
    pub is_ready: bool,
    /// What happened a moment ago, in the place of the level.
    pub news: Option<News>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// The level was reached, and may have crossed a milestone.
    Level {
        milestone: Option<&'static str>,
        /// The evolution of that milestone is ready.
        can_evolve: bool,
    },
    /// The user did the evolution with this name.
    Evolution(&'static str),
}

/// Writes the level into the right end of the sky, below the row of the message. Neither the Buddy nor a
/// bottle ever gets there. A milestone is longer, so it is named only where that is right of the Buddy.
pub(super) fn write_level(area: Rect, buf: &mut Buffer, level: &Level, view: View) {
    if !has_sky(area) {
        return;
    }
    let number = level.number;
    let mark = if level.is_ready { " ✦" } else { "" };
    // The shortest one of a new level fits everywhere. Without room for the name of an evolution, the level stays.
    let texts = match level.news {
        None => Vec::new(),
        Some(News::Level {
            milestone,
            can_evolve,
        }) => {
            let ready = if can_evolve { " ready" } else { "" };
            let named = milestone.map(|name| format!(" Level {number} · {name}{ready} "));
            let short = format!(" Level {number}!{mark} ");
            named.into_iter().chain([short]).collect()
        }
        Some(News::Evolution(name)) => vec![format!(" {name}{mark} "), format!(" {name} ")],
    };
    let room = f32::from(area.width) - 1.0 - right_end(view);
    let fits = |text: &&String| Span::raw(text.as_str()).width() as f32 <= room;
    if let Some(text) = texts.iter().find(fits) {
        let style = Style::new()
            .fg(color(PALE))
            .bg(color([176.0, 38.0, 120.0]))
            .bold();
        write_right(area, buf, 1, text, style);
        return;
    }
    let steps: String = (0..LEVEL_STEPS)
        .map(|step| if step < level.steps { '▰' } else { '▱' })
        .collect();
    let level = format!("Lv {number}{mark}");
    let texts = [format!("{level} {steps}"), level.clone() + &steps, level];
    if let Some(text) = texts.iter().find(fits) {
        write_in_sky(area, buf, 1, text, view);
    }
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

    use super::super::boats::{boat, boat_room, sail, sea_room};
    use super::super::bottles::{bottle, place};
    use super::super::buddy::{buddy, nap_place, room};
    use super::super::effects::Layer;
    use super::super::tests::{
        at_minute, at_sea, block, bottles, frame, frame_with, minutes, rgb, row, shrunk, with_level,
    };
    use super::super::{Body, Scene, drawn, is_quiet, pixels, render};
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
                        is_ready: step % 4 > 1,
                        news: (step % 2 == 0).then_some(News::Level {
                            milestone: None,
                            can_evolve: false,
                        }),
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
                        around: &Layer::default(),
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

    fn risen_to(number: u64, milestone: &'static str) -> Option<Level> {
        Some(Level {
            number,
            steps: 0,
            is_ready: false,
            news: Some(News::Level {
                milestone: Some(milestone),
                can_evolve: false,
            }),
        })
    }

    /// The row of the level, without the beach before it.
    fn told(level: Level, w: u16, h: u16) -> String {
        let scene = Scene {
            level: Some(level),
            ..Scene::default()
        };
        let buf = frame_with(Species::Sprout, w, h, 0.0, &scene);
        let row = row(&buf, h - drawn(buf.area).height + 1);
        row.trim_matches('▀').into()
    }

    #[test]
    fn a_mark_stands_behind_the_level_while_an_evolution_is_ready() {
        let level = |number, is_ready, news| Level {
            number,
            steps: 2,
            is_ready,
            news,
        };
        let plain = News::Level {
            milestone: None,
            can_evolve: false,
        };
        // In the narrowest pane, the space before the bar goes first, and then the bar.
        for (w, h, two, three) in [
            (40, 10, "Lv 30 ✦▰▰▱▱▱▱▱▱", "Lv 100 ✦"),
            (50, 10, "Lv 30 ✦ ▰▰▱▱▱▱▱▱", "Lv 100 ✦ ▰▰▱▱▱▱▱▱"),
            (80, 24, "Lv 30 ✦ ▰▰▱▱▱▱▱▱", "Lv 100 ✦ ▰▰▱▱▱▱▱▱"),
        ] {
            assert_eq!(told(level(30, false, None), w, h), "Lv 30 ▰▰▱▱▱▱▱▱");
            assert_eq!(told(level(100, false, None), w, h), "Lv 100 ▰▰▱▱▱▱▱▱");
            assert_eq!(told(level(30, true, None), w, h), two);
            assert_eq!(told(level(100, true, None), w, h), three);
            assert_eq!(told(level(31, true, Some(plain)), w, h), " Level 31! ✦ ");
        }
        // Where there is no room for the level, there is none for the mark.
        for (w, h) in [(39, 10), (200, 9)] {
            assert_eq!(told(level(30, true, None), w, h), "");
        }
    }

    #[test]
    fn what_is_ready_and_what_was_done_are_told_where_that_fits_beside_the_buddy() {
        let ready = News::Level {
            milestone: Some("First Ascension"),
            can_evolve: true,
        };
        let done = News::Evolution("First Ascension");
        let rest = "Lv 30 ▰▰▱▱▱▱▱▱";
        for (news, is_ready, w, h, wanted) in [
            (ready, true, 80, 24, " Level 30 · First Ascension ready "),
            (ready, true, 70, 10, " Level 30 · First Ascension ready "),
            (ready, true, 60, 10, " Level 30! ✦ "),
            (ready, true, 40, 10, " Level 30! ✦ "),
            (done, false, 80, 24, " First Ascension "),
            (done, true, 80, 24, " First Ascension ✦ "),
            (done, false, 60, 10, " First Ascension "),
            // Without room for the name, the level stays.
            (done, false, 40, 10, rest),
            (News::Evolution("Evolution"), true, 40, 10, " Evolution ✦ "),
        ] {
            let level = Level {
                number: 30,
                steps: 2,
                is_ready,
                news: Some(news),
            };
            assert_eq!(told(level, w, h), wanted, "{news:?} in {w}x{h}");
        }
    }

    #[test]
    fn a_milestone_is_named_where_the_name_fits_beside_the_buddy() {
        for (number, name, w, h, wanted) in [
            // At 40 columns, even the shortest one would reach the Buddy.
            (5, "Growth", 40, 10, " Level 5! "),
            (30, "First Ascension", 40, 10, " Level 30! "),
            (30, "First Ascension", 40, 24, " Level 30! "),
            (100, "Legendary Ascension", 40, 60, " Level 100! "),
            (5, "Growth", 50, 10, " Level 5 · Growth "),
            (30, "First Ascension", 50, 10, " Level 30! "),
            (
                30,
                "First Ascension",
                60,
                10,
                " Level 30 · First Ascension ",
            ),
            (100, "Legendary Ascension", 60, 10, " Level 100! "),
            // The narrowest and the lowest full beach.
            (
                100,
                "Legendary Ascension",
                80,
                24,
                " Level 100 · Legendary Ascension ",
            ),
            (
                100,
                "Legendary Ascension",
                80,
                200,
                " Level 100 · Legendary Ascension ",
            ),
        ] {
            let mut scene = with_level(true);
            scene.level = risen_to(number, name);
            let buf = frame_with(Species::Sprout, w, h, 0.0, &scene);
            let row = row(&buf, h - drawn(buf.area).height + 1);
            assert!(row.ends_with(&format!("▀{wanted}▀")), "{w}x{h}: {row}");
        }
    }

    #[test]
    fn the_name_of_a_milestone_covers_nothing_that_is_there() {
        let mut named = 0;
        for (w, h) in (40..=100).flat_map(|w| [(w, 10), (w, 23), (w, 24), (w, 60)]) {
            let area = Rect::new(0, 0, w, h);
            let (full, dragon) = (
                block(w, h, [9, 9, 9, 255]),
                shrunk(&nap::tests::dragon(), (192, 208), room(area)),
            );
            let species = Body::Species(art::of(Species::Dragon));
            for (step, (body, mood)) in [species, Body::Own(&full), Body::Own(&dragon)]
                .into_iter()
                .flat_map(|body| [(body, Mood::Waiting), (body, Mood::Napping)])
                .enumerate()
            {
                let t = 1.0 + step as f32 * 1.7;
                let mut scene = bottles(9, Some(1.0));
                scene.mood = mood;
                scene.boats = at_sea((0..boat_room(area)).collect(), 0).boats;
                let draw = |scene: &Scene| {
                    let mut buf = Buffer::empty(area);
                    render(area, &mut buf, t, body, scene);
                    buf
                };
                let bare = draw(&scene);
                let (quiet, strip) = (is_quiet(area), drawn(area));
                let (pw, ph) = pixels(strip);
                let nap = (mood == Mood::Napping).then(|| nap_place(body, pw, ph, quiet));
                let view = View {
                    w: pw,
                    h: ph,
                    t,
                    quiet,
                    body,
                    mood,
                    nap: nap.flatten(),
                    ink: DARK,
                    light: &Light::at(TimeOfDay::NOON),
                    bottles: &place(&scene.bottles, pw, ph, t, quiet),
                    finds: &[],
                    boats: &sail(&scene.boats.slots, pw, ph, t, quiet),
                    boat_scale: sea_room(pw, ph).scale,
                    surge: 0.0,
                    around: &Layer::default(),
                };
                let rise = |name, can_evolve| {
                    Some(News::Level {
                        milestone: Some(name),
                        can_evolve,
                    })
                };
                let done = |name| Some(News::Evolution(name));
                // The last ones have the mark too.
                for (number, name, news) in [
                    (5, "Growth", rise("Growth", false)),
                    (30, "First Ascension", rise("First Ascension", false)),
                    (
                        100,
                        "Legendary Ascension",
                        rise("Legendary Ascension", true),
                    ),
                    (30, "First Ascension", rise("First Ascension", true)),
                    (10, "Evolution", done("Evolution")),
                    (75, "Third Ascension", done("Third Ascension")),
                    (100, "Legendary Ascension", done("Legendary Ascension")),
                    (30, "Lv 30 ✦", None),
                    (100, "Lv 100 ✦", None),
                ] {
                    scene.level = Some(Level {
                        number,
                        steps: 0,
                        is_ready: !matches!(
                            news,
                            Some(News::Level {
                                can_evolve: false,
                                ..
                            })
                        ),
                        news,
                    });
                    let buf = draw(&scene);
                    named += usize::from(row(&buf, strip.y + 1).contains(name));
                    for cell in area.positions().filter(|cell| buf[*cell] != bare[*cell]) {
                        let (x, y) = (f32::from(cell.x), f32::from(cell.y - strip.y) * 2.0);
                        for y in [y, y + 1.0] {
                            let is_there = buddy(x, y, view).is_some()
                                || bottle(x, y, view).is_some()
                                || boat(x, y, view).is_some();
                            assert!(!is_there, "{name} in {w}x{h} at {t}: {x} {y}");
                        }
                    }
                }
            }
        }
        // Else nothing was tried.
        assert!(named > 1000, "{named}");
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
