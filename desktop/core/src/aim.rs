//! Where the pet belongs now, and whether its window is wanted at all. `place` knows how a pet stands on the screens.
//! Here is what that goes by: how large the pet is, which spot counts, and what keeps it from showing.

use crate::hit::Layout;
use crate::place::{self, Point, Screen, Sides, Spot};

/// The screens in points, and a scale. Where the screens share their pixels, it is the one that divided them all, and
/// otherwise that of the main one, which the position of the cursor is multiplied with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screens {
    pub all: Vec<Screen>,
    pub scale: f64,
}

/// Where the hand took hold of the pet, from the press on. A drag and another size go by it, and both begin only once the
/// cursor has moved on, by more the faster the hand is.
///
/// It goes by the feet of the pet and not by the window. Those stay where they are when a bubble comes or goes between
/// the press and the first move, while the window gets another size and another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hold {
    from_feet: Point,
    /// How many units of the window make a point of the page.
    pub unit: f64,
}

impl Hold {
    /// Of a press at this point of the page, which was drawn like `layout`, in the units of the window.
    pub fn new(press: Point, unit: f64, layout: &Layout) -> Self {
        let feet = place::foot(layout);
        Self {
            from_feet: (press.0 * unit - feet.0, press.1 * unit - feet.1),
            unit,
        }
    }

    /// The same point of the pet in a window that is drawn like `layout` by now, from its top left.
    pub fn grip(&self, layout: &Layout) -> Point {
        let feet = place::foot(layout);
        (feet.0 + self.from_feet.0, feet.1 + self.from_feet.1)
    }
}

/// A drag that runs.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    /// Where the window was when it began.
    pub start: Point,
    /// Where the cursor holds the window, from its top left.
    pub grip: Point,
}

impl Drag {
    /// Of a window at `start`, by a point of it.
    pub fn new(start: Point, grip: Point) -> Self {
        Self { start, grip }
    }

    /// Where the cursor was at the press.
    pub fn press(&self) -> Point {
        (self.start.0 + self.grip.0, self.start.1 + self.grip.1)
    }

    /// Whether this place of the cursor is the one it began with.
    pub fn is_back(&self, cursor: Point) -> bool {
        self.window(cursor) == self.start
    }

    /// Where the window belongs for this place of the cursor, in whole points.
    pub fn window(&self, cursor: Point) -> Point {
        (
            (cursor.0 - self.grip.0).round(),
            (cursor.1 - self.grip.1).round(),
        )
    }
}

/// All that it goes by, besides the screens.
#[derive(Clone, Copy, Debug)]
pub struct Facts<'a> {
    /// What the page drew. `None` before it drew anything.
    pub layout: Option<&'a Layout>,
    /// The height the pet aims for.
    pub pet_height: u32,
    /// Where the pet stands. `None` before the first drag.
    pub spot: Option<&'a Spot>,
    /// The spot of a pet that has none, while the user gives it another size.
    pub resizing_at: Option<&'a Spot>,
    /// Where the page puts the texts by now.
    pub sides: Sides,
    /// Whether there is something to show: a first picture and state, or the reason why there is none.
    pub has_begun: bool,
    /// Whether the stream has a picture for the page to draw.
    pub has_image: bool,
    /// Hidden for a while from the menu.
    pub is_hidden: bool,
    /// By the switch, `buddy desktop on` and `off`.
    pub is_on: bool,
    pub is_dragged: bool,
}

/// Where the pet belongs now, on every system.
#[derive(Clone, Debug, PartialEq)]
pub struct Aim {
    /// The middle of its lower edge. `None` without any screen.
    pub stand: Option<Point>,
    pub screens: Screens,
    /// Where the texts go from now on.
    pub sides: Sides,
    /// They go to other sides than before, which the page does not know yet.
    pub has_new_sides: bool,
    /// Whether it should show.
    pub is_wanted: bool,
    pub is_dragged: bool,
}

/// The size of the pet as it is drawn, or as it will be before the page has drawn it, for where it stands.
pub fn pet_size(layout: Option<&Layout>, pet_height: u32) -> Point {
    let height = f64::from(pet_height);
    // While its size changes, there is room for the largest, so that neither its spot nor the window moves with it.
    let room = layout.and_then(|layout| layout.room);
    let drawn = layout
        .and_then(|layout| layout.pet)
        .map(|pet| (pet.width, pet.height));
    room.or(drawn).unwrap_or((height * 1.25, height))
}

/// The spot of a pet that has none and stands where every pet does at first. There, its feet depend on its size.
pub fn first_spot(pet: Point, screens: &[Screen]) -> Option<Spot> {
    place::dropped_at(place::stand(None, pet, screens)?, pet, screens)
}

