//! For a system on which the pet is an ordinary window: `desk` places it, and `pointer` reads the cursor.

use tauri::{AppHandle, WindowEvent};

pub fn refuse(why: &str, _is_at_login: bool) {
    eprintln!("buddy-desktop: {why}");
}

pub fn on_window_event(_event: &WindowEvent) {}

pub fn settle(_app: &AppHandle) -> bool {
    false
}

pub fn follow_view() {}
