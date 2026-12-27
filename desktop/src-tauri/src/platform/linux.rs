use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::place::{self, Point};
use gtk::prelude::*;
use tauri::{App, LogicalPosition, LogicalSize, WebviewWindow};

use crate::desk::Screens;

pub fn prepare(_app: &mut App) {}

pub fn is_button_held(window: &WebviewWindow) -> Option<bool> {
    let window = window.gtk_window().ok()?.window()?;
    let pointer = window.display().default_seat()?.pointer()?;
    let (_, _, _, held) = window.device_position(&pointer);
    Some(held.contains(gtk::gdk::ModifierType::BUTTON1_MASK))
}

pub const SHARES_PIXELS: bool = false;

pub fn page_unit(_window: &WebviewWindow, _ratio: f64) -> f64 {
    1.0
}

pub fn fit(window: &WebviewWindow, stand: Point, layout: &Layout, screens: &Screens) {
    let (x, y) = place::window(stand, layout, &screens.all);
    let _ = window.set_size(LogicalSize::new(layout.width, layout.height));
    let _ = window.set_position(LogicalPosition::new(x, y));
}

pub fn with_menu(_window: &WebviewWindow, show: impl FnOnce()) {
    show();
}
