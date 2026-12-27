//! What differs between the systems. Each has a file of its own with the same functions, and everything else in the
//! app is shared:
//!
//! - `prepare` runs once at the start, before the pet shows.
//! - `is_button_held` tells whether the left button of the mouse is held anywhere, or `None` where that is not known.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod other;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub use other::*;
