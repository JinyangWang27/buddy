//! The one command of tmux that Buddy runs, and where it finds tmux.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use crate::base::program::find_among;

use super::command::{PATIENCE, run};

/// Where package managers put `tmux`, for a process whose `PATH` lacks them, such as an app that was started from
/// the Finder or the Dock. Homebrew on Apple silicon and on Intel, MacPorts, then the usual places elsewhere.
const TMUX_PLACES: [&str; 5] = [
    "/opt/homebrew/bin/tmux",
    "/usr/local/bin/tmux",
    "/opt/local/bin/tmux",
    "/usr/bin/tmux",
    "/home/linuxbrew/.linuxbrew/bin/tmux",
];

/// Brings the pane to the front, with its window and session. `None` means that it may not be there.
pub(super) fn focus(pane: &str, socket: &str, cancelled: &AtomicBool) -> Option<()> {
    let mut command = Command::new(tmux());
    // Given a pane, this changes session, window and pane.
    command.args(["-S", socket, "switch-client", "-t", pane]);
    run(command, Instant::now() + PATIENCE, cancelled).map(drop)
}

/// The `tmux` on the `PATH`, else the first one at a place where package managers put it.
fn tmux() -> PathBuf {
    find_among("tmux", TMUX_PLACES.map(Into::into))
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
