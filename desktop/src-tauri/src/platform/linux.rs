use gtk::prelude::*;
use tauri::{App, WebviewWindow};

pub fn prepare(_app: &mut App) {}

pub fn is_button_held(window: &WebviewWindow) -> Option<bool> {
    let window = window.gtk_window().ok()?.window()?;
    let pointer = window.display().default_seat()?.pointer()?;
    let (_, _, _, held) = window.device_position(&pointer);
    Some(held.contains(gtk::gdk::ModifierType::BUTTON1_MASK))
}
