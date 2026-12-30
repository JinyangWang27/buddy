//! Finds the pane of this process, and brings one to the front.

use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use crate::base::program::find_among;
use crate::terminal::Pane;
use crate::terminal::command::{PATIENCE, run};
use crate::terminal::pane::NOT_TEXT;
#[cfg(target_os = "macos")]
use crate::terminal::tab;
use crate::terminal::{cmux, rex};

/// Where package managers put `tmux`, for a process whose `PATH` lacks them, such as an app that was started from
/// the Finder or the Dock. Homebrew on Apple silicon and on Intel, MacPorts, then the usual places elsewhere.
const TMUX_PLACES: [&str; 5] = [
    "/opt/homebrew/bin/tmux",
    "/usr/local/bin/tmux",
    "/opt/local/bin/tmux",
    "/usr/bin/tmux",
    "/home/linuxbrew/.linuxbrew/bin/tmux",
];

impl Pane {
    /// The pane this process runs in, if its terminal is known.
    pub fn from_env() -> Option<Self> {
        let known = Self::from_vars(|name| match env::var(name) {
            Ok(value) => Some(value),
            Err(env::VarError::NotPresent) => None,
            // Set, but to nothing Buddy can read. A control character never passes for a value.
            Err(env::VarError::NotUnicode(_)) => Some(NOT_TEXT.into()),
        });
        #[cfg(target_os = "linux")]
        let known = known.or_else(crate::terminal::ghostty::own);
        known
    }

    /// Runs the terminal's own commands for a few seconds at most. `None` means that one of them failed
    /// and the pane may not be in front. For a pane that `is_valid`, as every one that the store hands out.
    pub fn focus(&self, cancelled: &AtomicBool) -> Option<()> {
        match self {
            Self::Rex { block, server } => rex::focus(block, server.as_deref(), cancelled)?,
            Self::Cmux { surface, socket } => cmux::focus(surface, socket.as_deref(), cancelled)?,
            Self::Tmux { pane, socket } => {
                let mut command = Command::new(tmux());
                // Given a pane, this changes session, window and pane.
                command.args(["-S", socket, "switch-client", "-t", pane]);
                run(command, Instant::now() + PATIENCE, cancelled)?;
            }
            #[cfg(target_os = "linux")]
            Self::Ghostty { surface, shell } => {
                crate::terminal::ghostty::focus(surface, *shell, cancelled)?;
            }
            #[cfg(not(target_os = "linux"))]
            Self::Ghostty { .. } => return None,
            #[cfg(windows)]
            Self::Console { process, born } => {
                crate::terminal::console::focus(*process, *born, cancelled)?
            }
            #[cfg(not(windows))]
            Self::Console { .. } => return None,
            #[cfg(target_os = "macos")]
            Self::AppleTerminal { .. } | Self::Iterm2 { .. } => {
                let deadline = Instant::now() + PATIENCE;
                tab::focus(self, |command| run(command, deadline, cancelled))?;
            }
            #[cfg(not(target_os = "macos"))]
            Self::AppleTerminal { .. } | Self::Iterm2 { .. } => return None,
            // Nothing in it can be chosen. `raise` brings the app itself to the front.
            Self::App { .. } => return None,
        }
        Some(())
    }
}

/// The `tmux` on the `PATH`, else the first one at a place where package managers put it.
fn tmux() -> PathBuf {
    find_among("tmux", TMUX_PLACES.map(Into::into))
}

/// Focuses panes in the background, so the view never waits. The latest jump replaces earlier ones.
/// Dropping it stops the command that still runs.
#[derive(Default)]
pub struct Jumper {
    cancelled: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Jumper {
    pub fn jump(&mut self, pane: Pane) {
        self.cancel();
        self.cancelled = Arc::default();
        let cancelled = Arc::clone(&self.cancelled);
        let earlier = self.worker.take();
        let worker = thread::Builder::new().spawn(move || {
            // Its command is gone before the next one starts, and joining the last covers all.
            let _ = earlier.map(JoinHandle::join);
            pane.focus(&cancelled);
        });
        self.worker = worker.ok();
    }

    /// Gives up the jump that still runs, if any.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// Gives up the jump and returns once its command is gone.
    pub fn stop(&mut self) {
        self.cancel();
        // The command is killed within moments, or soon ends by itself, but only if this process waits for it.
        let _ = self.worker.take().map(JoinHandle::join);
    }
}

impl Drop for Jumper {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn tmux_is_looked_for_only_at_absolute_places_of_tmux_itself() {
        for place in TMUX_PLACES {
            let place = Path::new(place);
            assert!(place.has_root(), "{place:?}");
            assert_eq!(place.file_name().unwrap(), "tmux", "{place:?}");
        }
    }
}
