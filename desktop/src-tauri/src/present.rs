//! Shows a change: the one place that sends to the page, settles the window and refreshes the menu together.
//!
//! None of it is called with the lock held.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use buddy_desktop_core::aim::Drag;
use tauri::{AppHandle, Manager};

use crate::state::Shared;
use crate::threads::on_main;
use crate::{desk, page, platform, tray};

/// Sends the page the view as it is once the main thread gets to it, with the pictures it lacks before it. All views
/// go this way, so none can overtake a newer one. The caller must not hold the lock.
pub fn publish(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    if !shared.is_publishing.swap(true, Ordering::AcqRel) {
        on_main(app, publish_now);
    }
}

fn publish_now(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    // First, so that a change from now on is sent again.
    shared.is_publishing.store(false, Ordering::Release);
    let sent = page::send(app);
    if sent.is_new_menu {
        tray::follow(app);
    }
    if sent.begins {
        settle(app);
    }
    platform::follow_view();
}

/// Has the window follow the state, on the main thread. The page hears of it if its texts go to another side.
pub fn settle(app: &AppHandle) {
    if desk::settle(app) {
        publish(app);
    }
}

/// The end of a drag, on the main thread.
pub fn drop_pet(app: &AppHandle, drag: Drag) {
    if desk::drop_pet(app, drag) {
        settle(app);
        publish(app);
    }
}
