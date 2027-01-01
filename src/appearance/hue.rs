//! The color of the effects around a pet of the user's own, from its picture alone.

use crate::companion::form::{self, Color};
use crate::companion::species::Species;

use super::alpha::is_visible;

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
        if is_visible(a) && high - low >= STRONG {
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
}
