//! Which points of the window take the mouse. Transparent parts let clicks through to the app behind.
//!
//! The page reports where it drew the pet and its bubble, badge and lines, in CSS pixels. The app reads the cursor
//! about 30 times a second and asks this module whether it is over one of them. Over the pet, only pixels whose alpha
//! is above `VISIBLE` count, the same threshold as in the CLI.

use std::time::Duration;

use serde::Deserialize;

use crate::stream::Image;

/// Alpha above which a pixel of the pet takes the mouse. `appearance::alpha::VISIBLE` in the CLI.
pub const VISIBLE: u8 = 16;
/// The largest picture on the screen that `region` looks at, in pixels, whatever the page says.
const LARGEST: f64 = 4096.0;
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
    /// How wide and high the pet may become where it stands, while the user gives it another size.
    pub room: Option<(f64, f64)>,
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
            room: self
                .room
                .map(|(width, height)| (width * factor, height * factor)),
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

/// The points that take the mouse as whole pixels, for a system that lets the mouse through by itself once it knows
/// them: left, top, width and height of areas that may overlap. A pixel counts if `hits` holds anywhere in it.
pub fn region(layout: &Layout, image: Option<&Image>) -> Vec<[i32; 4]> {
    let outwards = |rect: &Rect| {
        let (x, y) = (rect.x.floor(), rect.y.floor());
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        let (width, height) = (right.ceil() - x, bottom.ceil() - y);
        [x as i32, y as i32, width as i32, height as i32]
    };
    let mut region: Vec<_> = layout
        .rects
        .iter()
        .filter(|rect| rect.is_usable())
        .map(outwards)
        .collect();
    let is_sane = |pet: &Rect| pet.is_usable() && pet.width.max(pet.height) <= LARGEST;
    let (Some(pet), Some(image)) = (layout.pet.filter(is_sane), image) else {
        return region;
    };
    let (columns, rows) = (image.width as usize, image.height as usize);
    // The pixels of the picture under a pixel of the window, or none beside the picture.
    let under = |at: i32, start: f64, size: f64, count: usize| {
        let place = |edge: f64| (edge - start) / size * count as f64;
        let first = place(f64::from(at)).floor().max(0.0) as usize;
        let last = place(f64::from(at) + 1.0).ceil().max(0.0) as usize;
        first.min(count)..last.min(count)
    };
    let [left, top, width, height] = outwards(&pet);
    // The runs of the row above, which grow downwards as long as the next row has the same.
    let mut above: Vec<[i32; 4]> = Vec::new();
    for y in top..top.saturating_add(height) {
        let rows = under(y, pet.y, pet.height, rows);
        let is_drawn = |x: i32| {
            let columns_under = under(x, pet.x, pet.width, columns);
            rows.clone().any(|row| {
                let row = &image.alpha[row * columns..];
                columns_under.clone().any(|column| row[column] > VISIBLE)
            })
        };
        let mut runs: Vec<[i32; 4]> = Vec::new();
        for x in (left..left.saturating_add(width)).filter(|x| is_drawn(*x)) {
            match runs.last_mut() {
                Some(run) if run[0] + run[2] == x => run[2] += 1,
                _ => runs.push([x, y, 1, 1]),
            }
        }
        let is_same = runs.len() == above.len()
            && runs
                .iter()
                .zip(&above)
                .all(|(a, b)| (a[0], a[2]) == (b[0], b[2]));
        if is_same {
            above.iter_mut().for_each(|run| run[3] += 1);
        } else {
            region.append(&mut above);
            above = runs;
        }
    }
    region.append(&mut above);
    region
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

/// Whether the cursor counts as over the pet, decided anew for each reading. That opens and closes the bubble. While the
/// button is held, it stays as it was. A fast hand leaves the pet before the page has told of the drag, and if the
/// bubble closed then, the pet could jump by the height of it.
pub fn stays_over(is_held: bool, was_over: bool, is_hit: bool) -> bool {
    if is_held { was_over } else { is_hit }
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
            room: None,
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
    fn the_region_holds_every_point_that_is_hit_and_no_pixel_without_one() {
        // Also drawn at places and sizes that are no whole pixels, and smaller than the picture.
        for (x, y, width, height) in [
            (20.0, 30.0, 40.0, 20.0),
            (20.25, 30.5, 33.3, 17.7),
            (5.0, 5.0, 3.0, 1.5),
            (-4.5, -3.0, 40.0, 20.0),
        ] {
            let layout = Layout {
                pet: Some(Rect {
                    x,
                    y,
                    width,
                    height,
                }),
                ..layout()
            };
            let image = image();
            let region = region(&layout, Some(&image));
            for (px, py) in (-6..100).flat_map(|px| (-6..60).map(move |py| (px, py))) {
                let is_in = region
                    .iter()
                    .any(|[x, y, w, h]| (*x..x + w).contains(&px) && (*y..y + h).contains(&py));
                // Sixteen points on each side of the pixel are close enough to find a part that is drawn.
                let point = |n: i32, at: i32| f64::from(at) + (f64::from(n) + 0.5) / 16.0;
                let is_hit = (0..256).any(|n| {
                    let point = (point(n % 16, px), point(n / 16, py));
                    hits(&layout, Some(&image), point)
                });
                assert_eq!(is_in, is_hit, "{px} {py} of {:?}", layout.pet);
            }
        }
    }

    #[test]
    fn what_is_drawn_around_the_pet_lets_the_mouse_through() {
        use crate::stream::Stream;
        use std::time::Instant;

        // Two by two pixels, and only the first is drawn.
        let frame =
            r#"{"v":1,"type":"frame","width":2,"height":2,"pixels":"AAAA/wAAAAAAAAAAAAAAAA=="}"#;
        let mut stream = Stream::new(1, Instant::now());
        stream.take(frame.as_bytes());
        let bare = region(&layout(), stream.image());
        assert_eq!(bare, [[70, 0, 20, 10], [20, 30, 20, 10]]);
        for line in [
            concat!(
                r#"{"v":1,"type":"form","glow":3,"aura":3,"particles":3,"#,
                r##""rim":"#ffffff","halo":"#ffffff","colors":["#ffffff","#ffffff"]}"##
            ),
            concat!(
                r#"{"v":1,"type":"level","level":100,"xp":9,"level_xp":1,"next_level_xp":9,"#,
                r#""rose":true,"milestone":"Legendary Ascension","burst":true}"#
            ),
        ] {
            assert!(stream.take(line.as_bytes()).view);
        }
        assert!(stream.form().is_some());
        assert_eq!(region(&layout(), stream.image()), bare);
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
    fn rows_that_are_alike_are_one_area() {
        let region = region(&layout(), Some(&image()));
        assert_eq!(
            region,
            [[70, 0, 20, 10], [30, 30, 10, 10], [50, 40, 10, 10]]
        );
        // Without a picture, and with one that makes no sense, only the rest.
        assert_eq!(super::region(&layout(), None), [[70, 0, 20, 10]]);
        for size in [0.0, 1e9] {
            let broken = Layout {
                pet: Some(Rect {
                    width: size,
                    height: size,
                    ..Rect::default()
                }),
                ..layout()
            };
            assert_eq!(super::region(&broken, Some(&image())), [[70, 0, 20, 10]]);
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

    #[test]
    fn whether_the_cursor_is_over_the_pet_does_not_change_while_the_button_is_held() {
        for is_hit in [false, true] {
            assert_eq!(stays_over(false, true, is_hit), is_hit);
            assert_eq!(stays_over(false, false, is_hit), is_hit);
            // Pressed on the pet, or beside it.
            assert!(stays_over(true, true, is_hit));
            assert!(!stays_over(true, false, is_hit));
        }
    }
}
