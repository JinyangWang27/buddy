//! The window on the desktop: where it is, how large it is and whether it shows. The rules are in `place` of the
//! core. Here the numbers are read from Tauri and turned into points.
//!
//! All of this runs on the main thread, and the lock of the shared state is never held during a call to the window:
//! such a call can wait for the main thread or send an event at once, and both may need the lock.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use buddy_desktop_core::hit::{Layout, Rect};
use buddy_desktop_core::pixels::{self, Monitor as InPixels};
use buddy_desktop_core::place::{self, Point, Screen, Sides, Spot, points};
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

/// The screens in points, and a scale. Where the screens share their pixels, it is the one that divided them all, and
/// otherwise that of the main one, which the position of the cursor is multiplied with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screens {
    pub all: Vec<Screen>,
    pub scale: f64,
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

/// A drag that runs.
#[derive(Clone, Copy, Debug)]
pub struct Drag {
    /// Where the window was when it began.
    start: Point,
    /// Where the cursor holds the window, from its top left.
    grip: Point,
}

impl Drag {
    /// Of a window at `start`, by a point of it.
    pub fn new(start: Point, grip: Point) -> Self {
        Self { start, grip }
    }

    /// Whether this place of the cursor is the one it began with.
    #[cfg(target_os = "linux")]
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

/// The size of the pet as it is drawn, or as it will be before the page has drawn it, for where it stands.
pub fn pet_size(inner: &Inner) -> Point {
    let height = f64::from(inner.settings.pet_height());
    let layout = inner.layout.as_ref();
    // While its size changes, there is room for the largest, so that neither its spot nor the window moves with it.
    let room = layout.and_then(|layout| layout.room);
    let drawn = layout
        .and_then(|layout| layout.pet)
        .map(|pet| (pet.width, pet.height));
    room.or(drawn).unwrap_or((height * 1.25, height))
}

/// The spot of a pet that has none and stands where every pet does at first. There, its feet depend on its size.
pub fn first_spot(inner: &Inner) -> Option<Spot> {
    let (pet, all) = (pet_size(inner), &inner.screens.all);
    place::dropped_at(place::stand(None, pet, all)?, pet, all)
}

/// Whether the window should be there. At the start it waits until the pet or the reason why there is none is drawn.
fn is_wanted(inner: &Inner) -> bool {
    let is_drawn = inner
        .layout
        .as_ref()
        .is_some_and(|layout| layout.pet.is_some() || inner.stream.image().is_none());
    inner.has_begun && is_drawn && inner.hiding.is_none() && inner.switch.is_on()
}

/// Where the pet belongs now, on every system.
pub struct Aim {
    /// The middle of its lower edge. `None` without any screen.
    pub stand: Option<Point>,
    pub screens: Screens,
    /// The texts go to other sides than before, which the page does not know yet.
    pub has_new_sides: bool,
    /// Whether it should show.
    pub is_wanted: bool,
    pub is_dragged: bool,
}

/// Works out where the pet belongs on these screens, and keeps them and the sides of the texts.
pub fn aim(app: &AppHandle, screens: Screens) -> Aim {
    let shared = app.state::<Arc<Shared>>();
    let mut inner = shared.lock();
    inner.screens.clone_from(&screens);
    let pet = pet_size(&inner);
    let all = &screens.all;
    let spot = inner.spot.as_ref().or(inner.resizing_at.as_ref());
    let stand = place::stand(spot, pet, all);
    let sides: Sides = stand.map_or(inner.sides, |stand| place::sides(stand, pet, all));
    let has_new_sides = std::mem::replace(&mut inner.sides, sides) != sides;
    let is_wanted = is_wanted(&inner);
    if !is_wanted {
        inner.stop_resizing();
    }
    Aim {
        stand,
        screens,
        has_new_sides,
        is_wanted,
        is_dragged: inner.dragging.is_some(),
    }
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
