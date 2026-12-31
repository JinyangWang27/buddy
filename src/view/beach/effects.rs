//! The effects around whoever stands on the beach: a rim that glows, wisps and motes. They are worked out from the
//! silhouette, the time, and the strengths and colors of the form, and know nothing about how a pet is drawn.

use std::f32::consts::{PI, TAU};

use crate::companion::form::Effects;
use crate::view::daylight::{Rgb, mix};

/// How far anything gets from the silhouette, in steps in size. It never reaches the level or the message.
const REACH: usize = 8;
/// How opaque the glow, the wisps and the motes are at most.
/// The glow has all of it on the first step, so that at night, too, the rim is light and not a mix.
const GLOW: f32 = 0.92;
/// How far the rim goes, in steps in size: the first one, also around a corner. The halo is beyond.
const RIM: f32 = 1.5;
const WISP: f32 = 0.9;
const MOTE: f32 = 0.95;
/// Wisps and motes move this many times a second, half a step in size each time. More often would cost a terminal more.
const PACE: f32 = 4.0;
/// Motes for each strength.
const MOTES: [usize; 4] = [0, 4, 7, 10];
/// Seconds until a mote is at the top.
const CLIMB: f32 = 7.0;
/// The golden ratio, which spreads any number of motes evenly.
const SPREAD: f32 = 0.618_034;

/// The pixels that a pet fills.
pub(super) struct Silhouette {
    /// Where the first pixel is on the beach.
    pub left: i32,
    pub top: i32,
    pub width: usize,
    /// Row by row from the top.
    pub filled: Vec<bool>,
    /// Pixels to a step in size.
    pub scale: usize,
}

/// What the effects add to each pixel around a silhouette. By default that is nothing.
#[derive(Default)]
pub(super) struct Layer {
    left: i32,
    top: i32,
    width: usize,
    /// Row by row, a color that is multiplied with how opaque it is, and that.
    pixels: Vec<(Rgb, f32)>,
}

impl Layer {
    /// `silhouette` is only asked for if there is something to draw.
    pub fn new(effects: &Effects, t: f32, silhouette: impl FnOnce() -> Silhouette) -> Self {
        if effects.glow.max(effects.aura).max(effects.particles) == 0 {
            return Self::default();
        }
        Self::around(&silhouette(), effects, t)
    }

    fn around(silhouette: &Silhouette, effects: &Effects, t: f32) -> Self {
        let Some(shape) = Shape::of(silhouette) else {
            return Self::default();
        };
        let step = (t * PACE).floor();
        let mut layer = Self {
            left: shape.left,
            top: shape.top,
            width: shape.width,
            pixels: vec![([0.0; 3], 0.0); shape.width * shape.height],
        };
        let [main, pale] = effects.colors.map(|color| color.map(f32::from));
        let [rim, halo] = [effects.rim, effects.halo].map(|color| color.map(f32::from));
        let glow = f32::from(effects.glow);
        let aura = f32::from(effects.aura);
        for y in 0..shape.height {
            for x in 0..shape.width {
                let is_filled = shape.is_filled(x, y);
                // An image covers a pixel at its edge only in part, so the glow begins below it.
                if is_filled && !shape.is_edge(x, y) {
                    continue;
                }
                // Far enough to tell the first step from what is beyond, also without a glow.
                let away = shape.distance(x, y, glow.max(1.0) + 1.0, 1.0);
                // The wisps begin beyond the first step, which is left to the glow. They would blur the outline there.
                if effects.aura > 0 && away > 1.0 {
                    // They get twice as far up as to the sides.
                    let fade = 1.0 - shape.distance(x, y, aura + 1.0, 2.0) / (aura + 1.0);
                    if fade > 0.0 {
                        let wisp = wisp(
                            shape.steps(x, shape.left),
                            shape.steps(y, shape.top),
                            step / 2.0,
                        );
                        layer.add(x, y, mix(main, pale, wisp), WISP * wisp * fade.sqrt());
                    }
                }
                if effects.glow > 0 {
                    let fade = 1.0 - (away - 1.0).max(0.0) / glow;
                    let color = if away < RIM { rim } else { halo };
                    layer.add(x, y, color, GLOW * fade.max(0.0).sqrt());
                }
            }
        }
        let motes = MOTES[usize::from(effects.particles).min(MOTES.len() - 1)];
        for mote in 0..motes {
            layer.add_mote(&shape, pale, mote as f32 / motes as f32, step / PACE);
        }
        layer
    }

