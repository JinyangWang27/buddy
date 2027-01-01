//! The window on the desktop: where it is, how large it is and whether it shows. The rules are in `place` and
//! `aim` of the core. Here the numbers are read from Tauri and turned into points.
//!
//! All of this runs on the main thread, and the lock of the shared state is never held during a call to the window:
//! such a call can wait for the main thread or send an event at once, and both may need the lock.

use std::sync::Arc;

use buddy_desktop_core::aim::{self, Aim, Drag, Facts, Screens};
use buddy_desktop_core::hit::{Layout, Rect};
use buddy_desktop_core::pixels::{self, Monitor as InPixels};
use buddy_desktop_core::place::{self, Point, Screen, Spot, Standing, points};
use tauri::{
    AppHandle, LogicalPosition, Manager, Monitor, PhysicalPosition, Position, WebviewWindow,
};

use crate::platform::{self, SHARES_PIXELS};
use crate::state::{PET, Shared};

/// Largest window, in points, whatever the page asks for.
const LARGEST: f64 = 2000.0;

/// The screens for a pet with this spot.
pub fn read_screens(window: &WebviewWindow, spot: Option<&Spot>) -> Screens {
    if SHARES_PIXELS {
        let monitors = read_pixels(window);
        let scale = pixels::scale_for(spot, &monitors);
        return Screens {
            all: pixels::screens(&monitors, scale),
            scale,
        };
    }
    let main = window.primary_monitor().ok().flatten();
    let is_main = |monitor: &Monitor| {
        main.as_ref().is_some_and(|main| {
            main.position() == monitor.position() && main.name() == monitor.name()
        })
    };
    let all = window.available_monitors().unwrap_or_default();
    Screens {
        all: all
            .iter()
            .map(|monitor| {
                let scale = monitor.scale_factor();
                let rect = |x: i32, y: i32, width: u32, height: u32| {
                    let (x, y) = points((x.into(), y.into()), scale);
                    let (width, height) = points((width.into(), height.into()), scale);
                    Rect {
                        x,
                        y,
                        width,
                        height,
                    }
                };
                let (at, size, work) = (monitor.position(), monitor.size(), monitor.work_area());
                Screen {
                    name: monitor.name().cloned(),
                    bounds: rect(at.x, at.y, size.width, size.height),
                    work: rect(
                        work.position.x,
                        work.position.y,
                        work.size.width,
                        work.size.height,
                    ),
                    is_main: is_main(monitor),
                }
            })
            .collect(),
        scale: main.map_or(1.0, |main| main.scale_factor()),
    }
}

/// The screens as Tauri gives them.
fn read_pixels(window: &WebviewWindow) -> Vec<InPixels> {
    let main = window.primary_monitor().ok().flatten();
    let all = window.available_monitors().unwrap_or_default();
    let rect = |x: i32, y: i32, width: u32, height: u32| Rect {
        x: x.into(),
        y: y.into(),
        width: width.into(),
        height: height.into(),
    };
    all.iter()
        .map(|monitor| {
            let (at, size, work) = (monitor.position(), monitor.size(), monitor.work_area());
            InPixels {
                name: monitor.name().cloned(),
                bounds: rect(at.x, at.y, size.width, size.height),
                work: rect(
                    work.position.x,
                    work.position.y,
                    work.size.width,
                    work.size.height,
                ),
                scale: monitor.scale_factor(),
                is_main: main
                    .as_ref()
                    .is_some_and(|main| main.name() == monitor.name()),
            }
        })
        .collect()
}

/// The top left of the window in points.
pub fn position(window: &WebviewWindow) -> Option<Point> {
    let at = window.outer_position().ok()?;
    // Read right after it on the main thread, so that it is the scale the position was multiplied with.
    let scale = window.scale_factor().ok()?;
    Some(points((at.x.into(), at.y.into()), scale))
}

/// The cursor in points. The lock is taken for a moment.
pub fn cursor(app: &AppHandle, window: &WebviewWindow) -> Option<Point> {
    let at = app.cursor_position().ok()?;
    let scale = if SHARES_PIXELS {
        // As `position` divides the window, so that the two can be compared.
        window.scale_factor().ok()?
    } else {
        app.state::<Arc<Shared>>().lock().desk.screens.scale
    };
    Some(points((at.x, at.y), scale))
}

/// Begins a drag. The app moves the window itself: the system's way needs the event of the press, which is over once
/// the page has told that the mouse moves.
///
/// It begins at the press and not where the cursor is by now, or the pet would stay behind by all the way between.
/// `None` before a press, or if the window is gone.
pub fn grab(app: &AppHandle, window: &WebviewWindow) -> Option<Drag> {
    let start = position(window)?;
    let shared = app.state::<Arc<Shared>>();
    let inner = shared.lock();
    let (hold, layout) = (inner.pointer.hold?, inner.page.layout.as_ref()?);
    Some(Drag::new(start, hold.grip(layout)))
}

