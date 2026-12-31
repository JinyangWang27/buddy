//! Whoever stands on the beach: a species or a pet of the user's own, with its shadow and the "z"s of a nap.

use ratatui::layout::Rect;

use crate::appearance::alpha::VISIBLE;
use crate::appearance::art::{Arm, Art};
use crate::appearance::mood::Mood;
use crate::appearance::nap;
use crate::appearance::sprite::Picture;
use crate::view::daylight::Rgb;

use super::effects::Silhouette;
use super::writing::{LEVEL_COLUMNS, LEVEL_ROOM};
use super::{Body, View, drawn, is_quiet, key_at, pixels, stance};

/// Size of the Buddy alone, in pixels. An evolved look leaves the last four columns to its raised arm, and only what
/// sits on the head may lean into them above it. The arm of an infant begins farther left, and an ascended look may have
/// more in these columns, such as a tail.
pub const PORTRAIT: (usize, usize) = (20, 16);

/// Room for a pet of the user's own per step in size, in pixels: four columns more on the left than the
/// portrait, which centers it where a species stands. The bottles begin right of it. The height is what a
/// whole frame of a sheet needs at this width.
const OWN_ROOM: (f32, f32) = (24.0, 26.0);
const OWN_LEFT: f32 = 4.0;

/// Pixels a pet of the user's own may take in a pane, as width and height.
pub fn room(area: Rect) -> (usize, usize) {
    let (w, h) = pixels(drawn(area));
    let (_, width, height) = own_room(w, h, is_quiet(area));
    (width as usize, height as usize)
}

/// The same with the left edge. In a quiet pane it is as high as the pane.
pub(super) fn own_room(w: f32, h: f32, quiet: bool) -> (f32, f32, f32) {
    let (scale, buddy) = stance(w, h);
    let left = (buddy - OWN_LEFT * scale).max(0.0);
    let right = (buddy + (OWN_ROOM.0 - OWN_LEFT) * scale).min(w);
    let height = if quiet { h } else { OWN_ROOM.1 * scale };
    (left, right - left, height)
}

/// Wind strength between 0 and 1, with slow gusts.
fn wind(t: f32) -> f32 {
    0.5 + 0.35 * (t * 0.6).sin() + 0.15 * (t * 1.7).sin()
}

/// The Buddy without the beach, row by row from the top, `None` where nothing is drawn.
pub fn portrait(t: f32, art: &'static Art, mood: Mood) -> Vec<Option<[u8; 3]>> {
    let (width, height) = PORTRAIT;
    let letters = species_nap(art, 0, 0, 1);
    let pixel = |i: usize| {
        let (x, up) = (i % width, height - 1 - i / width);
        let (x, up) = (x as f32, up as f32);
        if mood == Mood::Napping && letters.is_drawn(x as i32, -up as i32, nap_step(t)) {
            return Some(nap::NAP_COLOR);
        }
        figure(x, up, t, art, mood).map(|c| c.map(|v| v as u8))
    };
    (0..width * height).map(pixel).collect()
}

/// A species at rest as a picture that never moves: awake, breathing in and without wind. Its size is that of a
/// portrait.
pub fn still(art: &Art) -> Vec<Option<[u8; 3]>> {
    // An infant does not reach the upper rows.
    let empty = PORTRAIT.1 - art.top.len() - art.body.len();
    let rows = std::iter::repeat_n(&"", empty)
        .chain(art.top)
        .chain(art.body);
    let pixel = |row: &str, x: usize| {
        let color = art.color(key_at(row, x as f32)?, false)?;
        Some(color.map(|v| v as u8))
    };
    rows.flat_map(|row| (0..PORTRAIT.0).map(move |x| pixel(row, x)))
        .collect()
}

/// The pixel of whoever stands there, and how much it hides of what is behind, from 0 to 1.
pub(super) fn buddy(x: f32, y: f32, mut view: View) -> Option<(Rgb, f32)> {
    // A nap in a quiet pane is a still picture.
    if view.mood == Mood::Napping && view.quiet {
        view.t = 0.0;
    }
    if letter(x, y, view) {
        return Some((view.ink, 1.0));
    }
    match view.body {
        Body::Species(art) => species(x, y, art, view).map(|c| (c, 1.0)),
        Body::Own(picture) => own(x, y, picture, view),
        Body::Image(picture) => shadow(x, y, picture, view),
    }
}

