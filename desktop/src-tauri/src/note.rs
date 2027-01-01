//! The window for a note, which `Take a note…` in the menu opens. It is an ordinary window and takes the keyboard, which
//! the pet never does.
//!
//! It is made when it is first wanted, and hidden when it is closed. So the text is only in its page, and is still there
//! the next time. Nothing of it is logged or kept in the state.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

use buddy_desktop_core::note;
use tauri::{AppHandle, Manager, Webview, WebviewWindowBuilder};

use crate::present::{self, tell};
use crate::state::{NOTE, Shared};
use crate::threads::{on_main, run_buddy};
use crate::{desk, platform};

/// The user wants to take a note: opens the window, or brings the one that is open to the front.
pub fn open(app: &AppHandle) {
    if app.get_webview_window(NOTE).is_some() {
        return show(app);
    }
    let shared = app.state::<Arc<Shared>>();
    if shared.is_note_wanted.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    // Not from within an event, where Windows would wait for itself. It shows once its page has loaded, so that no empty
    // window shows before.
    thread::spawn(move || {
        if let Err(e) = make(&app) {
            let shared = app.state::<Arc<Shared>>();
            shared.is_note_wanted.store(false, Ordering::Release);
            on_main(&app, move |app| {
                tell(app, &format!("The window for a note did not open: {e}"));
            });
        }
    });
}

/// Its height in `tauri.conf.json` is that of the page on Windows and Linux. On a Mac, where Tauri lets the content reach
/// under the title bar, it is that of the whole window.
fn make(app: &AppHandle) -> tauri::Result<()> {
    let mut windows = app.config().app.windows.iter();
    let config = windows.find(|window| window.label == NOTE);
    let config = config.ok_or(tauri::Error::WindowNotFound)?;
    WebviewWindowBuilder::from_config(app, config)?.build()?;
    Ok(())
}

/// The page of the window has loaded. It does so anew after it has crashed, and then nobody has asked for the window. So
/// that stays hidden, or shows on without taking the keyboard.
pub fn ready(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    if shared.is_note_wanted.load(Ordering::Acquire) {
        show(app);
    }
}

/// Shows the window beside the pet, or where it is if it shows already, with the keyboard. On the main thread.
fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window(NOTE) else {
        return;
    };
    let shared = app.state::<Arc<Shared>>();
    shared.is_note_wanted.store(false, Ordering::Release);
    if !window.is_visible().unwrap_or(false)
        && let Some(place) = desk::beside_pet(app, &window, present::is_visible(app))
    {
        let _ = window.set_position(place);
    }
    platform::remember_front();
    let _ = window.show();
    let _ = window.set_focus();
    // Also within the window, whose page may not have had it yet.
    let _ = AsRef::<Webview>::as_ref(&window).set_focus();
}

/// Hides the window with all that is typed in it. On the main thread.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(NOTE) {
        platform::put_away(app, &window);
    }
}

/// Asks `buddy` for the sessions that a note can be taken for. The window is open by then and does not wait for this.
pub async fn sessions(app: &AppHandle) -> Option<Vec<note::sessions::Session>> {
    let (answer, mut result) = tauri::async_runtime::channel(1);
    run_buddy(
        app,
        |buddy, env| Ok(note::sessions::list(buddy, env)),
        move |_, listed| {
            let _ = answer.try_send(listed.ok().flatten());
        },
    );
    result.recv().await.flatten()
}

/// Runs `buddy note` with this text, for this session if there is one. Once that worked, the window goes. If it did not,
/// the window stays and its page shows the reason. What the pet tells is a rule of the core.
pub async fn save(app: &AppHandle, text: String, session: Option<String>) -> Result<(), String> {
    let (answer, mut result) = tauri::async_runtime::channel(1);
    run_buddy(
        app,
        move |buddy, env| note::take(&text, session.as_deref(), buddy, env),
        move |app, taken| {
            let _ = answer.try_send(taken.as_ref().map(drop).map_err(Clone::clone));
            let has_window = is_open(app);
            if taken.is_ok() {
                close(app);
            }
            if let Some(told) = note::telling(&taken, has_window, present::is_visible(app)) {
                tell(app, told);
            }
        },
    );
    let ended = || Err("The app is about to end.".into());
    result.recv().await.unwrap_or_else(ended)
}

fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(NOTE)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}
