//! Where the pet stands, and where its window goes for that.
//!
//! What stays is the spot the pet stands on: the middle of its lower edge. The window around it grows and shrinks
//! with the bubble and the lines, so its corner says nothing about the pet. Only a drag changes the spot.
//!
//! **Everything here is in points**, the units of the page, with the origin at the top left of the main screen. The
//! screens can have different scales, and on macOS Tauri multiplies each position by a scale of its own: a screen by
//! the screen's, a window by that of the screen it is on, and the cursor by that of the main screen. So numbers from
//! Tauri are divided by the scale they were multiplied with, by `points`, before they are compared.

use serde::{Deserialize, Serialize};

use crate::hit::{Layout, Rect};

pub type Point = (f64, f64);

/// Room the page leaves around the pet for the badge, the shadow and its motions, as in `#root` of `style.css`.
const SIDE: f64 = 16.0;
const TOP: f64 = 28.0;
/// Below, the page leaves `BOTTOM` and `SPARE` together. Only `BOTTOM` has to be on the screen. `SPARE` is for the
/// effects around the feet, and the window reaches beyond the screen by it rather than push the pet up.
const BOTTOM: f64 = 4.0;
const SPARE: f64 = 12.0;
/// Space between the window, without `SPARE`, and the edges of the main screen where the pet stands at first.
const MARGIN: f64 = 24.0;
/// The widest text, `max-width` in `style.css`.
const WIDEST: f64 = 260.0;
/// Room that half of the widest bubble needs beside the middle of the pet.
const HALF_BUBBLE: f64 = WIDEST / 2.0 + SIDE;
/// Room that a bubble of five bottles and a long note needs above the pet.
const BUBBLE: f64 = 200.0;
/// Room that the line of text below the pet needs, wrapped.
const LINE: f64 = 110.0;
/// By how much a window may reach beyond the screen before it is moved. The page rounds its size up.
const SLACK: f64 = 1.0;

/// Undoes the multiplication by a scale.
pub fn points((x, y): Point, scale: f64) -> Point {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    (x / scale, y / scale)
}

/// A screen, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: Option<String>,
    pub bounds: Rect,
    /// Without the menu bar and the Dock.
    pub work: Rect,
    pub is_main: bool,
}

/// The spot of the pet as it is kept on disk: the middle of its lower edge, from the top left of its screen. So the
/// pet stays where it is on that screen, also if the screens are arranged in another way.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Spot {
    /// The name of the screen, and where it was. Two screens of one model have the same name.
    pub screen: Option<String>,
    pub screen_at: Point,
    pub at: Point,
}

impl Spot {
    /// The screen of this spot, if it is there.
    fn screen<'a>(&self, screens: &'a [Screen]) -> Option<&'a Screen> {
        let moved = |screen: &&Screen| distance(self.screen_at, (screen.bounds.x, screen.bounds.y));
        screens
            .iter()
            .filter(|screen| screen.name == self.screen)
            .min_by(|a, b| moved(a).total_cmp(&moved(b)))
    }
}

fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// How far a point is from an area, 0 inside it.
pub(crate) fn beyond(area: &Rect, (x, y): Point) -> f64 {
    let dx = (area.x - x).max(x - (area.x + area.width)).max(0.0);
    let dy = (area.y - y).max(y - (area.y + area.height)).max(0.0);
    dx.hypot(dy)
}

fn nearest(screens: &[Screen], point: Point) -> Option<&Screen> {
    screens
        .iter()
        .min_by(|a, b| beyond(&a.bounds, point).total_cmp(&beyond(&b.bounds, point)))
}

fn main(screens: &[Screen]) -> Option<&Screen> {
    (screens.iter().find(|screen| screen.is_main)).or(screens.first())
}

/// Between the two, or in the middle if there is no room between them.
fn between(value: f64, least: f64, most: f64) -> f64 {
    if least > most {
        f64::midpoint(least, most)
    } else {
        value.clamp(least, most)
    }
}