/// Whether the window should be there. At the start it waits until the pet or the reason why there is none is drawn.
fn is_wanted(facts: &Facts) -> bool {
    let is_drawn = facts
        .layout
        .is_some_and(|layout| layout.pet.is_some() || !facts.has_image);
    facts.has_begun && is_drawn && !facts.is_hidden && facts.is_on
}

/// Works out where the pet belongs on these screens.
pub fn aim(facts: &Facts, screens: Screens) -> Aim {
    let pet = pet_size(facts.layout, facts.pet_height);
    let all = &screens.all;
    let stand = place::stand(facts.spot.or(facts.resizing_at), pet, all);
    let sides = stand.map_or(facts.sides, |stand| place::sides(stand, pet, all));
    Aim {
        stand,
        sides,
        has_new_sides: sides != facts.sides,
        is_wanted: is_wanted(facts),
        is_dragged: facts.is_dragged,
        screens,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hit::Rect;
    use crate::place::{Across, Upright};

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn screen(name: &str, x: f64, is_main: bool) -> Screen {
        let bounds = rect(x, 0.0, 1000.0, 800.0);
        Screen {
            name: Some(name.into()),
            bounds,
            work: bounds,
            is_main,
        }
    }

    fn screens() -> Screens {
        Screens {
            all: vec![screen("main", 0.0, true), screen("second", 1000.0, false)],
            scale: 2.0,
        }
    }

    fn spot(screen: &str, screen_at: Point) -> Spot {
        Spot {
            screen: Some(screen.into()),
            screen_at,
            at: (500.0, 400.0),
        }
    }

    fn drawn(width: f64, height: f64) -> Layout {
        Layout {
            pet: Some(rect(16.0, 28.0, width, height)),
            ..Layout::default()
        }
    }

    /// A pet that shows, and stands where every pet does at first.
    fn facts(layout: Option<&Layout>) -> Facts<'_> {
        Facts {
            layout,
            pet_height: 96,
            spot: None,
            resizing_at: None,
            sides: Sides::default(),
            has_begun: true,
            has_image: true,
            is_hidden: false,
            is_on: true,
            is_dragged: false,
        }
    }

    #[test]
    fn the_pet_is_as_large_as_drawn_and_has_room_for_the_largest_while_it_changes() {
        assert_eq!(pet_size(None, 96), (120.0, 96.0));
        // The page has drawn a text and no pet.
        assert_eq!(pet_size(Some(&Layout::default()), 64), (80.0, 64.0));
        let mut layout = drawn(90.0, 100.0);
        assert_eq!(pet_size(Some(&layout), 64), (90.0, 100.0));
        layout.room = Some((160.0, 128.0));
        assert_eq!(pet_size(Some(&layout), 64), (160.0, 128.0));
        layout.pet = None;
        assert_eq!(pet_size(Some(&layout), 64), (160.0, 128.0));
        // Whatever the page says counts, also nothing.
        assert_eq!(pet_size(Some(&drawn(0.0, 0.0)), 64), (0.0, 0.0));
    }

    #[test]
    fn the_window_is_wanted_once_the_pet_or_the_reason_for_none_is_drawn() {
        let (pet, text) = (drawn(120.0, 96.0), Layout::default());
        for (layout, has_image, expected) in [
            // The page has drawn nothing yet.
            (None, true, false),
            (None, false, false),
            // It has drawn, but not the pet that is there by now.
            (Some(&text), true, false),
            (Some(&text), false, true),
            (Some(&pet), true, true),
            (Some(&pet), false, true),
        ] {
            let facts = Facts {
                has_image,
                ..facts(layout)
            };
            assert_eq!(is_wanted(&facts), expected, "{layout:?} {has_image}");
        }
    }

    #[test]
    fn each_reason_alone_keeps_the_window_away() {
        let pet = drawn(120.0, 96.0);
        let shown = facts(Some(&pet));
        let wanted = |facts: Facts| aim(&facts, screens()).is_wanted;
        assert!(wanted(shown));
        assert!(!wanted(Facts {
            has_begun: false,
            ..shown
        }));
        assert!(!wanted(Facts {
            is_hidden: true,
            ..shown
        }));
        assert!(!wanted(Facts {
            is_on: false,
            ..shown
        }));
        // A drag or a moment without any screen does not.
        let dragged = Facts {
            is_dragged: true,
            ..shown
        };
        assert!(aim(&dragged, screens()).is_dragged);
        assert!(wanted(dragged));
        assert!(aim(&shown, Screens::default()).is_wanted);
    }

    #[test]
    fn the_spot_of_a_drag_counts_before_that_of_another_size_and_then_the_corner() {
        let first = Some((900.0, 772.0));
        let own = spot("second", (1000.0, 0.0));
        let resizing = spot("main", (0.0, 0.0));
        let stand = |spot, resizing_at| {
            let facts = Facts {
                spot,
                resizing_at,
                ..facts(None)
            };
            aim(&facts, screens()).stand
        };
        assert_eq!(stand(None, None), first);
        assert_eq!(stand(None, Some(&resizing)), Some((500.0, 400.0)));
        assert_eq!(stand(Some(&own), Some(&resizing)), Some((1500.0, 400.0)));
        // A screen that is gone leads to the corner, and not to the other spot.
        let gone = spot("gone", (0.0, 0.0));
        assert_eq!(stand(Some(&gone), Some(&resizing)), first);
        // The screens are handed on as they came.
        assert_eq!(aim(&facts(None), screens()).screens, screens());
    }

    #[test]
    fn new_sides_are_told_once_and_stay_without_a_screen() {
        // At the bottom right, the texts go to the left and above.
        let there = Sides {
            across: Across::Right,
            bubble: Upright::Above,
            line: Upright::Above,
        };
        let first = aim(&facts(None), screens());
        assert_eq!((first.sides, first.has_new_sides), (there, true));
        let known = Facts {
            sides: there,
            ..facts(None)
        };
        let again = aim(&known, screens());
        assert_eq!((again.sides, again.has_new_sides), (there, false));
        let none = aim(&known, Screens::default());
        assert_eq!(
            (none.stand, none.sides, none.has_new_sides),
            (None, there, false)
        );
    }

    #[test]
    fn the_first_spot_is_where_a_pet_without_one_stands() {
        let all = screens().all;
        for pet in [(120.0, 96.0), (160.0, 128.0)] {
            let spot = first_spot(pet, &all).unwrap();
            assert_eq!(spot.screen.as_deref(), Some("main"));
            assert_eq!(
                place::stand(Some(&spot), pet, &all),
                place::stand(None, pet, &all)
            );
        }
        assert_eq!(first_spot((120.0, 96.0), &[]), None);
    }

    #[test]
    fn the_hand_holds_the_pet_where_the_button_went_down() {
        let bare = drawn(120.0, 96.0);
        let hold = Hold::new((70.0, 90.0), 1.0, &bare);
        assert_eq!(hold.grip(&bare), (70.0, 90.0));
        // However far the cursor got before the drag began, the pet catches up with all of it.
        let drag = Drag::new((300.0, 500.0), hold.grip(&bare));
        assert_eq!(drag.press(), (370.0, 590.0));
        assert!(drag.is_back(drag.press()));
        assert_eq!(drag.window((370.0, 390.0)), (300.0, 300.0));
    }

    #[test]
    fn a_bubble_that_comes_after_the_press_does_not_move_the_pet_in_the_hand() {
        let bare = drawn(120.0, 96.0);
        // The bubble needs 60 points above the pet and 70 on each side.
        let mut wide = drawn(120.0, 96.0);
        wide.pet = Some(rect(86.0, 88.0, 120.0, 96.0));
        let windows = [(&bare, (300.0, 500.0)), (&wide, (230.0, 440.0))];
        for (pressed, _) in windows {
            let at = place::foot(pressed);
            let hold = Hold::new((at.0 - 6.0, at.1 - 34.0), 1.0, pressed);
            for (layout, start) in windows {
                let window = Drag::new(start, hold.grip(layout)).window((370.0, 490.0));
                let feet = place::foot(layout);
                // 100 points above the press, and so is the pet.
                assert_eq!((window.0 + feet.0, window.1 + feet.1), (376.0, 524.0));
            }
        }
    }

    #[test]
    fn a_page_that_is_drawn_larger_is_held_at_the_same_point() {
        // Windows with a larger text size: the page counts 100 points where the window has 150.
        let layout = drawn(120.0, 96.0).times(1.5);
        let hold = Hold::new((70.0, 90.0), 1.5, &layout);
        assert_eq!((hold.grip(&layout), hold.unit), ((105.0, 135.0), 1.5));
    }

    #[test]
    fn a_dragged_window_goes_with_the_cursor_in_whole_points() {
        let drag = Drag::new((100.0, 200.0), (10.4, 20.0));
        assert_eq!(drag.window((160.0, 240.0)), (150.0, 220.0));
        assert_eq!(drag.window((110.4, 220.0)), drag.start);
        // Less than half a point is no way to go.
        assert!(drag.is_back((110.8, 219.6)));
        assert!(!drag.is_back((111.0, 220.0)));
        assert!(!drag.is_back((110.4, 221.0)));
    }
}
