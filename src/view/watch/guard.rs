//! Restores the terminal and ends the process when the loop of the view cannot, and leaves no image behind.

use std::io::{self, StdoutLock, Write};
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
use ratatui::crossterm::terminal::{EndSynchronizedUpdate, disable_raw_mode};

use crate::base::stdio::hung_up;
use crate::store::{Gap, tell_gaps};
use crate::terminal::Jumper;

/// How often the guard looks at the terminal and the stop flag.
const TICK: Duration = Duration::from_millis(50);
/// How long the loop may take to leave after a signal, before the guard does it in its place. A wait of the loop may
/// be longer than that: `leave` does the same for both, so nothing is lost.
const GRACE: Duration = Duration::from_millis(400);
/// How long the guard gives the terminal to take all that is left to write. One that needs longer counts as frozen, and
/// the process ends without it. It has to be long enough for a busy machine, and only a terminal that hardly reads ever
/// takes all of it.
const RESTORE: Duration = Duration::from_secs(2);

/// Ends the process when the loop cannot. Crossterm reads a closed terminal forever, waits for the
/// rest of an incomplete key without a limit, and a frozen pane blocks drawing.
pub(super) fn guard(stop: &AtomicBool, helpers: &Arc<Mutex<Helpers>>) {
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
    if gone {
        // Kept locked until the end, so no other jump starts.
        let mut helpers = lock(helpers);
        helpers.jumper.stop();
        process::exit(0);
    }
    let (done, has_left) = channel();
    let helpers = Arc::clone(helpers);
    // The blocked loop may hold stdout, or may be leaving itself and wait for the terminal, so this may never finish.
    let _ = thread::Builder::new().spawn(move || {
        // Both stay locked until the end, so that a loop that goes on neither draws over the shell nor starts a jump.
        let mut helpers = lock(&helpers);
        let _out = helpers.leave();
        let _ = done.send(());
        loop {
            thread::park();
        }
    });
    let _ = has_left.recv_timeout(RESTORE);
    process::exit(0);
}

/// What is left to do when the view ends. The loop and the guard share it, and whichever comes first does it.
#[derive(Default)]
pub(super) struct Helpers {
    /// Runs commands of the terminal beside the loop.
    pub(super) jumper: Jumper,
    /// What to write so that no image stays behind. Some terminals would show it over the shell.
    pub(super) farewell: String,
    /// Why another pet is drawn than the one that was asked for.
    pub(super) why: Option<String>,
    /// What of the logs could not be read at the last look.
    pub(super) gaps: Vec<Gap>,
    has_left: bool,
}

impl Helpers {
    /// All that the end of the view takes, once: takes the images away, restores the terminal, says what the user
    /// should know, and returns when no command of a jump is left. Nobody else writes to stdout until the caller drops
    /// what this returns.
    pub(super) fn leave(&mut self) -> StdoutLock<'static> {
        let is_first = !mem::replace(&mut self.has_left, true);
        if is_first {
            // First what needs no output, because the rest never comes in a frozen terminal: the command of the jump
            // ends by itself now, and the shell gets its keys again.
            self.jumper.cancel();
            let _ = disable_raw_mode();
        }
        // The loop holds it while a frame is stuck.
        let out = io::stdout().lock();
        if !is_first {
            return out;
        }
        // Before the rest, because some terminals have images of their own for the full-screen view.
        self.take_images_away();
        let _ = ratatui::try_restore();
        let _ = execute!(io::stdout(), Show);
        // On the view itself it would leave a mess.
        explain(self.why.take());
        tell_gaps("watch", &self.gaps);
        self.jumper.stop();
        out
    }

    fn take_images_away(&mut self) {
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

/// Says why another pet is shown than the user asked for.
pub(super) fn explain(why: Option<String>) {
    if let Some(why) = why {
        // Nothing helps if stderr is closed.
        let _ = writeln!(io::stderr(), "buddy watch: {why}");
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
