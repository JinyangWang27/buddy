//! What a transport does and what it may answer. `sync` decides what to make of that.

use std::io;

/// Largest log that is sent or taken in. GitHub refuses files above 100 MB.
pub const LARGEST_LOG: u64 = 32 * 1024 * 1024;

/// Moves copies of logs between devices. `sync::exchange` calls these in the order they have here. Nothing a
/// transport returns is trusted.
pub trait Transport {
    /// The devices whose logs the other side holds now, also this one.
    fn devices(&mut self) -> io::Result<Vec<String>>;

    /// The log of one of these devices, or why it cannot be taken. The ID was checked.
    fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal>;

    /// Replaces the copy of this device's log, and fails if that is no longer the one that `devices` found.
    /// Returns `false` if the other side already had it.
    fn send(&mut self, device: &str, log: &[u8]) -> io::Result<bool>;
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
