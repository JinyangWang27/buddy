//! Changes the settings: the size of the pet, which can also be pulled, and what its level unlocks.

use std::sync::Arc;

use buddy_desktop_core::resize::Resizing;
use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::unlock::News;
use tauri::{AppHandle, Manager};

use crate::page::{is_visible, publish, tell};
use crate::state::{Shared, settings_error};
use crate::{desk, tray};

/// Changes the size in the settings. Whoever was about to give the pet another one is done with that.
pub fn change_size(app: &AppHandle, change: impl Fn(&mut Settings)) {
    app.state::<Arc<Shared>>().lock().stop_resizing();
    change_settings(app, change);
    tray::show_sizes(app);
    desk::settle(app);
}

/// Has the pet wait for the user to pull it to another size. The page says how.
pub fn begin_resizing(app: &AppHandle) {
    let is_visible = is_visible(app);
    let is_there = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let is_drawn = inner
            .page
            .layout
            .as_ref()
            .is_some_and(|layout| layout.pet.is_some());
        if is_visible && is_drawn {
            if inner.desk.spot.is_none() && inner.desk.resizing_at.is_none() {
                inner.desk.resizing_at = desk::first_spot(&inner);
            }
            inner.desk.resizing = Some(Resizing::new(inner.settings.now.pet_height()));
        }
        is_visible && is_drawn
    };
    if !is_there {
        return tell(
            app,
            "The pet has to show for that. Show it, then choose this again",
        );
    }
    publish(app);
    desk::settle(app);
}

/// The hand that pulls the pet is at this height.
pub fn pull(app: &AppHandle, y: f64) {
    let shared = app.state::<Arc<Shared>>();
    let has_changed = shared
        .lock()
        .desk
        .resizing
        .as_mut()
        .is_some_and(|resizing| resizing.pull(y));
    if has_changed {
        publish(app);
    }
}

/// The hand let go of the pet, which keeps the size it has now. Nothing if none pulled it.
pub fn end_pull(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let (pulled, at) = {
        let mut inner = shared.lock();
        let pulled = inner.desk.resizing.filter(Resizing::is_pulled);
        (pulled, pulled.and_then(|_| inner.desk.resizing_at.take()))
    };
    if let Some(resizing) = pulled {
        // So that it stays there with its new size.
        desk::keep_spot(&shared, at);
        change_size(app, |settings| settings.resize(resizing.height()));
    }
}

/// Changes the settings, in the file too if it can be read, and lets the views follow.
pub fn change_settings(app: &AppHandle, change: impl Fn(&mut Settings)) {
    let shared = app.state::<Arc<Shared>>();
    let changed = Settings::change(&shared.settings_file, &change);
    let was_mended = {
        let mut inner = shared.lock();
        match changed {
            Ok(settings) => {
                inner.settings.now = settings;
                inner.settings.error.take().is_some()
            }
            Err(e) => {
                change(&mut inner.settings.now);
                inner.settings.error = Some(settings_error(&e));
                false
            }
        }
    };
    publish(app);
    if was_mended {
        // The rest of the file counts from now on too.
        shared.request_restart();
    }
}

/// Unlocks what the level of the stream has, and does nothing if that is nothing new. A file that cannot be written has
/// its own message once the user changes something.
pub fn reach_level(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let reached = {
        let mut inner = shared.lock();
        let Some(level) = inner.stream.level.clone() else {
            return;
        };
        let new = inner.settings.now.reach(level.level);
        if new.is_empty() {
            return;
        }
        // What a view finds at its start is no news.
        if level.rose {
            inner.settings.news = News::new(level.level, &new);
        }
        level.level
    };
    let _ = Settings::change(&shared.settings_file, |settings| {
        settings.reach(reached);
    });
    tray::show_sizes(app);
    publish(app);
}