/// The spot nearest to `at` where a pet of this size is whole on the screen, with its badge.
fn keep_on(work: &Rect, at: Point, (width, height): Point) -> Point {
    let half = width / 2.0 + SIDE;
    (
        between(at.0, work.x + half, work.x + work.width - half),
        between(at.1, work.y + height + TOP, work.y + work.height - BOTTOM),
    )
}

/// Where the pet stands now, for a pet of this size: on its spot, whole on the screen. Without a spot, and while the
/// screen of its spot is gone, at the bottom right of the main screen. `None` without any screen.
pub fn stand(spot: Option<&Spot>, pet: Point, screens: &[Screen]) -> Option<Point> {
    if let Some(spot) = spot
        && let Some(screen) = spot.screen(screens)
    {
        let at = (screen.bounds.x + spot.at.0, screen.bounds.y + spot.at.1);
        return Some(keep_on(&screen.work, at, pet));
    }
    let main = main(screens)?;
    let corner = (
        main.work.x + main.work.width - MARGIN - SIDE - pet.0 / 2.0,
        main.work.y + main.work.height - MARGIN - BOTTOM,
    );
    Some(keep_on(&main.work, corner, pet))
}

/// Where the pet is in its window: the middle of its lower edge, from the top left. Without a picture, the lines of
/// text stand in its place.
pub(crate) fn foot(layout: &Layout) -> Point {
    layout.pet.map_or(
        (layout.width / 2.0, layout.height - BOTTOM - SPARE),
        |pet| (pet.x + pet.width / 2.0, pet.y + pet.height),
    )
}

/// The spot after a drag that left the window at `window`. `None` without any screen.
pub fn dropped(window: Point, layout: &Layout, screens: &[Screen]) -> Option<Spot> {
    let foot = foot(layout);
    let at = (window.0 + foot.0, window.1 + foot.1);
    let pet = layout.pet.map_or((0.0, 0.0), |pet| (pet.width, pet.height));
    dropped_at(at, pet, screens)
}

/// The screen that shows the middle of a pet that stands at `at`, not its feet, which may already be on the one below.
pub fn screen_under(at: Point, pet: Point, screens: &[Screen]) -> Option<&Screen> {
    nearest(screens, (at.0, at.1 - pet.1 / 2.0))
}

/// The spot after a drag that left the feet of the pet at `at`. `None` without any screen.
pub fn dropped_at(at: Point, pet: Point, screens: &[Screen]) -> Option<Spot> {
    let screen = screen_under(at, pet, screens)?;
    Some(spot_on(screen, at, pet))
}

/// The spot nearest to `at` for a pet of this size on this screen.
pub(crate) fn spot_on(screen: &Screen, at: Point, pet: Point) -> Spot {
    let at = keep_on(&screen.work, at, pet);
    Spot {
        screen: screen.name.clone(),
        screen_at: (screen.bounds.x, screen.bounds.y),
        at: (at.0 - screen.bounds.x, at.1 - screen.bounds.y),
    }
}

/// The top left of the window, so that the pet stands at `stand`, in whole points, or the pixels of the pet would be
/// blurred on a screen without Retina.
pub fn window(stand: Point, layout: &Layout, screens: &[Screen]) -> Point {
    let (x, y) = corner(stand, layout, screens);
    (x.round(), y.round())
}

/// The same, not rounded. `sides` has the page put the bubble where there is room, so the window fits on the screen,
/// but for `SPARE`, in which no text is. If it does not, it is moved onto it for as long as that lasts.
pub(crate) fn corner(stand: Point, layout: &Layout, screens: &[Screen]) -> Point {
    let foot = foot(layout);
    let (x, y) = (stand.0 - foot.0, stand.1 - foot.1);
    let Some(screen) = nearest(screens, stand) else {
        return (x, y);
    };
    let onto = |at: f64, size: f64, start: f64, room: f64| {
        if at + size > start + room + SLACK {
            (start + room - size).max(start)
        } else if at < start - SLACK {
            start
        } else {
            at
        }
    };
    let work = &screen.work;
    (
        onto(x, layout.width, work.x, work.width),
        onto(y, layout.height - SPARE, work.y, work.height),
    )
}

