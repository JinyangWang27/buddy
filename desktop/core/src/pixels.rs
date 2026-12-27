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

/// The spot after a drag that left the window at `window`, in physical pixels. The page drew with `drawn`, the scale
/// of the screen that Windows takes the window to be on. That may be another one than the pet now stands on.
pub fn dropped(window: Point, drawn: f64, layout: &Layout, monitors: &[Monitor]) -> Option<Spot> {
    // Any scale tells the screen, since they all keep their places.
    let window = points(window, drawn);
    let near = place::dropped(window, layout, &screens(monitors, drawn))?;
    let scale = scale_for(Some(&near), monitors);
    // The pet keeps its foot where the user put it, and grows or shrinks around it.
    let foot = place::foot(layout);
    let at = points(
        ((window.0 + foot.0) * drawn, (window.1 + foot.1) * drawn),
        scale,
    );
    place::dropped(
        (at.0 - foot.0, at.1 - foot.1),
        layout,
        &screens(monitors, scale),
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

    /// The page with nothing but the pet, or with a bubble of 260 by 60 above it.
    fn layout(has_bubble: bool) -> Layout {
        let (width, above) = if has_bubble {
            (288.0, 64.0)
        } else {
            (148.0, 0.0)
        };
        Layout {
            width,
            height: 110.0 + above,
            pet: Some(rect((width - PET.0) / 2.0, 10.0 + above, PET.0, PET.1)),
            rects: Vec::new(),
        }
    }

    /// The middle of the lower edge of the pet in physical pixels, as the browser draws it into this window.
    fn drawn(window: (i32, i32, i32, i32), layout: &Layout, scale: f64) -> (i32, i32) {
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
        // 24 points from the edges, above the taskbar.
        assert_eq!((x + width, y + height), (2880 - 36, 1800 - 72 - 36));
        assert_eq!((width, height), (222, 165));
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
            let is = drawn(at, &bare, now);
            assert!(
                (f64::from(is.1) - was.1).abs() <= 1.0,
                "{name}: {is:?} {was:?}"
            );
            // Near the edge, it moves onto its screen as a whole.
            let edge = f64::from(is.0) - 2880.0;
            assert!(
                (f64::from(is.0) - was.0).abs() <= 1.0 || edge == 60.0 + 14.0,
                "{name}: {is:?} {was:?}"
            );
        }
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
                    drawn(at, &layout, scale)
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
