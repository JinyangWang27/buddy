//! A terminal for the real binary, small like a quiet pane. Shared by the tests that need one.

// Not every one of them needs all of it.
#![allow(dead_code)]

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rustix::io::{FdFlags, fcntl_setfd, ioctl_fionread};
use rustix::process::{ioctl_tiocsctty, setsid};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{Winsize, tcsetwinsize};

// Long, because a busy machine can take seconds to start a program. Only a failing test waits this long.
pub const LIMIT: Duration = Duration::from_secs(30);

/// Starts a command in a terminal, optionally as its controlling terminal, as in a real pane. Returns
/// it with both ends of the terminal.
pub fn spawn(command: Command, controlling: bool) -> (Child, File, File) {
    spawn_sized(command, controlling, (40, 10))
}

/// The same with this many columns and rows.
pub fn spawn_sized(command: Command, controlling: bool, size: (u16, u16)) -> (Child, File, File) {
    start(command, controlling, size, b"")
}

/// Starts a command that is going to ask, in a terminal where something was typed before. Returns what it writes too.
pub fn spawn_asking(command: Command, size: (u16, u16)) -> (Child, File, File, Receiver<u8>) {
    let (child, tty, master) = start(command, true, size, b"early\n");
    let output = read_in_background(master.try_clone().unwrap());
    (child, tty, master, output)
}

/// Waits for the question and until what was typed before is dropped. Only what is typed after that counts.
pub fn wait_for_question(output: &Receiver<u8>, tty: &File) -> bool {
    let deadline = Instant::now() + LIMIT;
    let is_shown = wait_for(output, b"? [y/N] ");
    while is_shown && Instant::now() < deadline {
        if ioctl_fionread(tty).unwrap() == 0 {
            return true;
        }
        thread::sleep(Duration::from_millis(5));
    }
    false
}

fn start(
    mut command: Command,
    controlling: bool,
    size: (u16, u16),
    typed: &[u8],
) -> (Child, File, File) {
    // A terminal only closes once no process holds a copy of its master, so none may inherit it,
    // not even one that another test starts right now.
    static SPAWNING: Mutex<()> = Mutex::new(());
    let _alone = SPAWNING.lock().unwrap_or_else(PoisonError::into_inner);
    let (tty, mut master) = open(size);
    master.write_all(typed).unwrap();
    if controlling {
        // SAFETY: both are plain system calls, which are allowed between fork and exec.
        unsafe {
            command.pre_exec(|| {
                setsid()?;
                ioctl_tiocsctty(io::stdin())?;
                Ok(())
            });
        }
    }
    let child = command
        .stdin(tty.try_clone().unwrap())
        .stdout(tty.try_clone().unwrap())
        .stderr(tty.try_clone().unwrap())
        .spawn()
        .unwrap();
    (child, tty, master)
}

/// Both ends of a new terminal, the one for a program first.
pub fn open((columns, rows): (u16, u16)) -> (File, File) {
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    fcntl_setfd(&master, FdFlags::CLOEXEC).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let name = ptsname(&master, Vec::new()).unwrap();
    let tty = OpenOptions::new()
        .read(true)
        .write(true)
        .open(std::ffi::OsStr::from_bytes(name.to_bytes()))
        .unwrap();
    let size = Winsize {
        ws_row: rows,
        ws_col: columns,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    tcsetwinsize(&tty, size).unwrap();
    (tty, File::from(master))
}

pub fn read_in_background(mut master: File) -> Receiver<u8> {
    let (sender, receiver) = channel();
    thread::spawn(move || {
        let mut chunk = [0; 4096];
        while let Ok(n @ 1..) = master.read(&mut chunk) {
            for &byte in &chunk[..n] {
                if sender.send(byte).is_err() {
                    // Closing between two frames finds the view waiting for keys.
                    thread::sleep(Duration::from_millis(50));
                    return;
                }
            }
        }
    });
    receiver
}

pub fn wait_for(output: &Receiver<u8>, wanted: &[u8]) -> bool {
    wait_longer_for(output, wanted, LIMIT)
}

/// For whichever of these comes first.
pub fn wait_for_any(output: &Receiver<u8>, wanted: &[Vec<u8>]) -> bool {
    wait_until(output, LIMIT, |seen| {
        wanted.iter().any(|wanted| seen.ends_with(wanted))
    })
}

/// For what a busy machine can miss, and what then comes again.
pub fn wait_longer_for(output: &Receiver<u8>, wanted: &[u8], limit: Duration) -> bool {
    wait_until(output, limit, |seen| seen.ends_with(wanted))
}

/// Reads until what was read since the call is enough.
fn wait_until(output: &Receiver<u8>, limit: Duration, is_enough: impl Fn(&[u8]) -> bool) -> bool {
    let deadline = Instant::now() + limit;
    let mut seen = Vec::new();
    while let Ok(byte) = output.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        seen.push(byte);
        if is_enough(&seen) {
            return true;
        }
    }
    false
}

/// Everything that is left once the program has ended. The other end has to be closed here too, because only then
/// does the output end.
pub fn read_to_end(output: &Receiver<u8>, tty: File) -> Vec<u8> {
    drop(tty);
    let deadline = Instant::now() + LIMIT;
    let next = || {
        let left = deadline.saturating_duration_since(Instant::now());
        output.recv_timeout(left).ok()
    };
    std::iter::from_fn(next).collect()
}

pub fn wait(child: &mut Child) -> ExitStatus {
    let deadline = Instant::now() + LIMIT;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        thread::sleep(Duration::from_millis(20));
    }
    child.kill().unwrap();
    child.wait().unwrap()
}

/// The text on a terminal of this size after this output, for the message of a test that fails.
pub fn screen(output: &str, (columns, rows): (u16, u16)) -> String {
    let (columns, rows) = (usize::from(columns), usize::from(rows));
    let mut cells = vec![vec![' '; columns]; rows];
    let (mut row, mut column) = (0, 0);
    for part in output.split('\x1b').skip(1) {
        // Only what starts with a bracket moves the cursor. A backslash ends a longer command.
        let text = if let Some(command) = part.strip_prefix('[') {
            let end = command.find(|c: char| c.is_ascii_alphabetic());
            let (command, text) = command.split_at(end.map_or(command.len(), |end| end + 1));
            if let Some(place) = command.strip_suffix('H') {
                let mut place = place.split(';').map(|n| n.parse().unwrap_or(1).max(1) - 1);
                (row, column) = (place.next().unwrap_or(0), place.next().unwrap_or(0));
            } else if command.ends_with('J') {
                cells.fill(vec![' '; columns]);
            }
            text
        } else {
            part.strip_prefix('\\').unwrap_or_default()
        };
        for c in text.chars() {
            if let Some(cell) = cells.get_mut(row).and_then(|row| row.get_mut(column)) {
                *cell = c;
            }
            column += 1;
        }
    }
    let lines = cells.into_iter().map(String::from_iter);
    lines.collect::<Vec<_>>().join("\n")
}
