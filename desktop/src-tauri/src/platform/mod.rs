//! What differs between the systems. Each has a file or folder of its own with the same functions, and everything
//! else in the app is shared:
//!
//! - `prepare` runs once at the start, before the pet shows. It returns whether the system itself tells the app about
//!   the mouse, so that `pointer` need not read the cursor, or why the pet cannot run here.
//! - `refuse` tells the user so.
//! - `is_button_held` tells whether the left button of the mouse is held anywhere, or `None` where that is not known.
//! - `settle` puts the pet where it stands if the system has its own way to, and else returns false.
//! - `follow_view` hears of each view that the page is about to draw, and `on_window_event` of what happens to the
//!   window.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod other;
#[cfg(not(target_os = "linux"))]
mod plain;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub use other::*;
#[cfg(not(target_os = "linux"))]
pub use plain::*;
