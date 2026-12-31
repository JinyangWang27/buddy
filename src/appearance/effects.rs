//! Whether this device draws effects around the pet, and the color of those around a pet of the user's own. How strong
//! they are follows from the form, see `companion::form`.

use std::io;

use serde_json::{Map, Value, json};

use crate::companion::form::{self, Color};
use crate::companion::species::Species;
use crate::store::Store;

use super::alpha::VISIBLE;

/// What `form.json` says. It holds for whatever is drawn, so `buddy look` keeps it apart from the look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Switch {
    pub is_on: bool,
}

impl Default for Switch {
    /// Without a file.
    fn default() -> Self {
        Self { is_on: true }
    }
}

impl Switch {
    /// Fails with one line that says why the file does not count.
    pub fn of(store: &Store) -> Result<Self, String> {
        let not_used = |why: &str| format!("form.json not used: {why}");
        match store.form() {
            Ok(Some(text)) => Self::parse(&text)
                .ok_or_else(|| not_used("it is damaged, or a newer version of Buddy wrote it")),
            Ok(None) => Ok(Self::default()),
            // The whole data directory is out of reach then, and one line about that is enough.
            Err(_) if store.is_away() => Ok(Self::default()),
            Err(e) => Err(not_used(&e.to_string())),
        }
    }

    /// `None` if it makes no sense. A field that is not there is one without a choice.
    fn parse(text: &[u8]) -> Option<Self> {
        let fields: Map<String, Value> = serde_json::from_slice(text).ok()?;
        let is_on = fields.get("effects").map_or(Some(true), Value::as_bool)?;
        Some(Self { is_on })
    }

    /// Keeps it. If that is how it is without a file, there is none.
    pub(super) fn keep(self, store: &Store) -> io::Result<()> {
        match self.is_on {
            true => store.forget_form(),
            false => store.set_form(json!({"effects": false}).to_string().as_bytes()),
        }
    }

    /// Takes over what the file says now, for an open view. While it cannot be read, everything stays as it was: it may
    /// be back soon, for example on a disk that is away.
    pub fn follow(&mut self, store: &Store) {
        if let Ok(file) = store.form() {
            *self = file
                .map_or(Some(Self::default()), |text| Self::parse(&text))
                .unwrap_or_default();
        }
    }
}

/// How far the largest and the smallest part of a color have to be apart for a strong hue.
const STRONG: u8 = 48;
/// Parts of the circle of hues. Three neighbors count together, so that a border between two divides no hue.
const PARTS: usize = 36;
/// The smallest and the largest part of a color for effects. It is bright enough at night and strong enough at noon.
const RANGE: (f32, f32) = (56.0, 246.0);

/// The color of the effects around a picture in red, green, blue and alpha: its most common strong hue, always as
/// bright and as strong. A picture without any, gray or black, gets the white of the glint.
pub(super) fn color_of(picture: &[u8]) -> Color {
    let mut parts = [(0_u64, [0_u64; 3]); PARTS];
    for &[r, g, b, a] in picture.as_chunks::<4>().0 {
        let color = [r, g, b];
        let (low, high) = ends(color);
        if a >= VISIBLE && high - low >= STRONG {
            let (count, sums) = &mut parts[(hue(color) * PARTS as f32) as usize % PARTS];
            *count += 1;
            for (sum, value) in sums.iter_mut().zip(color) {
                *sum += u64::from(value);
            }
        }
    }
    let around = |i: usize| [PARTS - 1, 0, 1].map(|by| parts[(i + by) % PARTS]);
    let count = |i: usize| around(i).iter().map(|(count, _)| count).sum::<u64>();
    // Of several that are as common, the first one, so that it is always the same.
    let most = (0..PARTS)
        .rev()
        .max_by_key(|&i| count(i))
        .unwrap_or_default();
    if count(most) == 0 {
        return form::color(Species::Glint);
    }
    let sum = |part: usize| around(most).iter().map(|(_, sums)| sums[part]).sum::<u64>();
    let average = [0, 1, 2].map(|part| (sum(part) / count(most)) as f32);
    let low = average.iter().copied().fold(f32::MAX, f32::min);
    let high = average.iter().copied().fold(f32::MIN, f32::max);
    // Moving the ends keeps the hue.
    let stretch = (RANGE.1 - RANGE.0) / (high - low).max(1.0);
    average.map(|value| (RANGE.0 + (value - low) * stretch).round() as u8)
}

fn ends(color: Color) -> (u8, u8) {
    let [r, g, b] = color;
    (r.min(g).min(b), r.max(g).max(b))
}

