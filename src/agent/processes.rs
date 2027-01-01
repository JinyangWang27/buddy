//! Looks at the processes of this device, for a hook that an agent runs in the background.
//!
//! Such a hook has no variable, terminal or parent that leads to its session. What the agent shows in a terminal is
//! another process, and the variables of that one name the pane. What to look for is up to the agent.

use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub use system::{arguments, folders, group, user, variables};

use crate::terminal::Pane;

/// How long the list of processes may take.
const GLANCE: Duration = Duration::from_millis(500);
/// How long a search may take. Some hooks of Codex are stopped after three seconds.
pub const PATIENCE: Duration = Duration::from_millis(900);
/// How long after that the hook goes on without an answer.
pub const LAST_MOMENT: Duration = Duration::from_millis(100);
/// For the test that adds up the waits of a hook.
#[cfg(test)]
pub const LONGEST_SEARCH: Duration = PATIENCE.saturating_add(LAST_MOMENT);
/// With more processes of the agent than this, none is looked at.
pub const MOST: usize = 8;

/// The last column of the table.
#[derive(Clone, Copy)]
pub enum Column {
    /// The name of the program.
    Name,
    /// The program and its arguments, in full.
    Arguments,
}

/// Every process of this device: lines of process ID, parent ID, terminal, user ID and this column.
pub fn table(column: Column, deadline: Instant) -> Option<String> {
    system::processes(column, deadline.min(Instant::now() + GLANCE))
}

/// Searches on another thread, and returns without an answer if there is none in time.
///
/// Reading a directory on a dead network drive can take forever, and nothing can stop that. So the search only reads. If
/// it is stuck, it is left behind and ends with this process. It is given its own deadline, a little earlier, to stop a
/// program that still runs.
pub fn search<T: Send + 'static>(
    patience: Duration,
    work: impl FnOnce(Instant) -> Option<T> + Send + 'static,
) -> Option<T> {
    let deadline = Instant::now() + patience;
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        // Nobody may be waiting any more.
        .spawn(move || sender.send(work(deadline)))
        .ok()?;
    let left = (deadline + LAST_MOMENT).saturating_duration_since(Instant::now());
    receiver.recv_timeout(left).ok()?
}

/// A process with a terminal, as the table has it. Lines of another shape are none.
pub struct Seated<'a> {
    pub pid: i32,
    /// Such as `ttys001` or `pts/3`.
    pub terminal: &'a str,
    /// The last column.
    pub program: &'a str,
}

/// The processes of this user that have a terminal.
pub fn seated(table: &str, user: u32) -> impl Iterator<Item = Seated<'_>> {
    table.lines().filter_map(move |line| {
        let mut rest = line;
        let mut field = || {
            let (field, after) = rest.trim_start().split_once(char::is_whitespace)?;
            rest = after.trim();
            Some(field)
        };
        let (pid, _, terminal, owner) = (field()?, field()?, field()?, field()?);
        // Zero and negative numbers stand for more than one process.
        let pid = pid.parse().ok().filter(|&pid: &i32| pid > 0)?;
        let is_mine = owner.parse() == Ok(user);
        (is_mine && is_terminal(terminal)).then_some(Seated {
            pid,
            terminal,
            program: rest,
        })
    })
}

/// Without a terminal, the column holds `?`, `??` or `-`.
pub fn is_terminal(column: &str) -> bool {
    column.contains(char::is_alphanumeric)
}

/// The pane that these variables of a process name.
pub fn pane(variables: &Variables) -> Option<Pane> {
    Pane::from_vars(|wanted| {
        let (_, value) = variables.iter().find(|(name, _)| *name == wanted)?;
        Some(value.clone())
    })
}