/// Moves the window along with the cursor.
pub fn drag_along(app: &AppHandle, window: &WebviewWindow, drag: Drag, cursor: Point) {
    if SHARES_PIXELS {
        let Ok(scale) = window.scale_factor() else {
            return;
        };
        let layout = app.state::<Arc<Shared>>().lock().page.layout.clone();
        let size = layout.map_or((1.0, 1.0), |layout| (layout.width, layout.height));
        let cursor = (cursor.0 * scale, cursor.1 * scale);
        let (x, y) = pixels::dragged(cursor, drag.grip, size, &read_pixels(window));
        if window.outer_position().ok() != Some(PhysicalPosition::new(x, y)) {
            let _ = window.set_position(PhysicalPosition::new(x, y));
        }
        return;
    }
    let at = drag.window(cursor);
    if position(window) != Some(at) {
        let _ = window.set_position(LogicalPosition::new(at.0, at.1));
    }
}

/// Works out where the pet belongs on these screens, and keeps them and the sides of the texts.
pub fn aim(app: &AppHandle, screens: Screens) -> Aim {
    let shared = app.state::<Arc<Shared>>();
    let mut inner = shared.lock();
    let facts = Facts {
        layout: inner.page.layout.as_ref(),
        pet_height: inner.settings.now().pet_height(),
        spot: inner.desk.spot.as_ref(),
        resizing_at: inner.desk.resizing_at.as_ref(),
        sides: inner.desk.sides,
        has_begun: inner.page.has_begun,
        has_image: inner.stream.image().is_some(),
        is_hidden: inner.showing.hiding.is_some(),
        is_on: inner.showing.switch.is_on(),
        is_dragged: inner.pointer.dragging.is_some(),
    };
    let aim = aim::aim(&facts, screens);
    inner.desk.screens.clone_from(&aim.screens);
    inner.desk.sides = aim.sides;
    if !aim.is_wanted {
        inner.stop_resizing();
    }
    aim
}

/// Fits the window to what the page drew, puts it where the pet stands, and shows or hides it. While the pet is
/// dragged, the window is the user's, and this happens at the end. Whether the page has to be told, since its texts go
/// to another side. Where the system has its own way to place the pet, it has told the page already.
pub fn settle(app: &AppHandle) -> bool {
    if platform::settle(app) {
        return false;
    }
    let Some(window) = app.get_webview_window(PET) else {
        return false;
    };
    let (spot, layout) = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        (inner.desk.spot.clone(), inner.page.layout.clone())
    };
    let aim = aim(app, read_screens(&window, spot.as_ref()));
    if let (Some(layout), Some(stand)) = (layout, aim.stand)
        && !aim.is_dragged
    {
        let layout = Layout {
            width: layout.width.clamp(1.0, LARGEST),
            height: layout.height.clamp(1.0, LARGEST),
            ..layout
        };
        platform::fit(&window, stand, &layout, &aim.screens);
    }
    if window.is_visible().unwrap_or(false) != aim.is_wanted {
        let _ = if aim.is_wanted {
            window.show()
        } else {
            window.hide()
        };
    }
    aim.has_new_sides
}

/// Where another window than the pet's opens: beside the pet if that shows, and else on the main screen. `None` without
/// any screen.
pub fn beside_pet(app: &AppHandle, window: &WebviewWindow, is_shown: bool) -> Option<Position> {
    let size = window.outer_size().ok()?;
    let size = points(
        (size.width.into(), size.height.into()),
        window.scale_factor().ok()?,
    );
    let (spot, pet) = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        (inner.desk.spot.clone(), inner.pet_size())
    };
    // Where the screens share their pixels, the scale is that of the screen on which the window opens, which without the
    // pet is the main one.
    let spot = spot.filter(|_| is_shown);
    let screens = read_screens(window, spot.as_ref());
    let standing = is_shown
        .then(|| place::stand(spot.as_ref(), pet, &screens.all))
        .flatten()
        .map(|at| Standing { at, size: pet });
    let (x, y) = place::beside(size, standing, &screens.all)?;
    Some(if SHARES_PIXELS {
        PhysicalPosition::new(x * screens.scale, y * screens.scale).into()
    } else {
        LogicalPosition::new(x, y).into()
    })
}

/// The spot of a window that was dropped at `at`, in points.
fn dropped(window: &WebviewWindow, at: Point, layout: &Layout) -> Option<Spot> {
    if SHARES_PIXELS {
        let scale = window.scale_factor().ok()?;
        let at = (at.0 * scale, at.1 * scale);
        return pixels::dropped(at, scale, layout, &read_pixels(window));
    }
    place::dropped(at, layout, &read_screens(window, None).all)
}

/// The end of a drag. The pet stands where it was dropped from now on. `false` if its window is gone.
pub fn drop_pet(app: &AppHandle, drag: Drag) -> bool {
    let Some(window) = app.get_webview_window(PET) else {
        return false;
    };
    let shared = app.state::<Arc<Shared>>();
    // A drag that moved nothing is none, and leaves the spot of a screen that is gone as it is.
    if let Some(at) = position(&window)
        && at != drag.start
    {
        let layout = shared.lock().page.layout.clone().unwrap_or_default();
        shared.keep_spot(dropped(&window, at, &layout));
    }
    true
}
