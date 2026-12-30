//! Restores the terminal and ends the process when the loop of the view cannot, and leaves no image behind.

use std::io::{self, Write};
use std::mem;
use std::panic;
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::EndSynchronizedUpdate;

use crate::base::stdio::hung_up;
use crate::terminal::Jumper;

/// How often the guard looks at the terminal and the stop flag.
const TICK: Duration = Duration::from_millis(50);
/// How long the loop may take to leave after a signal. It wakes at least every 250 ms.
const GRACE: Duration = Duration::from_millis(400);
/// How long the guard may take to restore a terminal that might be frozen.
const RESTORE: Duration = Duration::from_millis(100);

/// Ends the process when the loop cannot. Crossterm reads a closed terminal forever, waits for the
/// rest of an incomplete key without a limit, and a frozen pane blocks drawing.
pub(super) fn guard(stop: &AtomicBool, helpers: &Mutex<Helpers>) {
    let mut asked = None;
    let gone = loop {
        // Waiting in `poll` instead would miss a hangup on macOS once a key was pressed.
        thread::sleep(TICK);
        if hung_up(&io::stdin()) {
            break true;
        }
        if stop.load(Ordering::Relaxed) && asked.get_or_insert_with(Instant::now).elapsed() > GRACE
        {
            break false;
        }
    };
    // Kept locked until the end, so no other jump starts.
    let mut helpers = lock(helpers);
    helpers.stop();
    if !gone {
        let (done, restored) = channel();
        // The blocked loop may hold stdout, so this may never finish.
        let farewell = mem::take(&mut helpers.farewell);
        thread::spawn(move || {
            take_away(&farewell);
            let _ = ratatui::try_restore();
            let _ = execute!(io::stdout(), Show);
            let _ = done.send(());
        });
        let _ = restored.recv_timeout(RESTORE);
    }
    process::exit(0);
}

/// What runs commands of the terminal beside the loop.
#[derive(Default)]
pub(super) struct Helpers {
    pub(super) jumper: Jumper,
    /// What to write so that no image stays behind. Some terminals would show it over the shell.
    pub(super) farewell: String,
}

impl Helpers {
    /// Returns once none of their commands is left.
    pub(super) fn stop(&mut self) {
        self.jumper.stop();
    }

    pub(super) fn take_images_away(&mut self) {
        take_away(&mem::take(&mut self.farewell));
    }
}

/// Ends a command that may have been cut off, writes this one, and ends the frame. There is nobody left to tell if
/// that fails.
fn take_away(farewell: &str) {
    if !farewell.is_empty() {
        let mut out = io::stdout();
        let _ = write!(out, "\x1b\\{farewell}");
        let _ = execute!(out, EndSynchronizedUpdate);
    }
}

pub(super) fn lock(helpers: &Mutex<Helpers>) -> MutexGuard<'_, Helpers> {
    helpers.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The hook of ratatui leaves the full-screen view, so this has to come before it.
pub(super) fn take_images_away_in_a_panic(helpers: Arc<Mutex<Helpers>>) {
    let next = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        // The thread that panics may hold it already.
        if let Ok(mut helpers) = helpers.try_lock() {
            helpers.take_images_away();
        }
        next(info);
    }));
}