    /// Lays a color over what is there.
    fn add(&mut self, x: usize, y: usize, color: Rgb, alpha: f32) {
        let alpha = alpha.clamp(0.0, 1.0);
        let (sum, opaque) = &mut self.pixels[y * self.width + x];
        *sum = std::array::from_fn(|i| sum[i] * (1.0 - alpha) + color[i] * alpha);
        *opaque = *opaque * (1.0 - alpha) + alpha;
    }

    /// A square that climbs from the feet to above the head, each time in another column. `part` tells how far this one
    /// is ahead of the first.
    fn add_mote(&mut self, shape: &Shape, color: Rgb, part: f32, t: f32) {
        let climbed = t / CLIMB + part;
        let (round, way) = (climbed.floor(), climbed.fract());
        let scale = shape.scale as f32;
        // Out of step with `part`, or the motes would climb in a line.
        let column = ((round + part * 13.0) * SPREAD).fract() * 2.0 - 1.0;
        // Beside the pet more than behind it, where nobody sees them.
        let column = column.signum() * (0.5 + 0.5 * column.abs());
        let sway = (way * TAU + part * 40.0).sin();
        let x = shape.middle + column * (shape.half_width + 4.0 * scale) + sway * scale;
        let y = shape.feet as f32 - way * (shape.tall + 6.0 * scale);
        // `way` is below 1, so the sine is only negative for a time before 0, which no view has. It would have no root.
        let alpha = MOTE * (way * PI).sin().max(0.0).sqrt();
        let first = |at: f32| at.round() as i32;
        for (dx, dy) in (0..shape.scale).flat_map(|dy| (0..shape.scale).map(move |dx| (dx, dy))) {
            let (x, y) = (first(x) + dx as i32, first(y) - dy as i32);
            let inside =
                (0..shape.width as i32).contains(&x) && (0..shape.height as i32).contains(&y);
            if inside && !shape.is_filled(x as usize, y as usize) {
                self.add(x as usize, y as usize, color, alpha);
            }
        }
    }

    /// The color of a pixel of the beach with the effects over it.
    pub fn over(&self, x: f32, y: f32, behind: Rgb) -> Rgb {
        let (x, y) = (x as i32 - self.left, y as i32 - self.top);
        let inside = (0..self.width as i32).contains(&x) && y >= 0;
        let pixel = inside.then(|| self.pixels.get(y as usize * self.width + x as usize));
        match pixel.flatten() {
            Some((sum, opaque)) if *opaque > 0.0 => {
                std::array::from_fn(|i| sum[i] + behind[i] * (1.0 - opaque))
            }
            _ => behind,
        }
    }
}

/// How dense the aura is at a place that is counted in steps in size, from 0 to 1: bands that wind and rise.
fn wisp(x: f32, y: f32, risen: f32) -> f32 {
    let y = y + risen;
    let wave = (x * 1.3 + 1.6 * (y * 0.5).sin()).sin() + 0.4 * (x * 0.4 - y * 0.9).sin();
    (wave - 0.2).clamp(0.0, 1.0)
}

/// A silhouette with room for the effects around it, which ends at its feet.
struct Shape {
    left: i32,
    top: i32,
    width: usize,
    height: usize,
    scale: usize,
    /// How many columns away the nearest filled pixel of the same row is.
    across: Vec<f32>,
    /// The lowest row with a filled pixel.
    feet: usize,
    /// Where most of it is, for the motes. A raised arm hardly changes this.
    middle: f32,
    half_width: f32,
    tall: f32,
}

