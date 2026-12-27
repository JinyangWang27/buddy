//! Runs `buddy frames`, reads its lines and starts it again when it ends.
//!
//! Each run is a stream of its own, with a new generation: the numbers of its pictures, its state, level and name
//! start empty, and the page drops the pictures of the one before. While a stream starts or after it ended, the last
//! picture stays, drawn gray, with the reason.

use std::env;
use std::io::BufReader;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};

use buddy_desktop_core::locate::{child_env, find_buddy};
use buddy_desktop_core::process;
use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::shell;
use buddy_desktop_core::status;
use buddy_desktop_core::stream::{Backoff, Fault, LONGEST_LINE, Read, read_line};
use tauri::AppHandle;

use crate::app::{Shared, follow_switch, on_main, publish, settings_error};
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
    let loaded = Settings::load(&shared.settings_file);
    let settings = {
        let mut inner = shared.lock();
        match loaded {
            Ok(settings) => {
                inner.settings = settings;
                inner.settings_error = None;
            }
            // What counted so far still does.
            Err(e) => inner.settings_error = Some(settings_error(&e)),
        }
        inner.settings.clone()
    };
    on_main(app, tray::show_size);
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
        inner.env = env.clone();
        inner.buddy = found.as_ref().ok().cloned();
    }
    let buddy = match found {
        Ok(buddy) => buddy,
        Err(missing) => {
            shared.lock().hint = None;
            let fault = Fault::Unstartable(missing.to_string());
            fail(app, shared, generation, fault);
            return false;
        }
    };

    // The menu names the Buddy and the data directory that the CLI reads with this environment.
    let mut ask = Command::new(&buddy);
    ask.args(["status", "--json"]).envs(env.iter().cloned());
    let status = process::run(ask, STATUS_PATIENCE)
        .ok()
        .and_then(|finished| status::parse(&finished.stdout));
    let mut empty = status
        .as_ref()
        .and_then(|status| status.data_directory.clone())
        .filter(|directory| status::has_no_logs(directory));
    {
        let mut inner = shared.lock();
        inner.hint = empty.as_deref().map(hint);
        inner.status_name = status.as_ref().and_then(|status| status.name.clone());
    }
    on_main(app, move |app| tray::show_status(app, status.as_ref()));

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
        inner.unsent.clear();
        // A restart asked for since the settings were read, as during `buddy status`, found no child to end. The
        // flag is set before the child is looked for, so one of the two sees the other.
        if shared.restart.load(Ordering::SeqCst) {
            let _ = child.kill();
        }
        inner.child = Some(child);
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
            shared.lock().hint = None;
        }
        let (has_news, is_turned_on, is_over) = {
            let mut inner = shared.lock();
            match read {
                Ok(Read::Line) => {
                    let change = inner.stream.take(&line);
                    inner.unsent.extend(change.picture);
                    became_live |= inner.stream.is_live();
                    // With the line itself, so that no view shows a pet that is off.
                    let is_turned_on = change.switch.map(|news| inner.switch.hear(news));
                    (change.view, is_turned_on, inner.stream.is_stale())
                }
                Ok(Read::TooLong) => {
                    inner.stream.end(Fault::TooLong);
                    (true, None, true)
                }
                Ok(Read::End) | Err(_) => (false, None, true),
            }
        };
        if let Some(is_turned_on) = is_turned_on {
            on_main(app, move |app| follow_switch(app, is_turned_on));
        }
        if has_news || is_filled {
            publish(app);
        }
        if is_over {
            break;
        }
    }

    // Ended, given up or broken: the process goes, and what it showed is out of date.
    let child = shared.lock().child.take();
    let code = child.and_then(|mut child| {
        let _ = child.kill();
        child.wait().ok().and_then(|status| status.code())
    });
    shared.lock().stream.end(Fault::Ended(code));
    publish(app);
    became_live
}

/// A stream that never started.
fn fail(app: &AppHandle, shared: &Shared, generation: u64, fault: Fault) {
    {
        let mut inner = shared.lock();
        inner.stream = inner.stream.next(generation, Instant::now());
        inner.stream.end(fault);
        inner.unsent.clear();
    }
    publish(app);
}

/// Ends a stream that takes too long to start.
fn tick(app: &AppHandle, shared: &Shared) {
    loop {
        thread::sleep(TICK);
        let is_too_slow = shared.lock().stream.check(Instant::now());
        if is_too_slow {
            shared.stop_child();
            publish(app);
        }
    }
}

/// A line beside the pet while the data directory holds no logs: no agent is connected, none has started since, or
/// the hooks write to another one.
fn hint(directory: &Path) -> String {
    let advice = if shell::CAN_ASK {
        "choose Read BUDDY_HOME from your shell in the menu"
    } else {
        "set buddy_home in the settings"
    };
    format!(
        "No Buddy data in {} yet. Run buddy connect claude (or codex), then start that agent again. If your shell \
         sets BUDDY_HOME, {advice}.",
        directory.display()
    )
}
