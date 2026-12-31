//! Runs the command of a terminal or of the system, up to a deadline. What it prints is read, and what it starts is ended
//! if it takes too long.

use std::io::{ErrorKind, Read};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How long a terminal's commands may take together before they are given up.
pub(super) const PATIENCE: Duration = Duration::from_secs(5);

/// How long the output may stay open after the command itself has ended, because something else holds it: what the command
/// started, or on macOS a program that another thread of Buddy started in the same moment, such as a sync. All that the
/// command wrote is in the pipe by then.
const LEFT_OPEN: Duration = Duration::from_millis(500);

/// Returns what a successful command printed. Nothing it prints reaches this terminal.
pub(super) fn run(
    mut command: Command,
    deadline: Instant,
    cancelled: &AtomicBool,
) -> Option<Vec<u8>> {
    // Also not after the deadline: a command that is started may act before it can be stopped.
    if cancelled.load(Ordering::Relaxed) || Instant::now() >= deadline {
        return None;
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take();
    // Read along, a full pipe would stop the command.
    let arrived = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::clone(&arrived);
    let reader = thread::Builder::new().spawn(move || {
        let mut pipe = stdout?.take(1024 * 1024);
        let mut part = [0; 8192];
        loop {
            match pipe.read(&mut part) {
                Ok(0) => break,
                Ok(count) => lock(&output).extend_from_slice(&part[..count]),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        Some(())
    });
    // Without a thread to spare there is no answer, which must not end the caller.
    let Ok(reader) = reader else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    loop {
        match child.try_wait() {
            Ok(Some(status)) if !status.success() => return None,
            Ok(Some(_)) => {
                // It did its work in time, so its answer counts also if the deadline passes now.
                let left_open = Instant::now() + LEFT_OPEN;
                while !reader.is_finished() && Instant::now() < left_open {
                    thread::sleep(Duration::from_millis(5));
                }
                return Some(std::mem::take(&mut lock(&arrived)));
            }
            Ok(None) if Instant::now() < deadline && !cancelled.load(Ordering::Relaxed) => {
                thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

fn lock(output: &Mutex<Vec<u8>>) -> MutexGuard<'_, Vec<u8>> {
    output.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The same as text, for a look that nothing cancels.
#[cfg(unix)]
pub fn output(command: Command, deadline: Instant) -> Option<String> {
    let output = run(command, deadline, &AtomicBool::new(false))?;
    Some(String::from_utf8_lossy(&output).into_owned())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_started_once_the_deadline_has_passed() {
        let dir = tempfile::tempdir().unwrap();
        let mark = dir.path().join("ran");
        let touch = || {
            let mut command = Command::new("/usr/bin/touch");
            command.arg(&mark);
            command
        };
        let never = AtomicBool::new(false);
        let now = Instant::now();
        assert_eq!(run(touch(), now, &never), None);
        assert!(!mark.exists());
        // The same command runs while there is time.
        assert!(run(touch(), now + Duration::from_secs(10), &never).is_some());
        assert!(mark.exists());
    }

    #[test]
    fn a_command_that_hangs_is_given_up() {
        let start = Instant::now();
        let deadline = start + Duration::from_millis(50);
        let mut command = Command::new("/bin/sleep");
        command.arg("10");
        assert_eq!(run(command, deadline, &AtomicBool::new(false)), None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_command_that_leaves_its_output_open_has_answered() {
        let start = Instant::now();
        let mut command = Command::new("/bin/sh");
        // It ends before the deadline, and what holds its output is given up after that.
        command.args(["-c", "echo done; /bin/sleep 10 & /bin/sleep 0.8"]);
        let deadline = start + Duration::from_millis(1200);
        let output = run(command, deadline, &AtomicBool::new(false));
        assert_eq!(output.as_deref(), Some(&b"done\n"[..]));
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
