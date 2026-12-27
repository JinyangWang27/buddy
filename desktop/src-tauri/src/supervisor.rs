//! Runs `buddy frames`, reads its lines and starts it again when it ends.
//!
//! Each run is a stream of its own, with a new generation: the numbers of its pictures, its state, level and name
//! start empty, and the page drops the pictures of the one before. While a stream starts or after it ended, the pet
//! is drawn gray with the reason.

use std::env;
use std::io::BufReader;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use buddy_desktop_core::locate::{child_env, find_buddy};
use buddy_desktop_core::process;
use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::status::{self, Status};
use buddy_desktop_core::stream::{Backoff, Fault, LONGEST_LINE, Read, Stream, read_line};
use tauri::AppHandle;

use crate::app::{Shared, emit_picture, emit_view, fail};
use crate::tray;

/// How long `buddy status --json` may take.
const STATUS_PATIENCE: Duration = Duration::from_secs(10);
/// How often a stream that starts is checked for taking too long.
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
        shared.restart.store(false, Ordering::Relaxed);
        let became_live = run_once(app, shared, generation);
        if became_live {
            backoff.reset();
        }
        let wait = backoff.wait();
        let until = Instant::now() + wait;
        // A restart from the menu does not wait.
        while Instant::now() < until && !shared.restart.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(100));
        }
        if shared.restart.load(Ordering::Relaxed) {
            backoff.reset();
        }
    }
}

/// One run of `buddy frames`, from its start to its end. Whether it became live.
fn run_once(app: &AppHandle, shared: &Shared, generation: u64) -> bool {
    let settings = match Settings::load(&shared.settings_file) {
        Ok(settings) => settings,
        Err(e) => {
            shared.lock().hint = Some(format!("The settings file cannot be read: {e}"));
            shared.lock().settings.clone()
        }
    };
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
        inner.settings = settings;
        inner.env = env.clone();
        inner.buddy = found.as_ref().ok().cloned();
    }
    let buddy = match found {
        Ok(buddy) => buddy,
        Err(missing) => {
            shared.lock().hint = None;
            fail(
                app,
                shared,
                generation,
                Fault::Unstartable(missing.to_string()),
            );
            return false;
        }
    };

    // The menu names the Buddy and the data directory that the CLI reads with this environment.
    let mut ask = Command::new(&buddy);
    ask.args(["status", "--json"]).envs(env.iter().cloned());
    let status = process::run(ask, STATUS_PATIENCE)
        .ok()
        .and_then(|finished| status::parse(&finished.stdout));
    let hint = status.as_ref().and_then(hint);
    tray::show_status(app, status.as_ref());
    {
        let mut inner = shared.lock();
        inner.status = status;
        inner.hint = hint;
    }

    // No `--pet` and no `--species`: the pet is the one every view draws by default.
    let mut command = Command::new(&buddy);
    command
        .arg("frames")
        .envs(env)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => {
            fail(app, shared, generation, Fault::Unstartable(e.to_string()));
            return false;
        }
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        fail(app, shared, generation, Fault::Ended(None));
        return false;
    };
    {
        let mut inner = shared.lock();
        inner.stream = Stream::new(generation, Instant::now());
        inner.child = Some(child);
        emit_view(app, &inner);
    }

    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();
    let mut became_live = false;
    loop {
        let read = read_line(&mut reader, &mut line, LONGEST_LINE);
        let mut inner = shared.lock();
        if inner.stream.generation != generation {
            break;
        }
        match read {
            Ok(Read::Line) => {
                let change = inner.stream.take(&line);
                if let Some(id) = change.picture {
                    emit_picture(app, &inner.stream, id);
                }
                if change.view {
                    emit_view(app, &inner);
                    if let Some(name) = inner.stream.name() {
                        tray::show_name(app, &name);
                    }
                }
                became_live |= inner.stream.is_live();
                if inner.stream.is_stale() {
                    break;
                }
            }
            Ok(Read::TooLong) => {
                inner.stream.end(Fault::TooLong);
                break;
            }
            Ok(Read::End) | Err(_) => break,
        }
    }

    // Ended, given up or broken: the process goes, and what it showed is out of date.
    let child = shared.lock().child.take();
    let code = child.and_then(|mut child| {
        let _ = child.kill();
        child.wait().ok().and_then(|status| status.code())
    });
    let mut inner = shared.lock();
    if inner.stream.generation == generation {
        inner.stream.end(Fault::Ended(code));
        emit_view(app, &inner);
    }
    became_live
}

/// Ends a stream that takes too long to start.
fn tick(app: &AppHandle, shared: &Shared) {
    loop {
        thread::sleep(TICK);
        let mut inner = shared.lock();
        if inner.stream.check(Instant::now()) {
            if let Some(child) = inner.child.as_mut() {
                let _ = child.kill();
            }
            emit_view(app, &inner);
        }
    }
}

/// A line beside the pet when the data directory holds no logs: the hooks may write to another one.
fn hint(status: &Status) -> Option<String> {
    let directory = status.data_directory.as_ref()?;
    status::has_no_logs(directory).then(|| {
        format!(
            "No Buddy data in {}. If your shell sets BUDDY_HOME, choose Read BUDDY_HOME from the login shell in the menu.",
            directory.display()
        )
    })
}
