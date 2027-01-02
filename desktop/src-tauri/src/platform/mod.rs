//! What differs between the systems. Each has a file or folder of its own with the same functions, and everything
//! else in the app is shared. Nothing here uses a view or a feature: what a system has to call there, it finds in
//! `Calls`, which `app` hands to `set_up`.
//!
//! - `prepare` runs once at the start, from `set_up`, before the pet shows. It returns whether the system itself tells
//!   the app about the mouse, so that `pointer` need not read the cursor, or why the pet cannot run here.
//! - `refuse` tells the user so.
//! - `is_button_held` tells whether the left button of the mouse is held anywhere, or `None` where that is not known.
//! - `settle` puts the pet where it stands if the system has its own way to, and else returns false. Then `fit` moves
//!   and sizes the window, so that the pet stands on its spot.
//! - `follow_view` hears of each view that the page is about to draw, and `on_window_event` of what happens to the
//!   window.
//! - `keep_on_top` puts the pet above all windows, where it is from the start, or lets others cover it.
//! - `SHARES_PIXELS` tells whether the screens share one grid of physical pixels. Otherwise each has points of its own.
//! - `page_unit` is the size of a CSS pixel in the units of the window, for a page with this `devicePixelRatio`.
//! - `with_menu` shows the menu at the pointer.
//! - `ask_to_notify` has the system ask the user whether the app may show notifications, if it wants to be asked and has
//!   not been answered yet. If it may not, the pet says so if `tells`. `notify` shows one. A click on it goes to
//!   its session.
//! - `take_key` takes a key from all apps for the pet, gives back the one it had, and returns why it could not.
//! - `ICON` is the size of the icon of the menu.
//! - `open_page` opens an address in the browser, and `copy` puts a text into the clipboard.
//! - `updater` gives the `Updater` that puts a new app into the place of this one, or `None` if it cannot be replaced.
//!   `finish_update` does the last part of that, in a process of its own, and says whether this is one.
//!
//! - `remember_front` keeps which app is in front, before the window for a note takes the keyboard. `put_away` hides that
//!   window and gives the keyboard back.
//!
//! All but these two are about the window of the pet alone. `app` hands on nothing of the other one.
//!
//! Five files hold what several systems have in common: `plain`, where the pet always is an ordinary window, `keys`,
//! where an app can take a key from all others, `points`, where each screen has points of its own, `stays`, where the
//! app cannot replace itself, and `front`, where the system itself gives the keyboard back.

use buddy_desktop_core::aim::{Aim, Screens};
use buddy_desktop_core::place::Spot;
use tauri::menu::Menu;
use tauri::{App, AppHandle, Manager, WebviewWindow, Wry};

#[cfg(not(target_os = "macos"))]
mod front;
#[cfg(not(target_os = "linux"))]
mod keys;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "linux"))]
mod plain;
#[cfg(not(windows))]
mod points;
#[cfg(not(target_os = "macos"))]
mod stays;
#[cfg(windows)]
mod windows;

#[cfg(not(target_os = "macos"))]
pub use front::*;
#[cfg(not(target_os = "linux"))]
pub use keys::*;
#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(not(target_os = "linux"))]
pub use plain::*;
#[cfg(not(windows))]
pub use points::*;
#[cfg(not(target_os = "macos"))]
pub use stays::*;
#[cfg(windows)]
pub use windows::*;

/// What the systems call in the rest of the app, all of it on the main thread and never with the lock held.
#[derive(Clone, Copy)]
#[allow(dead_code, reason = "each system calls only some of them")]
pub struct Calls {
    /// The key for the next session was pressed.
    pub press_key: fn(&AppHandle),
    /// A notification was clicked, that of the bottle with this ID.
    pub go_to: fn(&AppHandle, String),
    /// Tells the user something.
    pub tell: fn(&AppHandle, &str),

    // The rest is for a system that hears the mouse itself and has its own way to place the pet.
    /// The pet was clicked.
    pub click: fn(&AppHandle),
    /// The cursor came onto the pet or left it.
    pub hover: fn(&AppHandle, bool),
    /// The hand that pulls the pet to another size is at this height, or let go of it.
    pub pull: fn(&AppHandle, f64),
    pub end_pull: fn(&AppHandle),
    /// Sends the page the view as it is.
    pub publish: fn(&AppHandle),
    /// Puts the pet in its place again, which comes back to `settle` of the system.
    pub settle: fn(&AppHandle),
    /// Reads the screens for a pet with this spot, and works out where on them it belongs.
    pub read_screens: fn(&WebviewWindow, Option<&Spot>) -> Screens,
    pub aim: fn(&AppHandle, Screens) -> Aim,
    /// The menu is about to open at the pointer. `None` if it is open. After it has closed, `end_menu` has to follow.
    pub begin_menu: fn(&AppHandle) -> Option<Menu<Wry>>,
    pub end_menu: fn(&AppHandle),
}

/// Keeps what the systems call, and then prepares this one. Returns what `prepare` does.
pub fn set_up(app: &mut App, calls: Calls) -> Result<bool, String> {
    app.manage(calls);
    prepare(app)
}

/// What `set_up` was given.
fn calls(app: &AppHandle) -> Calls {
    *app.state::<Calls>()
}
