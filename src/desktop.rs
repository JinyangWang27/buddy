//! The switch of the desktop pet. The strip has its own, and neither changes the other.
//!
//! The pet is an app that the user opens. Nothing here starts it, looks for it or knows whether it runs. It reads
//! `buddy frames`, which tells it what was chosen here.

use std::io;

use crate::stdio::say;
use crate::store::Store;

pub fn on(store: &Store) -> io::Result<()> {
    store.turn_desktop_on()?;
    say("The desktop pet is on. It shows while its app is open.")
}

pub fn off(store: &Store) -> io::Result<()> {
    store.turn_desktop_off()?;
    say("The desktop pet is off. If its app is open, the pet hides within seconds.")
}

pub fn status(store: &Store) -> io::Result<()> {
    say(if store.desktop_choice()? {
        "The desktop pet is on. Turn it off with `buddy desktop off`."
    } else {
        "The desktop pet is off. Turn it on with `buddy desktop on`."
    })
}
