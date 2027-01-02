//! Starts every other program of the app. Runs a short command of `buddy`, such as `buddy open`, and gives it up after a
//! while.

use std::io::{self, BufReader, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use crate::text;

/// Most bytes that are kept of what a command says, the last ones. One answer of `buddy open` or `buddy status` is far less.
const LARGEST: usize = 1024 * 1024;
/// How long a command that changes something may take.
pub const PATIENCE: Duration = Duration::from_secs(10);
/// How long a pipe may stay open after the command itself has ended.
const LEFT_OPEN: Duration = Duration::from_millis(500);
/// The exit code for a command or an option that is not known. An older `buddy` answers with it.
pub const USAGE: i32 = 2;

/// What a command printed, and its exit code. `None` if it was killed or ended by a signal.
#[derive(Debug, PartialEq)]
pub struct Finished {
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    /// For a reason to show. Never read for anything else.
    pub stderr: Vec<u8>,
}

/// How long a start waits for another one. One can hang, as with a program on a disk that does not answer, and must not hold
/// up the rest of the app, whose main thread starts programs too.
const TURN: Duration = Duration::from_secs(1);
/// Held while a program starts.
static STARTING: Mutex<()> = Mutex::new(());

/// Starts a program. Nothing in this app starts one in another way, which Clippy checks.
///
/// They start one at a time. A pipe to a child is made during its start, and macOS cannot make one that is closed to other
/// children from its first moment on. One that another thread starts in that moment would get it too and hold it open for
/// as long as it runs, as `buddy frames` does. Then a short command would seem not to have ended its answer, and one that
/// reads would wait for more.
pub fn start(command: &mut Command) -> io::Result<Child> {
    while_nothing_starts(|| {
        #[expect(clippy::disallowed_methods, reason = "this is the one place")]
        without_window(command).spawn()
    })
}

/// Does something during which no other program may start, such as writing one: on Linux, a program that is open for
/// writing cannot run, and a child that starts in that moment holds it open a little longer. The work must not start one
/// itself, which would wait for its own turn.
pub fn while_nothing_starts<T>(work: impl FnOnce() -> T) -> T {
    let deadline = Instant::now() + TURN;
    let _starting = loop {
        match STARTING.try_lock() {
            Ok(turn) => break Some(turn),
            Err(TryLockError::Poisoned(failed)) => break Some(failed.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() >= deadline => break None,
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(1)),
        }
    };
    work()
}

/// Lets a command of `buddy` run without a window. An app without a console that starts a program for the console would
/// otherwise show one, for a moment or for as long as that runs. What `buddy` itself starts shares the hidden one.
fn without_window(command: &mut Command) -> &mut Command {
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

/// Runs the command without input and waits for it, for `patience` at most. Then it is ended, and the error is `TimedOut`.
pub fn run(command: Command, patience: Duration) -> io::Result<Finished> {
    run_with(command, None, patience)
}

/// The same for a command that reads this text from its stdin, and then the end of it.
pub fn run_fed(command: Command, text: &str, patience: Duration) -> io::Result<Finished> {
    run_with(command, Some(text), patience)
}

fn run_with(mut command: Command, input: Option<&str>, patience: Duration) -> io::Result<Finished> {
    command
        .stdin(input.map_or_else(Stdio::null, |_| Stdio::piped()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = start(&mut command)?;
    if let (Some(mut stdin), Some(input)) = (child.stdin.take(), input) {
        let input = input.to_owned();
        // Beside the rest: a command that reads late, or writes much before it reads, would otherwise hold this up. One
        // that ends without reading it all may do so, and what it says counts. The pipe closes with the thread.
        thread::spawn(move || stdin.write_all(input.as_bytes()));
    }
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
    Ok(Finished {
        code: status.code(),
        stdout: stdout.map(Output::take).unwrap_or_default(),
        stderr: stderr.map(Output::take).unwrap_or_default(),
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
pub fn feed(command: Command, text: &str) -> bool {
    run_fed(command, text, PATIENCE).is_ok_and(|finished| finished.code == Some(0))
}

/// What a pipe gives while the command runs.
struct Output {
    arrived: Arc<Mutex<Vec<u8>>>,
    reader: thread::JoinHandle<()>,
}

/// Reads a pipe while the command runs, to its end: a full one would stop the command, and one that is closed could end it.
/// Of a command that says more than `LARGEST`, such as one that compiles, the end is kept, where it says what went wrong.
fn read_along(pipe: impl Read + Send + 'static) -> Output {
    let arrived = Arc::new(Mutex::new(Vec::new()));
    let output = Arc::clone(&arrived);
    let reader = thread::spawn(move || {
        // It takes what is there in one go, and waits only once that is used up.
        let pipe = BufReader::new(pipe);
        for byte in pipe.bytes().map_while(Result::ok) {
            let mut arrived = lock(&output);
            if arrived.len() == 2 * LARGEST {
                arrived.drain(..LARGEST);
            }
            arrived.push(byte);
        }
    });
    Output { arrived, reader }
}

impl Output {
    /// All that the command has written, once it has ended. Something that it started may still hold the pipe, which then
    /// has no end. But what the command itself wrote was in the pipe when it ended, and is read by now or in a moment.
    fn take(self) -> Vec<u8> {
        let deadline = Instant::now() + LEFT_OPEN;
        while !self.reader.is_finished() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        let mut said = std::mem::take(&mut *lock(&self.arrived));
        said.split_off(said.len().saturating_sub(LARGEST))
    }
}

fn lock(output: &Mutex<Vec<u8>>) -> std::sync::MutexGuard<'_, Vec<u8>> {
    output.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes a script to run in a test, although other tests start programs meanwhile.
#[cfg(all(test, unix))]
pub(crate) fn write_script(file: &std::path::Path, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    while_nothing_starts(|| std::fs::write(file, script)).unwrap();
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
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
    fn a_text_arrives_whole_whenever_the_command_reads_it() {
        // More than a pipe holds.
        let text = "é\n".repeat(200_000);
        let echo = |script: &str| run_fed(sh(script), &text, Duration::from_secs(20)).unwrap();
        assert!(echo("cat").stdout == text.as_bytes());
        // It writes more than a pipe holds before it reads.
        let late = "head -c 300000 /dev/zero; sleep 0.2; wc -c";
        let stdout = echo(late).stdout;
        let count = String::from_utf8_lossy(&stdout[300_000..]);
        assert_eq!(count.trim(), text.len().to_string());
    }

    #[test]
    fn a_command_may_end_before_it_has_read_the_text() {
        let text = "x".repeat(1_000_000);
        let script = "echo unknown >&2; exit 2";
        let finished = run_fed(sh(script), &text, Duration::from_secs(5)).unwrap();
        assert_eq!(finished.code, Some(2));
        assert_eq!(finished.stderr, b"unknown\n");
    }

    #[test]
    fn a_command_that_never_reads_the_text_is_given_up() {
        let text = "x".repeat(1_000_000);
        let start = Instant::now();
        let error = run_fed(sh("sleep 10"), &text, Duration::from_millis(100)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(5));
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
    fn a_command_that_says_much_runs_to_its_end_which_is_kept() {
        // On both pipes, each more than is kept twice.
        let script = "head -c 2500000 /dev/zero; head -c 2500000 /dev/zero >&2; echo last; echo why >&2; exit 4";
        let finished = run(sh(script), Duration::from_secs(20)).unwrap();
        assert_eq!(finished.code, Some(4));
        for (said, end) in [
            (finished.stdout, &b"\0last\n"[..]),
            (finished.stderr, b"\0why\n"),
        ] {
            assert_eq!(said.len(), LARGEST);
            assert!(said.ends_with(end));
        }
    }

    #[test]
    fn a_command_that_hangs_is_given_up() {
        let start = Instant::now();
        let error = run(sh("sleep 10"), Duration::from_millis(100)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_program_starts_only_once_no_other_does_unless_that_one_hangs() {
        let start_beside = |work: Duration| {
            let (tell, begun) = std::sync::mpsc::channel();
            thread::scope(|scope| {
                scope.spawn(move || {
                    while_nothing_starts(|| {
                        tell.send(()).unwrap();
                        thread::sleep(work);
                    });
                });
                begun.recv().unwrap();
                let asked = Instant::now();
                let mut child = start(&mut sh("exit")).unwrap();
                child.wait().unwrap();
                asked.elapsed()
            })
        };
        assert!(start_beside(Duration::from_millis(300)) >= Duration::from_millis(250));
        let waited = start_beside(3 * TURN);
        assert!(waited >= TURN && waited < 3 * TURN, "{waited:?}");
    }

    #[test]
    fn a_command_that_leaves_its_output_open_still_answers() {
        let start = Instant::now();
        let script = "echo done; echo noise >&2; sleep 10 & exit 3";
        let finished = run(sh(script), Duration::from_secs(5)).unwrap();
        assert!(start.elapsed() < Duration::from_secs(5));
        // With all that it said, as if the pipe had been closed.
        let expected = Finished {
            code: Some(3),
            stdout: b"done\n".to_vec(),
            stderr: b"noise\n".to_vec(),
        };
        assert_eq!(finished, expected);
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
