//! What the page asks for: the commands that it can call.

use std::sync::Arc;

use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::place::Point;
use tauri::{AppHandle, Emitter, WebviewWindow};

use crate::jump::click;
use crate::present::{self, publish};
use crate::settings::end_pull;
use crate::state::{PET, Shared};
use crate::{desk, platform, tray};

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

/// A press on the pet, or its release.
#[tauri::command]
pub fn hold(
    app: AppHandle,
    window: WebviewWindow,
    shared: tauri::State<'_, Arc<Shared>>,
    held: bool,
) {
    // Another button, or the window losing the focus, is no release.
    if !held && platform::is_button_held(&window) == Some(true) {
        return;
    }
    let drag = {
        let mut inner = shared.lock();
        inner.pointer.held = held;
        if held {
            inner.pointer.ignoring = Some(false);
        }
        inner.pointer.dragging.take()
    };
    if held {
        let _ = window.set_ignore_cursor_events(false);
    }
    if let Some(drag) = drag {
        present::drop_pet(&app, drag);
    }
    end_pull(&app);
}

/// The mouse moved with the button held on the pet, since a press at `press` on the page. From now on `pointer` moves the window along, until the release.
#[tauri::command]
pub fn dragging(
    app: AppHandle,
    window: WebviewWindow,
    shared: tauri::State<'_, Arc<Shared>>,
    press: Point,
    ratio: f64,
) {
    let unit = platform::page_unit(&window, ratio);
    if shared.lock().desk.resizing.is_some() {
        if let Some(cursor) = desk::cursor(&app, &window)
            && let Some(resizing) = &mut shared.lock().desk.resizing
        {
            resizing.grab(cursor.1, unit);
        }
        return;
    }
    let drag = desk::grab(&app, &window, (press.0 * unit, press.1 * unit));
    shared.lock().pointer.dragging = drag;
    publish(&app);
}

#[tauri::command]
pub fn open(app: AppHandle) {
    click(&app);
}

/// The menu at the pointer, the same as that of the menu bar.
#[tauri::command]
pub fn menu(app: AppHandle, window: WebviewWindow, menus: tauri::State<'_, tray::Menus>) {
    crate::threads::trace("menu asked");
    tray::with_menu(&app, || {
        crate::threads::trace("menu opens");
        platform::with_menu(&window, || {
            let _ = window.popup_menu(&menus.menu);
        });
        crate::threads::trace("menu closed");
    });
}