/// Whether a "z" of a nap is there.
pub(super) fn letter(x: f32, y: f32, view: View) -> bool {
    let t = if view.quiet { 0.0 } else { view.t };
    view.nap
        .is_some_and(|nap| nap.is_drawn(x as i32, y as i32, nap_step(t)))
}

/// Where the "z"s rise: from the right shoulder of a species, and from the head of a pet of the user's own.
/// They leave out the first row and the level. Bottles lie lower, and boats are out only while it is awake.
pub(super) fn nap_place(body: Body, w: f32, h: f32, quiet: bool) -> Option<nap::Place> {
    let (scale, buddy) = stance(w, h);
    match body {
        Body::Species(art) => {
            let place = species_nap(art, buddy as i32, feet(h) as i32, scale as i32);
            Some(place.below(1))
        }
        Body::Own(picture) | Body::Image(picture) => {
            let (left, top) = own_corner(picture, w, h, quiet);
            let end = if w < f32::from(LEVEL_ROOM.0) {
                w
            } else {
                w - LEVEL_COLUMNS
            };
            let room = nap::Room {
                left: -left as i32,
                top: 1 - top as i32,
                right: (end - left) as i32,
                bottom: (h - top) as i32,
            };
            let alpha: Vec<u8> = picture.pixels.iter().map(|p| p[3]).collect();
            let size = (picture.width, picture.height);
            let place = nap::beside_head(&alpha, size, scale as usize, room)?;
            Some(nap::Place {
                x: place.x + left as i32,
                y: place.y + top as i32,
                ..place
            })
        }
    }
}

/// The first column that no part of whoever stands there ever takes in the row of the level. On the full beach, all of
/// it is lower.
pub(super) fn right_end(view: View) -> f32 {
    if !view.quiet {
        return 0.0;
    }
    let (left, width, _) = own_room(view.w, view.h, view.quiet);
    let letters = view.nap.map_or(0.0, |nap| nap.right() as f32);
    letters.max(left + width)
}

/// The "z"s of a species whose left edge and lowest row are given.
fn species_nap(art: &Art, left: i32, feet: i32, scale: i32) -> nap::Place {
    nap::Place {
        x: left + art.letters.0 * scale,
        y: feet - art.letters.1 * scale,
        is_left: false,
        scale,
        letters: usize::MAX,
    }
}

fn nap_step(t: f32) -> usize {
    (t * 1000.0) as usize / nap::STEP as usize
}

/// The left and upper edge of a pet of the user's own.
pub(super) fn own_corner(picture: &Picture, w: f32, h: f32, quiet: bool) -> (f32, f32) {
    let (left, room, _) = own_room(w, h, quiet);
    let ground = if quiet { h } else { feet(h) + 1.0 };
    (
        left + ((room - picture.width as f32) / 2.0).floor(),
        ground - picture.height as f32,
    )
}

/// It stands where a species does. In a quiet pane it uses every row instead, without a shadow.
pub(super) fn own(x: f32, y: f32, picture: &Picture, view: View) -> Option<(Rgb, f32)> {
    let (left, top) = own_corner(picture, view.w, view.h, view.quiet);
    let (px, py) = (x - left, y - top);
    if !(0.0..picture.width as f32).contains(&px) || py < 0.0 {
        return None;
    }
    if py >= picture.height as f32 {
        return shadow(x, y, picture, view);
    }
    let [r, g, b, a] = picture.pixels[py as usize * picture.width + px as usize];
    (a > 0).then(|| ([r, g, b].map(f32::from), f32::from(a) / 255.0))
}

/// The shadow under a pet of the user's own.
fn shadow(x: f32, y: f32, picture: &Picture, view: View) -> Option<(Rgb, f32)> {
    let (scale, _) = stance(view.w, view.h);
    let (left, top) = own_corner(picture, view.w, view.h, view.quiet);
    let (width, below) = (picture.width as f32, y - top - picture.height as f32);
    let is_shadow = !view.quiet
        && (0.0..scale).contains(&below)
        && (scale..width - scale).contains(&(x - left));
    is_shadow.then_some((view.light.shadow, 1.0))
}

