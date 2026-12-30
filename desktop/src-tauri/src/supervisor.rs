//! Runs `buddy frames`, reads its lines and starts it again when it ends.
//!
//! Each run is a stream of its own, with a new generation: the numbers of its pictures, its state, level and name
//! start empty, and the page drops the pictures of the one before. While a stream starts or after it ended, the last
//! picture stays, drawn gray, with the reason.

use std::env;
use std::ffi::OsString;
use std::io::BufReader;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use buddy_desktop_core::backoff::Backoff;
use buddy_desktop_core::locate::{child_env, find_buddy};
use buddy_desktop_core::menu::Asked;
use buddy_desktop_core::process;
use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::shell;
use buddy_desktop_core::status::{self, ANYWAY, SOON, Status};
use buddy_desktop_core::stream::{Change, Fault, LONGEST_LINE, Read, read_line};
use tauri::{AppHandle, Manager};

use crate::page::publish;
use crate::remind::{go_to_awaited, remind};
use crate::settings::reach_level;
use crate::showing::{end_hiding, follow_switch};
use crate::state::{Shared, settings_error};
use crate::threads::on_main;
use crate::{shortcut, tray, update};

/// How long `buddy status --json` may take.
const STATUS_PATIENCE: Duration = Duration::from_secs(10);
/// How often `tick` looks.
const TICK: Duration = Duration::from_millis(250);

pub fn start(app: AppHandle, shared: Arc<Shared>) {
    let ticker = (app.clone(), Arc::clone(&shared));
    thread::spawn(move || supervise(&app, &shared));
    thread::spawn(move || tick(&ticker.0, &ticker.1));
}

fn supervise(app: &AppHandle, shared: &Shared) {
    let mut backoff = Backoff::default();
    let mut generation = 0;
    loop {
        generation += 1;
        shared.restart.store(false, Ordering::SeqCst);
        let became_live = run_once(app, shared, generation);
        if became_live {
            backoff.reset();
        }
        let wait = backoff.wait();
        let until = Instant::now() + wait;
        // A restart from the menu does not wait.
        while Instant::now() < until && !shared.restart.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(100));
        }
        if shared.restart.load(Ordering::SeqCst) {
            backoff.reset();
        }
    }
}

