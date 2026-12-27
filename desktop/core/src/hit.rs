//! Which points of the window take the mouse. Transparent parts let clicks through to the app behind.
//!
//! The page reports where it drew the pet and its bubble, badge and lines, in CSS pixels. The app reads the cursor
//! about 30 times a second and asks this module whether it is over one of them. Over the pet, only pixels whose alpha
//! is above `VISIBLE` count, the same threshold as in the CLI.

use std::time::Duration;

use serde::Deserialize;

use crate::stream::Image;

/// Alpha above which a pixel of the pet takes the mouse. `pet::VISIBLE` in the CLI.
pub const VISIBLE: u8 = 16;
/// How often the cursor is read near the window, and farther away.
pub const NEAR: Duration = Duration::from_millis(33);
pub const FAR: Duration = Duration::from_millis(250);
/// While the pet is dragged, and the window follows the cursor.
pub const DRAGGING: Duration = Duration::from_millis(16);
/// How far from the window the cursor is still near, in CSS pixels.
pub const NEARBY: f64 = 64.0;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    fn contains(&self, (x, y): (f64, f64)) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    fn is_usable(&self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|n| n.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// What the page drew, in CSS pixels from the top left of the window.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Layout {
    /// The size the window should have.
    pub width: f64,
    pub height: f64,
    /// Where the picture of the pet is, if one is drawn.
    pub pet: Option<Rect>,
    /// The bubble, the badge and lines of text: they take the mouse as a whole.
    pub rects: Vec<Rect>,
}

impl Layout {
    /// The same in units that are smaller by this factor.
    pub fn times(&self, factor: f64) -> Self {
        let times = |rect: &Rect| Rect {
            x: rect.x * factor,
            y: rect.y * factor,
            width: rect.width * factor,
            height: rect.height * factor,
        };
        Self {
            width: self.width * factor,
            height: self.height * factor,
            pet: self.pet.as_ref().map(times),
            rects: self.rects.iter().map(times).collect(),
        }
    }
}

/// Whether the point takes the mouse. `image` is the picture drawn into `layout.pet`.
pub fn hits(layout: &Layout, image: Option<&Image>, point: (f64, f64)) -> bool {
    if layout
        .rects
        .iter()
        .any(|rect| rect.is_usable() && rect.contains(point))
    {
        return true;
    }
    let (Some(pet), Some(image)) = (layout.pet, image) else {
        return false;
    };
    if !pet.is_usable() || !pet.contains(point) {
        return false;
    }
    let column = ((point.0 - pet.x) / pet.width * f64::from(image.width)) as usize;
    let row = ((point.1 - pet.y) / pet.height * f64::from(image.height)) as usize;
    let (column, row) = (
        column.min(image.width as usize - 1),
        row.min(image.height as usize - 1),
    );
    image
        .alpha
        .get(row * image.width as usize + column)
        .is_some_and(|&alpha| alpha > VISIBLE)
}

/// How long to wait before the cursor is read again.
pub fn interval(layout: &Layout, point: (f64, f64)) -> Duration {
    let dx = (-point.0).max(point.0 - layout.width).max(0.0);
    let dy = (-point.1).max(point.1 - layout.height).max(0.0);
    if dx.max(dy) > NEARBY { FAR } else { NEAR }
}

/// Whether the window lets the mouse through, decided anew for each reading. While a button is held, from a press on
/// the pet until it is released, also during a drag, it never does.
pub fn lets_through(is_held: bool, is_hit: bool) -> bool {
    !is_held && !is_hit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4 by 2 pixels, of which only the second of the top row and the last of the bottom one are drawn.
    fn image() -> Image {
        let alpha = vec![0, 255, VISIBLE, 0, 0, 0, 0, VISIBLE + 1];
        Image {
            width: 4,
            height: 2,
            pixels: String::new(),
            alpha,
        }
    }

    fn layout() -> Layout {
        Layout {
            width: 100.0,
            height: 60.0,
            // Drawn 10 times as large, at (20, 30).
            pet: Some(Rect {
                x: 20.0,
                y: 30.0,
                width: 40.0,
                height: 20.0,
            }),
            rects: vec![Rect {
                x: 70.0,
                y: 0.0,
                width: 20.0,
                height: 10.0,
            }],
        }
    }

    #[test]
    fn only_drawn_pixels_and_the_rects_take_the_mouse() {
        let (layout, image) = (layout(), image());
        let hit = |x, y| hits(&layout, Some(&image), (x, y));
        assert!(hit(35.0, 35.0));
        assert!(hit(30.0, 30.0));
        assert!(!hit(29.9, 30.0));
        // Exactly the threshold is not enough.
        assert!(!hit(45.0, 35.0));
        assert!(hit(59.9, 49.9));
        assert!(!hit(60.0, 49.9));
        assert!(!hit(20.0, 45.0));
        // The badge, as a whole.
        assert!(hit(70.0, 0.0));
        assert!(hit(89.0, 9.0));
        assert!(!hit(90.0, 9.0));
        // Nothing drawn, nothing taken, but the rects still are.
        assert!(!hits(&layout, None, (35.0, 35.0)));
        assert!(hits(&layout, None, (75.0, 5.0)));
    }

    #[test]
    fn a_layout_in_other_units_takes_the_same_places() {
        let (layout, image) = (layout(), image());
        let larger = layout.times(1.5);
        assert_eq!((larger.width, larger.height), (150.0, 90.0));
        for x in 0..100 {
            for y in 0..60 {
                let (x, y) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                assert_eq!(
                    hits(&larger, Some(&image), (x * 1.5, y * 1.5)),
                    hits(&layout, Some(&image), (x, y)),
                    "{x} {y}"
                );
            }
        }
    }

    #[test]
    fn a_layout_that_makes_no_sense_takes_nothing() {
        let image = image();
        let broken = |pet: Rect| Layout {
            pet: Some(pet),
            ..Layout::default()
        };
        for pet in [
            Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 10.0,
            },
            Rect {
                x: f64::NAN,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            Rect {
                x: 0.0,
                y: 0.0,
                width: f64::INFINITY,
                height: 10.0,
            },
        ] {
            assert!(!hits(&broken(pet), Some(&image), (1.0, 1.0)), "{pet:?}");
        }
    }

    #[test]
    fn the_cursor_is_read_less_often_far_from_the_window() {
        let layout = layout();
        assert_eq!(interval(&layout, (50.0, 30.0)), NEAR);
        assert_eq!(interval(&layout, (-64.0, 30.0)), NEAR);
        assert_eq!(interval(&layout, (-64.5, 30.0)), FAR);
        assert_eq!(interval(&layout, (50.0, 60.0 + 65.0)), FAR);
    }

    #[test]
    fn a_held_button_keeps_the_mouse() {
        assert!(lets_through(false, false));
        assert!(!lets_through(false, true));
        assert!(!lets_through(true, false));
    }
}
