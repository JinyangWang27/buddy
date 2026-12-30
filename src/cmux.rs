//! The commands of cmux. Everything Buddy knows about them is here.
//!
//! Only a UUID and the socket path become arguments. A password never does. If cmux wants one, its own command
//! finds it.

use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use crate::base::program::find;
use crate::terminal::command::{PATIENCE, run};

/// Where the app keeps its command. Only its own terminals have that directory on their `PATH`.
const BUNDLED: &str = "/Applications/cmux.app/Contents/Resources/bin/cmux";

/// Brings the surface, which is a tab in a pane, to the front, with its workspace and window. The socket is that of the
/// app that shows it. `None` means that it may not be there. The shape of both was checked when they were read from the
/// record.
pub fn focus(surface: &str, socket: Option<&str>, cancelled: &AtomicBool) -> Option<()> {
    let deadline = Instant::now() + PATIENCE;
    let mut command = Command::new(find("cmux", Some(BUNDLED.into())));
    if let Some(socket) = socket {
        command.args(["--socket", socket]);
    }
    // cmux calls a surface a panel here.
    command.args(["focus-panel", "--panel", surface]);
    run(command, deadline, cancelled).map(drop)
}
