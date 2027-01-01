//! Asks `buddy status` for the menu, and takes the answer. What it says and how often to ask, `status` of the core knows.
//!
//! No view asks by itself. `pointer` asks when the cursor comes onto the pet, `app` has it asked when the cursor comes
//! onto the icon of the menu, `actions` asks after another look was chosen, and `supervisor` at each start of the stream
//! and now and then.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use buddy_desktop_core::menu::Asked;
use buddy_desktop_core::process;
use buddy_desktop_core::status::{self, SOON, Status};
use tauri::{AppHandle, Manager};

use crate::present::publish;
use crate::state::Shared;

/// How long `buddy status --json` may take.
const STATUS_PATIENCE: Duration = Duration::from_secs(10);

/// The number of a new question. It is taken before the question is asked.
pub fn next_question(shared: &Shared) -> u64 {
    shared.asked.fetch_add(1, Ordering::Relaxed) + 1
}

pub fn read_status(buddy: &Path, env: &[(OsString, OsString)]) -> Option<Status> {
    let mut ask = Command::new(buddy);
    ask.args(["status", "--json"]).envs(env.iter().cloned());
    let finished = process::run(ask, STATUS_PATIENCE).ok()?;
    status::parse(&finished.stdout)
}

/// Has the menu show an answer, unless it has a newer one.
pub fn show_status(app: &AppHandle, number: u64, status: Asked) {
    {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        if !inner.status.answered.take(number) {
            return;
        }
        inner.status.last = status;
    }
    publish(app);
}

/// Asks `buddy status` again for the menu, which cannot ask as it opens: the look may have changed in a terminal, and
/// a pet may be new. Without an answer, the menu says so, rather than something old.
pub fn ask_status(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let shared = app.state::<Arc<Shared>>();
        let number = next_question(&shared);
        let (buddy, env) = {
            let inner = shared.lock();
            (inner.program.buddy.clone(), inner.program.env.clone())
        };
        // Without a program, the supervisor has said so.
        if let Some(buddy) = buddy {
            let status = read_status(&buddy, &env);
            show_status(&app, number, Asked::from(status));
        }
    });
}

/// The same when the menu may open soon, which happens often.
pub fn ask_status_soon(app: &AppHandle) {
    ask_status_after(app, SOON);
}

/// The same if the last time was that long ago.
pub fn ask_status_after(app: &AppHandle, pause: Duration) {
    let shared = app.state::<Arc<Shared>>();
    let now = Instant::now();
    let is_due = shared.lock().status.asked_at.is_due(now, pause);
    if is_due {
        ask_status(app);
    }
}
