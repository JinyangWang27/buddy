//! What shows the sessions and takes the user to one: the live view, the stream, one line, and the way to a pane. Also
//! the switch of the desktop pet, which another program draws.
//!
//! Only `main` uses this group. `watch` and `frames` run until they are left. What both know of the logs is in `session`,
//! and each has its own loop.

mod beach;
mod clock;
mod daylight;
pub mod desktop;
pub mod frames;
mod images;
pub mod line;
mod local_time;
pub mod open;
mod session;
pub mod watch;
