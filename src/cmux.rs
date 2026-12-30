//! The commands of cmux. Everything Buddy knows about them is here.
//!
//! Only a UUID and the socket path become arguments. A password never does. If cmux wants one, its own command
//! finds it.

use std::ffi::OsStr;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use crate::pane::{self, PATIENCE, Pane};
use crate::program::find;

/// Where the app keeps its command. Only its own terminals have that directory on their `PATH`.
const BUNDLED: &str = "/Applications/cmux.app/Contents/Resources/bin/cmux";

/// One surface, which is a tab in a pane, and the socket of the app that shows it.
pub struct Cmux<'a> {
    surface: &'a str,
    socket: Option<&'a str>,
    deadline: Instant,
    cancelled: &'a AtomicBool,
}

impl<'a> Cmux<'a> {
    /// `None` for a pane of another terminal, or one that is not valid.
    pub fn of(pane: &'a Pane, cancelled: &'a AtomicBool) -> Option<Self> {
        match pane {
            Pane::Cmux { surface, socket } if pane.is_valid() => Some(Self {
                surface,
                socket: socket.as_deref(),
                deadline: Instant::now() + PATIENCE,
                cancelled,
            }),
            _ => None,
        }
    }

    /// Returns what the command printed, unless it failed.
    fn run<S: AsRef<OsStr>>(&self, args: impl IntoIterator<Item = S>) -> Option<Vec<u8>> {
        let mut command = Command::new(find("cmux", Some(BUNDLED.into())));
        if let Some(socket) = self.socket {
            command.args(["--socket", socket]);
        }
        command.args(args);
        pane::run(command, self.deadline, self.cancelled)
    }

    /// Brings the surface to the front, with its workspace and window. `None` means that it may not be
    /// there.
    pub fn focus(&self) -> Option<()> {
        // cmux calls a surface a panel here.
        self.run(["focus-panel", "--panel", self.surface]).map(drop)
    }
}
