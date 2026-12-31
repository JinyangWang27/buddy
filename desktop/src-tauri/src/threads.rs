//! What takes work to another thread: to the main one, or a command of `buddy` to one of its own.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::thread;

use tauri::{AppHandle, Manager};

use crate::state::Shared;

pub fn trace(what: &str) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    eprintln!("{} {what}", now % 10_000_000);
}

/// Runs something on the main thread, soon, or at once if this is it. The caller must not hold the lock.
pub fn on_main(app: &AppHandle, run: impl FnOnce(&AppHandle) + Send + 'static) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || run(&handle));
}

/// Runs a command of `buddy` that changes something, only because the user asked for it, with the program and the
/// environment of the stream. What came of it goes to the main thread.
pub fn run_buddy(
    app: &AppHandle,
    run: impl FnOnce(&Path, &[(OsString, OsString)]) -> Result<(), String> + Send + 'static,
    then: impl FnOnce(&AppHandle, Result<(), String>) + Send + 'static,
) {
    let app = app.clone();
    thread::spawn(move || {
        let (buddy, env) = {
            let shared = app.state::<Arc<Shared>>();
            let inner = shared.lock();
            (inner.program.buddy.clone(), inner.program.env.clone())
        };
        let result = match buddy {
            Some(buddy) => run(&buddy, &env),
            None => Err("buddy is not installed, or cannot run.".into()),
        };
        on_main(&app, move |app| then(app, result));
    });
}
