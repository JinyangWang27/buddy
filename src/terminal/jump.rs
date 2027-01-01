//! The jump: has the terminal of a pane bring that pane to the front.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use super::pane::Pane;
use super::{cmux, rex, tmux};

/// Runs the terminal's own commands for a few seconds at most. `None` means that one of them failed
/// and the pane may not be in front. For a pane that `is_valid`, as every one that the store hands out.
pub fn focus(pane: &Pane, cancelled: &AtomicBool) -> Option<()> {
    match pane {
        Pane::Rex { block, server } => rex::focus(block, server.as_deref(), cancelled),
        Pane::Cmux { surface, socket } => cmux::focus(surface, socket.as_deref(), cancelled),
        Pane::Tmux { pane, socket } => tmux::focus(pane, socket, cancelled),
        #[cfg(target_os = "linux")]
        Pane::Ghostty { surface, shell } => super::ghostty::focus(surface, *shell, cancelled),
        #[cfg(not(target_os = "linux"))]
        Pane::Ghostty { .. } => None,
        #[cfg(windows)]
        Pane::Console { process, born } => super::console::focus(*process, *born, cancelled),
        #[cfg(not(windows))]
        Pane::Console { .. } => None,
        #[cfg(target_os = "macos")]
        Pane::AppleTerminal { .. } | Pane::Iterm2 { .. } => {
            use super::command::{PATIENCE, run};

            let deadline = std::time::Instant::now() + PATIENCE;
            super::tab::focus(pane, |command| run(command, deadline, cancelled))
        }
        #[cfg(not(target_os = "macos"))]
        Pane::AppleTerminal { .. } | Pane::Iterm2 { .. } => None,
        // Nothing in it can be chosen. `raise` brings the app itself to the front.
        Pane::App { .. } => None,
    }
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
            focus(&pane, &cancelled);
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