/// Where a color that is not gray is on the circle of hues, from 0 to 1. Red is at the start, then come green and blue.
fn hue(color: Color) -> f32 {
    let (low, high) = ends(color);
    let [r, g, b] = color.map(f32::from);
    let by = |a: f32, b: f32| (a - b) / f32::from(high - low);
    let sixth = match high {
        _ if high == color[0] => by(g, b).rem_euclid(6.0),
        _ if high == color[1] => 2.0 + by(b, r),
        _ => 4.0 + by(r, g),
    };
    sixth / 6.0
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    /// A picture of pixels in these colors, each this many times.
    fn picture(colors: &[([u8; 4], usize)]) -> Vec<u8> {
        let pixels = colors
            .iter()
            .flat_map(|(color, count)| color.repeat(*count));
        pixels.collect()
    }

    #[test]
    fn the_color_is_the_most_common_strong_hue() {
        const BLACK: [u8; 4] = [20, 20, 24, 255];
        const PINK: [u8; 4] = [250, 90, 170, 255];
        let blue = picture(&[
            (BLACK, 90),
            ([40, 60, 150, 255], 20),
            ([60, 90, 210, 255], 20),
            (PINK, 30),
            // What cannot be seen does not count.
            ([255, 200, 0, 15], 200),
        ]);
        let of_blue = color_of(&blue);
        assert!(
            of_blue[2] > of_blue[1] && of_blue[1] > of_blue[0],
            "{of_blue:?}"
        );
        assert_eq!(color_of(&blue), of_blue);
        // The order of the pixels plays no part.
        let mut turned = blue.as_chunks::<4>().0.to_vec();
        turned.reverse();
        assert_eq!(color_of(turned.as_flattened()), of_blue);

        let clearly = |a: Color, b: Color| {
            let apart = |(a, b): (u8, u8)| u32::from(a.abs_diff(b));
            a.into_iter().zip(b).map(apart).sum::<u32>() > 100
        };
        let pets = [
            PINK,
            [200, 40, 30, 255],
            [220, 140, 20, 255],
            [90, 160, 60, 255],
            [60, 90, 210, 255],
        ];
        let colors = pets.map(|color| color_of(&picture(&[(BLACK, 90), (color, 20)])));
        for (i, a) in colors.iter().enumerate() {
            assert!(
                colors[i + 1..].iter().all(|&b| clearly(*a, b)),
                "{colors:?}"
            );
        }
        // Reds on both sides of where the circle of hues begins are one hue.
        let reds = [
            ([220, 30, 40, 255], 20),
            ([220, 40, 30, 255], 20),
            ([40, 200, 40, 255], 30),
        ];
        assert_eq!(color_of(&picture(&reds)), [246, 56, 56]);
        for gray in [
            BLACK,
            [128, 128, 128, 255],
            [250, 250, 240, 255],
            [255, 0, 0, 0],
        ] {
            assert_eq!(
                color_of(&picture(&[(gray, 9)])),
                form::color(Species::Glint)
            );
        }
        assert_eq!(color_of(&[]), form::color(Species::Glint));
    }

    #[test]
    fn a_file_that_makes_no_sense_counts_as_not_there() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let on = Switch::default();
        let mut open = on;
        assert!(on.is_on && Switch::of(&store) == Ok(on));
        for (text, is_on) in [
            (r#"{"effects":false}"#, Some(false)),
            // As a version may write it that lets a form be chosen.
            (r#"{"form":"evolved","effects":false}"#, Some(false)),
            (r#"{"form":"evolved"}"#, Some(true)),
            (r#"{"effects":true}"#, Some(true)),
            (r#"{"effects":"off"}"#, None),
            (r#"{"effects":null}"#, None),
            ("[false]", None),
            ("{", None),
            ("", None),
        ] {
            // Before each, they are off.
            Switch { is_on: false }.keep(&store).unwrap();
            open.follow(&store);
            assert!(!open.is_on);
            store.set_form(text.as_bytes()).unwrap();
            open.follow(&store);
            assert_eq!(open.is_on, is_on.unwrap_or(true), "{text}");
            match is_on {
                Some(is_on) => assert_eq!(Switch::of(&store), Ok(Switch { is_on }), "{text}"),
                None => assert_eq!(
                    Switch::of(&store).unwrap_err(),
                    "form.json not used: it is damaged, or a newer version of Buddy wrote it",
                    "{text}"
                ),
            }
        }
        // An open view keeps what it has while nobody can tell.
        let file = dir.path().join("home/form.json");
        Switch { is_on: false }.keep(&store).unwrap();
        open.follow(&store);
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        open.follow(&store);
        assert!(!open.is_on);
        assert_eq!(
            Switch::of(&store).unwrap_err(),
            "form.json not used: it is a link or no file"
        );
        fs::remove_dir(&file).unwrap();
        open.follow(&store);
        assert!(open.is_on);
    }
}
