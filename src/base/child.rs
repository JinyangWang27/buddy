//! Commands that Buddy starts and that must never outlive it: how they end, and how they are ended.

use std::io;
use std::process::Child;
#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::{Duration, Instant};

/// How long killed processes may take to vanish. Usually milliseconds, and longer on a busy machine.
#[cfg(unix)]
const VANISH: Duration = Duration::from_secs(5);
/// How long a command may clean up after it was asked to end.
#[cfg(unix)]
const CLEAN_UP: Duration = Duration::from_secs(2);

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

#[cfg(not(unix))]
pub fn stop(child: &mut Child, _is_apart: bool) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(unix)]
pub use joined::{Limits, Outcome, Start, exec_if_apart, run_joined};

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

    use super::{End, end_of, stop};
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

    pub struct Limits {
        pub patience: Duration,
        /// Bytes of the output that are kept. The rest is read and thrown away, so that the command can go on.
        pub longest: u64,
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