impl Shape {
    /// `None` if nothing is filled.
    fn of(silhouette: &Silhouette) -> Option<Self> {
        let margin = REACH * silhouette.scale;
        let lowest = silhouette.filled.iter().rposition(|filled| *filled)? / silhouette.width;
        let (width, height) = (silhouette.width + 2 * margin, lowest + 1 + margin);
        let mut across = vec![f32::INFINITY; width * height];
        let rows = silhouette.filled.chunks(silhouette.width).take(lowest + 1);
        for (from, to) in rows.zip(across.chunks_mut(width).skip(margin)) {
            for (to, filled) in to[margin..].iter_mut().zip(from) {
                *to = if *filled { 0.0 } else { f32::INFINITY };
            }
            for x in 1..width {
                to[x] = to[x].min(to[x - 1] + 1.0);
            }
            for x in (1..width).rev() {
                to[x - 1] = to[x - 1].min(to[x] + 1.0);
            }
        }
        let filled = || {
            across
                .iter()
                .enumerate()
                .filter(|(_, away)| **away == 0.0)
                .map(|(i, _)| i)
        };
        let count = filled().count() as f32;
        let average = |of: &dyn Fn(usize) -> f32| filled().map(of).sum::<f32>() / count;
        let middle = average(&|i| (i % width) as f32);
        // Twice the average distance is the end of a block.
        let half_width = 2.0 * average(&|i| ((i % width) as f32 - middle).abs());
        let feet = height - 1;
        let tall = 2.0 * average(&|i| (feet - i / width) as f32);
        Some(Self {
            left: silhouette.left - margin as i32,
            top: silhouette.top - margin as i32,
            width,
            height,
            scale: silhouette.scale,
            across,
            feet,
            middle,
            half_width,
            tall,
        })
    }

    fn is_filled(&self, x: usize, y: usize) -> bool {
        self.across[y * self.width + x] == 0.0
    }

    /// Whether a filled pixel has one beside it that is not. The margin is never filled.
    fn is_edge(&self, x: usize, y: usize) -> bool {
        let above = y - 1;
        let below = (y + 1).min(self.height - 1);
        (above..=below).any(|y| (x - 1..=x + 1).any(|x| !self.is_filled(x, y)))
    }

    /// How far the nearest filled pixel is, in steps in size and at most `limit`. Rows below this one count for
    /// less, by `up`.
    fn distance(&self, x: usize, y: usize, limit: f32, up: f32) -> f32 {
        let scale = self.scale as f32;
        let reach = limit * scale;
        let first = y.saturating_sub(reach as usize);
        let last = (y + (reach * up) as usize).min(self.height - 1);
        let to = |row: usize| {
            let rows = row.abs_diff(y) as f32;
            let rows = if row > y { rows / up } else { rows };
            self.across[row * self.width + x].hypot(rows)
        };
        (first..=last).map(to).fold(reach, f32::min) / scale
    }

    /// Where a pixel is on the beach, in steps in size. The place of the canvas around a pet plays no part.
    fn steps(&self, at: usize, first: i32) -> f32 {
        (at as i32 + first) as f32 / self.scale as f32
    }
}

#[cfg(test)]
mod tests {
    use clap::ValueEnum;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    use crate::appearance::alpha::VISIBLE;
    use crate::appearance::art;
    use crate::appearance::mood::Mood;
    use crate::appearance::nap;
    use crate::appearance::sprite::Picture;
    use crate::companion::form::{ArtForm, FORMS, color};
    use crate::companion::species::Species;
    use crate::view::clock::TimeOfDay;
    use crate::view::daylight::Light;

    use super::super::buddy::{feet, nap_place, own_corner, room};
    use super::super::tests::{at_sea, bottles, minutes, rgb, shrunk, with_level};
    use super::super::{Body, PIXELS, Scene, Spot, render};
    use super::*;

    const LEGENDARY: Effects = Effects {
        glow: 3,
        aura: 3,
        particles: 3,
        rim: [255, 244, 216],
        halo: [255, 200, 60],
        colors: [[255, 200, 60], [255, 227, 157]],
    };
    const BEACHES: [(u16, u16); 4] = [(80, 24), (81, 66), (100, 100), (200, 60)];

    fn draw(body: Body, (w, h): (u16, u16), t: f32, scene: &Scene) -> (Buffer, Option<Spot>) {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        let spot = render(area, &mut buf, t, body, scene);
        (buf, spot)
    }

    /// The same moment without effects and with these.
    fn both(
        body: Body,
        size: (u16, u16),
        t: f32,
        scene: &mut Scene,
        effects: Effects,
    ) -> [Buffer; 2] {
        [Effects::default(), effects].map(|effects| {
            scene.effects = effects;
            draw(body, size, t, scene).0
        })
    }

