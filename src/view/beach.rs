//! The beach where a Buddy lives. Every terminal cell holds two square pixels, drawn with `▀`.

mod boats;
mod bottles;
mod buddy;
mod effects;
mod finds;
mod scenery;
mod writing;

use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;

use crate::appearance::alpha::VISIBLE;
use crate::appearance::art::Art;
use crate::appearance::mood::Mood;
use crate::appearance::nap;
use crate::appearance::sprite::{Frame, Picture};
use crate::companion::form::Effects;
use crate::companion::journal::Journal;

use super::clock::TimeOfDay;
use super::daylight::{Light, Rgb, mix};

use boats::{boat, sail, sea_room, write_more};
use bottles::{Placed, bottle, place, surge};
use buddy::{buddy, letter, nap_place, own, own_corner, silhouette};
use effects::Layer;
use finds::{Find, lay_out};
use scenery::scenery;
use writing::{INCOMPLETE, has_sky, nap_ink, write_in_sky, write_level, write_message};

pub use boats::{Boats, boat_room};
pub use bottles::Bottle;
pub use buddy::{PORTRAIT, portrait, room, still};
pub use writing::{LEVEL_STEPS, Level, News};

/// What is written on the beach is dark or pale, whichever can be read better.
const DARK: Rgb = [44.0, 62.0, 58.0];
const PALE: Rgb = [250.0, 253.0, 250.0];
/// Shows two pixels in a cell, the upper one in the color of the text.
const PIXELS: &str = "▀";

/// Rows the quiet strip takes at the bottom of the pane.
const STRIP: u16 = 10;

/// What the agents' news looks like on the beach.
#[derive(Default)]
pub struct Scene {
    pub time: TimeOfDay,
    pub mood: Mood,
    /// Most urgent first. The first ones are drawn when there is not enough room.
    pub bottles: Vec<Bottle>,
    /// One line of text from complete to shortest. The first that fits is shown.
    pub message: Vec<String>,
    /// Left out where there is no room.
    pub level: Option<Level>,
    /// Whether part of the event logs cannot be read, so that anything else here may be too little.
    pub is_incomplete: bool,
    pub boats: Boats,
    /// Left out in quiet panes.
    pub journal: Journal,
    /// What the form draws around the Buddy. Less of it is drawn while a session waits, and none in quiet panes.
    pub effects: Effects,
}

