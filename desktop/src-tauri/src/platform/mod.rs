//! What differs between the systems. Each has a file or folder of its own with the same functions, and everything
//! else in the app is shared:
//!
//! - `prepare` runs once at the start, before the pet shows. It returns whether the system itself tells the app about
//!   the mouse, so that `pointer` need not read the cursor, or why the pet cannot run here.
//! - `refuse` tells the user so.
//! - `is_button_held` tells whether the left button of the mouse is held anywhere, or `None` where that is not known.
//! - `settle` puts the pet where it stands if the system has its own way to, and else returns false. Then `fit` moves
//!   and sizes the window, so that the pet stands on its spot.
//! - `follow_view` hears of each view that the page is about to draw, and `on_window_event` of what happens to the
//!   window.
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
//! Four files hold what several systems have in common: `plain`, where the pet always is an ordinary window, `keys`,
//! where an app can take a key from all others, `points`, where each screen has points of its own, and `stays`, where the
//! app cannot replace itself.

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
