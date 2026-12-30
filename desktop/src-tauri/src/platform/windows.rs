use std::env;
use std::path::Path;
use std::process::Command;
use std::ptr;

use buddy_desktop_core::aim::Screens;
use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::icon::Size;
use buddy_desktop_core::pixels;
use buddy_desktop_core::place::Point;
use buddy_desktop_core::process;
use buddy_desktop_core::remind::Notice;
use tauri::{App, AppHandle, Manager, WebviewWindow};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetForegroundWindow, GetSystemMetrics, SM_SWAPBUTTON, STYLESTRUCT, SW_SHOWNORMAL,
    SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, WM_STYLECHANGING,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::shared::PET;

/// Every position is in the same physical pixels, whatever the scale of a screen is.
pub const SHARES_PIXELS: bool = true;

/// The taskbar shows 16 pixels, or up to 32 on a screen with a larger scale, and shrinks what is larger.
pub const ICON: Size = Size { side: 32, room: 32 };

/// A click never takes the keyboard from the app in front, and the pet is not among the windows of the taskbar and of
/// Alt+Tab.
pub fn prepare(app: &mut App) -> Result<bool, String> {
    let Some(window) = app.get_webview_window(PET) else {
        return Ok(false);
    };
    if let Some(handle) = handle(&window) {
        // SAFETY: the handle is that of a window of this app, on the thread that made it, and `keep_style` stays.
        unsafe { SetWindowSubclass(handle, Some(keep_style), 1, 0) };
    }
    // Also has the style set anew, through `keep_style`.
    let _ = window.set_focusable(false);
    Ok(false)
}

/// tao asks for a button in the taskbar with each style it sets, and it sets one whenever the mouse is let through or
/// not. So the style is corrected on its way to the window.
unsafe extern "system" fn keep_style(
    window: HWND,
    message: u32,
    which: WPARAM,
    styles: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // `which` is a negative number in the lower half.
    if message == WM_STYLECHANGING && which as i32 == GWL_EXSTYLE {
        // SAFETY: with this message, `styles` leads to such a struct, which is there to be changed.
        let styles = unsafe { &mut *(styles as *mut STYLESTRUCT) };
        styles.styleNew = (styles.styleNew & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW;
    }
    // SAFETY: hands on what came in.
    unsafe { DefSubclassProc(window, message, which, styles) }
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

/// The page is also enlarged by the size of text that the user chose for all apps, under "Accessibility". The scale of
/// the window knows nothing of that.
pub fn page_unit(window: &WebviewWindow, ratio: f64) -> f64 {
    let unit = window.scale_factor().map_or(1.0, |scale| ratio / scale);
    if unit.is_finite() && unit > 0.0 {
        unit
    } else {
        1.0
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
            ptr::null_mut(),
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
        // The user may have gone elsewhere meanwhile. What an item does comes after this.
        if handle(window).is_some_and(|own| own == GetForegroundWindow()) && !front.is_null() {
            SetForegroundWindow(front);
        }
    }
}

pub fn ask_to_notify(_app: &AppHandle, _tells: bool) {}

/// Windows shows no notification of an app that is not registered there, and the pet comes without an installer.
pub fn notify(_app: &AppHandle, _notice: &Notice) {}

pub fn open_page(address: &str) {
    let address: Vec<u16> = address.encode_utf16().chain([0]).collect();
    let none = ptr::null();
    // SAFETY: the address ends with a zero, and what is null stands for the defaults.
    unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            none,
            address.as_ptr(),
            none,
            none,
            SW_SHOWNORMAL,
        )
    };
}

/// The command reads letters by the language of the system, so this is for plain ones.
pub fn copy(text: &str) -> bool {
    let system = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let clip = Path::new(&system).join(r"System32\clip.exe");
    process::feed(Command::new(clip), text)
}

fn handle(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|handle| handle.0)
}
