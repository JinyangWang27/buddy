//! What is left of the strip, a small pane with `buddy watch` that opened by itself beside sessions in Rex and cmux.
//!
//! For a while, `buddy strip` says that it is gone, so that nobody who had it looks for a mistake.

use std::io;

use crate::stdio::say;
use crate::store::Store;

const GONE: &str = "The strip is gone, and Buddy opens no pane by itself any more. The desktop pet takes its place: \
                    https://github.com/JinyangWang27/buddy/blob/main/desktop/README.md\n\
                    `buddy watch` still shows your Buddy in a pane that you open yourself.";

/// `action` is what the user asked the strip for. Succeeds, so that a script which once set up a device goes on.
pub fn run(action: Option<&str>) -> io::Result<()> {
    // A strip that an earlier version opened runs until its sessions end. It leaves when this switch is gone.
    if action == Some("off") {
        Store::open()?.forget_strip_switch()?;
    }
    say(GONE)
}
