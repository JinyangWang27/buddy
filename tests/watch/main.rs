//! Runs the real binary to check `buddy watch` in a terminal and in pipes, and `buddy open`.
#![cfg(unix)]

#[path = "../earned/mod.rs"]
mod earned;
#[path = "../executable/mod.rs"]
mod executable;
#[path = "../sheet/mod.rs"]
mod sheet;
#[path = "../terminal/mod.rs"]
mod terminal;

mod desk;
mod effects;
mod enter;
mod images;
mod notes;
mod open;
mod pet;
mod rex_home;
mod view;
