//! The sky, the sea and the sand, with the finds that lie on it.

use std::f32::consts::PI;

use crate::view::daylight::{Rgb, mix};

use super::finds::found;
use super::{View, stance, subdue};

const MOON: Rgb = [238.0, 238.0, 222.0];

/// The first pixel row of the sea.
pub(super) fn horizon(h: f32) -> f32 {
    (h * 0.42).floor()
}

/// How far a lone wave has come in, from 0 to 1. One arrives every 24 seconds.
fn lone_wave(t: f32) -> f32 {
    let phase = (t % 24.0 - 18.0) / 6.0;
    (phase.max(0.0) * PI).sin()
}

/// The tide on the full beach, from -1 to 1.
fn tide(t: f32) -> f32 {
    (t * 0.45).sin()
}

/// How far above the middle of the beach a bottle's wave reaches.
pub(super) fn reach(h: f32, scale: f32, quiet: bool) -> f32 {
    if quiet { 2.5 } else { h * 0.025 + 3.0 * scale }
}

pub(super) fn waterline(x: f32, h: f32, t: f32, tide: f32) -> f32 {
    h * 0.66 + tide + (x * 0.11 + t * 0.35).sin() + (x * 0.05 - t * 0.2).sin()
}

/// The lowest that `waterline` can be without a tide.
pub(super) fn waterline_limit(h: f32) -> f32 {
    h * 0.66 + 2.0
}

pub(super) fn scenery(x: f32, y: f32, view: View) -> Rgb {
    let View {
        w, h, quiet, light, ..
    } = view;
    // In the quiet strip everything but the lone wave holds still.
    let t = if quiet { 0.0 } else { view.t };
    let horizon = horizon(h);
    let sun_x = w * 0.76;
    if y < horizon {
        return sky(x, y, View { t, ..view }, horizon, sun_x);
    }

    let usual = if quiet {
        lone_wave(view.t) * 2.5
    } else {
        tide(t) * h * 0.025
    };
    let high = reach(h, stance(w, h).0, quiet);
    let shore = waterline(x, h, t, usual + (high - usual) * view.surge);
    if y < shore {
        let depth = (y - horizon) / (shore - horizon);
        let sea = mix(light.sea[0], light.sea[1], depth);
        if shore - y < 1.5 {
            return light.foam;
        }
        if quiet {
            return sea;
        }
        // Swells roll toward the beach, wider apart as they get closer.
        let swell = (depth.sqrt() * 22.0 - t * 0.9 + (x * 0.09 + t * 0.15).sin()).sin();
        let sea = mix(sea, light.foam, (swell - 0.72).max(0.0) * 1.1);
        let glint = noise(x, y, (t * 2.0).floor());
        let spread = 2.0 + depth * w * 0.09;
        if (x - sun_x).abs() < spread && glint > 0.72 {
            return mix(sea, light.glint, 0.75);
        }
        return sea;
    }

    if let Some(c) = found(x, y, view) {
        return c;
    }
    let speckle = (noise(x, y, 0.0) - 0.5) * 12.0;
    let sand = light.sand.map(|c| c + speckle);
    // The sand stays damp as far up as the highest tide.
    let damp = 1.0 - (y - shore) / (h * 0.07).max(1.0);
    mix(sand, light.damp, damp.clamp(0.0, 1.0) * 0.8)
}

/// The color of the sky without anything in it, as it is drawn.
pub(super) fn open_sky(y: f32, view: View) -> Rgb {
    let [top, low] = view.light.sky;
    subdue(mix(top, low, y / horizon(view.h)), view.quiet)
}

fn sky(x: f32, y: f32, view: View, horizon: f32, sun_x: f32) -> Rgb {
    let View {
        w,
        h,
        t,
        quiet,
        light,
        ..
    } = view;
    let mut c = mix(light.sky[0], light.sky[1], y / horizon);
    let radius = (h * 0.075).max(2.0);
    let from_sun = (x - sun_x).hypot(y - h * light.sun_height);
    if from_sun < radius {
        return light.sun;
    }
    let glow = 1.0 - (from_sun - radius) / (radius * 3.0);
    c = mix(c, light.glow, glow.clamp(0.0, 1.0) * light.glow_strength);
    if light.night > 0.0 {
        c = night_sky(x, y, view, c, (sun_x, radius));
    }

    if quiet {
        return c;
    }

    // Each cloud: start, height, half width, speed.
    for (start, height, size, speed) in [(0.1, 0.12, 9.0, 0.7), (0.55, 0.24, 6.0, 0.45)] {
        let span = w + size * 4.0;
        let cx = (start * w + t * speed) % span - size * 2.0;
        for (dx, dy, r) in [(0.0, 0.0, 1.0), (-0.5, -1.0, 0.45), (0.3, -1.6, 0.5)] {
            let d = ((x - cx - dx * size) / (size * r)).hypot((y - h * height - dy) / 1.7);
            c = mix(c, light.cloud, ((1.0 - d) * 2.0).clamp(0.0, 0.85));
        }
    }
    c
}

/// Stars and the moon, which stands where the sun does at noon. It is a crescent where that can be made out.
fn night_sky(x: f32, y: f32, view: View, sky: Rgb, (moon_x, radius): (f32, f32)) -> Rgb {
    let View { h, t, light, .. } = view;
    let (dx, dy) = (x - moon_x, y - h * 0.17);
    let from_moon = dx.hypot(dy);
    let is_lit = radius < 3.0 || (dx + radius * 0.6).hypot(dy + radius * 0.25) > radius * 0.85;
    if from_moon < radius && is_lit {
        return mix(sky, MOON, light.night);
    }
    let halo = 1.0 - from_moon / (radius * 4.0);
    let sky = mix(
        sky,
        [150.0, 166.0, 210.0],
        halo.max(0.0) * 0.3 * light.night,
    );
    let star = noise(x, y, 5.0);
    if star < 0.982 || from_moon < radius * 1.5 {
        return sky;
    }
    // Each twinkles at its own pace.
    let brightness = 0.7 + 0.25 * (t * (0.5 + noise(x, y, 6.0)) + star * 900.0).sin();
    mix(sky, [232.0, 238.0, 255.0], brightness * light.night)
}

/// Repeatable speckle between 0 and 1.
fn noise(x: f32, y: f32, seed: f32) -> f32 {
    ((x * 12.99 + y * 78.23 + seed * 37.72).sin() * 43_758.547)
        .fract()
        .abs()
}
