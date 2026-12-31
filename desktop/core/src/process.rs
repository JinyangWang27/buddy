//! Runs a short command of `buddy`, such as `buddy open`, and gives it up after a while.

use std::io::{self, Read, Write};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::text;

/// Most bytes of an answer that are read. One answer of `buddy open` or `buddy status` is far less.
const LARGEST: u64 = 1024 * 1024;
/// How long a command that changes something may take.
const PATIENCE: Duration = Duration::from_secs(10);
/// The exit code for a command or an option that is not known. An older `buddy` answers with it.
const USAGE: i32 = 2;

/// What a command printed, and its exit code. `None` if it was killed or ended by a signal.
#[derive(Debug, PartialEq)]
pub struct Finished {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    /// For a reason to show. Never read for anything else.
    pub stderr: Vec<u8>,
}

/// Lets a command of `buddy` run without a window. An app without a console that starts a program for the console would
/// otherwise show one, for a moment or for as long as that runs. What `buddy` itself starts shares the hidden one.
pub fn without_window(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Has the system end this child when the app ends in any way. On macOS and Linux, `buddy frames` notices by itself
/// that its parent is gone. On Windows it does not, and would run on until it next has something to write.
pub fn end_with_the_app(child: &Child) {
    #[cfg(windows)]
    crate::job::add(child);
    #[cfg(not(windows))]
    let _ = child;
}

/// Runs the command without input and waits for it, for `patience` at most.
pub fn run(mut command: Command, patience: Duration) -> io::Result<Finished> {
    let mut child = without_window(&mut command)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().map(read_along);
    let stderr = child.stderr.take().map(read_along);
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
    Ok(Finished {
        code: status.code(),
        stdout: stdout.map(wait_briefly).unwrap_or_default(),
        stderr: stderr.map(wait_briefly).unwrap_or_default(),
    })
}

/// Runs a command that changes something. It holds if this gives no error. The error says why for the user, and is
/// `too_old` if this `buddy` does not know the command.
pub fn carry_out(command: Command, name: &str, too_old: &str) -> Result<(), String> {
    answer(command, name, too_old).map(drop)
}

/// The same for a command whose answer counts, which is what it printed.
pub fn answer(command: Command, name: &str, too_old: &str) -> Result<Vec<u8>, String> {
    let finished = run(command, PATIENCE).map_err(|e| format!("{name} did not work: {e}"))?;
    match finished.code {
        Some(0) => Ok(finished.stdout),
        Some(USAGE) => Err(too_old.into()),
        _ => {
            let why = String::from_utf8_lossy(&finished.stderr).replace('\n', " ");
            let why = text::clean(&why, text::LONGEST_LINE);
            // `buddy look` begins its errors with its name, and nobody has to read that twice.
            let why = why.strip_prefix(&format!("{name}: ")).unwrap_or(&why);
            Err(format!("{name} did not work: {why}"))
        }
    }
}

/// Hands a short text to a command that reads it, such as one for the clipboard. Whether it took it.
pub fn feed(mut command: Command, text: &str) -> bool {
    let child = without_window(&mut command)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    child.is_ok_and(|mut child| {
        // Closed right after, so that the command knows that this was all.
        let is_written = child
            .stdin
            .take()
            .is_some_and(|mut stdin| stdin.write_all(text.as_bytes()).is_ok());
        child.wait().is_ok_and(|status| status.success()) && is_written
    })
}

/// Reads a pipe while the command runs. A full one would stop it.
fn read_along(pipe: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut output = Vec::new();
        let _ = pipe.take(LARGEST).read_to_end(&mut output);
        output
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
    fn a_command_gets_the_text_and_then_the_end_of_it() {
        assert!(feed(sh("[ \"$(cat)\" = 'npx it' ]"), "npx it"));
        assert!(!feed(sh("cat; exit 1"), "npx it"));
        assert!(!feed(Command::new("/no/such/command"), "npx it"));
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
                stdout: b"hello\n".to_vec(),
                stderr: b"noise\n".to_vec(),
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

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    fn cmd(script: &str) -> Command {
        let mut command = Command::new("cmd.exe");
        command.args(["/d", "/c", script]);
        command
    }

    #[test]
    fn the_answer_and_the_exit_code_come_back() {
        let script = "echo hello& echo noise>&2& exit 3";
        let finished = run(cmd(script), Duration::from_secs(20)).unwrap();
        assert_eq!(finished.code, Some(3));
        assert_eq!(finished.stdout, b"hello\r\n");
        assert_eq!(finished.stderr, b"noise\r\n");
    }

    #[test]
    fn a_command_that_hangs_is_given_up() {
        let start = Instant::now();
        let mut ping = Command::new("ping.exe");
        ping.args(["-n", "30", "127.0.0.1"]);
        let error = run(ping, Duration::from_millis(500)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
