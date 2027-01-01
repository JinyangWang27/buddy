//! Screens that share one grid of pixels, as on Windows, in the units of `place`.
//!
//! On Windows, every position is in physical pixels, from the top left of the main screen, whatever the scale of a
//! screen is. Dividing each screen by its own scale, as `place` needs it for macOS, would let two of them overlap or
//! leave a gap between them. So one scale divides them all: that of the screen the pet stands on. There, one unit is
//! one of the page, and the other screens keep their places around it.

use crate::hit::{Layout, Rect};
use crate::place::{self, Point, Screen, Spot, points};

/// A screen in physical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: Option<String>,
    pub bounds: Rect,
    pub work: Rect,
    pub scale: f64,
    pub is_main: bool,
}

/// The scale of the screen on which the pet with this spot stands, as `place::stand` chooses it.
pub fn scale_for(spot: Option<&Spot>, monitors: &[Monitor]) -> f64 {
    let named = |spot: &Spot| {
        monitors
            .iter()
            .find(|monitor| monitor.name == spot.screen && monitor.name.is_some())
    };
    spot.and_then(named)
        .or(monitors.iter().find(|monitor| monitor.is_main))
        .or(monitors.first())
        .map_or(1.0, |monitor| monitor.scale)
}

/// All screens, divided by one scale.
pub fn screens(monitors: &[Monitor], scale: f64) -> Vec<Screen> {
    let rect = |rect: &Rect| {
        let (x, y) = points((rect.x, rect.y), scale);
        let (width, height) = points((rect.width, rect.height), scale);
        Rect {
            x,
            y,
            width,
            height,
        }
    };
    monitors
        .iter()
        .map(|monitor| Screen {
            name: monitor.name.clone(),
            bounds: rect(&monitor.bounds),
            work: rect(&monitor.work),
            is_main: monitor.is_main,
        })
        .collect()
}

/// The screen a point is on, or the nearest one.
fn nearest(monitors: &[Monitor], point: Point) -> Option<&Monitor> {
    monitors
        .iter()
        .min_by(|a, b| place::beyond(&a.bounds, point).total_cmp(&place::beyond(&b.bounds, point)))
}

/// The spot after a drag that left the window at `window`, in physical pixels. The page drew with `drawn`, the scale
/// of the screen that Windows takes the window to be on. That may be another one than the pet now stands on.
pub fn dropped(window: Point, drawn: f64, layout: &Layout, monitors: &[Monitor]) -> Option<Spot> {
    let foot = place::foot(layout);
    // The pet keeps its foot where the user put it, and grows or shrinks around it.
    let at = (window.0 + foot.0 * drawn, window.1 + foot.1 * drawn);
    let pet = layout.pet.map_or((0.0, 0.0), |pet| (pet.width, pet.height));
    // Chosen once, in pixels: the screen that shows the middle of the pet as it was drawn.
    let screen = nearest(monitors, (at.0, at.1 - pet.1 / 2.0 * drawn))?;
    let screens = screens(std::slice::from_ref(screen), screen.scale);
    place::spot_on(&screens[0], points(at, screen.scale), pet).into()
}

/// The top left of the window during a drag, in physical pixels. The cursor holds it at `grip`, in units of the page.
///
/// Windows gives a window the scale of the screen that shows most of it, and its size then changes, and with it what
/// the screens show of it. Near the border of two scales, that could go back and forth all the time. So the middle of
/// the window stays on the screen of the cursor until the cursor itself crosses the border.
pub fn dragged(cursor: Point, grip: Point, size: Point, monitors: &[Monitor]) -> (i32, i32) {
    let Some(screen) = nearest(monitors, cursor) else {
        return (cursor.0.round() as i32, cursor.1.round() as i32);
    };
    let has_one_scale = monitors.iter().all(|other| other.scale == screen.scale);
    let along = |cursor: f64, grip: f64, size: f64, start: f64, room: f64| {
        let at = cursor - grip * screen.scale;
        let half = size * screen.scale / 2.0;
        // A pixel inside, so that not both show the same.
        let middle = (at + half).clamp(start + 1.0, (start + room - 1.0).max(start + 1.0));
        let at = if has_one_scale { at } else { middle - half };
        at.round() as i32
    };
    let bounds = &screen.bounds;
    (
        along(cursor.0, grip.0, size.0, bounds.x, bounds.width),
        along(cursor.1, grip.1, size.1, bounds.y, bounds.height),
    )
}

