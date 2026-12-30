//! The window on the desktop: where it is, how large it is and whether it shows. The rules are in `place` and
//! `aim` of the core. Here the numbers are read from Tauri and turned into points.
//!
//! All of this runs on the main thread, and the lock of the shared state is never held during a call to the window:
//! such a call can wait for the main thread or send an event at once, and both may need the lock.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use buddy_desktop_core::aim::{self, Aim, Drag, Facts, Screens};
use buddy_desktop_core::hit::{Layout, Rect};
use buddy_desktop_core::pixels::{self, Monitor as InPixels};
use buddy_desktop_core::place::{self, Point, Screen, Spot, points};
use tauri::{AppHandle, LogicalPosition, Manager, Monitor, PhysicalPosition, WebviewWindow};

use crate::page::publish;
use crate::platform::{self, SHARES_PIXELS};
use crate::shared::{Inner, PET, Shared};

/// Largest window, in points, whatever the page asks for.
const LARGEST: f64 = 2000.0;

/// The spot from the last run. A file that cannot be read counts as none: the pet then stands where it does at first.
pub fn load_spot(file: &Path) -> Option<Spot> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn save_spot(file: &Path, spot: &Spot) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("json.new");
    fs::write(&new, serde_json::to_vec(spot)?)?;
    fs::rename(new, file)
}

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
        app.state::<Arc<Shared>>().lock().screens.scale
    };
    Some(points((at.x, at.y), scale))
}

/// Begins a drag. The app moves the window itself: the system's way needs the event of the press, which is over once
/// the page has told that the mouse moves.
///
/// `press` is where the button was pressed on the page. The cursor has moved on since, so without it the pet would stay
/// a little behind.
pub fn grab(app: &AppHandle, window: &WebviewWindow, press: Point) -> Option<Drag> {
    let start = position(window)?;
    if SHARES_PIXELS {
        return Some(Drag::new(start, press));
    }
    let cursor = cursor(app, window)?;
    Some(Drag::new(start, (cursor.0 - start.0, cursor.1 - start.1)))
}

/// Moves the window along with the cursor.
pub fn drag_along(app: &AppHandle, window: &WebviewWindow, drag: Drag, cursor: Point) {
    if SHARES_PIXELS {
        let Ok(scale) = window.scale_factor() else {
            return;
        };
        let layout = app.state::<Arc<Shared>>().lock().layout.clone();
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

/// The size of the pet, for where it stands.
pub fn pet_size(inner: &Inner) -> Point {
    aim::pet_size(inner.layout.as_ref(), inner.settings.pet_height())
}

/// The spot of a pet that has none and stands where every pet does at first.
pub fn first_spot(inner: &Inner) -> Option<Spot> {
    aim::first_spot(pet_size(inner), &inner.screens.all)
}

/// Works out where the pet belongs on these screens, and keeps them and the sides of the texts.
pub fn aim(app: &AppHandle, screens: Screens) -> Aim {
    let shared = app.state::<Arc<Shared>>();
    let mut inner = shared.lock();
    let facts = Facts {
        layout: inner.layout.as_ref(),
        pet_height: inner.settings.pet_height(),
        spot: inner.spot.as_ref(),
        resizing_at: inner.resizing_at.as_ref(),
        sides: inner.sides,
        has_begun: inner.has_begun,
        has_image: inner.stream.image().is_some(),
        is_hidden: inner.hiding.is_some(),
        is_on: inner.switch.is_on(),
        is_dragged: inner.dragging.is_some(),
    };
    let aim = aim::aim(&facts, screens);
    inner.screens.clone_from(&aim.screens);
    inner.sides = aim.sides;
    if !aim.is_wanted {
        inner.stop_resizing();
    }
    aim
}

/// Fits the window to what the page drew, puts it where the pet stands, and shows or hides it. While the pet is
/// dragged, the window is the user's, and this happens at the end.
pub fn settle(app: &AppHandle) {
    if platform::settle(app) {
        return;
    }
    let Some(window) = app.get_webview_window(PET) else {
        return;
    };
    let (spot, layout) = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        (inner.spot.clone(), inner.layout.clone())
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
    if aim.has_new_sides {
        publish(app);
    }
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

/// The end of a drag. The pet stands where it was dropped from now on.
pub fn drop_pet(app: &AppHandle, drag: Drag) {
    let Some(window) = app.get_webview_window(PET) else {
        return;
    };
    let shared = app.state::<Arc<Shared>>();
    // A drag that moved nothing is none, and leaves the spot of a screen that is gone as it is.
    if let Some(at) = position(&window)
        && at != drag.start
    {
        let layout = shared.lock().layout.clone().unwrap_or_default();
        keep_spot(&shared, dropped(&window, at, &layout));
    }
    settle(app);
    publish(app);
}

/// The pet stands with its feet at this place from now on, where a drag left them.
#[cfg(target_os = "linux")]
pub fn stand_at(app: &AppHandle, at: Point, pet: Point) {
    let shared = app.state::<Arc<Shared>>();
    let screens = shared.lock().screens.all.clone();
    keep_spot(&shared, place::dropped_at(at, pet, &screens));
}

pub fn keep_spot(shared: &Shared, spot: Option<Spot>) {
    if let Some(spot) = spot {
        shared.lock().spot = Some(spot.clone());
        let _ = save_spot(&shared.spot_file, &spot);
    }
}
