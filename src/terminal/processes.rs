//! The processes of a Mac as `ps` lists them, and the way from one of them up to the first.

use std::process::Command;

/// Processes on the way up. Between a hook and the app there are a handful, and a table that changes must not go round
/// for ever.
const DEEPEST: usize = 64;
/// The first process, which starts all apps and is none.
const LAUNCHD: i32 = 1;

/// A process in the list of `ps`.
pub(super) struct Process<'a> {
    pub(super) id: i32,
    /// Such as `ttys001`, or `??` without one.
    pub(super) device: &'a str,
    pub(super) born: String,
}

/// Lists processes with their parent, their terminal and when they were started. Always in the same language and time
/// zone, because the start is compared with that of another day.
pub(super) fn processes() -> Command {
    let mut ps = Command::new("ps");
    ps.env("LC_ALL", "C").env("TZ", "UTC0");
    for column in ["pid=", "ppid=", "tty=", "lstart="] {
        ps.args(["-o", column]);
    }
    ps
}

/// The one with this ID, from the lines of `processes`.
pub(super) fn process(table: &str, wanted: i32) -> Option<Process<'_>> {
    table.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let id = fields.next()?.parse().ok()?;
        let (_, device) = (fields.next()?, fields.next()?);
        let born = fields.collect::<Vec<_>>().join(" ");
        (id == wanted).then_some(Process { id, device, born })
    })
}

/// This process and all above it, the nearest first, from lines that begin with a process ID and that of its parent.
pub(super) fn way_up(table: &str, mut pid: i32) -> Vec<i32> {
    let parent_of = |wanted: i32| {
        table.lines().find_map(|line| {
            let mut fields = line.split_whitespace().map(str::parse);
            let (pid, parent) = (fields.next()?.ok()?, fields.next()?.ok()?);
            (pid == wanted).then_some(parent)
        })
    };
    let mut way = Vec::new();
    while pid > LAUNCHD && way.len() < DEEPEST {
        way.push(pid);
        let Some(parent) = parent_of(pid) else { break };
        pid = parent;
    }
    way
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_up_starts_at_the_nearest_and_ends_below_launchd() {
        // Shell, server and app of Wave, among others.
        let table =
            "    1     0\n 1960     1\n 1965  1960\n 1966  1960\n 2001  1965\n 2002  2001\n";
        assert_eq!(way_up(table, 2002), [2002, 2001, 1965, 1960]);
        assert!(way_up(table, 1).is_empty());
        assert!(way_up(table, 0).is_empty());
        // It may have ended, or its parent.
        assert_eq!(way_up(table, 7), [7]);
        assert_eq!(way_up("x y\n\n5 -3\n 6\n", 5), [5]);
        assert_eq!(way_up("5 6\n6 5\n", 5).len(), DEEPEST);
    }
}
