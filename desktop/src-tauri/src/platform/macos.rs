use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::place::{self, Point};
use tauri::{App, LogicalPosition, LogicalSize, WebviewWindow};

use crate::desk::Screens;

/// No icon in the Dock and no menu bar of its own: the menu is in the menu bar's tray.
pub fn prepare(app: &mut App) {
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
}

/// Reading it needs no permission.
pub fn is_button_held(_window: &WebviewWindow) -> Option<bool> {
    Some(objc2_app_kit::NSEvent::pressedMouseButtons() & 1 == 1)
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
