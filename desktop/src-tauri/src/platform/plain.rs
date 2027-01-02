//! For a system on which the pet is an ordinary window: `desk` places it, and `pointer` reads the cursor.

use tauri::{AppHandle, Manager, WindowEvent};

use crate::state::PET;

pub fn refuse(why: &str, _is_at_login: bool) {
    eprintln!("buddy-desktop: {why}");
}

pub fn on_window_event(_event: &WindowEvent) {}

pub fn settle(_app: &AppHandle) -> bool {
    false
}

pub fn follow_view() {}

pub fn keep_on_top(app: &AppHandle, is_on_top: bool) {
    if let Some(pet) = app.get_webview_window(PET) {
        let _ = pet.set_always_on_top(is_on_top);
    }
}
