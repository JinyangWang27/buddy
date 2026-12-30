//! Finds the pane that this process runs in: by its variables, and where they do not say it, by the processes above it.

use std::env;

use super::pane::{NOT_TEXT, Pane};

/// The pane this process runs in, if its terminal is known. Only for a hook, because on Windows it leaves the console of
/// this process for good.
///
/// Claude Code gives the hook of a session that ends, where `is_over` is true, little time. So the search on Windows and
/// the look at the processes on macOS are then left out. Ghostty on Linux is looked for all the same.
pub fn own(is_over: bool) -> Option<Pane> {
    let known = from_env();
    if known.is_some() || is_over {
        return known;
    }
    from_processes()
}

fn from_env() -> Option<Pane> {
    let known = Pane::from_vars(|name| match env::var(name) {
        Ok(value) => Some(value),
        Err(env::VarError::NotPresent) => None,
        // Set, but to nothing Buddy can read. A control character never passes for a value.
        Err(env::VarError::NotUnicode(_)) => Some(NOT_TEXT.into()),
    });
    #[cfg(target_os = "linux")]
    let known = known.or_else(super::ghostty::own);
    known
}

#[cfg(windows)]
fn from_processes() -> Option<Pane> {
    super::console::own()
}

#[cfg(target_os = "macos")]
fn from_processes() -> Option<Pane> {
    super::app::own()
}

/// Elsewhere, only the variables tell.
#[cfg(not(any(windows, target_os = "macos")))]
fn from_processes() -> Option<Pane> {
    None
}
