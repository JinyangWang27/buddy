//! The pet as an icon for the bar of the menu: all of it at rest, as large as the bar has room for.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::stream::Image;

/// How large the icon is in pixels. Each system has its own.
#[derive(Clone, Copy, Debug)]
pub struct Size {
    /// Of the square icon.
    pub side: u32,
    /// Of the square in its middle that the pet may fill.
    pub room: u32,
}

/// A square of pixels with four bytes each, red, green, blue and alpha, row by row from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub side: u32,
    pub pixels: Vec<u8>,
}

/// Fainter pixels do not count for the size of the pet, as in the CLI.
const VISIBLE: u8 = 16;
/// A whole factor keeps the pixels of pixel art square and equal. It is taken if the pet then still fills this much of
/// its room.
const FILLS: f64 = 0.75;

/// `None` if the image shows nothing.
pub fn icon(image: &Image, size: Size) -> Option<Icon> {
    let source = STANDARD.decode(&image.pixels).ok()?;
    let source = source.as_chunks::<4>().0;
    let width = image.width as usize;
    let visible = || (0..source.len()).filter(|&i| source[i][3] >= VISIBLE);
    let (left, right) = ends(visible().map(|i| i % width))?;
    let (top, bottom) = ends(visible().map(|i| i / width))?;

    let (wide, high) = (right - left, bottom - top);
    let exact = f64::from(size.room) / wide.max(high) as f64;
    let whole = exact.floor();
    let factor = if whole >= exact * FILLS { whole } else { exact };
    let scaled = |side: usize| ((side as f64 * factor).round() as usize).max(1);
    let (columns, rows) = (shares(wide, scaled(wide)), shares(high, scaled(high)));

    let side = size.side as usize;
    // Even, so that a species is still sharp where the bar shows the icon at half its size.
    let margin = |drawn: usize| side.saturating_sub(drawn) / 4 * 2;
    let (x, y) = (margin(columns.len()), margin(rows.len()));
    let mut pixels = vec![0; side * side * 4];
    for (row, line) in rows.iter().zip(pixels.chunks_exact_mut(side * 4).skip(y)) {
        for (column, pixel) in columns
            .iter()
            .zip(line.as_chunks_mut::<4>().0[x..].iter_mut())
        {
            *pixel = average(row, column, |x, y| source[(top + y) * width + left + x]);
        }
    }
    Some(Icon {
        side: size.side,
        pixels,
    })
}

/// The first of some places and the one behind the last.
fn ends(places: impl Iterator<Item = usize>) -> Option<(usize, usize)> {
    places.fold(None, |ends, at| {
        let (first, end) = ends.unwrap_or((at, at + 1));
        Some((first.min(at), end.max(at + 1)))
    })
}

/// For each new pixel along one side, the old ones it covers and how much of each.
fn shares(from: usize, to: usize) -> Vec<Vec<(usize, f64)>> {
    // In steps of 1/to of an old pixel, everything is a whole number.
    let share = |new: usize| {
        let (start, end) = (new * from, (new + 1) * from);
        (start / to..end.div_ceil(to))
            .map(|old| (old, (end.min((old + 1) * to) - start.max(old * to)) as f64))
            .collect()
    };
    (0..to).map(share).collect()
}

