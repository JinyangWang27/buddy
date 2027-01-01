//! Reads the cursor about 30 times a second and lets the mouse through the window wherever nothing is drawn.
//!
//! This needs no permission: `cursor_position` reads where the cursor is, and no global hook sees its events.
//! The window takes the mouse from a press until its release, also while it is dragged, so that a frame that changes
//! under the cursor cannot let the rest of a drag fall through to the app behind.

use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use buddy_desktop_core::hit::{self, DRAGGING, FAR};
use buddy_desktop_core::place::Point;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::settings::{end_pull, pull};
use crate::state::{PET, Shared};
use crate::threads::on_main;
use crate::{desk, page, platform, present, status};

/// How often to look whether the screens have changed. One that is unplugged takes the pet to the main one.
const SCREENS: Duration = Duration::from_secs(2);

/// Each reading is done on the main thread, where the cursor, the window and its scale are of the same moment. The
/// thread here only keeps the time, and never sends a second one before the first is done.
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let mut wait = FAR;
        let mut screens_at = Instant::now();
        loop {
            thread::sleep(wait);
            let checks_screens = screens_at.elapsed() >= SCREENS;
            if checks_screens {
                screens_at = Instant::now();
            }
            let (answer, reading) = mpsc::channel();
            on_main(&app, move |app| {
                if checks_screens {
                    follow_screens(app);
                }
                let _ = answer.send(look(app).unwrap_or(FAR));
            });
            let Ok(next) = reading.recv() else {
                // The app quits.
                break;
            };
            wait = next;
        }
    });
}

/// Puts the pet in its place again if a screen came, went or changed.
fn follow_screens(app: &AppHandle) {
    let Some(window) = app.get_webview_window(PET) else {
        return;
    };
    let spot = app.state::<Arc<Shared>>().lock().desk.spot.clone();
    let screens = desk::read_screens(&window, spot.as_ref());
    // None at all is a moment of change, or a closed lid. The pet stays where it is.
    let has_changed = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        !screens.all.is_empty() && screens != inner.desk.screens
    };
    // Windows may have moved the window itself, also while a screen was away for less than the time between two looks.
    if has_changed || platform::SHARES_PIXELS {
        present::settle(app);
    }
}

/// One reading. Returns how long to wait for the next.
fn look(app: &AppHandle) -> Option<Duration> {
    let window = app.get_webview_window(PET)?;
    let shared = app.state::<Arc<Shared>>();
    // The page does not hear every release: not one outside the window, and none that ends a drag.
    let button = platform::is_button_held(&window);
    if button == Some(false) {
        let drag = {
            let mut inner = shared.lock();
            inner.pointer.held = false;
            inner.pointer.dragging.take()
        };
        if let Some(drag) = drag {
            present::drop_pet(app, drag);
        }
        end_pull(app);
    }
    if !window.is_visible().ok()? {
        return None;
    }
    let cursor = desk::cursor(app, &window)?;
    if take_along(app, &window, cursor) {
        return Some(DRAGGING);
    }
    let window_at = desk::position(&window)?;
    let (through, hover, wait) = {
        let mut inner = shared.lock();
        let point = (cursor.0 - window_at.0, cursor.1 - window_at.1);
        let layout = inner.page.layout.as_ref()?;
        let is_hit = hit::hits(layout, inner.stream.image(), point);
        let wait = hit::interval(layout, point);
        let through = hit::lets_through(inner.pointer.held, is_hit);
        let has_changed = inner.pointer.ignoring != Some(through);
        inner.pointer.ignoring = Some(through);
        // The button itself is asked too, because the page tells of a press a moment later.
        let is_held = inner.pointer.held || button == Some(true);
        let is_over = hit::stays_over(is_held, inner.pointer.hovering, is_hit);
        let has_moved = inner.pointer.hovering != is_over;
        inner.pointer.hovering = is_over;
        (
            has_changed.then_some(through),
            has_moved.then_some(is_over),
            // Often while a drag may begin.
            if inner.pointer.held { hit::NEAR } else { wait },
        )
    };
    if let Some(through) = through {
        let _ = window.set_ignore_cursor_events(through);
    }
    if let Some(hover) = hover {
        self::hover(app, hover);
    }
    Some(wait)
}

/// Lets the pet follow the hand that drags it or gives it another size. Whether there is one.
pub fn take_along(app: &AppHandle, window: &WebviewWindow, cursor: Point) -> bool {
    let (drag, is_pulled) = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        (
            inner.pointer.dragging,
            inner
                .desk
                .resizing
                .is_some_and(|resizing| resizing.is_pulled()),
        )
    };
    if is_pulled {
        pull(app, cursor.1);
    } else if let Some(drag) = drag {
        desk::drag_along(app, window, drag, cursor);
    } else {
        return false;
    }
    true
}

/// The cursor came onto the pet or left it, as `look` found, or as the system told.
pub fn hover(app: &AppHandle, is_over: bool) {
    page::show_hover(app, is_over);
    if is_over {
        // A right click may follow.
        status::ask_status_soon(app);
    }
}
