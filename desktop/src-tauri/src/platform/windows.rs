use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::pixels;
use buddy_desktop_core::place::Point;
use tauri::{App, Manager, WebviewWindow};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetSystemMetrics, SM_SWAPBUTTON, SWP_NOACTIVATE, SWP_NOZORDER,
    SetForegroundWindow, SetWindowPos,
};

use crate::app::PET;
use crate::desk::Screens;

/// Every position is in the same physical pixels, whatever the scale of a screen is.
pub const SHARES_PIXELS: bool = true;

/// A click never takes the keyboard from the app in front. Windows gives such a window no button in the taskbar either.
pub fn prepare(app: &mut App) {
    if let Some(window) = app.get_webview_window(PET) {
        let _ = window.set_focusable(false);
    }
}

pub fn is_button_held(_window: &WebviewWindow) -> Option<bool> {
    // SAFETY: both only read a state of the system.
    unsafe {
        // The keys are those of the mouse itself. For a left hand, the buttons may be swapped.
        let is_swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let left = if is_swapped { VK_RBUTTON } else { VK_LBUTTON };
        // The highest bit, so a negative number, says that it is down now.
        Some(GetAsyncKeyState(left.into()) < 0)
    }
}

/// Moves and sizes the window at once, so that it never shows at one place with the size for another.
pub fn fit(window: &WebviewWindow, stand: Point, layout: &Layout, screens: &Screens) {
    let Some(handle) = handle(window) else {
        return;
    };
    let (x, y, width, height) = pixels::window(stand, layout, &screens.all, screens.scale);
    let set = || unsafe {
        // SAFETY: the handle is that of a window of this app, on the thread that made it.
        SetWindowPos(
            handle,
            std::ptr::null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    let before = window.scale_factor().ok();
    set();
    // On a screen with another scale, tao answers Windows by sizing the window anew, from a size that was already
    // that of the new screen.
    if window.scale_factor().ok() != before {
        set();
    }
}

/// Shows the menu, which has to come to the front to close again, and gives the keyboard back to the app that had it.
pub fn with_menu(window: &WebviewWindow, show: impl FnOnce()) {
    // SAFETY: these take and give handles of windows, and one that is gone does nothing.
    unsafe {
        let front = GetForegroundWindow();
        show();
        // An item may have opened something else meanwhile.
        if handle(window).is_some_and(|own| own == GetForegroundWindow()) && !front.is_null() {
            SetForegroundWindow(front);
        }
    }
}

fn handle(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|handle| handle.0)
}
