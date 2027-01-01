//! Whether the pet shows: `buddy desktop on` and `off`, hiding it for a while, and opening the app again.

use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Instant, SystemTime};

use buddy_desktop_core::hide::Hiding;
use buddy_desktop_core::remind::Clicked;
use buddy_desktop_core::switch;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::present::{settle_and_publish, settle_soon_and_publish, show_switch, tell};
use crate::state::Shared;
use crate::threads::{on_main, run_buddy};

/// Runs `buddy desktop on` or `off`. If it worked, it counts at once, also while no stream runs that would say so.
pub fn turn(app: &AppHandle, on: bool) {
    let run = move |buddy: &Path, env: &[_]| switch::turn(on, buddy, env);
    run_buddy(app, run, move |app, turned| match turned {
        Ok(()) => {
            let is_turned_on = app.state::<Arc<Shared>>().lock().showing.switch.set(on);
            follow_switch(app, is_turned_on);
        }
        Err(why) => tell(app, &why),
    });
}

/// Shows or hides the pet after the switch was heard of or changed. `is_turned_on` says that it was off before.
pub fn follow_switch(app: &AppHandle, is_turned_on: bool) {
    if is_turned_on {
        // The user just asked for the pet, so it does not stay hidden for a while either.
        hide(app, None);
    } else {
        // The menu follows too: what needs a pet that shows is gray.
        settle_and_publish(app);
    }
    let (switch, asks) = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let switch = inner.showing.switch;
        let is_for_click = inner.remind.clicked.explains_start(Instant::now());
        (
            switch,
            inner.showing.asks_if_off.heard(switch, is_for_click),
        )
    };
    show_switch(app, switch);
    if asks {
        ask_to_turn_on(app);
    }
}

/// The app was opened while it runs, by the user or, on macOS, for a click on a notification. That one goes to a
/// session, and leaves a pet that is hidden or off as it is.
pub fn opened_again(app: &AppHandle) {
    let app = app.clone();
    // Never on the thread that tells this: tao may still hold its own lock.
    thread::spawn(move || {
        if cfg!(target_os = "macos") {
            thread::sleep(Clicked::LAG);
        }
        let shared = app.state::<Arc<Shared>>();
        let is_for_click = shared.lock().remind.clicked.explains_start(Instant::now());
        if !is_for_click {
            on_main(&app, opened);
        }
    });
}

/// The user wants to see the pet, or opened the app while it runs: shows it, or says why it does not show.
pub fn opened(app: &AppHandle) {
    let asks = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let switch = inner.showing.switch;
        inner.showing.asks_if_off.opened(switch)
    };
    if asks {
        ask_to_turn_on(app);
    } else {
        hide(app, None);
    }
}

fn ask_to_turn_on(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    if std::mem::replace(&mut shared.lock().showing.is_asking, true) {
        return;
    }
    let handle = app.clone();
    app.dialog()
        .message(
            "The desktop pet is turned off on this device, with buddy desktop off. Turn it on?",
        )
        .title("Buddy")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Turn on".into(),
            "Leave it off".into(),
        ))
        .show(move |is_yes| {
            handle.state::<Arc<Shared>>().lock().showing.is_asking = false;
            if is_yes {
                turn(&handle, true);
            }
        });
}

/// Hides the pet for that many minutes, or shows it again. `buddy frames` keeps running, so that the state is fresh when
/// it comes back.
pub fn hide(app: &AppHandle, minutes: Option<u64>) {
    let now = (Instant::now(), SystemTime::now());
    app.state::<Arc<Shared>>().lock().showing.hiding =
        minutes.map(|minutes| Hiding::new(minutes, now));
    settle_and_publish(app);
}

/// Shows the pet again once its time is up. The supervisor asks, several times a second.
pub fn end_hiding(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let now = (Instant::now(), SystemTime::now());
    let ended = shared
        .lock()
        .showing
        .hiding
        .take_if(|hiding| hiding.is_over(now));
    if ended.is_some() {
        settle_soon_and_publish(app);
    }
}
