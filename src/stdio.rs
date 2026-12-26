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

/// Whether a question can be shown to a person who can answer it.
pub fn has_person() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// Asks a question that only `y` or `yes` answers with yes. The question goes to stdout, and only if that and stdin
/// are a terminal. So it never gets into the output that a program reads, and nothing that runs without a person
/// waits for an answer. What was typed before the question could be read is no answer to it and is dropped.
pub fn confirm(question: &str) -> io::Result<bool> {
    if !has_person() {
        return Err(io::Error::other(
            "nothing was changed, because there is no terminal to ask in. Run this in a terminal, or add --yes to \
             agree to the changes above",
        ));
    }
    ask(question, &mut io::stdout(), forget_input, |answer| {
        io::stdin().read_line(answer)
    })
}

/// Input is forgotten only once the question is out, because writing it can take long.
fn ask(
    question: &str,
    out: &mut impl Write,
    forget: impl FnOnce() -> io::Result<()>,
    read: impl FnOnce(&mut String) -> io::Result<usize>,
) -> io::Result<bool> {
    write!(out, "\n{question} [y/N] ")?;
    out.flush()?;
    forget()?;
    let mut answer = String::new();
    if read(&mut answer)? == 0 {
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// A terminal in which somebody types a yes whenever a part of the question is written.
    struct Hasty<'a> {
        typed: &'a RefCell<String>,
        shown: Vec<u8>,
    }

    impl Write for Hasty<'_> {
        fn write(&mut self, text: &[u8]) -> io::Result<usize> {
            self.typed.borrow_mut().push_str("yes\n");
            self.shown.extend_from_slice(text);
            Ok(text.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.typed.borrow_mut().push_str("yes\n");
            Ok(())
        }
    }

    #[test]
    fn an_answer_from_before_the_question_is_out_does_not_count() {
        for (later, is_agreed) in [("", false), ("n\n", false), ("y\n", true)] {
            let typed = RefCell::new("yes\n".to_owned());
            let mut out = Hasty {
                typed: &typed,
                shown: Vec::new(),
            };
            let forget = || {
                typed.borrow_mut().clear();
                Ok(())
            };
            let read = |answer: &mut String| {
                typed.borrow_mut().push_str(later);
                answer.push_str(typed.borrow().lines().next().unwrap_or_default());
                Ok(answer.len())
            };
            assert_eq!(ask("Sure?", &mut out, forget, read).unwrap(), is_agreed);
            assert!(out.shown.starts_with(b"\nSure? [y/N] "));
        }
    }
}
