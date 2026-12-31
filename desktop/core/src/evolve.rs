//! One step of the evolution, begun from the menu with `buddy evolve`. The stream then brings the new form and says
//! whether its burst plays, as after the same command in a terminal.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use crate::process;

/// Evolves the Buddy to the form with this key. `buddy` refuses it if that is not the next one any more. It holds if
/// this gives no error. The error says why for the user.
pub fn evolve(key: &str, buddy: &Path, env: &[(OsString, OsString)]) -> Result<(), String> {
    let mut command = Command::new(buddy);
    // A key is never an option, whatever a later `buddy` calls its forms.
    command
        .args(["evolve", "--", key])
        .envs(env.iter().cloned());
    process::carry_out(
        command,
        "buddy evolve",
        "This buddy cannot evolve yet. Update it.",
    )
}
