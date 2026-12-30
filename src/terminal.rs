//! The terminal panes that sessions live in: which one a hook runs in, and how to bring one to the front.
//!
//! This file only lists the parts and passes on what the rest of the crate may name. No part uses this file. `pane`,
//! `command` and `processes` know nothing of the others. The terminals use only these, but `app` also uses `tab`. Above
//! them are `own`, `jump` and `raise`, which choose between the terminals.

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod app;
mod cmux;
mod command;
#[cfg(windows)]
pub mod console;
#[cfg(target_os = "linux")]
mod ghostty;
mod jump;
mod own;
mod pane;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod processes;
mod raise;
mod rex;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod tab;
mod tmux;

#[cfg(unix)]
pub use command::output;
pub use jump::{Jumper, focus};
#[cfg(test)]
pub use own::LONGEST_LOOK;
pub use own::own;
pub use pane::Pane;
#[cfg(unix)]
pub use pane::VARIABLES;
pub use raise::raise;
