//! Where the marks around the pet stand: the star of an evolution that is ready, and the number of sessions.
//!
//! They stand at the upper corners of a usual look of a species, which leaves the last columns of its picture free for
//! a raised arm. An infant is smaller than that, and the marks would stand far from it. So they move in, by as much as
//! the pet at rest is smaller. They never move out, as for a look that is larger.
//!
//! This is only for a species. What a usual look of a pet of the user's own is, nobody can say: its pictures may have
//! any shape, and other poses may fill what is empty at rest.

use serde::Serialize;

use crate::alpha::is_visible;
use crate::stream::Image;

/// The part of the picture's width that a usual look fills, from the left: 16 of 20 columns.
const USUAL: (u32, u32) = (4, 5);

/// How far the marks move in from their usual places, in pixels of the picture.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Inset {
    /// Of the star, to the right.
    pub left: u32,
    /// Of both, down.
    pub top: u32,
    /// Of the number, to the left.
    pub right: u32,
}

/// For a species that looks like this at rest. A picture that shows nothing moves nothing.
pub fn inset(still: &Image) -> Inset {
    let width = still.width as usize;
    let visible = || (0..still.alpha.len()).filter(|&i| is_visible(still.alpha[i]));
    let columns = || visible().map(|i| (i % width) as u32);
    let (Some(left), Some(last), Some(first)) =
        (columns().min(), columns().max(), visible().next())
    else {
        return Inset::default();
    };
    Inset {
        left,
        top: (first / width) as u32,
        right: (still.width * USUAL.0 / USUAL.1).saturating_sub(last + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of 20 by 16 pixels with these columns and rows filled, each from the first to the one behind the last.
    /// The others are just too faint to count.
    fn still(columns: (u32, u32), rows: (u32, u32), alpha: u8) -> Image {
        let is_in = |at: u32, (start, end): (u32, u32)| (start..end).contains(&at);
        let alpha: Vec<_> = (0..320)
            .map(|i| is_in(i % 20, columns) && is_in(i / 20, rows))
            .map(|is_filled| if is_filled { alpha } else { 15 })
            .collect();
        Image {
            width: 20,
            height: 16,
            pixels: String::new(),
            alpha,
        }
    }

    #[test]
    fn the_marks_move_in_by_as_much_as_the_pet_is_smaller_and_never_out() {
        let of = |columns, rows| {
            let Inset { left, top, right } = inset(&still(columns, rows, 255));
            (left, top, right)
        };
        assert_eq!(of((0, 16), (0, 16)), (0, 0, 0));
        assert_eq!(of((3, 13), (6, 16)), (3, 6, 3));
        // A tail to the right of the usual look.
        assert_eq!(of((0, 19), (0, 16)), (0, 0, 0));
        // What is too faint to count as drawn moves nothing, and the faintest that counts does.
        assert_eq!(inset(&still((3, 13), (6, 16), 15)), Inset::default());
        assert_ne!(inset(&still((3, 13), (6, 16), 16)), Inset::default());
    }
}
