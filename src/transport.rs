//! What a transport does and what it may answer. `sync` decides what to make of that.

use std::io;

/// Largest log that is sent or taken in. GitHub refuses files above 100 MB.
pub const LARGEST_LOG: u64 = 32 * 1024 * 1024;

/// Largest file that is read only to save it. The same limit of GitHub, so there is hardly a larger one.
pub const LARGEST_SAVED: u64 = 100 * 1024 * 1024;

/// Moves copies of logs between devices. `sync::exchange` calls these in the order they have here. Nothing a
/// transport returns is trusted.
pub trait Transport {
    /// The devices whose logs the other side holds now, also this one.
    fn devices(&mut self) -> io::Result<Vec<String>>;

    /// The log of one of these devices, or why it cannot be taken. The ID was checked.
    fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal>;

    /// What is in the place of the log of a device that `receive` refuses, to save it. `None` if that is no file
    /// or larger than `LARGEST_SAVED`.
    fn refused(&mut self, device: &str) -> io::Result<Option<Vec<u8>>>;

    /// What tells the copy of a device's log that `devices` found from every other one, also from one that says
    /// the same but was written by somebody else, if it can. `None` if there is no copy or no such mark. It is
    /// only ever compared with others.
    fn mark(&mut self, device: &str) -> io::Result<Option<String>>;

    /// Replaces the copy of this device's log, and fails if that is no longer the one that `devices` found.
    /// Returns `false` if the other side already had it. Otherwise `announce` gets the mark of the new copy
    /// first, if there are marks, and nothing is sent if it fails.
    fn send(
        &mut self,
        device: &str,
        log: &[u8],
        announce: &mut dyn FnMut(String) -> io::Result<()>,
    ) -> io::Result<bool>;
}

/// Why a log is not taken in.
#[derive(Debug, PartialEq)]
pub struct Refusal {
    pub reason: String,
    /// Whether the fault is on this device, where its user can mend it. Otherwise it is in what the other
    /// side holds.
    pub is_here: bool,
}

impl Refusal {
    pub fn there(reason: impl Into<String>) -> Self {
        let (reason, is_here) = (reason.into(), false);
        Self { reason, is_here }
    }

    pub fn here(reason: impl Into<String>) -> Self {
        let (reason, is_here) = (reason.into(), true);
        Self { reason, is_here }
    }
}