/// The variables that were asked for, and nothing else of an environment.
pub type Variables = Vec<(&'static str, String)>;

#[cfg(unix)]
mod system {
    use std::process::Command;
    use std::time::Instant;

    use super::Column;
    #[cfg(target_os = "linux")]
    pub use super::linux::{arguments, folders, variables};
    #[cfg(target_os = "macos")]
    pub use super::macos::{arguments, folders, variables};
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub use super::nowhere::{arguments, folders, variables};
    use crate::terminal::output;

    pub fn processes(column: Column, deadline: Instant) -> Option<String> {
        let mut command = Command::new("ps");
        command.args(["-A", "-ww", "-o", "pid=", "-o", "ppid=", "-o", "tty="]);
        let last = match column {
            Column::Name => "ucomm=",
            Column::Arguments => "args=",
        };
        command.args(["-o", "uid=", "-o", last]);
        output(command, deadline)
    }

    pub fn group() -> Option<i32> {
        Some(rustix::process::getpgrp().as_raw_nonzero().get())
    }

    pub fn user() -> Option<u32> {
        Some(rustix::process::geteuid().as_raw())
    }
}

#[cfg(not(unix))]
mod system {
    use std::time::Instant;

    use super::Column;
    pub use super::nowhere::{arguments, folders, variables};

    pub fn processes(_: Column, _: Instant) -> Option<String> {
        None
    }

    pub fn group() -> Option<i32> {
        None
    }

    pub fn user() -> Option<u32> {
        None
    }
}

/// Systems where nobody has tried to look into another process.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod nowhere {
    use std::path::PathBuf;
    use std::time::Instant;

    pub fn folders(_: &[i32], _: Instant) -> Option<Vec<(i32, PathBuf)>> {
        None
    }

    pub fn arguments(_: i32, _: Instant) -> Option<Vec<String>> {
        None
    }

    pub fn variables(_: i32, _: &[&'static str], _: Instant) -> Option<super::Variables> {
        None
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::Instant;

    use super::Variables;
    use crate::terminal::output;

    /// Every candidate has to be in the answer. One that is missing could be in the same directory.
    pub fn folders(pids: &[i32], deadline: Instant) -> Option<Vec<(i32, PathBuf)>> {
        let list: Vec<String> = pids.iter().map(i32::to_string).collect();
        let mut command = Command::new("lsof");
        // Without a UTF-8 locale it writes other letters as escapes.
        command.env("LC_ALL", "en_US.UTF-8");
        command.args(["-a", "-p", &list.join(","), "-d", "cwd", "-Fn"]);
        let folders = parse_folders(&output(command, deadline)?);
        let folder = |&pid: &i32| folders.iter().find(|(known, _)| *known == pid).cloned();
        pids.iter().map(folder).collect()
    }

    /// Each line starts with a letter for what follows, here `p` for a process and `n` for a name.
    fn parse_folders(text: &str) -> Vec<(i32, PathBuf)> {
        let mut pid = None;
        let mut folders = Vec::new();
        for line in text.lines() {
            if let Some(number) = line.strip_prefix('p') {
                pid = number.parse().ok();
            } else if let (Some(pid), Some(path)) = (pid, line.strip_prefix('n')) {
                folders.push((pid, path.into()));
            }
        }
        folders
    }

    /// Split at every space, so an argument with spaces becomes several.
    pub fn arguments(pid: i32, deadline: Instant) -> Option<Vec<String>> {
        let line = command_line(pid, "-ww", deadline)?;
        Some(line.split(' ').map(Into::into).collect())
    }

    pub fn variables(pid: i32, wanted: &[&'static str], deadline: Instant) -> Option<Variables> {
        let arguments = command_line(pid, "-ww", deadline)?;
        parse_variables(&command_line(pid, "-Eww", deadline)?, &arguments, wanted)
    }

    /// One line, because `ps` writes a line break within it as `\012`. An answer that was cut off has no
    /// line break at its end.
    fn command_line(pid: i32, options: &str, deadline: Instant) -> Option<String> {
        let mut command = Command::new("ps");
        command.args([options, "-o", "command=", "-p", &pid.to_string()]);
        let text = output(command, deadline)?;
        let line = text.strip_suffix('\n')?;
        (!line.contains('\n')).then(|| line.into())
    }

    /// Picks the wanted variables from a line that holds the arguments and then the environment, all
    /// joined by spaces. `None` if it is not clear where one of them starts or ends.
    ///
    /// A variable starts at a word like `NAME=` that occurs once, and ends before the next word that
    /// starts a variable. Another word with a `=` could be part of the value or not.
    fn parse_variables(line: &str, arguments: &str, wanted: &[&'static str]) -> Option<Variables> {
        let environment = line.strip_prefix(arguments)?;
        if !environment.is_empty() && !environment.starts_with(' ') {
            return None;
        }
        let words: Vec<&str> = environment.split(' ').collect();
        let mut variables = Vec::new();
        for &name in wanted {
            let value_in = |word: &str| Some(word.strip_prefix(name)?.strip_prefix('=')?.len());
            let mut starts = (0..words.len()).filter(|&at| value_in(words[at]).is_some());
            let Some(start) = starts.next() else {
                continue;
            };
            if starts.next().is_some() {
                return None;
            }
            let rest = &words[start + 1..];
            let more = rest.iter().take_while(|word| !word.contains('=')).count();
            if rest.get(more).is_some_and(|word| !starts_variable(word)) {
                return None;
            }
            let text = words[start..=start + more].join(" ");
            let value = &text[name.len() + 1..];
            // Written in place of something else.
            if value.contains(['\\', char::REPLACEMENT_CHARACTER]) {
                return None;
            }
            variables.push((name, value.into()));
        }
        Some(variables)
    }

    fn starts_variable(word: &str) -> bool {
        word.split_once('=').is_some_and(|(name, _)| {
            name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::terminal::VARIABLES;

        const ARGUMENTS: &str = "codex fix TMUX=/not/this,1,0 now";

        fn parse(environment: &str) -> Option<Variables> {
            parse_variables(&format!("{ARGUMENTS}{environment}"), ARGUMENTS, &VARIABLES)
        }

        #[test]
        fn only_wanted_variables_are_taken_from_the_environment() {
            let found = parse(
                " HOME=/Users/a b KEY=x y\\012z TMUX_PANE=%3 TMUX=/tmp/a b/default,7,0 MY_TMUX=no \
                 REX_BLOCK= X=1 TERM_PROGRAM=tmux",
            );
            let expected = [
                ("TERM_PROGRAM", "tmux"),
                ("TMUX_PANE", "%3"),
                ("TMUX", "/tmp/a b/default,7,0"),
                ("REX_BLOCK", ""),
            ];
            let mut found = found.unwrap();
            found.sort();
            let mut expected = expected.map(|(name, value)| (name, value.to_string()));
            expected.sort();
            assert_eq!(found, expected);
            // An environment that may not be read is left out.
            assert_eq!(parse(""), Some(Vec::new()));
        }

        #[test]
        fn a_variable_without_clear_bounds_is_no_answer() {
            for unclear in [
                " TMUX_PANE=%3 NOTE=set TMUX_PANE=%4",
                " TMUX=/tmp/a /b=c,7,0",
                " TMUX=/tmp/a BASH_FUNC_x%%=() {",
                " TMUX=/tmp/a\\012b",
                " TMUX=/tmp/\u{fffd}",
                "TMUX=/tmp/a",
            ] {
                assert_eq!(parse(unclear), None, "{unclear}");
            }
            assert_eq!(
                parse_variables("codex TMUX_PANE=%3", "other", &VARIABLES),
                None
            );
        }

        #[test]
        fn folders_belong_to_the_process_named_before_them() {
            let text = "p12\nfcwd\nn/a b\npx\nfcwd\nn/lost\np13\nfcwd\nn/c\n";
            let expected = [(12, "/a b".into()), (13, "/c".into())];
            assert_eq!(parse_folders(text), expected);
        }
    }
}

/// Reads `/proc`, where nothing has to be parsed. Tests run this on every Unix.
#[cfg(all(unix, any(target_os = "linux", test)))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod linux {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    use super::Variables;

    const PROC: &str = "/proc";

    pub fn folders(pids: &[i32], _: Instant) -> Option<Vec<(i32, PathBuf)>> {
        folders_in(Path::new(PROC), pids)
    }

    pub fn arguments(pid: i32, _: Instant) -> Option<Vec<String>> {
        arguments_in(Path::new(PROC), pid)
    }

    pub fn variables(pid: i32, wanted: &[&'static str], _: Instant) -> Option<Variables> {
        variables_in(Path::new(PROC), pid, wanted)
    }

    /// Every candidate has to be readable. One that is not could be in the same directory.
    fn folders_in(proc: &Path, pids: &[i32]) -> Option<Vec<(i32, PathBuf)>> {
        let folder = |&pid| {
            let link = proc.join(format!("{pid}/cwd"));
            Some((pid, fs::read_link(link).ok()?))
        };
        pids.iter().map(folder).collect()
    }

    fn arguments_in(proc: &Path, pid: i32) -> Option<Vec<String>> {
        let text = fs::read(proc.join(format!("{pid}/cmdline"))).ok()?;
        // Each argument ends with a NUL, the last one too. That end is not one more argument.
        let text = text.strip_suffix(&[0]).unwrap_or(&text);
        let words = text.split(|&byte| byte == 0);
        Some(words.map(|w| String::from_utf8_lossy(w).into()).collect())
    }

    fn variables_in(proc: &Path, pid: i32, wanted: &[&'static str]) -> Option<Variables> {
        let text = fs::read(proc.join(format!("{pid}/environ"))).ok()?;
        let mut variables = Vec::new();
        for entry in text.split(|&byte| byte == 0) {
            for &name in wanted {
                let value = entry.strip_prefix(name.as_bytes());
                let Some(value) = value.and_then(|rest| rest.strip_prefix(b"=")) else {
                    continue;
                };
                // Set twice, so programs may disagree about its value.
                if variables.iter().any(|(known, _)| *known == name) {
                    return None;
                }
                variables.push((name, String::from_utf8(value.into()).ok()?));
            }
        }
        Some(variables)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::terminal::VARIABLES;

        #[test]
        fn a_process_is_read_from_its_files() {
            let proc = tempfile::tempdir().unwrap();
            let dir = proc.path().join("12");
            fs::create_dir(&dir).unwrap();
            std::os::unix::fs::symlink("/a b", dir.join("cwd")).unwrap();
            let environ = "KEY=x TMUX_PANE=%9\0TMUX_PANE=%3\0TMUX=/a b=c,1,0\0MY_TMUX=no\0";
            fs::write(dir.join("environ"), environ).unwrap();

            assert_eq!(
                folders_in(proc.path(), &[12]),
                Some(vec![(12, "/a b".into())])
            );
            assert_eq!(folders_in(proc.path(), &[12, 13]), None);
            let arguments = |line: &str| {
                fs::write(dir.join("cmdline"), line).unwrap();
                arguments_in(proc.path(), 12).unwrap()
            };
            assert_eq!(arguments("codex\0say it\0"), ["codex", "say it"]);
            assert_eq!(
                arguments("codex\0app-server\0\0"),
                ["codex", "app-server", ""]
            );
            let expected = vec![
                ("TMUX_PANE", "%3".to_string()),
                ("TMUX", "/a b=c,1,0".into()),
            ];
            assert_eq!(variables_in(proc.path(), 12, &VARIABLES), Some(expected));
            for broken in [&b"TMUX=a\0TMUX=b\0"[..], b"TMUX=\xff\0"] {
                fs::write(dir.join("environ"), broken).unwrap();
                assert_eq!(variables_in(proc.path(), 12, &VARIABLES), None);
            }
            assert_eq!(variables_in(proc.path(), 13, &VARIABLES), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_that_takes_too_long_leaves_no_answer() {
        let long = Duration::from_secs(60);
        assert_eq!(search(long, |_| Some(1)), Some(1));
        let (_release, stuck) = mpsc::channel::<()>();
        // Returns only once the test is over.
        let late = search(Duration::from_millis(10), move |_| {
            let _ = stuck.recv();
            Some(1)
        });
        assert_eq!(late, None);
    }

    #[test]
    fn only_processes_of_this_user_with_a_terminal_are_seated() {
        let table = "\
            10 1 ttys001 501 hermes\n\
            \x20 11    1 pts/3      501 /bin/python3 /a b/hermes  -c\n\
            12 1 ?? 501 hermes\n\
            13 1 ttys001 502 hermes\n\
            x 1 ttys001 501 hermes\n\
            0 1 ttys001 501 hermes\n\
            -1 1 ttys001 501 hermes\n\
            17 1 ttys001 x hermes\n\
            18 1 ttys001 501\n\
            hermes\n\n";
        let found: Vec<_> = seated(table, 501)
            .map(|process| (process.pid, process.terminal, process.program))
            .collect();
        let expected = [
            (10, "ttys001", "hermes"),
            (11, "pts/3", "/bin/python3 /a b/hermes  -c"),
        ];
        assert_eq!(found, expected);
    }
}
