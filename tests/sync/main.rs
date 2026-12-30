//! Runs the real binary with real git against repositories in temporary directories.

#[cfg(unix)]
#[path = "../executable/mod.rs"]
mod executable;
#[cfg(unix)]
#[path = "../terminal/mod.rs"]
mod terminal;

mod address;
mod background;
mod branches;
mod changed_copy;
mod exchange;
mod git;
mod keep;
mod restore;
mod rewritten;
#[cfg(unix)]
mod setup;
mod world;
