//! What single lines of cargo and libtest mean, whatever stands around them.

use super::super::LINE;
use super::gates;

/// Words in the name of a test, at most. A doctest has the most.
const WORDS: usize = 12;

/// What a header is about.
#[derive(Clone, Copy)]
pub(super) enum Target<'a> {
    /// The doctests of this crate.
    Doctests(&'a str),
    /// `source` is what stands before the path, such as `unittests src/lib.rs`. With `-v`, there is none.
    Binary {
        source: Option<&'a str>,
        file: &'a str,
    },
}

/// What cargo or libtest says in one line.
pub(super) enum Line<'a> {
    /// What runs next.
    Header(Target<'a>),
    /// `running 3 tests`
    Running(u64),
    Summary(Summary),
    Other,
}

#[derive(Clone, Copy)]
pub(super) struct Summary {
    pub(super) is_ok: bool,
    /// Passed, failed, ignored, measured, filtered out.
    pub(super) counts: [u64; 5],
}

impl Summary {
    pub(super) fn is_of(&self, tests: u64) -> bool {
        let sum = self.counts[..4]
            .iter()
            .try_fold(0_u64, |sum, n| sum.checked_add(*n));
        sum == Some(tests) && self.is_ok == (self.counts[1] == 0)
    }
}

impl<'a> Line<'a> {
    pub(super) fn of(line: &'a str) -> Self {
        let read = || {
            if let Some(tests) = line.strip_prefix("running ") {
                let (n, word) = tests.split_once(' ')?;
                return matches!(word, "test" | "tests").then_some(Self::Running(n.parse().ok()?));
            }
            if let Some(summary) = line.strip_prefix("test result: ") {
                return summary_of(summary).map(Self::Summary);
            }
            if line.starts_with("  ") {
                let line = line.trim_start();
                if let Some(name) = line.strip_prefix("Doc-tests ") {
                    return Some(Self::Header(Target::Doctests(name)));
                }
                let (source, path) = source_and_path(line.strip_prefix("Running ")?)?;
                let (source, file) = (Some(source), file_of(path));
                return Some(Self::Header(Target::Binary { source, file }));
            }
            None
        };
        read().unwrap_or(Self::Other)
    }
}

/// Takes `tests/a.rs (/work/a (copy)/a-0123456789abcdef)` apart. Either path can hold ` (`. A source ends with
/// `.rs`, so the first ` (` behind that is the one of cargo, or else the first at all.
fn source_and_path(text: &str) -> Option<(&str, &str)> {
    let text = text.strip_suffix(')')?;
    let end = text
        .find(".rs (")
        .map(|at| at + 3)
        .or_else(|| text.find(" ("))?;
    Some((&text[..end], &text[end + 2..]))
}

fn summary_of(text: &str) -> Option<Summary> {
    let (word, counts) = text.split_once(". ")?;
    let is_ok = match word {
        "ok" => true,
        "FAILED" => false,
        _ => return None,
    };
    let mut parts = counts.split("; ");
    let mut read = |what: &str| -> Option<u64> {
        let n = parts.next()?.strip_suffix(what)?;
        n.strip_suffix(' ')?.parse().ok()
    };
    let counts = [
        read("passed")?,
        read("failed")?,
        read("ignored")?,
        read("measured")?,
        read("filtered out")?,
    ];
    Some(Summary { is_ok, counts })
}

/// Finds the line of cargo about a target that failed, with the options that run it again. Whatever a test
/// wrote last can stand before it, without a line break. These are all the names that cargo has for it.
pub(super) fn target_failed(line: &str) -> Option<(&str, &str)> {
    let at = line.rfind(" failed, to rerun pass")?;
    let names = ["error: test", "error: doctest", "error: bench"];
    let before = names
        .iter()
        .find_map(|name| line[..at].strip_suffix(name))?;
    let options = &line[at + " failed, to rerun pass".len()..];
    // Without its end, it says no options, and all the same that something failed.
    let options = options
        .strip_prefix(" `")
        .and_then(|options| options.strip_suffix('`'));
    Some((before, options.unwrap_or_default()))
}

