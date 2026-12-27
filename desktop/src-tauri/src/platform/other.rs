use tauri::{App, WebviewWindow};

pub fn prepare(_app: &mut App) {}

pub fn is_button_held(_window: &WebviewWindow) -> Option<bool> {
    None
}
