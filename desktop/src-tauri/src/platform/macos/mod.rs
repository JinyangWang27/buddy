mod front;
mod notice;
mod updater;

use std::process::Command;

use buddy_desktop_core::icon::Size;
use buddy_desktop_core::process;
use tauri::{App, WebviewWindow};

pub use front::{put_away, remember_front};
pub use notice::{ask_to_notify, notify};
pub use updater::{Updater, finish_update, updater};

/// 22 points on a Retina screen, the most that the library for the icon allows, with a point around the pet. The pixels
/// of a species become points, so that they stay sharp on every screen.
pub const ICON: Size = Size { side: 44, room: 40 };

/// No icon in the Dock and no menu bar of its own: the menu is in the menu bar's tray.
pub fn prepare(app: &mut App) -> Result<bool, String> {
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    front::keep_pet(app);
    notice::listen(app.handle());
    Ok(false)
}

/// Reading it needs no permission.
pub fn is_button_held(_window: &WebviewWindow) -> Option<bool> {
    Some(objc2_app_kit::NSEvent::pressedMouseButtons() & 1 == 1)
}

pub fn open_page(address: &str) {
    let _ = process::start(Command::new("/usr/bin/open").arg(address));
}

pub fn copy(text: &str) -> bool {
    process::feed(Command::new("/usr/bin/pbcopy"), text)
}
