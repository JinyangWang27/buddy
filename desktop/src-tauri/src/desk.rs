//! The window on the desktop: where it is, how large it is and whether it shows. The rules are in `place` of the
//! core. Here the numbers are read from Tauri and turned into points.
//!
//! All of this runs on the main thread, and the lock of the shared state is never held during a call to the window:
//! such a call can wait for the main thread or send an event at once, and both may need the lock.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use buddy_desktop_core::hit::Rect;
use buddy_desktop_core::place::{self, Point, Screen, Sides, Spot, points};
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Monitor, WebviewWindow};

use crate::app::{Inner, PET, Shared, publish};
use crate::platform;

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

/// The screens in points, and the scale of the main one, which the position of the cursor is multiplied with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screens {
    pub all: Vec<Screen>,
    pub main_scale: f64,
}

pub fn read_screens(window: &WebviewWindow) -> Screens {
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
        main_scale: main.map_or(1.0, |main| main.scale_factor()),
    }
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
pub fn cursor(app: &AppHandle) -> Option<Point> {
    let at = app.cursor_position().ok()?;
    let scale = app.state::<Arc<Shared>>().lock().screens.main_scale;
    Some(points((at.x, at.y), scale))
}

/// Begins a drag. The app moves the window itself: the system's way needs the event of the press, which is over once
/// the page has told that the mouse moves.
pub fn grab(app: &AppHandle, window: &WebviewWindow) -> Option<Drag> {
    let (cursor, start) = (cursor(app)?, position(window)?);
    Some(Drag::new(start, (cursor.0 - start.0, cursor.1 - start.1)))
}

/// Moves the window along with the cursor.
pub fn drag_along(window: &WebviewWindow, drag: Drag, cursor: Point) {
    let at = drag.window(cursor);
    if position(window) != Some(at) {
        let _ = window.set_position(LogicalPosition::new(at.0, at.1));
    }
}

/// The size of the pet as it is drawn, or as it will be before the page has drawn it.
pub fn pet_size(inner: &Inner) -> Point {
    let height = f64::from(inner.settings.size.height());
    let drawn = inner.layout.as_ref().and_then(|layout| layout.pet);
    drawn.map_or((height * 1.25, height), |pet| (pet.width, pet.height))
}

/// Whether the window should be there. At the start it waits until the pet or the reason why there is none is drawn.
fn is_wanted(inner: &Inner) -> bool {
    let is_drawn = inner
        .layout
        .as_ref()
        .is_some_and(|layout| layout.pet.is_some() || inner.stream.image().is_none());
    inner.has_begun && is_drawn && !inner.hidden && inner.switch.is_on()
}

/// Where the pet belongs now, on every system.
pub struct Aim {
    /// The middle of its lower edge. `None` without any screen.
    pub stand: Option<Point>,
    pub screens: Vec<Screen>,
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
    inner.screens = screens;
    let pet = pet_size(&inner);
    let screens = inner.screens.all.clone();
    let stand = place::stand(inner.spot.as_ref(), pet, &screens);
    let sides: Sides = stand.map_or(inner.sides, |stand| place::sides(stand, pet, &screens));
    let has_new_sides = std::mem::replace(&mut inner.sides, sides) != sides;
    Aim {
        stand,
        screens,
        has_new_sides,
        is_wanted: is_wanted(&inner),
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
    let aim = aim(app, read_screens(&window));
    let layout = app.state::<Arc<Shared>>().lock().layout.clone();
    let (is_wanted, has_new_sides) = (aim.is_wanted, aim.has_new_sides);
    let place = match (layout, aim.stand) {
        (Some(layout), Some(stand)) if !aim.is_dragged => Some((
            (
                layout.width.clamp(1.0, LARGEST),
                layout.height.clamp(1.0, LARGEST),
            ),
            place::window(stand, &layout, &aim.screens),
        )),
        _ => None,
    };
    if let Some(((width, height), (x, y))) = place {
        let _ = window.set_size(LogicalSize::new(width, height));
        let _ = window.set_position(LogicalPosition::new(x, y));
    }
    if window.is_visible().unwrap_or(false) != is_wanted {
        let _ = if is_wanted {
            window.show()
        } else {
            window.hide()
        };
    }
    if has_new_sides {
        publish(app);
    }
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
        let screens = read_screens(&window);
        let layout = shared.lock().layout.clone().unwrap_or_default();
        keep_spot(&shared, place::dropped(at, &layout, &screens.all));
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

fn keep_spot(shared: &Shared, spot: Option<Spot>) {
    if let Some(spot) = spot {
        shared.lock().spot = Some(spot.clone());
        let _ = save_spot(&shared.spot_file, &spot);
    }
}
