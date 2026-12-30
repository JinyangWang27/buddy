//! Goes to a session, with `buddy open`: a click on the pet or on a notification, the key and a choice in
//! the menu.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{io, thread};

use buddy_desktop_core::open::{self, Opener, Outcome};
use buddy_desktop_core::stream::Phase;
use tauri::{AppHandle, Manager};

use crate::desk;
use crate::page::{publish, show_outcome, tell};
use crate::shared::{Shared, on_main};

/// Two clicks closer than this are one, so that a double click opens one bottle, as in the mod.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);

/// A click: opens the most urgent bottle and jumps to its pane. While the pet waits for another size, it only ends that.
pub fn click(app: &AppHandle) {
    let was_resizing = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let was_resizing = inner.stop_resizing();
        if was_resizing {
            // The second click of a double one opens nothing either.
            inner.last_click = Some(Instant::now());
        }
        was_resizing
    };
    if was_resizing {
        publish(app);
        return desk::settle(app);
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
    let now = Instant::now();
    let last = shared.lock().last_click.replace(now);
    if last.is_some_and(|last| now.duration_since(last) < DOUBLE_CLICK) {
        return;
    }
    // A click while the last jump still runs is one too many.
    let _ = jump(app, open);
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
        let Some(buddy) = inner.buddy.clone() else {
            let reason = match &inner.stream.phase {
                Phase::Stale(fault) => fault.to_string(),
                _ => "Starting…".into(),
            };
            drop(inner);
            tell(app, &reason);
            return true;
        };
        // Taken while it runs.
        let Some(opener) = inner.opener.take() else {
            return false;
        };
        (opener, buddy, inner.env.clone())
    };
    let (app, shared) = (app.clone(), Arc::clone(&shared));
    thread::spawn(move || {
        let outcome = open(&mut opener, &buddy, &env)
            .unwrap_or_else(|e| Outcome::note(&format!("That failed: {e}")));
        shared.lock().opener = Some(opener);
        on_main(&app, move |app| show_outcome(app, outcome));
    });
    true
}
