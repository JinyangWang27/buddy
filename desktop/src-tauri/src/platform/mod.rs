//! What differs between the systems. Each has a file of its own with the same functions, and everything else in the
//! app is shared:
//!
//! - `prepare` runs once at the start, before the pet shows.
//! - `is_button_held` tells whether the left button of the mouse is held anywhere, or `None` where that is not known.
//! - `SHARES_PIXELS` tells whether the screens share one grid of physical pixels. Otherwise each has points of its own.
//! - `page_unit` is the size of a CSS pixel in the units of the window, for a page with this `devicePixelRatio`.
//! - `fit` moves and sizes the window, so that the pet stands on its spot.
//! - `with_menu` shows the menu at the pointer.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
pub use windows::*;