/// A pet that shows: where it stands, and its size.
#[derive(Clone, Copy, Debug)]
pub struct Standing {
    pub at: Point,
    pub size: Point,
}

/// The top left of an ordinary window of this size, whole on the screen and in whole points. It opens beside the pet, on
/// the side with more room and level with its feet, and without a pet in the upper half of the main screen. `None`
/// without any screen.
pub fn beside((width, height): Point, pet: Option<Standing>, screens: &[Screen]) -> Option<Point> {
    let (work, x, y) = if let Some(Standing { at, size }) = pet {
        let work = &screen_under(at, size, screens)?.work;
        let away = size.0 / 2.0 + MARGIN;
        let is_left = at.0 - work.x > work.x + work.width - at.0;
        let x = if is_left {
            at.0 - away - width
        } else {
            at.0 + away
        };
        (work, x, at.1 - height)
    } else {
        let work = &main(screens)?.work;
        (
            work,
            work.x + (work.width - width) / 2.0,
            work.y + (work.height - height) / 3.0,
        )
    };
    // One that is larger than the screen keeps its upper left corner there, with the title and the text.
    let onto =
        |at: f64, size: f64, start: f64, room: f64| at.min(start + room - size).max(start).round();
    Some((
        onto(x, width, work.x, work.width),
        onto(y, height, work.y, work.height),
    ))
}

/// A window with room for every text on every side of the pet, for a system on which a window that changes its size
/// and its place at once shows the pet at a wrong place in between. It stays the same while texts come and go, and may
/// reach beyond the screen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Canvas {
    pub width: f64,
    pub height: f64,
    /// Where the feet of the pet are in it.
    pub foot: Point,
    /// The size of the pet, for the texts that stand in its place while there is no picture.
    pub pet: Point,
}

impl Canvas {
    pub fn new(pet: Point) -> Self {
        // In steps, so that a pet that changes by a pixel does not change the window.
        let step = |room: f64| (room / 32.0).ceil() * 32.0;
        let half = pet.0 / 2.0;
        // With its edge in line with that of the pet, a text reaches farthest on the other side.
        let side = step((WIDEST - half).max(half).max(WIDEST / 2.0) + SIDE);
        // The bubble and the line can be on one side, with the text of a new level between them.
        let texts = BUBBLE + LINE;
        let above = step(pet.1 + TOP + texts);
        // Without `SPARE`: below the longest texts, it may be cut off.
        let below = step(BOTTOM + texts);
        Self {
            width: 2.0 * side,
            height: above + below,
            foot: (side, above),
            pet,
        }
    }

