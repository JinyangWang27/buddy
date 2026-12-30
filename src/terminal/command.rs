//! Runs the command of a terminal or of the system, up to a deadline. What it prints is read, and what it starts is ended
//! if it takes too long.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// How long a terminal's commands may take together before they are given up.
pub(super) const PATIENCE: Duration = Duration::from_secs(5);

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
    let reader = thread::Builder::new().spawn(move || {
        let mut output = Vec::new();
        let _ = stdout?.take(1024 * 1024).read_to_end(&mut output);
        Some(output)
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
            // Something the command started may still hold the pipe, so do not wait for its end.
            Ok(Some(_)) if reader.is_finished() => return reader.join().ok().flatten(),
            Ok(_) if Instant::now() < deadline && !cancelled.load(Ordering::Relaxed) => {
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
    fn a_command_that_leaves_its_output_open_is_given_up() {
        let start = Instant::now();
        let deadline = start + Duration::from_millis(50);
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "/bin/sleep 10 &"]);
        assert_eq!(run(command, deadline, &AtomicBool::new(false)), None);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
