//! Commands that Buddy starts and that must never outlive it: how they end, and how they are ended.

use std::io::{self, ErrorKind, Read, Write};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How long killed processes may take to vanish. Usually milliseconds, and longer on a busy machine.
const VANISH: Duration = Duration::from_secs(5);
/// How long a command may clean up after it was asked to end.
#[cfg(unix)]
const CLEAN_UP: Duration = Duration::from_secs(2);
/// Bytes that `run` keeps of what a command says on stderr.
pub const COMPLAINT: usize = 64 * 1024;

/// How a command ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Code(i32),
    #[cfg_attr(not(unix), allow(dead_code, reason = "Windows has only codes"))]
    Signal(i32),
}

/// How a child ended, if it did. It is not collected yet, so its ID cannot pass to another process.
///
/// One that is only stopped has not ended. macOS reports it all the same, although only ended ones are asked for.
#[cfg(unix)]
pub fn end_of(child: &mut Child) -> io::Result<Option<End>> {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
    let id = Pid::from_child(child);
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let status = rustix::io::retry_on_intr(|| waitid(WaitId::Pid(id), options))?;
    Ok(status.and_then(|status| {
        let code = status.exit_status().map(End::Code);
        code.or_else(|| status.terminating_signal().map(End::Signal))
    }))
}

#[cfg(not(unix))]
pub fn end_of(child: &mut Child) -> io::Result<Option<End>> {
    let code = |status: std::process::ExitStatus| End::Code(status.code().unwrap_or(-1));
    Ok(child.try_wait()?.map(code))
}

