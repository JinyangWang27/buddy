//! The terminal panes that sessions live in. No part here uses this file, and none that a terminal needs uses a terminal.

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub mod app;
pub mod cmux;
pub mod command;
#[cfg(windows)]
pub mod console;
#[cfg(target_os = "linux")]
pub mod ghostty;
pub mod pane;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub mod processes;
pub mod raise;
pub mod rex;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub mod tab;

pub use pane::Pane;
