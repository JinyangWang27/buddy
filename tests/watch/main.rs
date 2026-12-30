//! Runs the real binary to check `buddy watch` in a terminal and in pipes, and `buddy open`.
#![cfg(unix)]

#[path = "../executable/mod.rs"]
mod executable;
#[path = "../rex_home/mod.rs"]
mod rex_home;
#[path = "../sheet/mod.rs"]
mod sheet;
#[path = "../terminal/mod.rs"]
mod terminal;

mod desk;
mod enter;
mod images;
mod open;
mod pet;
mod view;
