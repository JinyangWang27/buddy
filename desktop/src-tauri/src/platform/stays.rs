//! Where the app cannot put a new one into its own place, because nothing there tells whether that one is genuine. The
//! user gets a command instead.

use std::path::Path;

use buddy_desktop_core::update::release::Releases;
use buddy_desktop_core::update::{Failure, Version};

/// There is none.
pub enum Updater {}

pub fn updater() -> Option<Updater> {
    None
}

pub fn finish_update() -> bool {
    false
}

impl Updater {
    pub fn replace(&self, _: &Releases, _: Version, _: Option<&Path>) -> Result<(), Failure> {
        match *self {}
    }
}
