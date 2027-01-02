//! The few functions of the C library gtk-layer-shell that the pet needs. It makes a GTK window a surface of the
//! protocol `wlr-layer-shell`, the way bars and launchers float on Wayland.
//!
//! The crate of the same name is unmaintained and wants another version of GTK's bindings than Tauri.

use std::ffi::{c_char, c_int};

use gtk::ffi::GtkWindow;
use gtk::gdk;
use gtk::gdk::ffi::GdkMonitor;
use gtk::glib::ffi::gboolean;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;

unsafe extern "C" {
    fn gtk_layer_is_supported() -> gboolean;
    fn gtk_layer_init_for_window(window: *mut GtkWindow);
    fn gtk_layer_set_namespace(window: *mut GtkWindow, name: *const c_char);
    fn gtk_layer_set_layer(window: *mut GtkWindow, layer: c_int);
    fn gtk_layer_set_monitor(window: *mut GtkWindow, monitor: *mut GdkMonitor);
    fn gtk_layer_set_anchor(window: *mut GtkWindow, edge: c_int, anchored: gboolean);
    fn gtk_layer_set_margin(window: *mut GtkWindow, edge: c_int, margin: c_int);
    fn gtk_layer_set_exclusive_zone(window: *mut GtkWindow, zone: c_int);
    fn gtk_layer_set_keyboard_mode(window: *mut GtkWindow, mode: c_int);
}

// `GtkLayerShellLayer`, `GtkLayerShellEdge` and `GtkLayerShellKeyboardMode`.
const BOTTOM: c_int = 1;
const OVERLAY: c_int = 3;
const LEFT: c_int = 0;
const TOP: c_int = 2;
const NO_KEYBOARD: c_int = 0;

fn raw(window: &impl IsA<gtk::Window>) -> *mut GtkWindow {
    window.upcast_ref::<gtk::Window>().to_glib_none().0
}

/// Whether the compositor has the protocol. GTK must run.
pub fn is_supported() -> bool {
    // SAFETY: it takes nothing, and GTK is initialized, which the bindings check at each call before this one.
    unsafe { gtk_layer_is_supported() != 0 }
}

/// Makes the window a surface above all others, also above one in full screen. It never gets the keyboard, so a
/// click leaves the focus where it is. The window must not show yet.
pub fn init(window: &impl IsA<gtk::Window>) {
    let window = raw(window);
    // SAFETY: the pointer is that of a window which the caller holds, and the name is a constant.
    unsafe {
        gtk_layer_init_for_window(window);
        gtk_layer_set_namespace(window, c"buddy-pet".as_ptr());
        gtk_layer_set_layer(window, OVERLAY);
        gtk_layer_set_keyboard_mode(window, NO_KEYBOARD);
        // Bars neither push the pet around nor make room for it.
        gtk_layer_set_exclusive_zone(window, -1);
        gtk_layer_set_anchor(window, LEFT, 1);
        gtk_layer_set_anchor(window, TOP, 1);
    }
}

/// Puts the surface above all windows, or below them. It goes out with the next frame, which this asks for.
pub fn keep_on_top(window: &impl IsA<gtk::Window>, is_on_top: bool) {
    let layer = if is_on_top { OVERLAY } else { BOTTOM };
    // SAFETY: the pointer is that of a window which the caller holds.
    unsafe { gtk_layer_set_layer(raw(window), layer) }
    window.upcast_ref::<gtk::Window>().queue_draw();
}

/// Shows the window on this monitor from now on. One that shows already is made anew there.
pub fn set_monitor(window: &impl IsA<gtk::Window>, monitor: &gdk::Monitor) {
    // SAFETY: both pointers are those of objects which the caller holds.
    unsafe { gtk_layer_set_monitor(raw(window), monitor.to_glib_none().0) }
}

/// Where the top left of the window is, from that of its monitor. It goes out with the next frame.
pub fn place(window: &impl IsA<gtk::Window>, left: i32, top: i32) {
    // SAFETY: the pointer is that of a window which the caller holds.
    unsafe {
        gtk_layer_set_margin(raw(window), LEFT, left);
        gtk_layer_set_margin(raw(window), TOP, top);
    }
}
