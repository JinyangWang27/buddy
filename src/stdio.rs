//! What the commands share about their ends of a terminal or pipe.

use std::io::{self, ErrorKind, Write};

/// Prints a text and ends its line.
pub fn say(text: &str) -> io::Result<()> {
    print(&format!("{text}\n"))
}

/// Prints a text as it is.
pub fn print(text: &str) -> io::Result<()> {
    match io::stdout().write_all(text.as_bytes()) {
        // The reader left early, which is fine.
        Err(e) if e.kind() == ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

/// Whether the other end of a terminal or pipe is closed.
#[cfg(unix)]
pub fn hung_up(end: &impl std::os::fd::AsFd) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};

    let mut fds = [PollFd::new(end, PollFlags::HUP)];
    poll(&mut fds, Some(&Timespec::default())).is_ok() && fds[0].revents().contains(PollFlags::HUP)
}

#[cfg(not(unix))]
pub fn hung_up<T>(_: &T) -> bool {
    false
}
