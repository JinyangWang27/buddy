//! The effects around whoever stands on the beach: a rim that glows, wisps and motes. They are worked out from the
//! silhouette, the time, and the strengths and colors of the form, and know nothing about how a pet is drawn.

use std::f32::consts::{PI, TAU};

use crate::companion::form::{Color, Effects};
use crate::view::daylight::{Rgb, mix};

/// How far anything gets from the silhouette, in steps in size. It never reaches the level or the message.
const REACH: usize = 8;
/// How opaque the glow, the wisps and the motes are at most.
const GLOW: f32 = 0.7;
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
        let [main, pale] = effects.colors.map(|color: Color| color.map(f32::from));
        let glow = f32::from(effects.glow);
        let aura = f32::from(effects.aura);
        for y in 0..shape.height {
            for x in 0..shape.width {
                let is_filled = shape.is_filled(x, y);
                // An image covers a pixel at its edge only in part, so the glow begins below it.
                if effects.glow > 0 && (!is_filled || shape.is_edge(x, y)) {
                    let fade = 1.0 - shape.distance(x, y, glow + 1.0, 1.0) / (glow + 1.0);
                    layer.add(x, y, main, GLOW * fade);
                }
                if effects.aura > 0 && !is_filled {
                    // Wisps get twice as far up as to the sides.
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
        let alpha = MOTE * (way * PI).sin().sqrt();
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

    /// How far the nearest filled pixel is, in steps in size and at most `limit`. Rows below this one count for less, by
    /// `up`.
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
