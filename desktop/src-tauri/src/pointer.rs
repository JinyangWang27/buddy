//! Reads the cursor about 30 times a second and lets the mouse through the window wherever nothing is drawn.
//!
//! This needs no permission: `cursor_position` reads where the cursor is, and no global hook sees its events.
//! The window takes the mouse from a press until its release, also while it is dragged, so that a frame that changes
//! under the cursor cannot let the rest of a drag fall through to the app behind.

use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use buddy_desktop_core::hit::{self, FAR};
use buddy_desktop_core::place::points;
use tauri::{AppHandle, Emitter, Manager};

use crate::app::{PET, Shared, on_main};
use crate::desk;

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
    let screens = desk::read_screens(&window);
    // None at all is a moment of change, or a closed lid. The pet stays where it is.
    let has_changed = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        !screens.all.is_empty() && screens != inner.screens
    };
    if has_changed {
        desk::settle(app);
    }
}

/// One reading. Returns how long to wait for the next.
fn look(app: &AppHandle) -> Option<Duration> {
    let window = app.get_webview_window(PET)?;
    let shared = app.state::<Arc<Shared>>();
    // The page does not hear every release: not one outside the window, and none that ends a drag.
    if desk::is_button_held(&window) == Some(false) {
        let dragged_from = {
            let mut inner = shared.lock();
            inner.held = false;
            inner.dragging.take()
        };
        if let Some(start) = dragged_from {
            desk::drop_pet(app, start);
        }
    }
    if !window.is_visible().ok()? {
        return None;
    }
    let cursor = app.cursor_position().ok()?;
    let window_at = desk::position(&window)?;
    let (through, hover, wait) = {
        let mut inner = shared.lock();
        let cursor = points((cursor.x, cursor.y), inner.screens.main_scale);
        let point = (cursor.0 - window_at.0, cursor.1 - window_at.1);
        let layout = inner.layout.as_ref()?;
        let is_hit = hit::hits(layout, inner.stream.image(), point);
        let wait = hit::interval(layout, point);
        let through = hit::lets_through(inner.held, is_hit);
        let has_changed = inner.ignoring != Some(through);
        inner.ignoring = Some(through);
        // During a drag, the cursor may run ahead of the window. What is open stays open.
        let has_moved = inner.hovering != is_hit && inner.dragging.is_none();
        if has_moved {
            inner.hovering = is_hit;
        }
        (
            has_changed.then_some(through),
            has_moved.then_some(is_hit),
            // Faster while a drag may end.
            if inner.held { hit::NEAR } else { wait },
        )
    };
    if let Some(through) = through {
        let _ = window.set_ignore_cursor_events(through);
    }
    if let Some(hover) = hover {
        let _ = app.emit_to(PET, "hover", hover);
    }
    Some(wait)
}