/// One run of `buddy frames`, from its start to its end. Whether it became live.
fn run_once(app: &AppHandle, shared: &Shared, generation: u64) -> bool {
    let loaded = Settings::read(&shared.settings_file);
    let settings = {
        let mut inner = shared.lock();
        match loaded {
            Ok(settings) => {
                inner.settings.now = settings;
                inner.settings.error = None;
            }
            // What counted so far still does.
            Err(e) => inner.settings.error = Some(settings_error(&e)),
        }
        inner.settings.now.clone()
    };
    on_main(app, |app| {
        tray::show_sizes(app);
        shortcut::follow(app);
    });
    let home = env::home_dir();
    let path = env::var_os("PATH");
    let found = find_buddy(settings.buddy.as_deref(), path.as_deref(), home.as_deref());
    let env = child_env(
        path.as_deref(),
        home.as_deref(),
        settings.buddy_home.as_deref(),
        settings.rex_client.as_deref(),
    );
    {
        let mut inner = shared.lock();
        inner.program.env = env.clone();
        inner.program.buddy = found.as_ref().ok().cloned();
    }
    update::greet(app);
    let buddy = match found {
        Ok(buddy) => buddy,
        Err(missing) => {
            shared.lock().status.hint = None;
            show_status(app, next_question(shared), Asked::NoAnswer);
            let fault = Fault::Unstartable(missing.to_string());
            fail(app, shared, generation, fault);
            go_to_awaited(app);
            return false;
        }
    };
    go_to_awaited(app);

    // The menu names the Buddy and the data directory that the CLI reads with this environment.
    let number = next_question(shared);
    let status = read_status(&buddy, &env);
    let mut empty = status
        .as_ref()
        .and_then(|status| status.data_directory.clone())
        .filter(|directory| status::has_no_logs(directory));
    shared.lock().status.hint = empty
        .as_deref()
        .map(|directory| status::hint(directory, shell::CAN_ASK));
    show_status(app, number, Asked::from(status));

    // No `--pet` and no `--species`: the pet is the one every view draws by default.
    let mut command = Command::new(&buddy);
    command
        .arg("frames")
        .envs(env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match process::without_window(&mut command).spawn() {
        Ok(child) => child,
        Err(e) => {
            fail(app, shared, generation, Fault::Unstartable(e.to_string()));
            return false;
        }
    };
    process::end_with_the_app(&child);
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        fail(app, shared, generation, Fault::Ended(None));
        return false;
    };
    {
        let mut inner = shared.lock();
        inner.stream = inner.stream.next(generation, Instant::now());
        inner.page.unsent.clear();
        // A restart asked for since the settings were read, as during `buddy status`, found no child to end. The
        // flag is set before the child is looked for, so one of the two sees the other.
        if shared.restart.load(Ordering::SeqCst) {
            let _ = child.kill();
        }
        inner.program.child = Some(child);
    }
    publish(app);

    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();
    let mut became_live = false;
    loop {
        let read = read_line(&mut reader, &mut line, LONGEST_LINE);
        // A session wrote the first log meanwhile.
        let is_filled = empty
            .take_if(|directory| !status::has_no_logs(directory))
            .is_some();
        if is_filled {
            shared.lock().status.hint = None;
        }
        let (change, is_turned_on, is_over) = {
            let mut inner = shared.lock();
            match read {
                Ok(Read::Line) => {
                    let change = inner.stream.take(&line);
                    inner.page.unsent.extend(change.picture);
                    became_live |= inner.stream.is_live();
                    // With the line itself, so that no view shows a pet that is off.
                    let is_turned_on = change.switch.map(|news| inner.showing.switch.hear(news));
                    (change, is_turned_on, inner.stream.is_stale())
                }
                Ok(Read::TooLong) => {
                    inner.stream.end(Fault::TooLong);
                    let change = Change {
                        view: true,
                        ..Change::default()
                    };
                    (change, None, true)
                }
                Ok(Read::End) | Err(_) => (Change::default(), None, true),
            }
        };
        if let Some(is_turned_on) = is_turned_on {
            on_main(app, move |app| follow_switch(app, is_turned_on));
        }
        if let Some(still) = change.still {
            tray::draw(app, &still);
        }
        if change.view || is_filled {
            // First, so that the page gets a new level and what it unlocked at once.
            on_main(app, reach_level);
            publish(app);
        }
        if is_over {
            break;
        }
    }

    // Ended, given up or broken: the process goes, and what it showed is out of date.
    let child = shared.lock().program.child.take();
    let code = child.and_then(|mut child| {
        let _ = child.kill();
        child.wait().ok().and_then(|status| status.code())
    });
    shared.lock().stream.end(Fault::Ended(code));
    publish(app);
    became_live
}

fn next_question(shared: &Shared) -> u64 {
    shared.asked.fetch_add(1, Ordering::Relaxed) + 1
}

fn read_status(buddy: &Path, env: &[(OsString, OsString)]) -> Option<Status> {
    let mut ask = Command::new(buddy);
    ask.args(["status", "--json"]).envs(env.iter().cloned());
    let finished = process::run(ask, STATUS_PATIENCE).ok()?;
    status::parse(&finished.stdout)
}

/// Has the menu show an answer, unless it has a newer one.
fn show_status(app: &AppHandle, number: u64, status: Asked) {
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
fn ask_status_after(app: &AppHandle, pause: Duration) {
    let shared = app.state::<Arc<Shared>>();
    let now = Instant::now();
    let is_due = shared.lock().status.asked_at.is_due(now, pause);
    if is_due {
        ask_status(app);
    }
}

/// A stream that never started.
fn fail(app: &AppHandle, shared: &Shared, generation: u64, fault: Fault) {
    {
        let mut inner = shared.lock();
        inner.stream = inner.stream.next(generation, Instant::now());
        inner.stream.end(fault);
        inner.page.unsent.clear();
    }
    publish(app);
}

/// Ends a stream that takes too long to start and the time for which the pet was hidden, reminds of sessions that wait,
/// and keeps the menu up to date.
fn tick(app: &AppHandle, shared: &Shared) {
    loop {
        thread::sleep(TICK);
        let is_too_slow = shared.lock().stream.check(Instant::now());
        if is_too_slow {
            shared.stop_child();
            publish(app);
        }
        end_hiding(app);
        remind(app);
        ask_status_after(app, ANYWAY);
    }
}