    fn at(buf: &Buffer, (x, y): (u16, u16)) -> Rgb {
        let cell = &buf[(x, y / 2)];
        rgb(if y % 2 == 0 { cell.fg } else { cell.bg })
    }

    /// The pixels in which two pictures of the same size differ.
    fn changed(a: &Buffer, b: &Buffer) -> Vec<(u16, u16)> {
        let area = a.area;
        let all = (0..area.height * 2).flat_map(|y| (0..area.width).map(move |x| (x, y)));
        all.filter(|&p| at(a, p) != at(b, p)).collect()
    }

    /// A silhouette from rows of text, on a canvas with this much empty space around it.
    fn canvas(rows: &[&str], space: usize) -> Silhouette {
        let width = rows[0].len() + 2 * space;
        let empty = || std::iter::repeat_n(false, width * space);
        let row = |row: &&str| {
            let side = || std::iter::repeat_n(false, space);
            let filled: Vec<bool> = row.bytes().map(|key| key == b'#').collect();
            side().chain(filled).chain(side()).collect::<Vec<_>>()
        };
        Silhouette {
            left: 30 - space as i32,
            top: 30 - space as i32,
            width,
            filled: empty()
                .chain(rows.iter().flat_map(row))
                .chain(empty())
                .collect(),
            scale: 1,
        }
    }

