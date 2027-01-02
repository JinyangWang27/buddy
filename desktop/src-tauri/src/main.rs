//! Buddy on the desktop: a small transparent window above all others that draws the same pet as the mod and jumps to
//! the session that waits when it is clicked.
//!
//! It is a view like `buddy watch`: it runs while it is open and starts nothing that outlives it, except for an update
//! that the user has asked for. One `buddy frames` sends the pictures and the state, and a click runs
//! `buddy open --raise`. The rules for both are in `buddy-desktop-core`. This crate holds the window, the menu and the
//! threads.

// No console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod app;
mod commands;
mod desk;
mod jump;
mod note;
mod page;
mod platform;
mod pointer;
mod present;
mod remind;
mod settings;
mod shortcut;
mod showing;
mod state;
mod status;
mod supervisor;
mod threads;
mod tray;
mod update;

fn main() {
    if !platform::finish_update() {
        app::run();
    }
}
