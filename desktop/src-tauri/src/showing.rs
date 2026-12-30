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

use crate::page::{publish, tell};
use crate::shared::{Shared, on_main, run_buddy};
use crate::{desk, tray};

/// Runs `buddy desktop on` or `off`. If it worked, it counts at once, also while no stream runs that would say so.
pub fn turn(app: &AppHandle, on: bool) {
    let run = move |buddy: &Path, env: &[_]| switch::turn(on, buddy, env);
    run_buddy(app, run, move |app, turned| match turned {
        Ok(()) => {
            let is_turned_on = app.state::<Arc<Shared>>().lock().switch.set(on);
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
        desk::settle(app);
    }
    let (switch, asks) = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let is_known = inner.switch.is_known();
        let asks = is_known
            && std::mem::take(&mut inner.asks_if_off)
            && !inner.switch.is_on()
            && !inner.clicked.explains_start(Instant::now());
        (inner.switch, asks)
    };
    tray::show_switch(app, switch);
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
        let is_for_click = shared.lock().clicked.explains_start(Instant::now());
        if !is_for_click {
            on_main(&app, opened);
        }
    });
}

/// The user wants to see the pet, or opened the app while it runs: shows it, or says why it does not show.
pub fn opened(app: &AppHandle) {
    let is_on = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        // Nothing has said so yet. If the pet turns out to be off, the question comes then.
        inner.asks_if_off |= !inner.switch.is_known();
        inner.switch.is_on()
    };
    if is_on {
        hide(app, None);
    } else {
        ask_to_turn_on(app);
    }
}

fn ask_to_turn_on(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    if std::mem::replace(&mut shared.lock().is_asking, true) {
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
            handle.state::<Arc<Shared>>().lock().is_asking = false;
            if is_yes {
                turn(&handle, true);
            }
        });
}

/// Hides the pet for that many minutes, or shows it again. `buddy frames` keeps running, so that the state is fresh when
/// it comes back.
pub fn hide(app: &AppHandle, minutes: Option<u64>) {
    let now = (Instant::now(), SystemTime::now());
    app.state::<Arc<Shared>>().lock().hiding = minutes.map(|minutes| Hiding::new(minutes, now));
    desk::settle(app);
    publish(app);
}

/// Shows the pet again once its time is up. The supervisor asks, several times a second.
pub fn end_hiding(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let now = (Instant::now(), SystemTime::now());
    let ended = shared.lock().hiding.take_if(|hiding| hiding.is_over(now));
    if ended.is_some() {
        on_main(app, desk::settle);
        publish(app);
    }
}