/// The number in cargo's last line `error: 2 targets failed:`, also behind something else.
pub(super) fn targets_failed(line: &str) -> Option<usize> {
    let endings = [" target failed:", " targets failed:"];
    let start = endings
        .iter()
        .find_map(|ending| line.strip_suffix(ending))?;
    start.rsplit_once("error: ")?.1.parse().ok()
}

/// The command that cargo runs, as `-v` shows it.
pub(super) fn command_of(line: &str) -> Option<&str> {
    let command = line
        .strip_prefix("  ")?
        .trim_start()
        .strip_prefix("Running `")?;
    command.strip_suffix('`')
}

/// The name of a binary with its hash, which no other one has.
pub(super) fn file_of(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    file.strip_suffix(".exe").unwrap_or(file)
}

/// The number of characters in the hash that cargo puts behind the name of a file.
const HASH: usize = 16;

/// The name of a target in that of its file, which has a hash behind it.
pub(super) fn name_of(file: &str) -> &str {
    file.rsplit_once('-')
        .filter(|(_, hash)| hash.len() == HASH && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .map_or(file, |(name, _)| name)
}

/// The first word of a command, and the rest. Cargo puts quotes around a word with spaces, and writes a quote in
/// it as `'\\''`.
fn first_word(text: &str) -> (&str, &str) {
    let mut quote = None;
    let mut is_escaped = false;
    let end = text.find(|c: char| {
        match quote {
            _ if is_escaped => {}
            Some(open) if open == c => quote = None,
            None if matches!(c, '\'' | '"') => quote = Some(c),
            _ => {}
        }
        is_escaped = !is_escaped && quote.is_none() && c == '\\';
        c == ' ' && quote.is_none()
    });
    end.map_or((text, ""), |end| (&text[..end], &text[end + 1..]))
}

/// The path of the program in a command, and its arguments.
///
/// Before it, `-vv` shows variables of the environment. Cargo puts quotes around these and the arguments, but
/// not around the program. So its path can hold spaces and quotes, and only the hash shows where it ends.
pub(super) fn program_of(command: &str) -> (&str, &str) {
    let mut rest = command;
    loop {
        let (word, more) = first_word(rest);
        let is_variable = word.split_once('=').is_some_and(|(name, _)| {
            let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
            !name.is_empty() && name.chars().all(is_part)
        });
        if !is_variable || more.is_empty() {
            break;
        }
        rest = more;
    }
    let end = rest.match_indices('-').find_map(|(at, _)| {
        let hash = rest.as_bytes().get(at + 1..at + 1 + HASH)?;
        let after = &rest.as_bytes()[at + 1 + HASH..];
        let after = after.strip_prefix(b".exe").unwrap_or(after);
        let is_end = matches!(after.first(), None | Some(b' ' | b'\'' | b'"'));
        (is_end && hash.iter().all(u8::is_ascii_hexdigit)).then_some(rest.len() - after.len())
    });
    let (program, arguments) = end.map_or_else(|| first_word(rest), |end| rest.split_at(end));
    let is_quote = |c: char| matches!(c, '\'' | '"');
    (
        program.trim_matches(is_quote),
        arguments.trim_start_matches(is_quote).trim_start(),
    )
}

/// Whether these arguments let libtest run one test after the other.
pub(super) fn is_one_thread(arguments: &str) -> bool {
    let (mut word, mut rest) = first_word(arguments);
    while !word.is_empty() {
        let next = first_word(rest);
        if word == "--test-threads=1" || (word == "--test-threads" && next.0 == "1") {
            return true;
        }
        (word, rest) = next;
    }
    false
}

/// The results in a line of `cargo test -q`, such as `..i. 4/10`: how many passed and were ignored.
pub(super) fn progress(line: &str) -> Option<(u64, u64)> {
    let signs = match line.split_once(' ') {
        Some((signs, count)) => {
            let (n, all) = count.split_once('/')?;
            let is_number =
                |text: &str| text.bytes().all(|b| b.is_ascii_digit()) && !text.is_empty();
            (is_number(n) && is_number(all)).then_some(signs)?
        }
        None => line,
    };
    let is_progress = !signs.is_empty() && signs.bytes().all(|b| matches!(b, b'.' | b'i'));
    let ignored = signs.bytes().filter(|b| *b == b'i').count();
    is_progress.then(|| ((signs.len() - ignored) as u64, ignored as u64))
}

/// The name in a line such as `test a::b ... `, whatever follows.
pub(super) fn started(line: &str) -> Option<&str> {
    Some(line.strip_prefix("test ")?.split_once(" ...")?.0)
}

/// Whether a line says that the tests were only listed: `3 tests, 0 benchmarks`.
pub(super) fn is_list(line: &str) -> bool {
    let is_count = |text: &str, one: &str, many: &str| {
        text.split_once(' ')
            .is_some_and(|(n, what)| n.parse::<u64>().is_ok() && (what == one || what == many))
    };
    line.split_once(", ").is_some_and(|(tests, benchmarks)| {
        is_count(tests, "test", "tests") && is_count(benchmarks, "benchmark", "benchmarks")
    })
}

/// Whether a line comes from `cargo nextest`, whose output can hold that of libtest.
pub(super) fn is_nextest(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("Nextest run ID ")
        || (line.starts_with("Starting ") && line.contains(" across ") && line.contains(" binar"))
}

/// Whether these are options of cargo that only choose a target. Someone may copy them into a shell. Longer
/// ones than a line can hold are none, because without their end they would name something else.
pub(super) fn is_target(options: &str) -> bool {
    if options.len() > LINE {
        return false;
    }
    let is_word = |c: char| c.is_ascii_alphanumeric() || "-_.@/:".contains(c);
    let mut words = options.split(' ');
    let mut any = false;
    while let Some(word) = words.next() {
        any = true;
        let is_known = match word {
            "--lib" | "--doc" | "--bins" => true,
            "-p" | "--package" | "--bin" | "--test" | "--example" | "--bench" => {
                words.next().is_some_and(|name| {
                    !name.starts_with('-') && !name.is_empty() && name.chars().all(is_word)
                })
            }
            _ => false,
        };
        if !is_known {
            return false;
        }
    }
    any
}

/// How a test ended, by a line such as `test a::b ... ok`. The words after ` - ` say how it was run, and are
/// not in the list of failures.
pub(super) fn result_of(line: &str) -> Option<(&str, &str)> {
    if let Some(name) = line.strip_suffix(" --- FAILED") {
        return Some((name, "FAILED"));
    }
    let (name, result) = line.strip_prefix("test ")?.rsplit_once(" ... ")?;
    let word = result.split(',').next()?;
    matches!(word, "ok" | "FAILED" | "ignored").then_some((name, word))
}

/// The same, with something before it that a test or its child wrote without a line break.
pub(super) fn result_behind_noise(line: &str) -> Option<(&str, &str)> {
    if let Some(before) = line.strip_suffix(" --- FAILED") {
        // The longest end that can be the name of a test. Only that of a doctest has a few spaces.
        let starts = before.rmatch_indices(' ').map(|(at, _)| at + 1);
        let starts: Vec<_> = starts.take(WORDS).collect();
        let names = starts.iter().rev().map(|start| &before[*start..]);
        return names
            .into_iter()
            .find(|name| gates::is_name(name))
            .map(|name| (name, "FAILED"));
    }
    result_of(&line[line.rfind("test ")?..]).filter(|(name, _)| gates::is_name(name))
}

/// Whether the words of a line come from a test with this result, and nothing else is there.
pub(super) fn is_clean(line: &str) -> bool {
    result_of(line).is_some_and(|(name, _)| {
        !name.contains(" ... ") && (line.starts_with("test ") || gates::is_name(name))
    })
}

/// Whether a line can be the rest of a result that something else got mixed with.
pub(super) fn may_tell_of_failure(line: &str) -> bool {
    line.ends_with("FAILED") || line.contains(" ... FAILED") || line.contains(" --- FAILED")
}

/// The names under which a test can stand in the list of failures, given that in the line of its result.
pub(super) fn listed(reported: &str) -> impl Iterator<Item = &str> {
    let modes = ["", " - should panic", " - compile", " - compile fail"];
    modes
        .into_iter()
        .filter_map(|mode| reported.strip_suffix(mode))
}
