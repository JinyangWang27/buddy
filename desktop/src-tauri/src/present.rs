//! Shows a change: the one place that sends to the page, settles the window and refreshes the menu together. The
//! features change the state and then call this.
//!
//! None of it is called with the lock held. There is one function for each order in which something is shown. Two that
//! differ only in that order stay two.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use buddy_desktop_core::aim::Drag;
use buddy_desktop_core::open::Outcome;
use buddy_desktop_core::switch::Switch;
use buddy_desktop_core::update::Step;
use buddy_desktop_core::view::Telling;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::state::{PET, Shared};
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

/// The page first and then the window, on the main thread: another size begins or ends.
pub fn publish_and_settle(app: &AppHandle) {
    publish(app);
    settle(app);
}

/// The window first and then the page, on the main thread: the pet was hidden, shown or dropped.
pub fn settle_and_publish(app: &AppHandle) {
    settle(app);
    publish(app);
}

/// The same from another thread. The window waits for the main one.
pub fn settle_soon_and_publish(app: &AppHandle) {
    on_main(app, settle);
    publish(app);
}

/// The end of a drag, on the main thread.
pub fn drop_pet(app: &AppHandle, drag: Drag) {
    if desk::drop_pet(app, drag) {
        settle_and_publish(app);
    }
}

/// The pet has another size: the menu first and then the window, on the main thread. The page has heard of it with the
/// settings.
pub fn show_size(app: &AppHandle) {
    tray::show_sizes(app);
    settle(app);
}

/// The level unlocked something: the menu first and then the page, on the main thread.
pub fn show_unlocked(app: &AppHandle) {
    tray::show_sizes(app);
    publish(app);
}

/// Which key goes to the next session and whether it is turned on, in the menu. Then the page, with why it does not work.
pub fn show_shortcut(app: &AppHandle, title: &str, is_on: bool) {
    tray::show_shortcut(app, title, is_on);
    publish(app);
}

/// How far a look for updates is, in the menu and then on the page.
pub fn show_update(app: &AppHandle, step: Step) {
    tray::show_update(app, step);
    publish(app);
}

/// How `buddy desktop` is set, only in the menu.
pub fn show_switch(app: &AppHandle, switch: Switch) {
    tray::show_switch(app, switch);
}

/// Shows it in the bubble for a while, or in a window while the pet is not there. That is one at a time: a key is
/// quickly pressed again.
pub fn show_outcome(app: &AppHandle, outcome: Outcome) {
    match Telling::of(outcome, is_visible(app)) {
        Telling::Bubble(outcome) => page::show_opened(app, outcome),
        Telling::Window(text) => {
            let shared = app.state::<Arc<Shared>>();
            if std::mem::replace(&mut shared.lock().page.is_telling, true) {
                return;
            }
            let handle = app.clone();
            app.dialog().message(text).title("Buddy").show(move |_| {
                handle.state::<Arc<Shared>>().lock().page.is_telling = false;
            });
        }
        Telling::Nothing => {}
    }
}

pub fn is_visible(app: &AppHandle) -> bool {
    app.get_webview_window(PET)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

/// Tells the user something as the answer to what they did.
pub fn tell(app: &AppHandle, text: &str) {
    show_outcome(app, Outcome::note(text));
}