    /// The top left of the window, in whole points, so that the pet stands at `stand`.
    pub fn at(&self, stand: Point) -> Point {
        (
            (stand.0 - self.foot.0).round(),
            (stand.1 - self.foot.1).round(),
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Across {
    /// The edges of the bubble and the pet are in line on this side, so that the bubble reaches away from it.
    Left,
    #[default]
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Upright {
    Above,
    Below,
}

/// Where the page puts the texts around the pet, so that all fits on the screen and the pet need not move. Goes only
/// by where the pet stands, never by the text of the moment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Sides {
    pub across: Across,
    pub bubble: Upright,
    pub line: Upright,
}

impl Default for Sides {
    fn default() -> Self {
        Self {
            across: Across::Middle,
            bubble: Upright::Above,
            line: Upright::Below,
        }
    }
}

pub fn sides(stand: Point, pet: Point, screens: &[Screen]) -> Sides {
    let Some(screen) = nearest(screens, stand) else {
        return Sides::default();
    };
    let work = &screen.work;
    let (left, right) = (stand.0 - work.x, work.x + work.width - stand.0);
    let (above, below) = (stand.1 - pet.1 - work.y, work.y + work.height - stand.1);
    Sides {
        across: if right < HALF_BUBBLE && left >= right {
            Across::Right
        } else if left < HALF_BUBBLE {
            Across::Left
        } else {
            Across::Middle
        },
        bubble: if above < BUBBLE && below > above {
            Upright::Below
        } else {
            Upright::Above
        },
        line: if below < LINE {
            Upright::Above
        } else {
            Upright::Below
        },
    }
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

    fn screen(name: &str, bounds: Rect, is_main: bool) -> Screen {
        // A menu bar of 30 points on top, and a Dock of 70 on the main screen.
        let dock = if is_main { 70.0 } else { 0.0 };
        Screen {
            name: Some(name.into()),
            bounds,
            work: rect(
                bounds.x,
                bounds.y + 30.0,
                bounds.width,
                bounds.height - 30.0 - dock,
            ),
            is_main,
        }
    }

    /// A MacBook with Retina, and to its right a larger screen without, a bit higher up.
    fn desk() -> Vec<Screen> {
        vec![
            screen("built-in", rect(0.0, 0.0, 1512.0, 982.0), true),
            screen("external", rect(1512.0, -98.0, 1920.0, 1080.0), false),
        ]
    }

    /// The page with nothing but the pet, and with a bubble of 260 by 60 on the given side.
    fn bare() -> Layout {
        Layout {
            room: None,
            width: PET.0 + 2.0 * SIDE,
            height: PET.1 + TOP + BOTTOM + SPARE,
            pet: Some(rect(SIDE, TOP, PET.0, PET.1)),
            rects: Vec::new(),
        }
    }

    fn with_bubble(sides: Sides) -> Layout {
        let width = 260.0 + 2.0 * SIDE;
        let x = match sides.across {
            Across::Left => SIDE,
            Across::Middle => (width - PET.0) / 2.0,
            Across::Right => width - SIDE - PET.0,
        };
        let y = match sides.bubble {
            Upright::Above => TOP + 64.0,
            Upright::Below => TOP,
        };
        Layout {
            room: None,
            width,
            height: PET.1 + TOP + BOTTOM + SPARE + 64.0,
            pet: Some(rect(x, y, PET.0, PET.1)),
            rects: Vec::new(),
        }
    }

    /// Where the pet is on the desktop, if the window with this layout is placed for `stand`.
    fn drawn(stand: Point, layout: &Layout, screens: &[Screen]) -> Point {
        let window = window(stand, layout, screens);
        (window.0 + foot(layout).0, window.1 + foot(layout).1)
    }

    #[test]
    fn numbers_from_tauri_are_divided_by_the_scale_they_were_multiplied_with() {
        // The cursor at (2000, 500) on the second screen: tao multiplies it by 2, the scale of the main screen. The
        // window at (1950, 450) there is multiplied by 1, the scale of its own.
        let cursor = points((4000.0, 1000.0), 2.0);
        let window = points((1950.0, 450.0), 1.0);
        assert_eq!((cursor.0 - window.0, cursor.1 - window.1), (50.0, 50.0));
        // With the main screen at 1 and the pet on one with Retina, it is the other way round.
        let cursor = points((2000.0, 500.0), 1.0);
        let window = points((3900.0, 900.0), 2.0);
        assert_eq!((cursor.0 - window.0, cursor.1 - window.1), (50.0, 50.0));
        // A scale that makes no sense changes nothing.
        for scale in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(points((3.0, 4.0), scale), (3.0, 4.0));
        }
    }

    #[test]
    fn at_first_the_pet_stands_at_the_bottom_right_of_the_main_screen() {
        let screens = desk();
        let stand = stand(None, PET, &screens).unwrap();
        let window = window(stand, &bare(), &screens);
        assert_eq!(window.0 + bare().width, 1512.0 - MARGIN);
        assert_eq!(window.1 + bare().height - SPARE, 982.0 - 70.0 - MARGIN);
        assert_eq!(super::stand(None, PET, &[]), None);
    }

    #[test]
    fn a_bubble_never_moves_the_pet_wherever_it_stands() {
        let screens = desk();
        // Every corner and edge of both screens, and beyond them.
        for x in (-200..3700).step_by(50) {
            for y in (-300..1300).step_by(50) {
                let spot = dropped((f64::from(x), f64::from(y)), &bare(), &screens).unwrap();
                let stand = stand(Some(&spot), PET, &screens).unwrap();
                let before = drawn(stand, &bare(), &screens);
                let open = with_bubble(sides(stand, PET, &screens));
                assert_eq!(drawn(stand, &open, &screens), before, "{x} {y}");
                // And all of it is on one screen, but for the room below that is always empty of texts.
                let at = window(stand, &open, &screens);
                let is_whole = |screen: &Screen| {
                    let work = &screen.work;
                    at.0 >= work.x - SLACK
                        && at.1 >= work.y - SLACK
                        && at.0 + open.width <= work.x + work.width + SLACK
                        && at.1 + open.height - SPARE <= work.y + work.height + SLACK
                };
                assert!(screens.iter().any(is_whole), "{x} {y}: {at:?}");
            }
        }
    }

    #[test]
    fn a_spot_survives_restarts_and_another_size_without_drifting() {
        let screens = desk();
        let open = with_bubble(Sides::default());
        // Dropped with the bubble open, as always, since the cursor is on the pet.
        let spot = dropped((700.0, 400.0), &open, &screens).unwrap();
        let first = stand(Some(&spot), PET, &screens).unwrap();
        assert_eq!(first, (700.0 + 130.0 + SIDE, 400.0 + 64.0 + TOP + 96.0));
        let mut kept = spot;
        for _ in 0..20 {
            let text = serde_json::to_string(&kept).unwrap();
            kept = serde_json::from_str(&text).unwrap();
            // Another size of the pet stands on the same spot.
            for pet in [PET, (80.0, 64.0), (160.0, 128.0)] {
                assert_eq!(stand(Some(&kept), pet, &screens).unwrap(), first);
            }
            // Dropped again where it stands, whatever is open.
            for layout in [bare(), with_bubble(Sides::default())] {
                kept = dropped(window(first, &layout, &screens), &layout, &screens).unwrap();
            }
        }
        assert_eq!(stand(Some(&kept), PET, &screens).unwrap(), first);
    }

    #[test]
    fn a_pet_dropped_beyond_an_edge_comes_back_whole_and_stays_on_its_screen() {
        let screens = desk();
        // Over the right edge of the second screen, and its feet on the Dock of the first.
        let spot = dropped((3400.0, 300.0), &bare(), &screens).unwrap();
        assert_eq!(spot.screen.as_deref(), Some("external"));
        let at = window(
            stand(Some(&spot), PET, &screens).unwrap(),
            &bare(),
            &screens,
        );
        assert_eq!(at, (3432.0 - bare().width, 300.0));
        let spot = dropped((300.0, 900.0), &bare(), &screens).unwrap();
        assert_eq!(spot.screen.as_deref(), Some("built-in"));
        let at = window(
            stand(Some(&spot), PET, &screens).unwrap(),
            &bare(),
            &screens,
        );
        assert_eq!(at, (300.0, 912.0 - bare().height + SPARE));
    }

    /// In plain numbers, so that a change of the constants is noticed. Spots of users were kept with them.
    #[test]
    fn at_the_lower_edge_the_pet_stays_4_points_above_it_and_only_empty_room_reaches_beyond() {
        let screens = desk();
        let ground = 912.0;
        // The page as `style.css` has it: 28 points above the pet and 16 below, alone, with a line of 24 points and the
        // gap below the pet, and with a text alone.
        let page = |texts: f64, pet: Option<Rect>| Layout {
            width: PET.0 + 32.0,
            height: 28.0 + pet.map_or(0.0, |pet| pet.height) + texts + 16.0,
            pet,
            ..Layout::default()
        };
        let pet = Some(rect(16.0, 28.0, PET.0, PET.1));
        let spot = Spot {
            screen: Some("built-in".into()),
            screen_at: (0.0, 0.0),
            at: (700.0, ground - 4.0),
        };
        let lowest = stand(Some(&spot), PET, &screens).unwrap();
        assert_eq!(lowest, (700.0, ground - 4.0));
        let bottom = |layout: &Layout| window(lowest, layout, &screens).1 + layout.height;
        let alone = page(0.0, pet);
        assert_eq!(drawn(lowest, &alone, &screens), lowest);
        assert_eq!(bottom(&alone), ground + 12.0);
        // Dropped there or lower, it has the same spot again.
        for beyond in [0.0, 1.0, 500.0] {
            let at = window(lowest, &alone, &screens);
            let again = dropped((at.0, at.1 + beyond), &alone, &screens[..1]);
            assert_eq!(again.as_ref(), Some(&spot));
        }
        // A line that is below the pet all the same is moved onto the screen, and a text alone stands there.
        for layout in [page(28.0, pet), page(24.0, None)] {
            assert_eq!(bottom(&layout) - 16.0, ground - 4.0);
        }
        // At first, it stands where it did too.
        let first = stand(None, PET, &screens).unwrap();
        assert_eq!(first, (1512.0 - 24.0 - 16.0 - 60.0, ground - 24.0 - 4.0));
    }

    #[test]
    fn the_spot_belongs_to_its_screen() {
        let screens = desk();
        let spot = dropped((2000.0, 300.0), &bare(), &screens).unwrap();
        let there = stand(Some(&spot), PET, &screens).unwrap();
        // The screen is unplugged: the main one, until it is back.
        let alone = &screens[..1];
        assert_eq!(
            stand(Some(&spot), PET, alone),
            stand(None, PET, alone),
            "the spot of a screen that is gone"
        );
        assert_eq!(stand(Some(&spot), PET, &screens), Some(there));
        // It is arranged on the other side: the pet moves along.
        let moved = [
            screens[0].clone(),
            screen("external", rect(-1920.0, 0.0, 1920.0, 1080.0), false),
        ];
        let after = stand(Some(&spot), PET, &moved).unwrap();
        assert_eq!(after, (there.0 - 1512.0 - 1920.0, there.1 + 98.0));
        // It has become smaller: whole on it.
        let small = [
            screens[0].clone(),
            screen("external", rect(1512.0, 0.0, 400.0, 300.0), false),
        ];
        let after = stand(Some(&spot), PET, &small).unwrap();
        assert_eq!(after, (1912.0 - SIDE - 60.0, 300.0 - BOTTOM));
        // Two of one model: the one that is where it was.
        let twins = [
            screens[0].clone(),
            screen("external", rect(3432.0, -98.0, 1920.0, 1080.0), false),
            screens[1].clone(),
        ];
        assert_eq!(stand(Some(&spot), PET, &twins), Some(there));
    }

    #[test]
    fn a_canvas_has_room_for_the_texts_on_every_side() {
        for pet in [PET, (80.0, 64.0), (40.0, 128.0), (400.0, 96.0)] {
            let canvas = Canvas::new(pet);
            let (x, y) = canvas.foot;
            let texts = BUBBLE + LINE;
            for across in [Across::Left, Across::Middle, Across::Right] {
                let left = match across {
                    Across::Left => x - pet.0 / 2.0,
                    Across::Middle => x - WIDEST / 2.0,
                    Across::Right => x + pet.0 / 2.0 - WIDEST,
                };
                assert!(left >= SIDE, "{pet:?} {across:?}");
                assert!(left + WIDEST + SIDE <= canvas.width, "{pet:?} {across:?}");
            }
            assert!(x - pet.0 / 2.0 >= SIDE && x + pet.0 / 2.0 + SIDE <= canvas.width);
            assert!(y - pet.1 - TOP - texts >= 0.0, "{pet:?}");
            assert!(y + BOTTOM + texts <= canvas.height, "{pet:?}");
        }
        // It is far smaller than a screen, and a pixel more or less changes nothing.
        let canvas = Canvas::new(PET);
        assert!(canvas.width * canvas.height < 1920.0 * 1080.0 / 4.0);
        let next = Canvas::new((PET.0 + 1.0, PET.1 - 1.0));
        assert_eq!((next.width, next.foot), (canvas.width, canvas.foot));
    }

    #[test]
    fn a_pet_in_a_canvas_is_dropped_where_it_stands() {
        let screens = desk();
        let canvas = Canvas::new(PET);
        for stand in [(700.0, 500.0), (2000.4, 300.6)] {
            let window = canvas.at(stand);
            let at = (window.0 + canvas.foot.0, window.1 + canvas.foot.1);
            assert_eq!(at, (stand.0.round(), stand.1.round()));
            let mut spot = dropped_at(at, PET, &screens).unwrap();
            for _ in 0..5 {
                let again = super::stand(Some(&spot), PET, &screens).unwrap();
                assert_eq!(again, at);
                spot = dropped_at(again, PET, &screens).unwrap();
            }
        }
        // Between two screens, the one with the middle of the pet.
        let name = |at| screen_under(at, PET, &screens).unwrap().name.clone();
        assert_eq!(name((1500.0, 500.0)).as_deref(), Some("built-in"));
        assert_eq!(name((1520.0, 500.0)).as_deref(), Some("external"));
    }

    #[test]
    fn a_window_beside_the_pet_is_whole_on_its_screen_and_leaves_the_pet_free() {
        let screens = desk();
        let size = (400.0, 238.0);
        for x in (-200..3700).step_by(50) {
            for y in (-300..1300).step_by(50) {
                let spot = dropped((f64::from(x), f64::from(y)), &bare(), &screens).unwrap();
                let at = stand(Some(&spot), PET, &screens).unwrap();
                let standing = Standing { at, size: PET };
                let window = beside(size, Some(standing), &screens).unwrap();
                let work = &screen_under(at, PET, &screens).unwrap().work;
                assert!(window.0 >= work.x && window.0 + size.0 <= work.x + work.width);
                assert!(window.1 >= work.y && window.1 + size.1 <= work.y + work.height);
                let half = PET.0 / 2.0;
                let is_free = window.0 + size.0 < at.0 - half || window.0 > at.0 + half;
                assert!(is_free, "{x} {y}");
            }
        }
    }

    #[test]
    fn a_window_without_a_pet_opens_on_the_main_screen() {
        let screens = desk();
        let main = &screens[0].work;
        let (x, y) = beside((400.0, 238.0), None, &screens).unwrap();
        assert_eq!(x, main.x + (main.width - 400.0) / 2.0);
        assert!(y > main.y && y + 238.0 < main.y + main.height / 2.0 + 238.0 / 2.0);
        // One that is larger than the screen shows its upper left corner.
        let large = beside((5000.0, 5000.0), None, &screens);
        assert_eq!(large, Some((main.x, main.y)));
        assert_eq!(beside((400.0, 238.0), None, &[]), None);
    }

    #[test]
    fn a_window_that_does_not_fit_is_moved_onto_the_screen_only_while_it_is_there() {
        let screens = desk();
        let stand = stand(None, PET, &screens).unwrap();
        let mut long = with_bubble(sides(stand, PET, &screens));
        long.height = 2000.0;
        long.pet = Some(rect(154.0, 1900.0, PET.0, PET.1));
        // Larger than the screen: its top is what is seen.
        assert_eq!(window(stand, &long, &screens).1, 30.0);
        assert_eq!(drawn(stand, &bare(), &screens), stand);
        // Without a picture, the text stands there.
        let text = Layout {
            width: 200.0,
            height: 40.0 + SPARE,
            ..Layout::default()
        };
        let at = window(stand, &text, &screens);
        assert_eq!(at.0 + 200.0, 1512.0);
        // No screen at all, as while they change.
        assert_eq!(window((100.0, 100.0), &text, &[]), (0.0, 64.0));
        assert_eq!(sides((100.0, 100.0), PET, &[]), Sides::default());
        assert_eq!(dropped((0.0, 0.0), &text, &[]), None);
    }
}