    #[test]
    fn the_same_silhouette_time_and_numbers_give_the_same_picture() {
        let rows = ["..##...", ".#####.", "#######", ".##.##."];
        let picture = |rows: &[&str], space, effects: &Effects, t| {
            let layer = Layer::new(effects, t, || canvas(rows, space));
            let pixels = (0..80 * 80).map(|i| ((i % 80) as f32, (i / 80) as f32));
            pixels
                .map(|(x, y)| layer.over(x, y, [90.0; 3]))
                .collect::<Vec<_>>()
        };
        for form in &FORMS {
            let effects = form.effects([70, 176, 132]);
            for t in [0.0, 0.3, 7.1, 60.0, 100_000.0] {
                let first = picture(&rows, 0, &effects, t);
                assert_eq!(first, picture(&rows, 0, &effects, t));
                // How large the canvas of a pet is plays no part.
                assert_eq!(first, picture(&rows, 9, &effects, t), "{} at {t}", form.key);
                assert_eq!(first.iter().all(|c| *c == [90.0; 3]), form.level == 1);
            }
            // The glow holds still, and nothing else does.
            let moves = picture(&rows, 0, &effects, 1.0) != picture(&rows, 0, &effects, 3.0);
            assert_eq!(moves, effects.aura > 0, "{}", form.key);
        }
        let shown = |effects| picture(&rows, 0, &effects, 5.0);
        let all = [
            LEGENDARY,
            Effects {
                glow: 2,
                ..LEGENDARY
            },
            Effects {
                aura: 2,
                ..LEGENDARY
            },
            Effects {
                particles: 2,
                ..LEGENDARY
            },
            Effects {
                colors: [[70, 176, 132]; 2],
                ..LEGENDARY
            },
        ]
        .map(shown);
        for (i, one) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(one), "{i}");
        }
        assert_ne!(shown(LEGENDARY), picture(&rows[1..], 0, &LEGENDARY, 5.0));
        assert_eq!(
            picture(&["...", "..."], 0, &LEGENDARY, 5.0),
            [[90.0; 3]; 80 * 80]
        );
    }

    #[test]
    fn each_effect_is_there_without_the_others() {
        let none = Effects {
            glow: 0,
            aura: 0,
            particles: 0,
            ..LEGENDARY
        };
        for strength in 1..=3 {
            for alone in [
                Effects {
                    glow: strength,
                    ..none
                },
                Effects {
                    aura: strength,
                    ..none
                },
                Effects {
                    particles: strength,
                    ..none
                },
            ] {
                let layer = Layer::new(&alone, 5.0, || canvas(&["########"; 9], 2));
                assert!(
                    layer.pixels.iter().any(|(_, opaque)| *opaque > 0.1),
                    "{alone:?}"
                );
            }
        }
    }

    #[test]
    fn every_value_is_a_color_at_any_time_and_for_any_silhouette() {
        let block = ["########"; 9];
        for rows in [
            &["....", "...."][..],
            &["#"],
            &["#...", "....", "...#"],
            &block,
        ] {
            for form in &FORMS {
                let effects = form.effects(color(Species::Sprout));
                for effects in [effects, effects.quiet()] {
                    let steps = (0..300).map(|step| step as f32 * 0.24);
                    for t in steps.chain([6.999_999, 7.0, 86_399.9, 1e7]) {
                        let layer = Layer::new(&effects, t, || canvas(rows, 2));
                        for (sum, opaque) in &layer.pixels {
                            let is_sound = (0.0..=1.0).contains(opaque)
                                && sum.iter().all(|v| (0.0..=255.01 * opaque).contains(v));
                            assert!(is_sound, "{} at {t}: {sum:?} {opaque}", form.key);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_species_and_a_pet_of_the_users_own_with_the_same_silhouette_get_the_same_effect() {
        for (w, h) in BEACHES {
            let area = Rect::new(0, 0, w, h);
            let lowest = feet(f32::from(h) * 2.0) as u16;
            for &species in Species::value_variants() {
                let body = Body::Species(art::of(species, ArtForm::Evolved));
                for (t, mood) in [
                    (0.4, Mood::Idle),
                    (3.3, Mood::Working),
                    (8.0, Mood::Waiting),
                ] {
                    let mut scene = Scene {
                        mood,
                        ..Scene::default()
                    };
                    let [bare, with] = both(body, (w, h), t, &mut scene, LEGENDARY);
                    // Filled wherever the species is, in one color that no species has.
                    let (width, height) = room(area);
                    let blank = Picture {
                        width,
                        height,
                        pixels: vec![[0; 4]; width * height],
                    };
                    let (left, top) = own_corner(&blank, f32::from(w), f32::from(h) * 2.0, false);
                    let empty = draw(Body::Own(&blank), (w, h), t, &Scene::default()).0;
                    let is_species = |i: usize| {
                        let p = (
                            left as u16 + (i % width) as u16,
                            top as u16 + (i / width) as u16,
                        );
                        at(&bare, p) != at(&empty, p)
                    };
                    let pixel = |i| {
                        if is_species(i) {
                            [1, 2, 3, 255]
                        } else {
                            [0; 4]
                        }
                    };
                    let twin = Picture {
                        width,
                        height,
                        pixels: (0..width * height).map(pixel).collect(),
                    };
                    let twins = both(Body::Own(&twin), (w, h), t, &mut scene, LEGENDARY);
                    let pixels = changed(&bare, &with);
                    assert!(pixels.len() > 40, "{species:?}");
                    assert_eq!(
                        pixels,
                        changed(&twins[0], &twins[1]),
                        "{species:?} in {w}x{h} at {t}"
                    );
                    assert!(pixels.iter().all(|&p| at(&with, p) == at(&twins[1], p)));
                    // Nothing is below the feet.
                    assert!(pixels.iter().all(|p| p.1 <= lowest));
                }
            }
        }
    }

    #[test]
    fn no_pixel_of_the_pet_a_bottle_or_a_text_differs() {
        // One with parts of it that can be seen through.
        let mut dragon = nap::tests::dragon();
        for (i, pixel) in dragon.iter_mut().enumerate() {
            pixel[3] = if i % 192 < 96 {
                pixel[3].min(120)
            } else {
                pixel[3]
            };
        }
        for size in BEACHES {
            let (w, h) = (f32::from(size.0), f32::from(size.1) * 2.0);
            let own = shrunk(&dragon, (192, 208), room(Rect::new(0, 0, size.0, size.1)));
            for (body, name) in [
                (
                    Body::Species(art::of(Species::Glint, ArtForm::Evolved)),
                    "glint",
                ),
                (
                    Body::Species(art::of(Species::Dragon, ArtForm::Evolved)),
                    "dragon",
                ),
                (Body::Own(&own), "own"),
                (Body::Image(&own), "image"),
            ] {
                for mood in [
                    Mood::Idle,
                    Mood::Waiting,
                    Mood::Working,
                    Mood::Review,
                    Mood::Napping,
                ] {
                    let mut scene = bottles(5, None);
                    scene.mood = mood;
                    scene.level = with_level(mood == Mood::Review).level;
                    scene.is_incomplete = mood == Mood::Idle;
                    scene.boats = at_sea(vec![0], 3).boats;
                    if mood == Mood::Working {
                        scene.message = vec!["claude · web — finished".into()];
                    }
                    let nap =
                        (mood == Mood::Napping).then(|| nap_place(body, w, h, false).unwrap());
                    for t in [0.2, 2.9, 11.0] {
                        let case = format!("{name} {mood:?} in {size:?} at {t}");
                        let [bare, with] = both(body, size, t, &mut scene, LEGENDARY);
                        let pixels = changed(&bare, &with);
                        assert!(pixels.len() > 40, "{case}");
                        for (bare, with) in bare.content.iter().zip(&with.content) {
                            assert_eq!(bare.symbol(), with.symbol(), "{case}");
                            assert!(bare.symbol() == PIXELS || bare == with, "{case}: {bare:?}");
                        }
                        // A bottle and a species look the same at any time, unlike all that is behind them.
                        scene.time = TimeOfDay::from_minutes(0);
                        scene.effects = Effects::default();
                        let night = draw(body, size, t, &scene).0;
                        scene.time = TimeOfDay::default();
                        let (left, top) = own_corner(&own, w, h, false);
                        let is_own = |(x, y): (u16, u16)| {
                            let (x, y) = (x as usize - left as usize, y as usize - top as usize);
                            own.pixels[y * own.width + x][3] >= VISIBLE
                        };
                        for p in pixels {
                            let step = (t * 1000.0) as usize / nap::STEP as usize;
                            let is_letter =
                                nap.is_some_and(|nap| nap.is_drawn(p.0.into(), p.1.into(), step));
                            assert!(!is_letter, "{case}: {p:?}");
                            // One of the three boats lies in the sea to the right, behind the effects.
                            assert!(
                                at(&bare, p) != at(&night, p) || is_boat(at(&bare, p)),
                                "{case}: {p:?}"
                            );
                            let inside = (left as u16..left as u16 + own.width as u16)
                                .contains(&p.0)
                                && (top as u16..top as u16 + own.height as u16).contains(&p.1);
                            let is_pet = matches!(body, Body::Own(_)) && inside && is_own(p);
                            assert!(!is_pet, "{case}: {p:?}");
                        }
                    }
                }
            }
        }
    }

    fn is_boat(color: Rgb) -> bool {
        [[255.0, 250.0, 240.0], [120.0, 72.0, 52.0]].contains(&color)
    }

    #[test]
    fn an_image_and_all_that_is_in_front_of_it_stay_as_they_are() {
        let own = shrunk(
            &nap::tests::dragon(),
            (192, 208),
            room(Rect::new(0, 0, 80, 24)),
        );
        for mood in [Mood::Idle, Mood::Napping] {
            let mut scene = Scene {
                mood,
                ..bottles(5, None)
            };
            let bare = draw(Body::Image(&own), (80, 24), 0.0, &scene).1.unwrap();
            scene.effects = LEGENDARY;
            let (image, spot) = draw(Body::Image(&own), (80, 24), 0.0, &scene);
            assert_eq!(spot.as_ref(), Some(&bare));
            // Away from the pet, and in every cell that is in front of it, the beach is the same as in blocks.
            let blocks = draw(Body::Own(&own), (80, 24), 0.0, &scene).0;
            for cell in image.area.positions() {
                if !bare.cells.contains(cell) || bare.hidden.contains(&cell) {
                    assert_eq!(image[cell], blocks[cell], "{cell}");
                }
            }
        }
    }

    #[test]
    fn while_a_session_waits_or_the_pet_naps_only_the_glow_is_there() {
        let glow = Effects {
            aura: 0,
            particles: 0,
            ..LEGENDARY
        };
        let own = shrunk(
            &nap::tests::dragon(),
            (192, 208),
            room(Rect::new(0, 0, 80, 24)),
        );
        let species = Species::value_variants()
            .iter()
            .map(|&s| Body::Species(art::of(s, ArtForm::Evolved)));
        for (i, body) in species
            .chain([Body::Own(&own), Body::Image(&own)])
            .enumerate()
        {
            for (mood, is_quiet) in [
                (Mood::Idle, false),
                (Mood::Working, false),
                (Mood::Review, false),
                (Mood::Waiting, true),
                (Mood::Napping, true),
            ] {
                let mut scene = Scene {
                    mood,
                    ..Scene::default()
                };
                let [bare, with] = both(body, (80, 24), 5.0, &mut scene, LEGENDARY);
                let [_, only] = both(body, (80, 24), 5.0, &mut scene, glow);
                assert_ne!(bare, only, "{i} {mood:?}");
                assert_eq!(with == only, is_quiet, "{i} {mood:?}");
            }
        }
    }

    #[test]
    fn a_quiet_pane_has_no_effects() {
        for (size, has_effects) in [
            ((79, 24), false),
            ((80, 23), false),
            ((40, 10), false),
            ((200, 23), false),
            ((80, 24), true),
        ] {
            let own = shrunk(
                &nap::tests::dragon(),
                (192, 208),
                room(Rect::new(0, 0, size.0, size.1)),
            );
            for body in [
                Body::Species(art::of(Species::Ember, ArtForm::Evolved)),
                Body::Own(&own),
                Body::Image(&own),
            ] {
                for mood in [Mood::Idle, Mood::Waiting, Mood::Napping] {
                    let mut scene = Scene {
                        mood,
                        ..Scene::default()
                    };
                    let [bare, with] = both(body, size, 5.0, &mut scene, LEGENDARY);
                    assert_eq!(bare != with, has_effects, "{size:?} {mood:?}");
                }
            }
        }
    }

    #[test]
    fn every_color_can_be_told_from_what_is_behind_a_pet_at_any_time() {
        let species = Species::value_variants().iter().flat_map(|&s| {
            let effects = FORMS[1].effects(color(s));
            [effects.rim, effects.colors[0]].map(|color| (s.key(), color))
        });
        for (name, color) in species.chain([
            ("gold".into(), LEGENDARY.rim),
            ("gold".into(), LEGENDARY.halo),
        ]) {
            let color = color.map(f32::from);
            for minute in minutes() {
                let light = Light::at(TimeOfDay::from_minutes(minute));
                for behind in [light.sea[1], light.damp, light.sand] {
                    let squares = color.iter().zip(behind).map(|(a, b)| (a - b).powi(2));
                    let apart = squares.sum::<f32>().sqrt();
                    assert!(apart > 40.0, "{name}: {apart} at {minute}, {behind:?}");
                }
            }
        }
    }

    /// Where a rim lies beside a pixel of the body, the two are at least `CLEAR` apart, as the straight distance
    /// between two colors in red, green and blue. White and black are 442 apart. A few pixels may be closer, such as a
    /// pale belly between the feet.
    #[test]
    fn the_outline_of_every_species_stays_clear_from_the_rim() {
        const CLEAR: f32 = 45.0;
        let size = (80, 24);
        for &species in Species::value_variants() {
            let body = Body::Species(art::of(species, ArtForm::Evolved));
            for form in &FORMS[1..] {
                // Without the motes, which pass by.
                let effects = Effects {
                    particles: 0,
                    ..form.effects(color(species))
                };
                for t in [2.0, 7.3] {
                    let mut scenes = [0, 360, 720, 1140].map(|minute| Scene {
                        time: TimeOfDay::from_minutes(minute),
                        ..Scene::default()
                    });
                    let drawn = scenes
                        .each_mut()
                        .map(|scene| both(body, size, t, scene, effects));
                    // The light of the day changes everything but the body.
                    let is_body = |p| {
                        drawn
                            .iter()
                            .all(|[bare, _]| at(bare, p) == at(&drawn[0][0], p))
                    };
                    for [bare, with] in &drawn {
                        let mut beside = Vec::new();
                        for (x, y) in changed(bare, with) {
                            for next in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                                if next.1 < size.1 * 2 && is_body(next) {
                                    let (rim, skin) = (at(with, (x, y)), at(with, next));
                                    let squares =
                                        rim.iter().zip(skin).map(|(a, b)| (a - b).powi(2));
                                    beside.push(squares.sum::<f32>().sqrt());
                                }
                            }
                        }
                        let clear = beside.iter().filter(|apart| **apart >= CLEAR).count();
                        let found = clear as f32 / beside.len() as f32;
                        assert!(beside.len() > 40, "{}: {}", species.key(), beside.len());
                        assert!(found >= 0.9, "{} {}: {found}", species.key(), form.key);
                    }
                }
            }
        }
    }
}
