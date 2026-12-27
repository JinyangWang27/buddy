//! Reads the cursor about 30 times a second and lets the mouse through the window wherever nothing is drawn.
//!
//! This needs no permission: `cursor_position` reads where the cursor is, and no global hook sees its events.
//! The window takes the mouse from a press until its release, also while it is dragged, so that a frame that changes
//! under the cursor cannot let the rest of a drag fall through to the app behind.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use buddy_desktop_core::hit::{self, FAR};
use tauri::{AppHandle, Emitter, Manager};

use crate::app::{PET, Shared};

/// A drag counts as over once the window has not moved for this long.
const DRAG_REST: Duration = Duration::from_millis(400);

pub fn start(app: AppHandle, shared: Arc<Shared>) {
    thread::spawn(move || {
        let mut wait = FAR;
        loop {
            thread::sleep(wait);
            wait = look(&app, &shared).unwrap_or(FAR);
        }
    });
}

/// One reading. Returns how long to wait for the next.
fn look(app: &AppHandle, shared: &Shared) -> Option<Duration> {
    let window = app.get_webview_window(PET)?;
    if !window.is_visible().ok()? {
        return None;
    }
    let cursor = app.cursor_position().ok()?;
    let position = window.inner_position().ok()?;
    let scale = window.scale_factor().ok()?;
    let point = hit::in_window(
        (cursor.x, cursor.y),
        (f64::from(position.x), f64::from(position.y)),
        scale,
    );
    let mut inner = shared.lock();
    if inner
        .dragging
        .is_some_and(|moved| moved.elapsed() >= DRAG_REST)
    {
        inner.dragging = None;
        inner.held = false;
    }
    // A press without a drag that left the window was released outside it, where the page does not hear it.
    let is_inside = (0.0..inner.layout.width).contains(&point.0)
        && (0.0..inner.layout.height).contains(&point.1);
    if inner.held && inner.dragging.is_none() && !is_inside {
        inner.held = false;
    }
    let is_hit = hit::hits(&inner.layout, inner.stream.image(), point);
    let through = hit::lets_through(inner.held, is_hit);
    if inner.ignoring != Some(through) {
        inner.ignoring = Some(through);
        let _ = window.set_ignore_cursor_events(through);
    }
    if inner.hovering != is_hit {
        inner.hovering = is_hit;
        let _ = app.emit_to(PET, "hover", is_hit);
    }
    // Faster while a drag may end.
    let wait = hit::interval(&inner.layout, point);
    Some(if inner.held { hit::NEAR } else { wait })
}
