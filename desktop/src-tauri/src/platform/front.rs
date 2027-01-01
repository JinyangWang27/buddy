//! For a system that itself gives the keyboard back to the window that had it, once the one in front is hidden.

use tauri::{AppHandle, WebviewWindow};

pub fn remember_front() {}

pub fn put_away(_app: &AppHandle, window: &WebviewWindow) {
    let _ = window.hide();
}