/// The window in physical pixels, so that the pet stands at `stand`: left, top, width and height.
///
/// The browser draws the pet on whole pixels, so its place in the window is rounded by itself. Otherwise, with a scale
/// such as 125 %, the pet could move by a pixel each time its bubble comes or goes.
pub fn window(
    stand: Point,
    layout: &Layout,
    screens: &[Screen],
    scale: f64,
) -> (i32, i32, i32, i32) {
    let (at, foot) = (place::corner(stand, layout, screens), place::foot(layout));
    let whole = |at: f64, foot: f64| ((at + foot) * scale).round() - (foot * scale).round();
    (
        whole(at.0, foot.0) as i32,
        whole(at.1, foot.1) as i32,
        (layout.width * scale).ceil() as i32,
        (layout.height * scale).ceil() as i32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PET: Point = (120.0, 96.0);

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// A laptop at 150 %, with a taskbar of 72 pixels, and to its right a screen at 100 % and one at 200 % above it.
    fn desk() -> Vec<Monitor> {
        let monitor = |name: &str, bounds: Rect, bar: f64, scale, is_main| Monitor {
            name: Some(name.into()),
            bounds,
            work: rect(bounds.x, bounds.y, bounds.width, bounds.height - bar),
            scale,
            is_main,
        };
        vec![
            monitor(
                r"\\.\DISPLAY1",
                rect(0.0, 0.0, 2880.0, 1800.0),
                72.0,
                1.5,
                true,
            ),
            monitor(
                r"\\.\DISPLAY2",
                rect(2880.0, 0.0, 1920.0, 1080.0),
                0.0,
                1.0,
                false,
            ),
            monitor(
                r"\\.\DISPLAY3",
                rect(0.0, -2160.0, 3840.0, 2160.0),
                0.0,
                2.0,
                false,
            ),
        ]
    }

    #[test]
    fn a_window_without_a_pet_is_in_the_middle_of_the_main_screen_at_its_scale() {
        for main in 0..3 {
            let mut monitors = desk();
            for (index, monitor) in monitors.iter_mut().enumerate() {
                monitor.is_main = index == main;
            }
            let (work, scale) = (&monitors[main].work, scale_for(None, &monitors));
            assert_eq!(scale, monitors[main].scale);
            let (width, height) = (400.0, 238.0);
            let at = place::beside((width, height), None, &screens(&monitors, scale)).unwrap();
            // The window has the scale of its screen, so this is its size in pixels.
            let middle = (at.0 + width / 2.0) * scale;
            assert!((middle - (work.x + work.width / 2.0)).abs() <= scale);
            let (top, bottom) = (at.1 * scale, (at.1 + height) * scale);
            assert!(top >= work.y && bottom <= work.y + work.height);
        }
    }

    /// The page with nothing but the pet, or with a bubble of 260 by 60 above it.
    fn layout(has_bubble: bool) -> Layout {
        let (width, above) = if has_bubble {
            (292.0, 64.0)
        } else {
            (152.0, 0.0)
        };
        Layout {
            room: None,
            width,
            height: 140.0 + above,
            pet: Some(rect((width - PET.0) / 2.0, 28.0 + above, PET.0, PET.1)),
            rects: Vec::new(),
        }
    }

    /// The middle of the lower edge of the pet in physical pixels, as the browser draws it into this window.
    fn drawn_at(window: (i32, i32, i32, i32), layout: &Layout, scale: f64) -> (i32, i32) {
        let foot = place::foot(layout);
        (
            window.0 + (foot.0 * scale).round() as i32,
            window.1 + (foot.1 * scale).round() as i32,
        )
    }

    /// The window for a spot, with its scale.
    fn put(spot: Option<&Spot>, layout: &Layout, desk: &[Monitor]) -> ((i32, i32, i32, i32), f64) {
        let scale = scale_for(spot, desk);
        let screens = screens(desk, scale);
        let stand = place::stand(spot, PET, &screens).unwrap();
        (window(stand, layout, &screens, scale), scale)
    }

    #[test]
    fn the_pet_first_stands_at_the_bottom_right_of_the_main_screen() {
        let desk = desk();
        let ((x, y, width, height), scale) = put(None, &layout(false), &desk);
        assert_eq!(scale, 1.5);
        // 24 points from the edges, above the taskbar, but for the 12 of the empty room below.
        assert_eq!((x + width, y + height), (2880 - 36, 1800 - 72 - 36 + 18));
        assert_eq!((width, height), (228, 210));
    }

    #[test]
    fn a_pet_dropped_on_any_screen_stays_there() {
        let (desk, bare) = (desk(), layout(false));
        // The window in pixels, the scale it was drawn with, and the screen that shows the pet.
        for (window, by, name, scale) in [
            ((1000.0, 700.0), 1.5, "DISPLAY1", 1.5),
            ((3500.0, 400.0), 1.0, "DISPLAY2", 1.0),
            ((3000.0, -900.0), 2.0, "DISPLAY3", 2.0),
            // Mostly still on the laptop, but with the middle of the pet beyond it.
            ((2790.0, 400.0), 1.5, "DISPLAY2", 1.0),
        ] {
            let spot = dropped(window, by, &bare, &desk).unwrap();
            assert!(spot.screen.as_ref().unwrap().ends_with(name), "{spot:?}");
            let (at, now) = put(Some(&spot), &bare, &desk);
            assert_eq!(now, scale, "{name}");
            let foot = place::foot(&bare);
            let was = (window.0 + foot.0 * by, window.1 + foot.1 * by);
            let is = drawn_at(at, &bare, now);
            assert!(
                (f64::from(is.1) - was.1).abs() <= 1.0,
                "{name}: {is:?} {was:?}"
            );
            // Near the edge, it moves onto its screen as a whole.
            let edge = f64::from(is.0) - 2880.0;
            assert!(
                (f64::from(is.0) - was.0).abs() <= 1.0 || edge == 60.0 + 16.0,
                "{name}: {is:?} {was:?}"
            );
        }
    }

    #[test]
    fn a_pet_dropped_near_the_border_of_two_scales_stays_where_it_is() {
        for below in [1.0, 1.25, 1.5, 2.0] {
            for above in [1.0, 1.5, 2.0] {
                let mut desk = desk();
                desk[0].scale = below;
                desk[2].scale = above;
                for has_bubble in [false, true] {
                    let layout = layout(has_bubble);
                    let foot = place::foot(&layout);
                    for y in -400..400 {
                        let window = (1000.0, f64::from(y));
                        for drawn in [below, above] {
                            let spot = dropped(window, drawn, &layout, &desk).unwrap();
                            // The page then opens the bubble where there is room.
                            let bare = self::layout(false);
                            let (at, scale) = put(Some(&spot), &bare, &desk);
                            let is = drawn_at(at, &bare, scale);
                            let was = (window.0 + foot.0 * drawn, window.1 + foot.1 * drawn);
                            // As far as the screen it is on needs it, to show the pet and its badge as a whole.
                            let most = (PET.1 + 14.0) * below.max(above);
                            assert!((f64::from(is.0) - was.0).abs() <= 1.0);
                            assert!(
                                (f64::from(is.1) - was.1).abs() <= most,
                                "{below} {above} {y}: {is:?} {was:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    /// The scale that Windows gives a window: that of the screen that shows most of it.
    fn scale_of(at: (i32, i32), size: Point, monitors: &[Monitor]) -> f64 {
        let shown = |monitor: &Monitor| {
            let along = |at: i32, size: f64, start: f64, room: f64| {
                let at = f64::from(at);
                ((at + size).min(start + room) - at.max(start)).max(0.0)
            };
            let bounds = &monitor.bounds;
            along(at.0, size.0, bounds.x, bounds.width)
                * along(at.1, size.1, bounds.y, bounds.height)
        };
        monitors
            .iter()
            .max_by(|a, b| shown(a).total_cmp(&shown(b)))
            .unwrap()
            .scale
    }

    #[test]
    fn a_drag_across_a_border_changes_the_scale_once() {
        let desk = desk();
        let layout = layout(true);
        let size = (layout.width, layout.height);
        for (from, step, steps) in [
            ((2500.0, 500.0), (1.0, 0.0), 800),
            ((900.0, 400.0), (0.0, -1.0), 800),
        ] {
            for grip in [(30.0, 150.0), (144.0, 100.0), (260.0, 20.0)] {
                let (mut scale, mut changes) = (1.5, 0);
                for n in 0..steps {
                    let by = f64::from(n);
                    let cursor = (from.0 + step.0 * by, from.1 + step.1 * by);
                    // A few readings at each place, as if the mouse is held still.
                    for _ in 0..3 {
                        let at = dragged(cursor, grip, size, &desk);
                        let new = scale_of(at, (size.0 * scale, size.1 * scale), &desk);
                        changes += u32::from(new != scale);
                        scale = new;
                    }
                }
                assert_eq!(changes, 1, "{from:?} {grip:?}");
            }
        }
    }

    #[test]
    fn the_cursor_holds_the_window_where_it_was_pressed() {
        let desk = desk();
        assert_eq!(
            dragged((1000.0, 700.0), (74.0, 60.0), (148.0, 110.0), &desk),
            (889, 610)
        );
        // With one scale, nothing holds it back at a border.
        let one = [desk[0].clone()];
        assert_eq!(
            dragged((2870.0, 700.0), (10.0, 60.0), (148.0, 110.0), &one),
            (2855, 610)
        );
    }

    #[test]
    fn a_bubble_does_not_move_the_pet_at_any_scale() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.25] {
            let mut desk = desk();
            desk[0].scale = scale;
            for x in 0..40 {
                let window = (900.0 + f64::from(x), 700.0 + f64::from(x) / 3.0);
                let spot = dropped(window, scale, &layout(false), &desk).unwrap();
                let feet = [false, true].map(|has_bubble| {
                    let layout = layout(has_bubble);
                    let (at, scale) = put(Some(&spot), &layout, &desk);
                    drawn_at(at, &layout, scale)
                });
                assert_eq!(feet[0], feet[1], "{scale} {window:?}");
            }
        }
    }

    #[test]
    fn without_its_screen_the_pet_stands_on_the_main_one_and_comes_back() {
        let (mut desk, bare) = (desk(), layout(false));
        let spot = dropped((3500.0, 400.0), 1.0, &bare, &desk).unwrap();
        let there = put(Some(&spot), &bare, &desk);
        let away = desk.remove(1);
        assert_eq!(put(Some(&spot), &bare, &desk), put(None, &bare, &desk));
        desk.push(away);
        assert_eq!(put(Some(&spot), &bare, &desk), there);
        assert_eq!(scale_for(Some(&spot), &[]), 1.0);
        assert!(dropped((0.0, 0.0), 1.0, &bare, &[]).is_none());
    }
}
