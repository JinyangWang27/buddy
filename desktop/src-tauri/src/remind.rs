//! The notification about a session that has waited for long, and the click on it.

use std::sync::Arc;
use std::time::SystemTime;

use buddy_desktop_core::remind;
use buddy_desktop_core::stream::Phase;
use tauri::{AppHandle, Manager};

use crate::jump::jump_by_choice;
use crate::platform;
use crate::state::Shared;
use crate::threads::on_main;

/// Goes to the session with this event after a click on a notification. While the app starts, that waits until the
/// supervisor has looked for the program.
pub fn go_to(app: &AppHandle, id: String) {
    {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        if inner.program.buddy.is_none() && matches!(inner.stream.phase, Phase::Starting(_)) {
            inner.remind.awaited = Some(id);
            return;
        }
    }
    jump_by_choice(app, move |opener, buddy, env| {
        opener.open_this(&id, buddy, env)
    });
}

/// Goes where a click wanted to before the supervisor had looked for the program. Without one, the pet says so.
pub fn go_to_awaited(app: &AppHandle) {
    let awaited = app.state::<Arc<Shared>>().lock().remind.awaited.take();
    if let Some(id) = awaited {
        on_main(app, move |app| go_to(app, id));
    }
}

/// Shows a notification once a session of this device has waited for long and nobody opened its bottle. The supervisor
/// asks, several times a second.
pub fn remind(app: &AppHandle) {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.map_or(0, |now| now.as_millis() as u64);
    let notice = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let inner = &mut *inner;
        let Some(state) = inner.stream.live_state() else {
            return;
        };
        let is_quiet = remind::is_quiet(inner.showing.hiding.is_some(), inner.showing.switch);
        let after = inner.settings.now().remind_after;
        inner.remind.reminders.due(state, after, now, is_quiet)
    };
    if let Some(notice) = notice {
        on_main(app, move |app| platform::notify(app, &notice));
    }
}
