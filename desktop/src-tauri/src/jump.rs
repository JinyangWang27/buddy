//! Goes to a session, with `buddy open`: a click on the pet or on a notification, the key and a choice in
//! the menu.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use std::{io, thread};

use buddy_desktop_core::open::{self, Opener, Outcome};
use buddy_desktop_core::stream::Phase;
use tauri::{AppHandle, Manager};

use crate::present::{publish_and_settle, show_outcome, tell};
use crate::state::Shared;
use crate::threads::on_main;

/// A click: opens the most urgent bottle and jumps to its pane. While the pet waits for another size, it only ends that.
pub fn click(app: &AppHandle) {
    let was_resizing = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let was_resizing = inner.stop_resizing();
        if was_resizing {
            // The second click of a double one opens nothing either.
            inner.jump.clicks.take(Instant::now());
        }
        was_resizing
    };
    if was_resizing {
        return publish_and_settle(app);
    }
    go_on(app, |opener, buddy, env| {
        opener.open(buddy, env).map(|answer| open::outcome(&answer))
    });
}

/// The key for the next session: the same as a click. But it is also pressed while the pet is hidden, and a window would
/// then take the keyboard from the terminal that has just come.
pub fn press_key(app: &AppHandle) {
    go_on(app, |opener, buddy, env| {
        opener.open(buddy, env).map(|answer| Outcome {
            is_there: answer.brought_the_terminal(),
            ..open::outcome(&answer)
        })
    });
}

fn go_on(
    app: &AppHandle,
    open: impl FnOnce(&mut Opener, &Path, &[(OsString, OsString)]) -> io::Result<Outcome>
    + Send
    + 'static,
) {
    let shared = app.state::<Arc<Shared>>();
    if !shared.lock().jump.clicks.take(Instant::now()) {
        return;
    }
    let clicked = Arc::clone(&shared);
    // A click while the last jump still runs is one too many.
    let _ = jump(app, move |opener, buddy, env| {
        let outcome = open(opener, buddy, env);
        clicked.lock().jump.clicks.answered(Instant::now());
        outcome
    });
}

/// Like `jump`, and says so if the last one still runs. A choice in the menu is never one click too many.
pub fn jump_by_choice(
    app: &AppHandle,
    open: impl FnOnce(&mut Opener, &Path, &[(OsString, OsString)]) -> io::Result<Outcome>
    + Send
    + 'static,
) {
    if !jump(app, open) {
        tell(app, "Buddy is still busy with the last one");
    }
}

/// Runs `buddy open`, once at a time, and shows what came of it. `false` if the last one still runs.
fn jump(
    app: &AppHandle,
    open: impl FnOnce(&mut Opener, &Path, &[(OsString, OsString)]) -> io::Result<Outcome>
    + Send
    + 'static,
) -> bool {
    let shared = app.state::<Arc<Shared>>();
    let (mut opener, buddy, env) = {
        let mut inner = shared.lock();
        let Some(buddy) = inner.program.buddy.clone() else {
            let reason = match &inner.stream.phase {
                Phase::Stale(fault) => fault.to_string(),
                _ => "Starting…".into(),
            };
            drop(inner);
            tell(app, &reason);
            return true;
        };
        // Taken while it runs.
        let Some(opener) = inner.jump.opener.take() else {
            return false;
        };
        (opener, buddy, inner.program.env.clone())
    };
    let (app, shared) = (app.clone(), Arc::clone(&shared));
    thread::spawn(move || {
        let outcome = open(&mut opener, &buddy, &env)
            .unwrap_or_else(|e| Outcome::note(&format!("That failed: {e}")));
        shared.lock().jump.opener = Some(opener);
        on_main(&app, move |app| show_outcome(app, outcome));
    });
    true
}
