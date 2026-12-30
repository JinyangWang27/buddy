//! The terminal panes that sessions live in. No part here uses this file, and none that a terminal needs uses a terminal.

pub mod command;
pub mod pane;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub mod processes;

pub use pane::Pane;
