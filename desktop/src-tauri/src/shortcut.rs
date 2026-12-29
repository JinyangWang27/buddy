//! The key for the next session, which does from any app what a click on the pet does, also while the pet is hidden or
//! turned off. `platform` takes it from the system. Where only the desktop itself can bind a key, that key runs
//! `buddy-desktop --next`, and the app that is open hears of it.

use std::sync::Arc;

use buddy_desktop_core::shortcut;
use buddy_desktop_core::text;
use tauri::{AppHandle, Manager};

use crate::app::{self, Shared};
use crate::{platform, tray};

/// The argument that asks the app that is open for the next session.
pub const NEXT: &str = "--next";

/// Takes or gives back the key as the settings say, on the main thread. If that fails, the menu and a line beside the
/// pet say so for as long as it is turned on.
pub fn follow(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let settings = shared.lock().settings.clone();
    let is_on = settings.shortcut_on;
    let wanted = settings.shortcut();
    let key = wanted.as_ref().ok();
    let taken = platform::take_key(app, key.filter(|_| is_on));
    let failure = match &wanted {
        Err(why) if is_on => Some(why.clone()),
        _ => taken.err(),
    };
    let title = shortcut::title(key, failure.is_none());
    shared.lock().shortcut_error = failure.map(|why| {
        // What the settings say, if it is no key.
        let said = settings.shortcut.as_deref().unwrap_or_default();
        let key = key.map_or_else(|| text::clean(said, 40), |key| key.shown());
        shortcut::complaint(&key, &why)
    });
    tray::show_shortcut(app, &title, is_on);
    app::publish(app);
}

/// Turns it on or off from the menu.
pub fn toggle(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let wanted = !shared.lock().settings.shortcut_on;
    app::change_settings(app, |settings| settings.shortcut_on = wanted);
    follow(app);
    let error = shared.lock().shortcut_error.clone();
    // Beside a pet that shows, the line says it.
    if let Some(error) = error
        && !app::is_visible(app)
    {
        app::tell(app, &error);
    }
}
