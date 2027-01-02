//! The window for a note, which `Take a note…` in the menu opens. It is an ordinary window and takes the keyboard, which
//! the pet never does.
//!
//! It is made when it is first wanted, and hidden when it is closed. So the text is only in its page, and is still there
//! the next time. Nothing of it is logged or kept in the state.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

use buddy_desktop_core::note::{self, Whom, folders, sessions};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, Webview, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

use crate::present::{self, tell};
use crate::state::{NOTE, PET, Shared};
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
pub fn ready(app: &AppHandle, opened: Channel<bool>) {
    let shared = app.state::<Arc<Shared>>();
    hear(&shared, opened);
    if shared.is_note_wanted.load(Ordering::Acquire) {
        show(app);
    } else if is_open(app) {
        // It missed the opening.
        tell_page(&shared, false);
    }
}

/// From now on, this page hears of each opening.
fn hear(shared: &Shared, opened: Channel<bool>) {
    let before = shared.lock().note.opened.replace(opened);
    // Its end goes to the page, and nothing does while the lock is held.
    drop(before);
}

/// Tells the page that the user has opened the window, and whether it was hidden until then. The page cannot see that by
/// itself: on Windows, a web view counts as visible while its window is hidden. The channel needs no permission, as one
/// for events would, with which the page could also hear what is for the pet.
fn tell_page(shared: &Shared, was_hidden: bool) {
    let opened = shared.lock().note.opened.clone();
    if let Some(opened) = opened {
        let _ = opened.send(was_hidden);
    }
}

/// Shows the window beside the pet, or where it is if it shows already, with the keyboard. On the main thread.
fn show(app: &AppHandle) {
    let Some(window) = app.get_webview_window(NOTE) else {
        return;
    };
    let shared = app.state::<Arc<Shared>>();
    shared.is_note_wanted.store(false, Ordering::Release);
    let was_hidden = !window.is_visible().unwrap_or(false);
    // First, so that the cursor is in the field by the time the window has the keyboard.
    tell_page(&shared, was_hidden);
    if was_hidden && let Some(place) = desk::beside_pet(app, &window, present::is_visible(app)) {
        let _ = window.set_position(place);
    }
    platform::remember_front();
    let _ = window.show();
    give_keyboard(&window);
}

fn give_keyboard(window: &WebviewWindow) {
    let _ = window.set_focus();
    // Also within the window, whose page may not have had it yet.
    let _ = AsRef::<Webview>::as_ref(window).set_focus();
}

/// Hides the window with all that is typed in it. On the main thread.
pub fn close(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(NOTE) {
        platform::put_away(app, &window);
    }
}

fn ended<T>() -> Result<T, String> {
    Err("The app is about to end.".into())
}

/// What came of a command of `buddy`, for the page.
async fn answer<T: Send + 'static>(
    app: &AppHandle,
    run: impl FnOnce(&Path, &[(OsString, OsString)]) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (answer, mut result) = tauri::async_runtime::channel(1);
    run_buddy(app, run, move |_, came| {
        let _ = answer.try_send(came);
    });
    result.recv().await.unwrap_or_else(ended)
}

/// Asks `buddy` what a note can be taken for. The window is open by then and does not wait for this.
pub async fn listed(app: &AppHandle) -> Option<sessions::Listed> {
    let listed = answer(app, |buddy, env| Ok(sessions::list(buddy, env)));
    listed.await.ok().flatten()
}

/// Lets the user pick a folder and adds it to the list. `None` if they picked none.
pub async fn add_folder(app: &AppHandle) -> Result<Option<sessions::Folder>, String> {
    let Some(folder) = pick_folder(app).await? else {
        return Ok(None);
    };
    let added = answer(app, move |buddy, env| folders::add(&folder, buddy, env));
    added.await.map(Some)
}

pub async fn remove_folder(app: &AppHandle, path: String) -> Result<(), String> {
    answer(app, move |buddy, env| folders::remove(&path, buddy, env)).await
}

/// Opens the dialog of the system for a folder, on the window for a note, which stays as it is behind it.
async fn pick_folder(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let (answer, mut result) = tauri::async_runtime::channel(1);
    on_main(app, move |app| {
        let Some(window) = app.get_webview_window(NOTE) else {
            return;
        };
        let app = app.clone();
        keep_pet_on_top(&app, false);
        let dialog = app.dialog().file().set_title("Add a folder");
        // Without a window of its own, macOS would hang the dialog on any other one, such as the pet.
        dialog.set_parent(&window).pick_folder(move |folder| {
            let _ = answer.try_send(folder.and_then(|folder| folder.into_path().ok()));
            // The user is in the dialog until then, so the window takes the keyboard from no other app. One that they have
            // closed meanwhile stays closed.
            on_main(&app, |app| {
                keep_pet_on_top(app, true);
                if let Some(window) = app.get_webview_window(NOTE).filter(|_| is_open(app)) {
                    give_keyboard(&window);
                }
            });
        });
    });
    result.recv().await.map_or_else(ended, Ok)
}

/// The window for a note opens beside the pet, and the dialog on it is larger. So a pet on top would cover the buttons of
/// the dialog, and take the clicks on them.
fn keep_pet_on_top(app: &AppHandle, is_on_top: bool) {
    if let Some(pet) = app.get_webview_window(PET) {
        let _ = pet.set_always_on_top(is_on_top);
    }
}

/// Runs `buddy note` with this text, for this session or this folder if there is one. Once that worked, the window goes. If
/// it did not, the window stays and its page shows the reason. What the pet tells is a rule of the core.
pub async fn save(
    app: &AppHandle,
    text: String,
    session: Option<String>,
    folder: Option<String>,
) -> Result<(), String> {
    let (answer, mut result) = tauri::async_runtime::channel(1);
    run_buddy(
        app,
        move |buddy, env| {
            let session = session.as_deref().map(Whom::Session);
            let whom = session.or_else(|| folder.as_deref().map(Whom::Folder));
            note::take(&text, whom.unwrap_or_default(), buddy, env)
        },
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
    result.recv().await.unwrap_or_else(ended)
}

fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(NOTE)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use tauri::ipc::InvokeResponseBody;

    use super::*;

    #[test]
    fn the_page_that_loaded_last_hears_of_each_opening() {
        let folder = std::env::temp_dir().join("buddy-no-such-folder");
        let shared = Shared::new(folder.join("settings.json"), folder.join("position.json"));
        // Nobody listens yet.
        tell_page(&shared, true);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let page = |name: &'static str| {
            let heard = Arc::clone(&heard);
            Channel::new(move |body| {
                let InvokeResponseBody::Json(body) = body else {
                    panic!("no JSON");
                };
                heard.lock().unwrap().push(format!("{name} {body}"));
                Ok(())
            })
        };
        hear(&shared, page("first"));
        tell_page(&shared, true);
        tell_page(&shared, false);
        hear(&shared, page("second"));
        tell_page(&shared, true);
        assert_eq!(
            *heard.lock().unwrap(),
            ["first true", "first false", "second true"]
        );
    }
}
