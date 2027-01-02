//! Linux, on compositors with the protocol `wlr-layer-shell`, such as Hyprland. Wayland lets an ordinary window
//! neither place itself nor stay above others, and tells nobody where the cursor is.
//!
//! Elsewhere, as in GNOME and on X11, the app says so and ends.

mod layer;
mod notice;
mod shell;

use std::env;
use std::process::Command;

use buddy_desktop_core::icon::Size;
use buddy_desktop_core::process;
use buddy_desktop_core::shortcut::Shortcut;
use gtk::prelude::*;
use tauri::{App, AppHandle, WebviewWindow};

pub use layer::{follow_view, keep_on_top, on_window_event, settle};
pub use notice::{ask_to_notify, notify};

/// Each bar shrinks it to a size of its own. This is enough for one of 32 at twice the scale.
pub const ICON: Size = Size { side: 64, room: 64 };

/// Leaves the pet an ordinary window, moved and polled as on macOS, to try that code on X11 without a Mac.
const PLAIN: &str = "BUDDY_DESKTOP_PLAIN";

pub fn prepare(app: &mut App) -> Result<bool, String> {
    if env::var_os(PLAIN).is_some() {
        return Ok(false);
    }
    if !shell::is_supported() {
        let is_wayland = gtk::gdk::Display::default()
            .is_some_and(|display| display.type_().name().contains("Wayland"));
        return Err(if is_wayland {
            "The desktop pet cannot float here: this desktop has no wlr-layer-shell, the protocol for windows above all others. Hyprland has it, GNOME does not. buddy watch shows the same pet in any terminal.".into()
        } else {
            "The desktop pet needs Wayland with wlr-layer-shell, as in Hyprland, and this session or GDK_BACKEND makes it use X11. buddy watch shows the same pet in any terminal.".into()
        });
    }
    layer::start(app.handle()).map_err(|e| format!("The desktop pet cannot start: {e}"))?;
    Ok(true)
}

pub fn refuse(why: &str, is_at_login: bool) {
    eprintln!("buddy-desktop: {why}");
    // Not at each login, where nobody asked.
    if !is_at_login {
        let dialog = gtk::MessageDialog::new(
            None::<&gtk::Window>,
            gtk::DialogFlags::empty(),
            gtk::MessageType::Info,
            gtk::ButtonsType::Close,
            why,
        );
        dialog.set_title("Buddy");
        dialog.run();
    }
}

/// Wayland gives no app the keys of others. The compositor starts a program for a key, which then tells this one.
pub fn take_key(_app: &AppHandle, key: Option<&Shortcut>) -> Result<(), String> {
    match key {
        None => Ok(()),
        Some(_) => Err("on Linux, the desktop has to bind it to buddy-desktop --next".into()),
    }
}

pub fn is_button_held(window: &WebviewWindow) -> Option<bool> {
    let window = window.gtk_window().ok()?.window()?;
    let pointer = window.display().default_seat()?.pointer()?;
    let (_, _, _, held) = window.device_position(&pointer);
    Some(held.contains(gtk::gdk::ModifierType::BUTTON1_MASK))
}

pub fn open_page(address: &str) {
    let _ = process::start(Command::new("xdg-open").arg(address));
}

/// The text stays there for as long as the app runs.
pub fn copy(text: &str) -> bool {
    gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_text(text);
    true
}