/// Which pixels whoever stands there fills, without a shadow and without the "z"s of a nap. An image fills the same
/// ones as the pet in blocks.
pub(super) fn silhouette(view: View) -> Silhouette {
    let (scale, _) = stance(view.w, view.h);
    let (left, width, height) = own_room(view.w, view.h, view.quiet);
    // A species fits into the room for a pet of the user's own, and both stand on the same row.
    let top = feet(view.h) + 1.0 - height;
    let counts = |alpha: f32| (alpha * 255.0).round() >= f32::from(VISIBLE);
    let is_filled = |x: f32, y: f32| match view.body {
        Body::Species(art) => species(x, y, art, view).is_some(),
        Body::Own(picture) | Body::Image(picture) => {
            own(x, y, picture, view).is_some_and(|(_, alpha)| counts(alpha))
        }
    };
    let rows = (0..height as usize).map(|y| top + y as f32);
    let filled = rows.flat_map(|y| (0..width as usize).map(move |x| (left + x as f32, y)));
    Silhouette {
        left: left as i32,
        top: top as i32,
        width: width as usize,
        filled: filled.map(|(x, y)| is_filled(x, y)).collect(),
        scale: scale as usize,
    }
}

/// The lowest pixel row of a species.
pub(super) fn feet(h: f32) -> f32 {
    (h * 0.92).floor()
}

fn species(x: f32, y: f32, art: &Art, view: View) -> Option<Rgb> {
    let View { w, h, t, .. } = view;
    let (scale, left) = stance(w, h);
    let feet = feet(h);
    let px = ((x - left) / scale).floor();
    let up = ((feet - y) / scale).floor();
    if up < 0.0 {
        let shadow = up == -1.0 && (art.shadow.0..art.shadow.1).contains(&px);
        return shadow.then_some(view.light.shadow);
    }
    figure(px, up, t, art, view.mood)
}

/// One pixel of the Buddy. `up` counts from the feet, so breathing only moves what is above them.
fn figure(px: f32, up: f32, t: f32, art: &Art, mood: Mood) -> Option<Rgb> {
    if mood == Mood::Napping {
        return napping(px, up, t, art);
    }
    let waving = mood == Mood::Waiting;
    let breath_in = (t * 1.3).sin() > 0.0;
    let full = art.body.len();
    let height = if breath_in { full } else { full - 1 } as f32;

    let peeking = t % 9.0 > 7.6;
    let arm = || {
        let Arm {
            frames,
            left,
            shoulder,
        } = art.arm;
        let frame = frames[usize::from((t * 5.0).sin() > 0.0)];
        let row = frame.get((shoulder + frame.len() - 1).checked_sub(up as usize)?)?;
        art.color(key_at(row, px - *left as f32)?, false)
    };
    let arm = || if waving { arm() } else { None };
    if up >= height {
        let above = up - height + 1.0;
        let row = art.top.get(art.top.len().checked_sub(above as usize)?)?;
        let lean = (wind(t) * above * art.sway).round();
        return art.color(key_at(row, px - lean)?, peeking);
    }

    // Breathing out drops one plain row and lets everything above it settle.
    let mut row = full - 1 - up as usize;
    if !breath_in && row <= art.fold {
        row -= 1;
    }
    let key = key_at(art.body[row], px).unwrap_or(b'.');
    let key = if waving {
        turned(art.body[row], px, art.turn, key)
    } else {
        key
    };
    art.color(key, peeking).or_else(arm)
}

/// One pixel of a species that lies down. Breathing in, slowly, shows the upper row of its body twice.
fn napping(px: f32, up: f32, t: f32, art: &Art) -> Option<Rgb> {
    let row = art.nap.len() - 1;
    let chest = art
        .nap
        .iter()
        .position(|row| row.contains('G'))
        .unwrap_or(row);
    let mut from_feet = up as usize;
    if (t * 0.8).sin() > 0.0 && from_feet > row - chest {
        from_feet -= 1;
    }
    art.color(key_at(art.nap[row.checked_sub(from_feet)?], px)?, false)
}