/// The average of the area that a new pixel covers. Colors count by their alpha, so that nothing of what is hidden
/// under transparent pixels bleeds into the edges.
fn average(
    row: &[(usize, f64)],
    column: &[(usize, f64)],
    at: impl Fn(usize, usize) -> [u8; 4],
) -> [u8; 4] {
    let (mut sum, mut alphas, mut area) = ([0.0; 3], 0.0, 0.0);
    for &(y, tall) in row {
        for &(x, wide) in column {
            let [red, green, blue, alpha] = at(x, y).map(f64::from);
            area += tall * wide;
            alphas += alpha * tall * wide;
            for (sum, value) in sum.iter_mut().zip([red, green, blue]) {
                *sum += value * alpha * tall * wide;
            }
        }
    }
    if alphas == 0.0 {
        return [0; 4];
    }
    let [red, green, blue] = sum.map(|sum| (sum / alphas).round() as u8);
    [red, green, blue, (alphas / area).round() as u8]
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: Size = Size { side: 44, room: 40 };

    fn image(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Image {
        let pixels = (0..width * height).flat_map(|i| pixel(i % width, i / width));
        let pixels: Vec<u8> = pixels.collect();
        Image {
            width,
            height,
            alpha: pixels.as_chunks::<4>().0.iter().map(|p| p[3]).collect(),
            pixels: STANDARD.encode(&pixels),
        }
    }

    /// Where the icon shows something: left, top, right and bottom.
    fn bounds(icon: &Icon) -> (usize, usize, usize, usize) {
        let side = icon.side as usize;
        assert_eq!(icon.pixels.len(), side * side * 4);
        let shown = || (0..side * side).filter(|i| icon.pixels[i * 4 + 3] > 0);
        let (left, right) = ends(shown().map(|i| i % side)).unwrap();
        let (top, bottom) = ends(shown().map(|i| i / side)).unwrap();
        (left, top, right, bottom)
    }

    /// Like a frame of a species: 16 by 16 pixels in the lower left of 20 by 16, each with another color.
    fn species() -> Image {
        image(20, 16, |x, y| {
            [x as u8 * 10, y as u8 * 10, 7, if x < 16 { 255 } else { 0 }]
        })
    }

    #[test]
    fn a_species_keeps_square_pixels_and_stands_in_the_middle() {
        for (size, factor, bounds) in [
            (BAR, 2, (6, 6, 38, 38)),
            (Size { side: 32, room: 32 }, 2, (0, 0, 32, 32)),
            (Size { side: 64, room: 64 }, 4, (0, 0, 64, 64)),
        ] {
            let icon = icon(&species(), size).unwrap();
            assert_eq!(self::bounds(&icon), bounds);
            for (i, pixel) in icon.pixels.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (i % icon.side as usize, i / icon.side as usize);
                if (bounds.0..bounds.2).contains(&x) && (bounds.1..bounds.3).contains(&y) {
                    let (x, y) = ((x - bounds.0) / factor, (y - bounds.1) / factor);
                    assert_eq!(*pixel, [x as u8 * 10, y as u8 * 10, 7, 255]);
                }
            }
        }
    }

    #[test]
    fn a_species_of_any_height_stays_sharp_at_half_the_size() {
        // Some species leave the first row empty.
        for high in 11..=16 {
            let species = image(20, 16, |x, y| {
                let is_pet = x < 16 && y >= 16 - high;
                [x as u8 * 10, y as u8 * 10, 7, if is_pet { 255 } else { 0 }]
            });
            for size in [BAR, Size { side: 32, room: 32 }] {
                let icon = icon(&species, size).unwrap();
                let pixels = icon.pixels.as_chunks::<4>().0;
                for (i, pixel) in pixels.iter().enumerate() {
                    let (x, y) = (i % icon.side as usize, i / icon.side as usize);
                    let corner = y / 2 * 2 * icon.side as usize + x / 2 * 2;
                    assert_eq!(*pixel, pixels[corner], "{high} {size:?}");
                }
            }
        }
    }

    #[test]
    fn a_pet_of_any_size_fills_its_room_without_its_margin() {
        // The size of the picture, the pet in it, and how large that gets.
        for (size, pet, drawn) in [
            ((192, 208), (192, 208), (37, 40)),
            ((192, 208), (150, 75), (40, 20)),
            ((192, 208), (2, 208), (1, 40)),
            // Twice as large would be too much, and as it is too small.
            ((30, 40), (22, 11), (40, 20)),
            ((1, 1), (1, 1), (40, 40)),
        ] {
            let image = image(size.0, size.1, |x, y| {
                let is_pet = x >= size.0 - pet.0 && y >= size.1 - pet.1;
                // What cannot be seen does not count.
                [9, 9, 9, if is_pet { 255 } else { VISIBLE - 1 }]
            });
            let icon = icon(&image, BAR).unwrap();
            let (left, top, right, bottom) = bounds(&icon);
            assert_eq!((right - left, bottom - top), drawn, "{size:?} {pet:?}");
            let is_centered = |start: usize, end: usize| start.abs_diff(44 - end) <= 3;
            assert!(is_centered(left, right) && is_centered(top, bottom));
        }
    }

    #[test]
    fn what_is_hidden_does_not_color_the_edges() {
        let image = image(160, 160, |x, y| match (x + y) % 2 {
            0 => [200, 100, 50, 255],
            _ => [0, 255, 0, 0],
        });
        let icon = icon(&image, BAR).unwrap();
        let shown = icon.pixels.as_chunks::<4>().0.iter().filter(|p| p[3] > 0);
        for pixel in shown {
            assert_eq!(*pixel, [200, 100, 50, 128]);
        }
    }

    #[test]
    fn an_image_that_shows_nothing_gives_no_icon() {
        assert_eq!(icon(&image(20, 16, |_, _| [255, 0, 0, 0]), BAR), None);
    }
}
