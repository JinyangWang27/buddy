//! What the commands share about their ends of a terminal or pipe.

use std::io::{self, ErrorKind, IsTerminal, Write};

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

/// Asks a question that only `y` or `yes` answers with yes. The question goes to stdout, and only if that and stdin
/// are a terminal. So it never gets into the output that a program reads, and nothing that runs without a person
/// waits for an answer. What was typed before the question is no answer to it and is dropped.
pub fn confirm(question: &str) -> io::Result<bool> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "nothing was changed, because there is no terminal to ask in. Run this in a terminal, or add --yes to \
             agree to the changes above",
        ));
    }
    forget_input()?;
    let mut out = io::stdout();
    write!(out, "\n{question} [y/N] ")?;
    out.flush()?;
    let mut answer = String::new();
    if io::stdin().read_line(&mut answer)? == 0 {
        writeln!(out)?;
    }
    Ok(["y", "yes"].contains(&answer.trim().to_ascii_lowercase().as_str()))
}

/// Drops what was typed into the terminal and nobody has read yet.
#[cfg(unix)]
fn forget_input() -> io::Result<()> {
    use rustix::termios::{QueueSelector, tcflush};

    Ok(tcflush(io::stdin(), QueueSelector::IFlush)?)
}

/// The console has no safe call for that, so every key that waits is read. The pause lets it get past events that
/// are no keys.
#[cfg(not(unix))]
fn forget_input() -> io::Result<()> {
    use ratatui::crossterm::event;

    while event::poll(std::time::Duration::from_millis(50))? {
        event::read()?;
    }
    Ok(())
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
