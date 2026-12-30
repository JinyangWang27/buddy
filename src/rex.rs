//! The commands of Rex. Everything Buddy knows about them is here.
//!
//! What Rex prints is checked before it is used, and only IDs and the address of the server become arguments.

use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use serde_json::Value;

use crate::base::names::has_id;
use crate::base::program::find;
use crate::terminal::command::{PATIENCE, run};

/// Where Rex keeps its command, below the user's home. Only its own terminals have that directory on the
/// `PATH`. On a Mac, Rex points `Current` to another version when it updates. Elsewhere, this is where its
/// install script puts it for a single user.
const IN_HOME: &str = if cfg!(target_os = "macos") {
    "Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/\
     Rex Server.app/Contents/MacOS/rex"
} else {
    ".local/bin/rex"
};

/// Brings the block to the front. `None` means that it may not be there. The shape of both was checked when they were
/// read from the record.
pub fn focus(block: &str, server: Option<&str>, cancelled: &AtomicBool) -> Option<()> {
    let rex = Rex {
        server,
        deadline: Instant::now() + PATIENCE,
        cancelled,
    };
    // A block ID also names the session that holds it.
    rex.run(&["focus", "-s", block, block])?;
    // That moves the focus within the session. The app may still show another one,
    // and switching it needs the session's own ID.
    let found = rex.run(&["session", "inspect", block, "--json"])?;
    let found: Value = serde_json::from_slice(&found).ok()?;
    let session = found["session_id"].as_str()?;
    // Anything else than an ID is not passed on, and the session may then not be in front.
    if !has_id(session, "session:") {
        return None;
    }
    rex.run(&["do", "session.select", &format!("session_id={session}")])?;
    Some(())
}

/// The server that holds a block, for a few commands in a row.
struct Rex<'a> {
    server: Option<&'a str>,
    deadline: Instant,
    cancelled: &'a AtomicBool,
}

impl Rex<'_> {
    /// Returns what the command printed, unless it failed.
    fn run(&self, args: &[&str]) -> Option<Vec<u8>> {
        let mut command = Command::new(find("rex", known_place()));
        if let Some(server) = self.server {
            command.args(["-S", server]);
        }
        command.arg("--autostart=false").args(args);
        run(command, self.deadline, self.cancelled)
    }
}

fn known_place() -> Option<PathBuf> {
    known_place_in(env::home_dir()?)
}

/// A relative home would let the folder Buddy was started in choose what runs.
fn known_place_in(home: PathBuf) -> Option<PathBuf> {
    home.is_absolute().then(|| home.join(IN_HOME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_absolute_home_names_the_known_place() {
        assert_eq!(
            known_place_in(env::temp_dir()),
            Some(env::temp_dir().join(IN_HOME))
        );
        for relative in ["", ".", "home/pat", "../pat"] {
            assert_eq!(known_place_in(relative.into()), None, "{relative:?}");
        }
    }
}