/// Moves the face this many pixels toward the raised arm, which turns the head.
fn turned(row: &str, px: f32, by: usize, key: u8) -> u8 {
    let is_face = |key: &u8| matches!(key, b'o' | b'K' | b'P');
    match key_at(row, px - by as f32).filter(is_face) {
        Some(face) if key != b'.' => face,
        // The face may lie on the belly color, as on a pale snout. Else it leaves skin behind.
        _ if is_face(&key) => {
            let mut beside = (1..4).filter_map(|n| key_at(row, px - n as f32));
            let beside = beside.find(|key| !is_face(key));
            beside.filter(|&key| key == b'C').unwrap_or(b'G')
        }
        _ => key,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use clap::ValueEnum;
    use ratatui::style::Color;

    use crate::appearance::art::{self, tests::ART_FORMS};
    use crate::companion::form::ArtForm;
    use crate::companion::species::Species;

    use super::super::tests::{
        block, bottles, drawn_area, find, frame_in, napping_scene, own_frame, row, shrunk,
        with_level,
    };
    use super::super::{DARK, Scene, color};
    use super::*;

    #[test]
    fn every_species_turns_and_waves() {
        let scene = Scene {
            mood: Mood::Waiting,
            ..Scene::default()
        };
        for (name, art) in art::tests::all() {
            for (w, h) in [(80, 24), (40, 10)] {
                let wave = |t| frame_in(art, w, h, t, &scene);
                let idle = frame_in(art, w, h, 0.2, &Scene::default());
                let skin = art.color(b'G', false).unwrap();
                let right_edge = |buf| find(buf, skin).iter().map(|p| p.0).max();
                assert!(right_edge(&wave(0.2)) > right_edge(&idle), "{name}");
                // The hand moves between two frames while the rest of the pose is the same.
                assert_ne!(find(&wave(0.2), skin), find(&wave(0.8), skin));
                let eyes = art.color(b'K', false).unwrap();
                let moved = |p: (u16, u16)| (p.0 + art.turn as u16, p.1);
                let expected: Vec<_> = find(&idle, eyes).into_iter().map(moved).collect();
                assert_eq!(find(&wave(0.2), eyes), expected, "{name}");
            }
        }
    }

    /// A number for how a species looks alone, in every pose over four minutes.
    fn looks(species: Species) -> u64 {
        let mut number = 0xcbf2_9ce4_8422_2325_u64;
        for step in 0..2000 {
            for mood in [Mood::Idle, Mood::Waiting, Mood::Napping] {
                for pixel in portrait(step as f32 * 0.12, art::of(species, ArtForm::Evolved), mood)
                {
                    // Nothing drawn is no color either.
                    let color = pixel.map_or(1 << 24, |[r, g, b]| u32::from_be_bytes([0, r, g, b]));
                    number = (number ^ u64::from(color)).wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
        number
    }

    /// The numbers are those of version 0.6.0, and of the first five also from before the dragon. Whoever has hatched
    /// one of these knows how it looks.
    #[test]
    fn every_evolved_look_is_the_one_of_version_0_6_0() {
        for (species, number) in [
            (Species::Glint, 0xa4a3_43d2_fe83_0d6b),
            (Species::Sprout, 0x7249_0d7b_0707_ae03),
            (Species::Ripple, 0x03cb_caeb_0968_b5d9),
            (Species::Ember, 0xa2e4_aa2f_cfee_8f4d),
            (Species::Pebble, 0x8a98_9d79_a4f3_2757),
            (Species::Dragon, 0x5f45_f826_386b_2d67),
        ] {
            assert_eq!(looks(species), number, "{species:?}");
        }
    }

    /// The columns and rows of a portrait that the pet fills, without the "z"s of a nap.
    fn filled(portrait: &[Option<[u8; 3]>]) -> Vec<(i32, i32)> {
        let is_pet = |i: &usize| portrait[*i].is_some_and(|color| color != nap::NAP_COLOR);
        let place = |i| ((i % PORTRAIT.0) as i32, (i / PORTRAIT.0) as i32);
        (0..portrait.len()).filter(is_pet).map(place).collect()
    }

    /// Moments with every breath, every gust and both places of the arm.
    fn moments() -> impl Iterator<Item = f32> {
        (0..700).map(|step| step as f32 * 0.13)
    }

    #[test]
    fn an_infant_is_clearly_smaller_and_an_ascended_look_fills_the_picture() {
        for &species in Species::value_variants() {
            for (mood, t) in [(Mood::Idle, 39.5), (Mood::Napping, 0.0)] {
                let [infant, evolved, ascended] = ART_FORMS
                    .map(|form| filled(&portrait(t, art::of(species, form), mood)))
                    .map(|filled| (filled.len(), filled.iter().map(|p| p.1).min().unwrap()));
                let case = format!("{species:?} {mood:?}: {infant:?} {evolved:?} {ascended:?}");
                assert!(infant.0 * 10 <= evolved.0 * 7, "{case}");
                assert!(ascended.0 > evolved.0, "{case}");
                assert!(infant.1 > evolved.1 && evolved.1 >= ascended.1, "{case}");
            }
            let ascended = art::of(species, ArtForm::Ascended);
            let filled = filled(&still(ascended));
            for wanted in [0, 15] {
                assert!(filled.iter().any(|p| p.0 == wanted), "{species:?}");
                assert!(filled.iter().any(|p| p.1 == wanted), "{species:?}");
            }
        }
    }

    /// The numbers in docs/evolution.md.
    #[test]
    fn an_infant_is_large_enough_to_be_seen_and_its_arm_stands_out() {
        for &species in Species::value_variants() {
            let art = art::of(species, ArtForm::Infant);
            for t in moments() {
                let [idle, waving, napping] = [Mood::Idle, Mood::Waiting, Mood::Napping]
                    .map(|mood| filled(&portrait(t, art, mood)));
                let sizes = [idle.len(), waving.len(), napping.len()];
                let is_large = sizes[0] >= 55 && sizes[1] >= 55 && sizes[2] >= 40;
                assert!(is_large, "{species:?} at {t}: {sizes:?}");
                let is_beside = |pet: &[(i32, i32)]| pet.iter().any(|p| p.0 >= 14 && p.1 >= 6);
                assert!(
                    !is_beside(&idle) && is_beside(&waving),
                    "{species:?} at {t}"
                );
            }
        }
    }

    /// The evolved looks are as they always were, and some of them lose hold of a leaf or a flame in a gust.
    #[test]
    fn every_part_of_an_infant_and_of_an_ascended_look_holds_on_to_it() {
        for &species in Species::value_variants() {
            for form in [ArtForm::Infant, ArtForm::Ascended] {
                for mood in [Mood::Idle, Mood::Waiting, Mood::Napping] {
                    for t in moments() {
                        let mut apart = filled(&portrait(t, art::of(species, form), mood));
                        let mut open = vec![apart.pop().unwrap()];
                        while let Some((x, y)) = open.pop() {
                            let is_beside =
                                |p: &mut (i32, i32)| p.0.abs_diff(x) <= 1 && p.1.abs_diff(y) <= 1;
                            open.extend(apart.extract_if(.., is_beside));
                        }
                        let case = format!("{species:?} {form:?} {mood:?} at {t}");
                        assert!(apart.is_empty(), "{case}: {apart:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_hand_that_waves_can_be_seen_whole_in_both_places() {
        for (name, art) in art::tests::all() {
            let skin = art.color(b'G', false).map(|color| color.map(|v| v as u8));
            let mut heights = HashSet::new();
            for t in moments() {
                let [idle, waving] = [Mood::Idle, Mood::Waiting].map(|mood| portrait(t, art, mood));
                let hand: Vec<_> = (0..waving.len())
                    .filter(|&i| waving[i] == skin && idle[i].is_none())
                    .map(|i| (i % PORTRAIT.0, i / PORTRAIT.0))
                    .collect();
                // The upper two rows of the arm that are filled are the hand.
                let top = hand.iter().map(|p| p.1).min().unwrap();
                let upper = hand.iter().filter(|p| p.1 <= top + 1).count();
                assert!(upper >= 4, "{name} at {t}: {hand:?}");
                assert!(hand.iter().any(|p| p.0 >= 15), "{name} at {t}");
                heights.insert(top);
            }
            assert_eq!(heights.len(), 2, "{name}");
        }
    }

    #[test]
    fn no_breath_and_no_turn_takes_a_part_of_the_face() {
        for (name, art) in art::tests::all() {
            let count = |portrait: &[Option<[u8; 3]>], key| {
                let color = art.color(key, false).map(|color| color.map(|v| v as u8));
                portrait.iter().filter(|pixel| **pixel == color).count()
            };
            let rest = still(art);
            let (eyes, cheeks) = (count(&rest, b'K'), count(&rest, b'P'));
            assert!(eyes >= 6 && cheeks >= 4, "{name}: {eyes} {cheeks}");
            let opened = art.body.concat().matches('o').count();
            for t in moments() {
                for mood in [Mood::Idle, Mood::Waiting] {
                    let picture = portrait(t, art, mood);
                    let seen = count(&picture, b'K');
                    assert!(seen == eyes || seen == eyes + opened, "{name} at {t}");
                    // The farther one may turn out of sight in part.
                    let hidden = if mood == Mood::Waiting { 2 } else { 0 };
                    assert!(count(&picture, b'P') + hidden >= cheeks, "{name} at {t}");
                }
            }
        }
    }

    #[test]
    fn the_letters_of_a_nap_rise_from_every_look() {
        for (name, art) in art::tests::all() {
            for t in moments() {
                let picture = portrait(t, art, Mood::Napping);
                let pet = filled(&picture);
                let near = |i: usize| {
                    let (x, y) = ((i % PORTRAIT.0) as i32, (i / PORTRAIT.0) as i32);
                    let away = pet.iter().map(|p| p.0.abs_diff(x).max(p.1.abs_diff(y)));
                    away.min().unwrap()
                };
                let letters = (0..picture.len()).filter(|&i| picture[i] == Some(nap::NAP_COLOR));
                let nearest = letters.map(near).min().unwrap();
                assert!(nearest <= 2, "{name} at {t}: {nearest}");
            }
        }
    }

    #[test]
    fn breathing_out_hides_one_plain_row_and_nothing_else_of_the_body() {
        // Both with the same wind, as far as the body goes.
        let (breath_in, breath_out) = (1.0, 3.0);
        for (name, art) in art::tests::all() {
            let hidden = art.body[art.fold];
            assert!(!hidden.contains(['o', 'K', 'P']), "{name}: {hidden}");
            let row = |up: usize, t| -> Vec<_> {
                let pixel = |px: usize| figure(px as f32, up as f32, t, art, Mood::Idle);
                (0..PORTRAIT.0).map(pixel).collect()
            };
            // Counted from the feet.
            let fold = art.body.len() - 1 - art.fold;
            for up in 0..art.body.len() - 1 {
                let before = if up < fold { up } else { up + 1 };
                assert_eq!(row(up, breath_out), row(before, breath_in), "{name} {up}");
            }
        }
    }

    #[test]
    fn a_waving_dragon_turns_its_face_and_its_snout_stays_pale() {
        let art = art::of(Species::Dragon, ArtForm::Evolved);
        let [skin, belly, eyes] = b"GCK".map(|key| art.color(key, false));
        let row = art.body.iter().position(|row| row.contains("CKKC"));
        let up = (art.body.len() - 1 - row.unwrap()) as f32;
        // Breathing in, so that every row is in its place.
        let at = |px: usize, mood| figure(px as f32, up, 0.2, art, mood);
        let mouth = |mood| {
            (0..16)
                .filter(|&px| at(px, mood) == eyes)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            (mouth(Mood::Idle), mouth(Mood::Waiting)),
            (vec![9, 10], vec![11, 12])
        );
        for px in mouth(Mood::Idle) {
            assert_eq!(at(px, Mood::Waiting), belly);
        }
        assert!((6..14).all(|px| at(px, Mood::Waiting) != skin));
    }

    #[test]
    fn the_dragon_shows_its_antlers_and_its_tail_awake_and_asleep() {
        let art = art::of(Species::Dragon, ArtForm::Evolved);
        let [antlers, tail] = b"TD".map(|key| art.color(key, false));
        for mood in [Mood::Idle, Mood::Waiting, Mood::Napping] {
            for step in 0..200 {
                let pixels = portrait(step as f32 * 0.13, art, mood);
                let columns = |color: Option<Rgb>, rows: std::ops::Range<usize>| {
                    let color = color.map(|c| c.map(|v| v as u8));
                    let found = rows.flat_map(|y| (0..PORTRAIT.0).map(move |x| (x, y)));
                    let found = found.filter(|(x, y)| pixels[y * PORTRAIT.0 + x] == color);
                    found.map(|(x, _)| x).collect::<Vec<_>>()
                };
                let is_nap = mood == Mood::Napping;
                let top = columns(antlers, if is_nap { 5..9 } else { 0..4 });
                let middle = if is_nap { 7 } else { 10 };
                let (left, right) = top.into_iter().partition::<Vec<_>, _>(|&x| x < middle);
                assert!(left.len() >= 4 && right.len() >= 4, "{mood:?} at {step}");
                // Apart from the mane, on the left when it sits and on the right when it lies.
                let tail = columns(tail, 4..16);
                let is_tail = |x: &usize| if is_nap { *x > 12 } else { *x < 3 };
                assert!(tail.iter().any(is_tail), "{mood:?} at {step}");
            }
        }
    }

    #[test]
    fn the_portrait_is_the_buddy_from_the_beach() {
        let (width, height) = PORTRAIT;
        for (name, art) in art::tests::all() {
            let moods = [Mood::Idle, Mood::Waiting, Mood::Napping];
            for (step, mood) in (0..200).flat_map(|step| moods.map(|mood| (step, mood))) {
                let t = step as f32 * 0.13;
                let scene = Scene {
                    mood,
                    ..Scene::default()
                };
                let beach = frame_in(art, 80, 24, t, &scene);
                for (i, pixel) in portrait(t, art, mood).iter().enumerate() {
                    // At this size it stands 16 columns in, with its feet in pixel row 44.
                    let (x, y) = (16 + i % width, 44 + 1 - height + i / width);
                    let cell = &beach[(x as u16, y as u16 / 2)];
                    let drawn = if y % 2 == 0 { cell.fg } else { cell.bg };
                    if *pixel == Some(nap::NAP_COLOR) {
                        assert_eq!(drawn, color(DARK), "{name} at {t}");
                    } else if let Some([r, g, b]) = *pixel {
                        assert_eq!(drawn, Color::Rgb(r, g, b), "{name} at {t}");
                    }
                }
                // Nothing sticks out of the canvas.
                for (px, up) in (-8..40).flat_map(|px| (0..40).map(move |up| (px, up))) {
                    let inside = (0..width as i32).contains(&px) && up < height as i32;
                    let drawn = figure(px as f32, up as f32, t, art, mood);
                    assert!(inside || drawn.is_none(), "{name} at {t}: {px} {up}");
                }
            }
        }
    }

    #[test]
    fn at_rest_a_species_looks_as_it_does_in_a_calm_moment() {
        for (name, art) in art::tests::all() {
            // One of the moments with hardly any wind, while it breathes in with open eyes.
            assert_eq!(still(art), portrait(39.5, art, Mood::Idle), "{name}");
        }
    }

    #[test]
    fn every_species_naps_lower_than_it_stands_and_with_closed_eyes() {
        for (name, art) in art::tests::all() {
            let highest = |mood| {
                let is_pet = |p: &Option<[u8; 3]>| p.is_some_and(|c| c != nap::NAP_COLOR);
                portrait(0.0, art, mood).iter().position(is_pet).unwrap() / PORTRAIT.0
            };
            assert!(highest(Mood::Napping) > highest(Mood::Idle), "{name}");
            // Closed eyes are a line, open ones are two rows high.
            let eyes = art.nap.iter().filter(|row| row.contains("KK"));
            let lids = art.nap.iter().filter(|row| row.contains("KKK"));
            assert_eq!((eyes.count(), lids.count()), (2, 1), "{name}");
        }
    }

    #[test]
    fn a_breath_in_a_nap_lifts_the_chest_and_not_what_sits_on_the_head() {
        for (name, art) in art::tests::all() {
            let size = |t| filled(&portrait(t, art, Mood::Napping)).len();
            let (low, high) = (
                moments().map(size).min().unwrap(),
                moments().map(size).max().unwrap(),
            );
            // One more row, which is wider than any tip.
            assert!(high - low >= 6, "{name}: {low} {high}");
        }
    }

    #[test]
    fn a_nap_moves_on_the_full_beach_and_stands_still_in_a_quiet_pane() {
        for (name, art) in art::tests::all() {
            let nap = |w, h, t| frame_in(art, w, h, t, &napping_scene());
            for (w, h) in [(40, 8), (80, 8), (40, 10)] {
                assert_ne!(nap(w, h, 0.0), frame_in(art, w, h, 0.0, &Scene::default()));
                // The lone wave comes later.
                for step in 1..34 {
                    let t = step as f32 / 2.0;
                    assert_eq!(nap(w, h, 0.0), nap(w, h, t), "{name} {w}x{h} at {t}");
                }
            }
            for (w, h) in [(80, 24), (100, 44)] {
                let seen: Vec<_> = [0.1, 1.6, 3.1].map(|t| find(&nap(w, h, t), DARK)).into();
                assert!(seen.iter().all(|z| !z.is_empty()));
                assert!(seen[0] == seen[1] && seen[2].len() < seen[1].len());
            }
        }
    }

    #[test]
    fn the_letters_of_a_nap_start_at_the_head_of_a_pet_of_the_users_own() {
        let pink = [255.0, 0.0, 200.0];
        for (w, h) in [(80, 8), (40, 8), (60, 10), (80, 24), (100, 44), (200, 60)] {
            let mut scene = with_level(false);
            let size = room(Rect::new(0, 0, w, h));
            let picture = shrunk(&nap::tests::dragon(), (192, 208), size);
            let idle = own_frame(&picture, w, h, &scene);
            scene.mood = Mood::Napping;
            let nap = own_frame(&picture, w, h, &scene);
            // The level is written in the same color.
            let mut drawn = find(&nap, DARK);
            let written = find(&idle, DARK);
            drawn.retain(|p| !written.contains(p));
            let (scale, _) = stance(f32::from(w), pixels(drawn_area(w, h)).1);
            let scale = scale as i32;
            // The small one is there, and on the full beach the other one too.
            assert!(drawn.len() as i32 >= 10 * scale * scale, "{w}x{h}");
            assert!(
                h < 24 || drawn.len() as i32 == 23 * scale * scale,
                "{w}x{h}"
            );
            let (left, top) = own_corner(
                &picture,
                f32::from(w),
                pixels(drawn_area(w, h)).1,
                is_quiet(Rect::new(0, 0, w, h)),
            );
            let above = i32::from(h * 2) - pixels(drawn_area(w, h)).1 as i32;
            let part = |at: usize, whole: usize, size: usize| (at * size) as i32 / whole as i32;
            let [head_left, head_top, head_right, _] = nap::tests::HEAD;
            let head_left = left as i32 + part(head_left, 192, picture.width);
            let head_right = left as i32 + part(head_right, 192, picture.width);
            let head_top = above + top as i32 + part(head_top, 208, picture.height);
            let lowest = drawn.iter().map(|p| i32::from(p.1)).max().unwrap();
            let small = drawn.iter().filter(|p| i32::from(p.1) > lowest - 4 * scale);
            let columns = || small.clone().map(|p| i32::from(p.0));
            let (first, last) = (columns().min().unwrap(), columns().max().unwrap());
            let apart = (first - head_right).max(head_left - last);
            assert!(apart <= 3 * scale, "{w}x{h}: {apart} columns from the head");
            assert!(
                (lowest - head_top).abs() <= 3 * scale,
                "{w}x{h}: {lowest} {head_top}"
            );
            // Nothing but a bit of a feeler or a wing is hidden.
            let before = find(&idle, pink);
            let hidden = before.iter().filter(|p| drawn.contains(p)).count();
            assert_eq!(find(&nap, pink).len(), before.len() - hidden, "{w}x{h}");
            assert!(hidden <= 3 * (scale * scale) as usize, "{w}x{h}: {hidden}");
            // The level stays readable.
            for y in 0..h {
                assert_eq!(row(&nap, y), row(&idle, y), "{w}x{h}");
            }
        }
    }

    #[test]
    fn a_translucent_pet_of_the_users_own_gets_its_letters_in_every_size() {
        for (w, h) in [(80, 8), (40, 8), (60, 10), (80, 24), (100, 44)] {
            for alpha in [127, 16] {
                let mut faint = nap::tests::dragon();
                for pixel in &mut faint {
                    pixel[3] = pixel[3].min(alpha);
                }
                let size = room(Rect::new(0, 0, w, h));
                let picture = shrunk(&faint, (192, 208), size);
                let nap = own_frame(&picture, w, h, &napping_scene());
                // The small one at least.
                assert!(find(&nap, DARK).len() >= 10, "{w}x{h}, alpha {alpha}");
            }
        }
    }

    #[test]
    fn a_pet_of_the_users_own_has_a_room_that_nothing_else_needs() {
        const PINK: [u8; 4] = [255, 0, 200, 255];
        let pink = [255.0, 0.0, 200.0];
        for (w, h, expected) in [
            (80, 8, (24, 16)),
            (80, 10, (24, 20)),
            (40, 8, (24, 16)),
            // Panes on both sides of the full beach.
            (79, 24, (24, 20)),
            (80, 23, (24, 20)),
            (80, 24, (24, 26)),
            (200, 60, (48, 52)),
            (80, 200, (48, 52)),
            (27, 10, (20, 20)),
            (12, 6, (12, 12)),
            (1, 1, (1, 2)),
        ] {
            let area = Rect::new(0, 0, w, h);
            assert_eq!(room(area), expected, "{w}x{h}");
            let picture = block(w, h, PINK);
            let mut scene = with_level(false);
            scene.bottles = bottles(if w < 40 { 0 } else { 9 }, None).bottles;
            let buf = own_frame(&picture, w, h, &scene);
            // Every pixel is there, so nothing covers it and nothing sticks out.
            let shown = find(&buf, pink);
            assert_eq!(shown.len(), expected.0 * expected.1, "{w}x{h}");
            if is_quiet(area) {
                assert_eq!(shown.iter().map(|p| p.1).max(), Some(h * 2 - 1));
            }
        }
        for (w, h) in [(0, 0), (0, 8), (40, 0)] {
            own_frame(&block(w, h, PINK), w, h, &with_level(true));
        }
    }
}
