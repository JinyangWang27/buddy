//! Runs a short command of `buddy`, such as `buddy open`, and gives it up after a while.

use std::io::{self, Read};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Most bytes of an answer that are read. One answer of `buddy open` or `buddy status` is far less.
const LARGEST: u64 = 1024 * 1024;

/// What a command printed, and its exit code. `None` if it was killed or ended by a signal.
#[derive(Debug, PartialEq)]
pub struct Finished {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
}

/// Runs the command without input and waits for it, for `patience` at most. Its stderr is dropped.
pub fn run(mut command: Command, patience: Duration) -> io::Result<Finished> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take();
    // Read along, a full pipe would stop the command.
    let reader = thread::spawn(move || {
        let mut output = Vec::new();
        if let Some(stdout) = stdout {
            let _ = stdout.take(LARGEST).read_to_end(&mut output);
        }
        output
    });
    let deadline = Instant::now() + patience;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(20));
    };
    let Some(status) = status else {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "it took too long"));
    };
    // Something the command started may still hold the pipe. Its answer is complete once it ended.
    let stdout = wait_briefly(reader);
    Ok(Finished {
        code: status.code(),
        stdout,
    })
}

fn wait_briefly(reader: thread::JoinHandle<Vec<u8>>) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_millis(500);
    while !reader.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    if reader.is_finished() {
        reader.join().unwrap_or_default()
    } else {
        Vec::new()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn the_answer_and_the_exit_code_come_back() {
        let finished = run(
            sh("echo hello; echo noise >&2; exit 3"),
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(
            finished,
            Finished {
                code: Some(3),
                stdout: b"hello\n".to_vec()
            }
        );
    }

    #[test]
    fn a_command_that_hangs_is_given_up() {
        let start = Instant::now();
        let error = run(sh("sleep 10"), Duration::from_millis(100)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_command_that_leaves_its_output_open_still_answers() {
        let start = Instant::now();
        let finished = run(sh("echo done; sleep 10 &"), Duration::from_secs(5)).unwrap();
        assert_eq!(finished.code, Some(0));
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
