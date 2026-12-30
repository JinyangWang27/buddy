//! For a system on which each screen has points of its own: the window is moved and sized in those.

use buddy_desktop_core::aim::Screens;
use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::place::{self, Point};
use tauri::{LogicalPosition, LogicalSize, WebviewWindow};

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
