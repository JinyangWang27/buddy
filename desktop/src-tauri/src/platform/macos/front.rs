//! Gives the keyboard back to the app that had it, once the window for a note is closed. macOS does so only when all
//! windows of an app are gone, and the pet stays.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWindow, NSWorkspace};
use tauri::{App, AppHandle, Manager, WebviewWindow};

use crate::state::PET;

thread_local! {
    /// The app that was in front before the window came. Only on the main thread.
    static BEFORE: RefCell<Option<Retained<NSRunningApplication>>> = const { RefCell::new(None) };
}

/// Lets the pet stay when the app is hidden, as with Command and H in the window for a note. `Hide` in the menu is for
/// the pet.
pub fn keep_pet(app: &App) {
    let pet = app.get_webview_window(PET);
    if let Some(window) = pet.and_then(|pet| pet.ns_window().ok()) {
        // SAFETY: it is the window of the pet, which stays until the app ends, on the main thread.
        unsafe { &*window.cast::<NSWindow>() }.setCanHide(false);
    }
}

/// Another app than this one.
fn other(app: Option<Retained<NSRunningApplication>>) -> Option<Retained<NSRunningApplication>> {
    let own = NSRunningApplication::currentApplication();
    app.filter(|app| *app != own)
}

/// Keeps which app is in front. If it is this one, as after a click on the pet, the one from before stays.
pub fn remember_front() {
    if let Some(app) = other(NSWorkspace::sharedWorkspace().frontmostApplication()) {
        BEFORE.set(Some(app));
    }
}

/// Hides the window. If it had the keyboard, the app gets it that the user was in before, and not the pet.
pub fn put_away(app: &AppHandle, window: &WebviewWindow) {
    // Not if the user works elsewhere by now.
    let had_keyboard = window.is_focused().unwrap_or(false);
    // macOS would at once give it to the next window of this app, which is the pet.
    let pet = app.get_webview_window(PET);
    let let_pet = |takes_it| pet.as_ref().map(|pet| pet.set_focusable(takes_it));
    let_pet(false);
    let _ = window.hide();
    let_pet(true);
    if !had_keyboard {
        return;
    }
    // This app has no menu bar, so the bar is still that of the app that the user was in last. That can be another one
    // than at first, if they went elsewhere and came back to the window.
    let before =
        other(NSWorkspace::sharedWorkspace().menuBarOwningApplication()).or_else(|| BEFORE.take());
    if let Some(before) = before {
        before.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}
