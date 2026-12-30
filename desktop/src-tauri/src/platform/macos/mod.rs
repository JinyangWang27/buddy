mod notice;

use buddy_desktop_core::icon::Size;
use tauri::{App, WebviewWindow};

pub use notice::{ask_to_notify, notify};

/// 22 points on a Retina screen, the most that the library for the icon allows, with a point around the pet. The pixels
/// of a species become points, so that they stay sharp on every screen.
pub const ICON: Size = Size { side: 44, room: 40 };

/// No icon in the Dock and no menu bar of its own: the menu is in the menu bar's tray.
pub fn prepare(app: &mut App) -> Result<bool, String> {
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    notice::listen(app.handle());
    Ok(false)
}

/// Reading it needs no permission.
pub fn is_button_held(_window: &WebviewWindow) -> Option<bool> {
    Some(objc2_app_kit::NSEvent::pressedMouseButtons() & 1 == 1)
}