/// Ends a command, and if it ran apart, also everything it started that still runs. In a terminal,
/// those share a group with Buddy and are left alone.
#[cfg(unix)]
pub fn stop(child: &mut Child, is_apart: bool) {
    use rustix::io::Errno;
    use rustix::process::{Pid, Signal, kill_process, kill_process_group, test_kill_process_group};
    let id = Pid::from_child(child);
    if matches!(end_of(child), Ok(None)) {
        // Asked first, a program can remove its lock files.
        // One that is stopped only hears it when it goes on.
        for signal in [Signal::TERM, Signal::CONT] {
            // One that has not moved to its group yet is still alone.
            if !is_apart || kill_process_group(id, signal).is_err() {
                let _ = kill_process(id, signal);
            }
        }
        let moment = Instant::now() + CLEAN_UP;
        while matches!(end_of(child), Ok(None)) && Instant::now() < moment {
            thread::sleep(Duration::from_millis(5));
        }
    }
    // The child was not collected, so the group still is its own.
    if is_apart {
        let _ = kill_process_group(id, Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
    // They end by themselves now. Only then may another run start. On macOS, a group whose last
    // process is still ending already refuses signals, so only "no such process" means that it is gone.
    let moment = Instant::now() + VANISH;
    while is_apart && test_kill_process_group(id) != Err(Errno::SRCH) && Instant::now() < moment {
        thread::sleep(Duration::from_millis(5));
    }
}

/// Windows has no such groups, and keeps only who started whom. So this has to come while the child still runs, which
/// it does for a script such as the `.cmd` of an npm package: that waits for what it started.
#[cfg(not(unix))]
pub fn stop(child: &mut Child, is_apart: bool) {
    if is_apart && matches!(end_of(child), Ok(None)) {
        // By its full path, or Windows would look in the working directory first.
        let system = crate::base::home::folder_in("SystemRoot").map(|root| root.join("System32"));
        let killer = system.and_then(|system| {
            Command::new(system.join("taskkill.exe"))
                .args(["/T", "/F", "/PID", &child.id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        });
        if let Some(mut killer) = killer {
            let moment = Instant::now() + VANISH;
            while matches!(killer.try_wait(), Ok(None)) && Instant::now() < moment {
                thread::sleep(Duration::from_millis(5));
            }
            let _ = killer.kill();
            let _ = killer.wait();
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub struct Limits {
    pub patience: Duration,
    /// Bytes of the output that are kept. What `run_joined` runs can go on after that, because the rest is read and
    /// thrown away. For `run`, the output ends there, so its command may fail.
    pub longest: u64,
}

/// What a command said, and how it ended.
pub struct Answer {
    pub end: End,
    /// Nothing if it ended with anything but the code 0.
    pub output: Vec<u8>,
    pub complaint: Complaint,
}

/// What a command says on stderr.
pub struct Complaint {
    heard: Arc<Mutex<Vec<u8>>>,
    listener: thread::JoinHandle<()>,
}

impl Complaint {
    fn listen(stderr: Option<ChildStderr>) -> io::Result<Self> {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::clone(&heard);
        let listener = thread::Builder::new().spawn(move || {
            let mut part = [0; 4096];
            let Some(mut stderr) = stderr else { return };
            // Ends with the pipe: a read of nothing does not match.
            while let Ok(length @ 1..) = stderr.read(&mut part) {
                let mut heard = shared.lock().unwrap_or_else(PoisonError::into_inner);
                let room = COMPLAINT - heard.len();
                heard.extend_from_slice(&part[..length.min(room)]);
            }
        })?;
        Ok(Self { heard, listener })
    }

    /// Waits for the rest of it once the command has ended, but not for long: what it started may keep stderr open, such
    /// as a shared ssh connection. `run` does this after a failure. After a good end, it is up to whoever wants to know.
    pub fn wait(&self) {
        let moment = Instant::now() + Duration::from_millis(200);
        while !self.listener.is_finished() && Instant::now() < moment {
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// At most `COMPLAINT` bytes, and whether that is all.
    pub fn said(&self) -> (String, bool) {
        let heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        let is_whole = self.listener.is_finished() && heard.len() < COMPLAINT;
        (String::from_utf8_lossy(&heard).into_owned(), is_whole)
    }
}

/// Runs a command with stdout and stderr in pipes of their own. Once `cancelled` is set, the command is ended and none is
/// started. That error is of the kind `Interrupted`, and `TimedOut` if it took longer than `patience`, also if only its
/// stdout stays open.
///
/// With `is_apart`, all that the command started is ended with it if it fails or is given up. It then has a group of its
/// own, and a terminal stops it if it asks something there.
pub fn run(
    mut command: Command,
    input: &[u8],
    limits: &Limits,
    is_apart: bool,
    cancelled: &AtomicBool,
) -> io::Result<Answer> {
    if cancelled.load(Ordering::Relaxed) {
        return Err(ErrorKind::Interrupted.into());
    }
    #[cfg(unix)]
    if is_apart {
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
    }
    let deadline = Instant::now() + limits.patience;
    let stdin = if input.is_empty() {
        Stdio::null()
    } else {
        Stdio::piped()
    };
    let mut child = command
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let result = talk(
        &mut child,
        input.to_vec(),
        deadline,
        limits.longest,
        cancelled,
    );
    if matches!(&result, Ok(answer) if answer.end == End::Code(0)) {
        child.wait()?;
    } else {
        stop(&mut child, is_apart);
    }
    result
}

/// Leaves an ended child for the caller to collect.
fn talk(
    child: &mut Child,
    input: Vec<u8>,
    deadline: Instant,
    longest: u64,
    cancelled: &AtomicBool,
) -> io::Result<Answer> {
    // A full pipe would stop the command, so all of them are served at once.
    if let Some(mut stdin) = child.stdin.take() {
        thread::Builder::new().spawn(move || {
            // If the command does not want it all, its status says so.
            let _ = stdin.write_all(&input);
        })?;
    }
    let stdout = child.stdout.take();
    let reader = thread::Builder::new().spawn(move || {
        let mut output = Vec::new();
        if let Some(stdout) = stdout {
            stdout.take(longest).read_to_end(&mut output)?;
        }
        io::Result::Ok(output)
    })?;
    let complaint = Complaint::listen(child.stderr.take())?;
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(ErrorKind::Interrupted.into());
        }
        match end_of(child)? {
            Some(end) if end != End::Code(0) => {
                // Before what it started is ended too, which may still say why.
                complaint.wait();
                let output = Vec::new();
                return Ok(Answer {
                    end,
                    output,
                    complaint,
                });
            }
            Some(end) if reader.is_finished() => {
                let output = reader
                    .join()
                    .unwrap_or_else(|_| Err(io::Error::other("its output was lost")))?;
                return Ok(Answer {
                    end,
                    output,
                    complaint,
                });
            }
            _ if Instant::now() < deadline => thread::sleep(Duration::from_millis(2)),
            _ => return Err(ErrorKind::TimedOut.into()),
        }
    }
}

#[cfg(unix)]
pub use joined::{Outcome, Start, exec_if_apart, run_joined};

/// Runs a command whose stdout and stderr are one pipe. Only for Unix, where a group holds all that the command
/// started, so that all of it can be ended.
///
/// The command gets a session of its own, without a terminal. In that of Buddy, it could ask something at
/// `/dev/tty`, and the system would stop it there for ever, because it is in the background. Now such a question
/// fails at once. Only the process itself can move to a session, so this binary is started a second time, moves,
/// and becomes the program.
#[cfg(unix)]
mod joined {
    use std::env;
    use std::io::{self, PipeReader, Read};
    use std::os::unix::process::CommandExt;
    use std::path::Path;
    use std::process::{self, Child, Command, Stdio};
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::{End, Limits, end_of, stop};
    use crate::base::background::leave_terminal;

    /// The name under which this binary is started to become a program. It is no command of `buddy`: whoever
    /// allowed an agent all of those did not allow it to start anything.
    const APART: &str = "buddy-apart";
    const LOOK: Duration = Duration::from_millis(5);
    /// How long the output may stay open after the command itself has ended, because something that it started
    /// holds it. All that the command wrote is in the pipe by then.
    const LEFT_OPEN: Duration = Duration::from_secs(2);

    pub struct Start<'a> {
        /// An absolute path.
        pub program: &'a Path,
        pub arguments: &'a [String],
        pub folder: &'a Path,
    }

    /// If this process was started as the command of a recipe, becomes that and never returns.
    pub fn exec_if_apart() {
        let mut arguments = env::args_os();
        if arguments.next().is_none_or(|name| name != APART) {
            return;
        }
        // Stdin is a pipe to Buddy. This copy of it closes when the program takes over. Anything written to it says
        // why that did not happen.
        let Ok(report) = rustix::io::fcntl_dupfd_cloexec(io::stdin(), 3) else {
            process::exit(1);
        };
        let error = match arguments.next() {
            Some(program) if leave_terminal() => {
                let mut command = Command::new(program);
                command.args(arguments).stdin(Stdio::null()).exec()
            }
            _ => io::Error::other("it could not leave the terminal"),
        };
        let _ = rustix::io::write(&report, error.to_string().as_bytes());
        process::exit(1);
    }

    /// Starts `binary`, which is to move to a session of its own and to become the program. Returns it with its
    /// output and with the pipe that closes once it has done so, or that says why it could not.
    fn start(binary: &Path, start: &Start) -> io::Result<(Child, PipeReader, PipeReader)> {
        let (reader, writer) = io::pipe()?;
        let (report, reporter) = io::pipe()?;
        // The command holds this process's ends of the pipes, which would never close. So it goes at the end of this.
        let child = Command::new(binary)
            .arg0(APART)
            .arg(start.program)
            .args(start.arguments)
            .current_dir(start.folder)
            .stdin(reporter)
            .stdout(writer.try_clone()?)
            .stderr(writer)
            .spawn()?;
        Ok((child, reader, report))
    }

    pub enum Outcome {
        Ended(End),
        TimedOut,
        /// Asked to, with this signal.
        Stopped(i32),
    }

    pub struct Joined {
        pub outcome: Outcome,
        /// What the command wrote, in its order. At most `longest` bytes.
        pub output: Vec<u8>,
        pub is_too_long: bool,
    }

    #[derive(Default)]
    struct Heard {
        output: Vec<u8>,
        is_too_long: bool,
    }

    /// `asked` tells the signal with which somebody wants this to end. It is asked again and again. Fails only
    /// if the command could not be started or watched.
    pub fn run_joined(
        command: &Start,
        limits: &Limits,
        asked: impl Fn() -> Option<i32>,
    ) -> io::Result<Joined> {
        run_through(&env::current_exe()?, command, limits, asked)
    }

    /// The same with another binary in place of this one, for the tests.
    fn run_through(
        binary: &Path,
        command: &Start,
        limits: &Limits,
        asked: impl Fn() -> Option<i32>,
    ) -> io::Result<Joined> {
        let deadline = Instant::now() + limits.patience;
        let (mut child, mut reader, mut report) = start(binary, command)?;
        let report = thread::Builder::new().spawn(move || {
            let mut reason = String::new();
            report.read_to_string(&mut reason).map(|_| reason)
        });
        let report = match report {
            Ok(report) => report,
            Err(e) => {
                stop(&mut child, true);
                return Err(e);
            }
        };
        // This start can hang too, for example if the disk of the program does not answer.
        while !report.is_finished() {
            let outcome = match asked() {
                Some(signal) => Outcome::Stopped(signal),
                None if Instant::now() >= deadline => Outcome::TimedOut,
                None => {
                    thread::sleep(Duration::from_millis(1));
                    continue;
                }
            };
            stop(&mut child, true);
            return Ok(Joined {
                outcome,
                output: Vec::new(),
                is_too_long: false,
            });
        }
        let reason = report
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("its report was lost")));
        match reason {
            Ok(reason) if reason.is_empty() => {}
            reason => {
                stop(&mut child, true);
                return Err(reason.map_or_else(|e| e, io::Error::other));
            }
        }
        let heard = Arc::new(Mutex::new(Heard::default()));
        let shared = Arc::clone(&heard);
        let longest = usize::try_from(limits.longest).unwrap_or(usize::MAX);
        let listener = thread::Builder::new().spawn(move || {
            let mut part = [0; 64 * 1024];
            loop {
                let length = match reader.read(&mut part) {
                    Ok(0) => break,
                    Ok(length) => length,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                let mut heard = shared.lock().unwrap_or_else(PoisonError::into_inner);
                let room = longest - heard.output.len();
                heard.output.extend_from_slice(&part[..length.min(room)]);
                heard.is_too_long |= length > room;
            }
        });
        let listener = match listener {
            Ok(listener) => listener,
            Err(e) => {
                stop(&mut child, true);
                return Err(e);
            }
        };
        let mut open_until = None;
        let outcome = loop {
            if let Some(signal) = asked() {
                break Outcome::Stopped(signal);
            }
            match end_of(&mut child) {
                Err(e) => {
                    stop(&mut child, true);
                    return Err(e);
                }
                Ok(Some(end)) => {
                    let until = *open_until.get_or_insert_with(|| Instant::now() + LEFT_OPEN);
                    // After a signal, nobody wants the rest of the output.
                    let is_over = matches!(end, End::Signal(_)) || listener.is_finished();
                    if is_over || Instant::now() >= until {
                        break Outcome::Ended(end);
                    }
                }
                Ok(None) if Instant::now() >= deadline => break Outcome::TimedOut,
                Ok(None) => {}
            }
            thread::sleep(LOOK);
        };
        if matches!(outcome, Outcome::Ended(End::Code(_))) {
            // What it left running on purpose, such as a build server, goes on as it would without Buddy.
            child.wait()?;
        } else {
            // A program that a signal ended did not leave anything on purpose.
            stop(&mut child, true);
        }
        let mut heard = heard.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(Joined {
            outcome,
            output: std::mem::take(&mut heard.output),
            is_too_long: heard.is_too_long,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// `sleep` gets the path of the program as its time, and keeps the pipe for the report open.
        #[test]
        fn a_second_start_that_hangs_ends_at_the_limit_or_by_a_signal() {
            let command = Start {
                program: Path::new("30"),
                arguments: &[],
                folder: Path::new("/"),
            };
            let run = |patience: Duration, asked: &dyn Fn() -> Option<i32>| {
                let limits = Limits {
                    patience,
                    longest: 100,
                };
                let start = Instant::now();
                let joined = run_through(Path::new("/bin/sleep"), &command, &limits, asked);
                // It heard the signal, or this would take two seconds more.
                assert!(start.elapsed() < Duration::from_millis(1500));
                joined.unwrap().outcome
            };
            let outcome = run(Duration::from_millis(200), &|| None);
            assert!(matches!(outcome, Outcome::TimedOut));
            let start = Instant::now();
            let asked = || (start.elapsed() > Duration::from_millis(200)).then_some(15);
            let outcome = run(Duration::from_secs(60), &asked);
            assert!(matches!(outcome, Outcome::Stopped(15)));
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// As the script of an npm package: `cmd.exe` waits for what it started, and that has the pipe too.
    #[test]
    fn what_a_script_started_ends_with_it() {
        let start = Instant::now();
        let mut child = Command::new("cmd.exe")
            .args(["/d", "/c", "echo on& ping -n 30 127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        // The second line is from `ping`, so that runs by now.
        let mut heard = Vec::new();
        while !String::from_utf8_lossy(&heard).contains("127.0.0.1") {
            let mut part = [0; 256];
            let length = stdout.read(&mut part).unwrap();
            assert!(length > 0, "{}", String::from_utf8_lossy(&heard));
            heard.extend_from_slice(&part[..length]);
        }
        stop(&mut child, true);
        // Ends only once nobody has the pipe any more.
        stdout.read_to_end(&mut heard).unwrap();
        assert!(start.elapsed() < Duration::from_secs(15));
    }
}
