//! What the pages ask for: the commands that they can call. Which page may call which is in `permissions/pages.toml`.

use std::sync::Arc;

use buddy_desktop_core::aim::{Drag, Hold};
use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::note::sessions::{Folder, Listed};
use buddy_desktop_core::place::Point;
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::jump::click;
use crate::present::{self, publish};
use crate::settings::end_pull;
use crate::state::{PET, Shared};
use crate::{desk, note, platform, pointer, tray};

/// The page has (re)loaded: it gets the whole state again, the pictures first.
#[tauri::command]
pub fn ready(app: AppHandle, shared: tauri::State<'_, Arc<Shared>>) {
    let hovering = {
        let mut inner = shared.lock();
        let mut ids: Vec<_> = inner.stream.pictures.keys().copied().collect();
        ids.sort_unstable();
        inner.page.unsent = ids;
        inner.pointer.hovering
    };
    publish(&app);
    let _ = app.emit_to(PET, "hover", hovering);
}

/// Where the page drew what, and how large the window should be. `ratio` is the page's own scale.
#[tauri::command]
pub fn layout(
    app: AppHandle,
    window: WebviewWindow,
    shared: tauri::State<'_, Arc<Shared>>,
    layout: Layout,
    ratio: f64,
) {
    let layout = layout.times(platform::page_unit(&window, ratio));
    shared.lock().page.layout = Some(layout);
    present::settle(&app);
}

/// The button went down on the pet, at `press` on the page. `ratio` is the page's own scale.
#[tauri::command]
pub fn hold(
    app: AppHandle,
    window: WebviewWindow,
    shared: tauri::State<'_, Arc<Shared>>,
    press: Point,
    ratio: f64,
) {
    let unit = platform::page_unit(&window, ratio);
    let drag = {
        let mut inner = shared.lock();
        // By what the page drew last, which is what the user pressed on.
        inner.pointer.hold =
            (inner.page.layout.as_ref()).map(|layout| Hold::new(press, unit, layout));
        inner.pointer.held = true;
        inner.pointer.ignoring = Some(false);
        inner.pointer.dragging.take()
    };
    let _ = window.set_ignore_cursor_events(false);
    let_go(&app, drag);
}

/// The page heard that the button went up.
#[tauri::command]
pub fn release(app: AppHandle, window: WebviewWindow, shared: tauri::State<'_, Arc<Shared>>) {
    // Another button, or the window losing the focus, is no release.
    if platform::is_button_held(&window) == Some(true) {
        return;
    }
    let drag = {
        let mut inner = shared.lock();
        inner.pointer.held = false;
        inner.pointer.dragging.take()
    };
    let_go(&app, drag);
}

/// The end of what the hand did with the pet, if anything.
fn let_go(app: &AppHandle, drag: Option<Drag>) {
    if let Some(drag) = drag {
        present::drop_pet(app, drag);
    }
    end_pull(app);
}

/// The mouse moved with the button held on the pet. From now on `pointer` moves the window along, or gives the pet
/// another size, until the release.
#[tauri::command]
pub fn dragging(app: AppHandle, window: WebviewWindow, shared: tauri::State<'_, Arc<Shared>>) {
    let Some(drag) = desk::grab(&app, &window) else {
        return;
    };
    {
        let mut inner = shared.lock();
        let unit = inner.pointer.hold.map_or(1.0, |hold| hold.unit);
        if let Some(resizing) = &mut inner.desk.resizing {
            resizing.grab(drag.press().1, unit);
        } else {
            inner.pointer.dragging = Some(drag);
        }
    }
    // At once, because it can be over before `pointer` looks again.
    if present::is_visible(&app)
        && let Some(cursor) = desk::cursor(&app, &window)
    {
        pointer::take_along(&app, &window, cursor);
    }
    publish(&app);
}

#[tauri::command]
pub fn open(app: AppHandle) {
    click(&app);
}

/// The menu at the pointer, the same as that of the menu bar.
#[tauri::command]
pub fn menu(app: AppHandle, window: WebviewWindow, menus: tauri::State<'_, tray::Menus>) {
    tray::with_menu(&app, || {
        platform::with_menu(&window, || {
            let _ = window.popup_menu(&menus.menu);
        });
    });
}

/// The page of the window for a note has loaded, and hears of each opening by this channel.
#[tauri::command]
pub fn note_ready(app: AppHandle, opened: Channel<bool>) {
    note::ready(&app, opened);
}

/// The sessions and the folders that a note can be taken for. `None` if nobody knows.
#[tauri::command]
pub async fn note_sessions(app: AppHandle) -> Option<Listed> {
    note::listed(&app).await
}

/// Asks the user for a folder and adds it to the list. `None` if they picked none. The error is the reason for the page
/// to show.
#[tauri::command]
pub async fn add_note_folder(app: AppHandle) -> Result<Option<Folder>, String> {
    note::add_folder(&app).await
}

/// Takes the folder with this path out of the list.
#[tauri::command]
pub async fn remove_note_folder(app: AppHandle, path: String) -> Result<(), String> {
    note::remove_folder(&app, path).await
}

/// Adds this text to the user's notes, for the session with this ID or the folder with this path if there is one. The
/// error is the reason for the page to show.
#[tauri::command]
pub async fn save_note(
    app: AppHandle,
    text: String,
    session: Option<String>,
    folder: Option<String>,
) -> Result<(), String> {
    note::save(&app, text, session, folder).await
}

#[tauri::command]
pub fn close_note(app: AppHandle) {
    note::close(&app);
}