/// Who stands on the beach.
#[derive(Clone, Copy)]
pub enum Body<'a> {
    Species(&'static Art),
    /// A pet of the user's own, scaled to fit into `room`.
    Own(&'a Picture),
    /// The same one, but the terminal shows it as an image. The beach leaves it out, and `render` tells its place.
    Image(&'a Picture),
}

/// Where the image of a pet goes.
#[derive(Debug, PartialEq)]
pub struct Spot {
    /// All cells it touches.
    pub cells: Rect,
    pub frame: Frame,
    /// Which of them show something that is in front of the pet.
    pub hidden: Vec<Position>,
}

#[derive(Clone, Copy)]
struct View<'a> {
    w: f32,
    h: f32,
    t: f32,
    quiet: bool,
    body: Body<'a>,
    mood: Mood,
    /// Where the "z"s are, during a nap.
    nap: Option<nap::Place>,
    /// The color of the "z"s.
    ink: Rgb,
    light: &'a Light,
    bottles: &'a [Placed],
    finds: &'a [Find],
    /// The left edge and the row of the hull of each boat.
    boats: &'a [(f32, f32)],
    boat_scale: f32,
    /// How far a bottle's wave lifts the water above its usual tide, from 0 to 1.
    surge: f32,
    /// The effects around whoever stands there.
    around: &'a Layer,
}

/// Small panes sit beside work, so they get a calm strip instead of the full beach.
pub fn is_quiet(area: Rect) -> bool {
    area.width < 80 || area.height < 24
}

/// The part of a pane that is drawn.
fn drawn(mut area: Rect) -> Rect {
    if is_quiet(area) {
        let height = area.height.min(STRIP);
        area.y += area.height - height;
        area.height = height;
    }
    area
}

/// Width and height in pixels.
fn pixels(area: Rect) -> (f32, f32) {
    (f32::from(area.width), f32::from(area.height) * 2.0)
}

// shortcut: needs a truecolor terminal, add a 256-color palette when someone lacks one
pub fn render(area: Rect, buf: &mut Buffer, t: f32, body: Body, scene: &Scene) -> Option<Spot> {
    let quiet = is_quiet(area);
    let area = drawn(area);
    let (w, h) = pixels(area);
    let bottles = place(&scene.bottles, w, h, t, quiet);
    let boats = sail(&scene.boats.slots, w, h, t, quiet);
    let finds = if quiet {
        Vec::new()
    } else {
        lay_out(&scene.journal, w, h)
    };
    let surges = scene.bottles.iter().filter_map(|b| b.arrival);
    let light = Light::at(scene.time);
    let nothing = Layer::default();
    let mut view = View {
        w,
        h,
        t,
        quiet,
        body,
        mood: scene.mood,
        nap: (scene.mood == Mood::Napping)
            .then(|| nap_place(body, w, h, quiet))
            .flatten(),
        ink: DARK,
        light: &light,
        bottles: &bottles,
        finds: &finds,
        boats: &boats,
        boat_scale: sea_room(w, h).scale,
        surge: surges.map(|a| surge(t, a, quiet)).fold(0.0, f32::max),
        around: &nothing,
    };
    if let Some(nap) = view.nap {
        view.ink = nap_ink(nap, view);
    }
    let effects = match scene.mood {
        _ if quiet => Effects::default(),
        Mood::Waiting | Mood::Napping => scene.effects.quiet(),
        Mood::Idle | Mood::Working | Mood::Review => scene.effects,
    };
    let around = Layer::new(&effects, t, || silhouette(view));
    view.around = &around;
    for row in 0..area.height {
        for col in 0..area.width {
            let (x, y) = (f32::from(col), f32::from(row) * 2.0);
            buf[(area.x + col, area.y + row)]
                .set_symbol(PIXELS)
                .set_fg(color(pixel(x, y, view)))
                .set_bg(color(pixel(x, y + 1.0, view)));
        }
    }
    if let Some(level) = &scene.level {
        write_level(area, buf, level, view);
    }
    // The message takes the same row, and what the user asked for comes first.
    if scene.is_incomplete && scene.message.is_empty() && has_sky(area) {
        write_in_sky(area, buf, 0, INCOMPLETE, view);
    }
    write_more(area, buf, scene.boats.more, view);
    write_message(area, buf, &scene.message);
    match body {
        Body::Image(picture) => spot(area, buf, picture, view),
        Body::Species(_) | Body::Own(_) => None,
    }
}

/// Finds the place of an image, once everything else is drawn. Bottles, the "z"s and all that is written are in front
/// of the pet. A cell of the first two has two pixels, so the one beside them gets the color it has without images.
fn spot(area: Rect, buf: &mut Buffer, picture: &Picture, view: View) -> Option<Spot> {
    let (left, top) = own_corner(picture, view.w, view.h, view.quiet);
    let (top, bottom) = (top as usize, top as usize + picture.height);
    let rows = top / 2..bottom.div_ceil(2);
    let cells = Rect::new(
        area.x + left as u16,
        area.y + rows.start as u16,
        picture.width as u16,
        rows.len() as u16,
    );
    let view = View {
        body: Body::Own(picture),
        ..view
    };
    let is_covered = |x: f32, y: f32| {
        let is_letter = || {
            let pet = own(x, y, picture, view)
                .is_some_and(|(_, alpha)| alpha * 255.0 >= f32::from(VISIBLE));
            pet && letter(x, y, view)
        };
        bottle(x, y, view).is_some() || is_letter()
    };
    let mut hidden = Vec::new();
    for cell in cells.positions() {
        let (x, y) = (f32::from(cell.x - area.x), f32::from(cell.y - area.y) * 2.0);
        if buf[cell].symbol() != PIXELS {
            hidden.push(cell);
        } else if is_covered(x, y) || is_covered(x, y + 1.0) {
            buf[cell]
                .set_fg(color(pixel(x, y, view)))
                .set_bg(color(pixel(x, y + 1.0, view)));
            hidden.push(cell);
        }
    }
    (!cells.is_empty()).then(|| Spot {
        cells,
        frame: Frame {
            rows: rows.len() * 2,
            above: top % 2,
            height: picture.height,
        },
        hidden,
    })
}

/// The color that a pixel of a pet gets where it is not drawn as part of the beach.
pub fn tint(c: [u8; 3], is_quiet: bool) -> [u8; 3] {
    calm(c.map(f32::from), is_quiet).map(|v| v as u8)
}

fn pixel(x: f32, y: f32, view: View) -> Rgb {
    if let Some(c) = bottle(x, y, view) {
        return calm(c, view.quiet);
    }
    let behind = || backdrop(x, y, view);
    match buddy(x, y, view) {
        Some((c, alpha)) => {
            let c = calm(c, view.quiet);
            if alpha >= 1.0 {
                return c;
            }
            // Where a pixel counts as one of the pet, no effect shows through it.
            let is_pet = (alpha * 255.0).round() >= f32::from(VISIBLE);
            let behind = match is_pet {
                true => behind(),
                false => view.around.over(x, y, behind()),
            };
            mix(behind, c, alpha)
        }
        None => {
            let boat = boat(x, y, view).map(|c| calm(c, view.quiet));
            view.around.over(x, y, boat.unwrap_or_else(behind))
        }
    }
}

/// The scenery as it is drawn, calmer in a quiet pane.
fn backdrop(x: f32, y: f32, view: View) -> Rgb {
    subdue(scenery(x, y, view), view.quiet)
}

/// Whoever stands on the beach changes less than the beach.
fn calm(c: Rgb, quiet: bool) -> Rgb {
    if quiet { soften(c, 0.08, 0.92) } else { c }
}

fn subdue(c: Rgb, quiet: bool) -> Rgb {
    if quiet { soften(c, 0.18, 0.82) } else { c }
}

fn soften(c: Rgb, gray: f32, brightness: f32) -> Rgb {
    let average = c.iter().sum::<f32>() / 3.0;
    mix(c, [average; 3], gray).map(|v| v * brightness)
}

/// Size and left edge of a 16-pixel Buddy. Left of center, it needs 27 columns per step in size.
fn stance(w: f32, h: f32) -> (f32, f32) {
    let scale = (h / 44.0).min(w / 27.0).floor().max(1.0);
    (scale, (w * 0.3 - 8.0 * scale).floor().max(0.0))
}

fn key_at(row: &str, px: f32) -> Option<u8> {
    row.as_bytes()
        .get(usize::try_from(px as i32).ok()?)
        .copied()
}

fn color([r, g, b]: Rgb) -> Color {
    Color::Rgb(r as u8, g as u8, b as u8)
}

#[cfg(test)]
mod contact_sheet;
#[cfg(test)]
mod tests;
