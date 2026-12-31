//! Changes the settings: the size of the pet, which can also be pulled, and what its level unlocks.

use std::sync::Arc;

use buddy_desktop_core::resize::Resizing;
use buddy_desktop_core::settings::Settings;
use tauri::{AppHandle, Manager};

use crate::present::{is_visible, publish, publish_and_settle, show_size, show_unlocked, tell};
use crate::state::Shared;

/// Changes the size in the settings. Whoever was about to give the pet another one is done with that.
pub fn change_size(app: &AppHandle, change: impl Fn(&mut Settings)) {
    app.state::<Arc<Shared>>().lock().stop_resizing();
    change_settings(app, change);
    show_size(app);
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
                inner.desk.resizing_at = inner.first_spot();
            }
            inner.desk.resizing = Some(Resizing::new(inner.settings.now().pet_height()));
        }
        is_visible && is_drawn
    };
    if !is_there {
        return tell(
            app,
            "The pet has to show for that. Show it, then choose this again",
        );
    }
    publish_and_settle(app);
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
        shared.keep_spot(at);
        change_size(app, |settings| settings.resize(resizing.height()));
    }
}

/// Changes the settings, in the file too if it can be read, and lets the views follow. The lock is held during `change`,
/// so that must not take it.
pub fn change_settings(app: &AppHandle, change: impl Fn(&mut Settings)) {
    let shared = app.state::<Arc<Shared>>();
    let was_mended = shared.lock().settings.change(change);
    publish(app);
    if was_mended {
        // The rest of the file counts from now on too.
        shared.request_restart();
    }
}

/// Keeps what there is to tell of a level that rose, and unlocks what it has, if that is anything new.
pub fn reach_level(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let is_new = {
        let mut inner = shared.lock();
        let level = inner.stream.level.clone();
        level.is_some_and(|level| inner.settings.reach(&level))
    };
    if is_new {
        show_unlocked(app);
    }
}
