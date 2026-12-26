//! The skill `test-failures`: what the output of `cargo test` says about the tests that failed. That of `pytest` has
//! a grammar and gates of its own in `pytest`. Both give the same kind of report.
//!
//! Everything here is a pure function of that output. It comes from the code under test, so nothing in it is
//! trusted: it is only shown, cleaned and within limits, and never decides anything outside this report. The
//! text format of libtest is not a stable interface. So whatever does not add up is an error.
//!
//! One rule stands above all others: never say that a run passed if cargo said that something failed, and
//! refuse if that cannot be told. What is read here finds failures. That there are none is only said if the
//! whole output passes the two gates in `gates`, which do not rely on what is read here.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::ops::Range;
use std::rc::Rc;

use serde::{Serialize, Serializer};

use crate::events::clean;

mod answer;
mod gates;
mod pytest;

use answer::share_of;
use gates::{Doubt, Why};

/// Failures, crashes, compiler errors and targets that did not compile, each told in full up to this many.
const IN_FULL: usize = 20;
/// Of the rest, this many are named.
const NAMED: usize = 200;
/// Lines of all messages of one failure, and of what else its test printed.
const MESSAGE_LINES: usize = 20;
const OUTPUT_LINES: usize = 10;
/// Panics of one failure, the last one included.
const CAUSES: usize = 3;
/// Words in the name of a test, at most. A doctest has the most.
const WORDS: usize = 12;
/// Characters of one line.
const LINE: usize = 300;

/// What the output says, in the shape of the answer with `--json`.
#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Report {
    v: u32,
    skill: &'static str,
    format: Format,
    result: Outcome,
    passed: u64,
    failed: u64,
    ignored: u64,
    measured: u64,
    filtered_out: u64,
    /// Test binaries that ran, and crates whose doctests did.
    binaries: usize,
    doctests: usize,
    /// Cargo named no list of failed targets at the end, so it stopped at the first one.
    stopped_early: bool,
    failures: Vec<Failure>,
    more_failures: Vec<Name>,
    failures_not_listed: usize,
    crashed: Vec<Crash>,
    crashed_not_listed: usize,
    not_compiled: Vec<String>,
    not_compiled_not_listed: usize,
    errors: Vec<CompileError>,
    errors_not_listed: usize,
    /// Who ran the tests. It only changes the advice how to run one of them.
    #[serde(skip)]
    runner: Runner,
    /// What only pytest counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pytest: Option<pytest::Counts>,
}

/// Who ran the tests, and how a single one can be run.
#[derive(Debug, Default, PartialEq)]
enum Runner {
    /// Somebody else, and the output came through a pipe.
    #[default]
    Pipe,
    /// Buddy, with the command of a recipe. This is the beginning of it, up to the name of the tool.
    #[cfg(unix)]
    Recipe(Option<String>),
}

/// The program whose output this is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
enum Format {
    #[default]
    #[serde(rename = "cargo test")]
    Cargo,
    #[serde(rename = "pytest")]
    Pytest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    #[default]
    Passed,
    Failed,
    NotCompiled,
}

#[derive(Debug, PartialEq, Serialize)]
struct Failure {
    #[serde(flatten)]
    name: Name,
    causes: Vec<Cause>,
    /// The last lines of what else the test printed.
    output: Vec<Cut>,
    /// The binary crashed before libtest printed anything about this test.
    reason_lost: bool,
    lines_cut: usize,
    characters_cut: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Name {
    name: String,
    binary: Option<String>,
    /// The options with which cargo runs only this binary, as it said itself.
    rerun: Option<String>,
    /// When it failed in pytest, if that was not in the test itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    phase: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Cause {
    place: Option<String>,
    /// Only if it is not the thread of the test.
    thread: Option<String>,
    message: Message,
}

#[derive(Debug, PartialEq, Serialize)]
struct Crash {
    binary: Option<String>,
    rerun: Option<String>,
    how: String,
    /// The test that was running, if the output tells.
    test: Option<String>,
    /// How many tests have no result. `None` if the output does not tell.
    without_result: Option<u64>,
    /// The last lines before the end.
    output: Vec<Cut>,
    lines_cut: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
struct CompileError {
    code: Option<String>,
    message: Message,
    /// What rustc wrote beside the place, or what the linker did not find.
    label: Option<Cut>,
    place: Option<String>,
}

/// Why there is no report.
#[derive(Debug, PartialEq)]
pub struct Problem {
    reason: String,
    /// The first tests that had failed before that, and how many there were.
    failed: Vec<String>,
    count: usize,
    /// How to know the result all the same.
    way_out: &'static str,
}

impl Problem {
    /// Without the advice, which is about a pipe.
    pub fn reason(&self) -> String {
        let mut text = self.reason.clone();
        if !self.failed.is_empty() {
            text += &format!(
                ". {} had failed by then: {}",
                counted(self.count, "test"),
                self.failed.join(", ")
            );
            match self.count - self.failed.len() {
                0 => {}
                more => text += &format!(" and {more} more"),
            }
        }
        text
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.reason(), self.way_out)
    }
}

/// Told if the input may be that of several runs. The shell only knows how the last one ended.
const ONE_BY_ONE: &str = ". Run each `cargo test` in a pipe of its own. The exit code of a pipe with several tells only how the last one ended";

/// Cargo knows how it ended, and the shell too, until the next command.
pub const WAY_OUT: &str = ". If only one cargo ran in the pipe, its exit code tells: `${PIPESTATUS[0]}` in bash or `${pipestatus[1]}` in zsh, right after the pipe. Or run the tests once more without the pipe, and read the exit code of that command";

const LISTED: &str = "these tests were only listed, as with `--list`, and none of them ran";
const BUILT: &str = "these tests were only built, as with `--no-run`, and none of them ran";

impl From<&str> for Problem {
    fn from(reason: &str) -> Self {
        Self {
            reason: reason.into(),
            failed: Vec::new(),
            count: 0,
            way_out: WAY_OUT,
        }
    }
}

fn counted(n: usize, thing: &str) -> String {
    format!("{n} {thing}{}", if n == 1 { "" } else { "s" })
}

/// Text from the output in one line that cannot control a terminal. Tabs stay.
fn cleaned(text: &str) -> String {
    let parts: Vec<_> = text.split('\t').map(clean).collect();
    parts.join("\t")
}

/// The same within the limit of a line.
fn shown(text: &str) -> String {
    Cut::of(text).to_string()
}

/// The beginning of a line of the output, cleaned, and how many characters of it are missing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
struct Cut {
    text: String,
    more: usize,
}

impl Cut {
    fn of(line: &str) -> Self {
        let end = line
            .char_indices()
            .nth(LINE)
            .map_or(line.len(), |(at, _)| at);
        Self {
            text: cleaned(&line[..end]),
            more: line[end..].chars().count(),
        }
    }

    fn within(&self, limit: usize) -> Self {
        let end = self.text.char_indices().nth(limit);
        let end = end.map_or(self.text.len(), |(at, _)| at);
        Self {
            text: self.text[..end].to_owned(),
            more: self.more + self.text[end..].chars().count(),
        }
    }
}

impl fmt::Display for Cut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.more {
            0 => f.write_str(&self.text),
            more => write!(f, "{}… ({more} more characters)", self.text),
        }
    }
}

impl Serialize for Cut {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// Lines of the output. If some are left out, they stood between `start` and `end`. Else all are in `start`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
struct Message {
    start: Vec<Cut>,
    left_out: usize,
    end: Vec<Cut>,
}

impl Message {
    /// At most `limit` lines, with the one that says how many are missing.
    fn of(lines: &[&str], limit: usize) -> Self {
        let kept = |lines: &[&str]| lines.iter().map(|line| Cut::of(line)).collect();
        if lines.len() <= limit {
            return Self {
                start: kept(lines),
                ..Self::default()
            };
        }
        let (start, end) = start_and_end(limit);
        Self {
            start: kept(&lines[..start]),
            left_out: lines.len() - start - end,
            end: kept(&lines[lines.len() - end..]),
        }
    }

    fn lines(&self) -> Vec<String> {
        let hole = (self.left_out > 0)
            .then(|| format!("… {} left out here", counted(self.left_out, "line")));
        let start = self.start.iter().map(Cut::to_string);
        start
            .chain(hole)
            .chain(self.end.iter().map(Cut::to_string))
            .collect()
    }
}

impl Serialize for Message {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.lines().join("\n"))
    }
}

/// How many lines stay at the start and at the end of a message that is longer than `limit`. One more says what
/// is missing. The first line says what went wrong, and `left` and `right` stand at the end.
fn start_and_end(limit: usize) -> (usize, usize) {
    let kept = limit.saturating_sub(1).max(1);
    let end = 3.min(kept - (kept / 2).max(1));
    (kept - end, end)
}

/// Takes out the colors that cargo, rustc and libtest use. Any other escape sequence stays, and is cleaned
/// later.
fn without_colors(text: Cow<str>) -> Cow<str> {
    if !text.contains('\u{1b}') {
        return text;
    }
    let mut plain = String::with_capacity(text.len());
    let mut rest = &*text;
    while let Some(start) = rest.find('\u{1b}') {
        plain.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = if rest.starts_with("\u{1b}(B") {
            Some(3)
        } else {
            rest.strip_prefix("\u{1b}[").and_then(|code| {
                let end = code.find(|c: char| !c.is_ascii_digit() && c != ';')?;
                code[end..].starts_with(['m', 'K']).then_some(end + 3)
            })
        };
        if end.is_none() {
            plain.push('\u{1b}');
        }
        rest = &rest[end.unwrap_or(1)..];
    }
    Cow::Owned(plain + rest)
}

/// What a header is about.
#[derive(Clone, Copy)]
enum Target<'a> {
    /// The doctests of this crate.
    Doctests(&'a str),
    /// `source` is what stands before the path, such as `unittests src/lib.rs`. With `-v`, there is none.
    Binary {
        source: Option<&'a str>,
        file: &'a str,
    },
}

/// What cargo or libtest says in one line.
enum Line<'a> {
    /// What runs next.
    Header(Target<'a>),
    /// `running 3 tests`
    Running(u64),
    Summary(Summary),
    Other,
}

#[derive(Clone, Copy)]
struct Summary {
    is_ok: bool,
    /// Passed, failed, ignored, measured, filtered out.
    counts: [u64; 5],
}

impl Summary {
    fn is_of(&self, tests: u64) -> bool {
        let sum = self.counts[..4]
            .iter()
            .try_fold(0_u64, |sum, n| sum.checked_add(*n));
        sum == Some(tests) && self.is_ok == (self.counts[1] == 0)
    }
}

impl<'a> Line<'a> {
    fn of(line: &'a str) -> Self {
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
fn target_failed(line: &str) -> Option<(&str, &str)> {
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
fn targets_failed(line: &str) -> Option<usize> {
    let endings = [" target failed:", " targets failed:"];
    let start = endings
        .iter()
        .find_map(|ending| line.strip_suffix(ending))?;
    start.rsplit_once("error: ")?.1.parse().ok()
}

/// The command that cargo runs, as `-v` shows it.
fn command_of(line: &str) -> Option<&str> {
    let command = line
        .strip_prefix("  ")?
        .trim_start()
        .strip_prefix("Running `")?;
    command.strip_suffix('`')
}

/// The name of a binary with its hash, which no other one has.
fn file_of(path: &str) -> &str {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    file.strip_suffix(".exe").unwrap_or(file)
}

/// The number of characters in the hash that cargo puts behind the name of a file.
const HASH: usize = 16;

/// The name of a target in that of its file, which has a hash behind it.
fn name_of(file: &str) -> &str {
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
fn program_of(command: &str) -> (&str, &str) {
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
fn is_one_thread(arguments: &str) -> bool {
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
fn progress(line: &str) -> Option<(u64, u64)> {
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
fn started(line: &str) -> Option<&str> {
    Some(line.strip_prefix("test ")?.split_once(" ...")?.0)
}

/// Whether a line says that the tests were only listed: `3 tests, 0 benchmarks`.
fn is_list(line: &str) -> bool {
    let is_count = |text: &str, one: &str, many: &str| {
        text.split_once(' ')
            .is_some_and(|(n, what)| n.parse::<u64>().is_ok() && (what == one || what == many))
    };
    line.split_once(", ").is_some_and(|(tests, benchmarks)| {
        is_count(tests, "test", "tests") && is_count(benchmarks, "benchmark", "benchmarks")
    })
}

/// Whether a line comes from `cargo nextest`, whose output can hold that of libtest.
fn is_nextest(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("Nextest run ID ")
        || (line.starts_with("Starting ") && line.contains(" across ") && line.contains(" binar"))
}

/// Whether these are options of cargo that only choose a target. Someone may copy them into a shell. Longer
/// ones than a line can hold are none, because without their end they would name something else.
fn is_target(options: &str) -> bool {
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
fn result_of(line: &str) -> Option<(&str, &str)> {
    if let Some(name) = line.strip_suffix(" --- FAILED") {
        return Some((name, "FAILED"));
    }
    let (name, result) = line.strip_prefix("test ")?.rsplit_once(" ... ")?;
    let word = result.split(',').next()?;
    matches!(word, "ok" | "FAILED" | "ignored").then_some((name, word))
}

/// The same, with something before it that a test or its child wrote without a line break.
fn result_behind_noise(line: &str) -> Option<(&str, &str)> {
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
fn is_clean(line: &str) -> bool {
    result_of(line).is_some_and(|(name, _)| {
        !name.contains(" ... ") && (line.starts_with("test ") || gates::is_name(name))
    })
}

/// Whether a line can be the rest of a result that something else got mixed with.
fn may_tell_of_failure(line: &str) -> bool {
    line.ends_with("FAILED") || line.contains(" ... FAILED") || line.contains(" --- FAILED")
}

/// The names under which a test can stand in the list of failures, given that in the line of its result.
fn listed(reported: &str) -> impl Iterator<Item = &str> {
    let modes = ["", " - should panic", " - compile", " - compile fail"];
    modes
        .into_iter()
        .filter_map(|mode| reported.strip_suffix(mode))
}

#[derive(Clone)]
struct Binary<'a> {
    /// Which header it is. Doctests can have several runs below one.
    number: usize,
    /// Only to be shown. It is cleaned and may be cut.
    label: Rc<str>,
    target: Target<'a>,
    has_run: bool,
}

impl Binary<'_> {
    fn is_doc(&self) -> bool {
        matches!(self.target, Target::Doctests(_))
    }

    /// Whether these options of cargo can mean this binary. Only what surely does not fit is refused, because
    /// a library can have another name than its package.
    fn may_be(&self, options: &str, proof: Proof) -> bool {
        let mut words = options.split(' ').skip_while(|word| {
            !matches!(
                *word,
                "--lib" | "--doc" | "--bin" | "--test" | "--example" | "--bench"
            )
        });
        let (Some(option), name) = (words.next(), words.next()) else {
            return true;
        };
        let Target::Binary { source, file } = self.target else {
            return option == "--doc";
        };
        // With `-v`, only the name of the file is known, and that is the same for all targets of one name.
        if option == "--doc" || !source.is_none_or(|source| may_be_source(source, option, proof)) {
            return false;
        }
        name.filter(|_| option != "--lib")
            .is_none_or(|name| name_of(file).replace('-', "_") == name.replace('-', "_"))
    }
}

/// What shows, besides the words of cargo, that the last binary is the one that failed.
#[derive(Clone, Copy, PartialEq)]
enum Proof {
    Nothing,
    /// It has failed tests and a summary that says so.
    Failures,
    /// Cargo repeats the name of its file, with the hash.
    File,
}

/// Whether cargo can write this before the file of a binary, such as `unittests src/main.rs` or `tests/a.rs`, if
/// the target is of this kind.
///
/// A manifest can name any file for any target. So the path only counts if it is one where cargo itself looks
/// for targets of another kind, and if there is no better proof. It always begins at the folder of the package.
fn may_be_source(source: &str, option: &str, proof: Proof) -> bool {
    let unit = source.strip_prefix("unittests ");
    // Not all versions of cargo write that for a benchmark.
    if option != "--bench" && unit.is_some() == (option == "--test") {
        return false;
    }
    let path = unit.unwrap_or(source).replace('\\', "/");
    let parts: Vec<&str> = path.split('/').collect();
    let (usual, is_only_one) = match parts[..] {
        ["src", "lib.rs"] => ("--lib", true),
        ["src", "main.rs"] => ("--bin", true),
        ["src", "bin", _] | ["src", "bin", _, "main.rs"] => ("--bin", false),
        ["tests", _] | ["tests", _, "main.rs"] => ("--test", false),
        ["examples", _] | ["examples", _, "main.rs"] => ("--example", false),
        ["benches", _] | ["benches", _, "main.rs"] => ("--bench", false),
        _ => return true,
    };
    // What cargo writes before the path already tells a test from the first ones and from an example.
    let is_told = (unit.is_some() && usual == "--test")
        || (unit.is_none() && !matches!(usual, "--test" | "--bench"));
    usual == option
        || is_told
        || match proof {
            Proof::Nothing => false,
            Proof::Failures => !is_only_one,
            Proof::File => true,
        }
}

/// One `running N tests` with all that follows from it.
///
/// There can be many of these, so what they share is not copied. Only what is told in full is put together.
struct Run<'a> {
    binary: Option<Binary<'a>>,
    rerun: Option<&'a str>,
    counts: [u64; 5],
    /// All tests that failed.
    failed: Vec<&'a str>,
    /// The first of them, as far as there is room for them in the report.
    failures: Vec<Failure>,
    crash: Option<Crash>,
}

impl Run<'_> {
    fn is_bad(&self) -> bool {
        self.counts[1] > 0 || self.crash.is_some()
    }

    fn proof(&self, is_same_file: bool) -> Proof {
        if is_same_file {
            Proof::File
        } else if self.crash.is_none() && self.counts[1] > 0 {
            Proof::Failures
        } else {
            Proof::Nothing
        }
    }

    /// Which header it stands below.
    fn number(&self) -> Option<usize> {
        self.binary.as_ref().map(|binary| binary.number)
    }
}

struct Parser<'a> {
    lines: Vec<&'a str>,
    at: usize,
    header: Option<Binary<'a>>,
    headers: usize,
    runs: Vec<Run<'a>>,
    /// How many more failures can be told in full.
    room: usize,
    /// Targets of cargo's list that nothing else tells of, and those of them beyond the limit.
    unseen: usize,
    unseen_not_listed: usize,
    /// Where the last run ended, and how many there were when cargo last said that a target failed.
    end: usize,
    judged: usize,
    /// The options of each target that failed, as cargo gave them.
    targets_failed: Vec<&'a str>,
    /// Cargo is done with compiling.
    is_built: bool,
    is_listed: bool,
    binaries: usize,
    doctests: usize,
    stopped_early: bool,
    not_compiled: Vec<String>,
    errors: Vec<CompileError>,
    /// The first error outside of any run that is none of those above.
    unknown_error: Option<&'a str>,
}

/// Reads the output of one or several runs of `cargo test`.
pub fn read(output: &[u8]) -> Result<Report, Problem> {
    let text = without_colors(String::from_utf8_lossy(output));
    if text.trim().is_empty() {
        return Err(
            "the input is empty. Cargo writes compiler errors to stderr, so use `cargo test 2>&1`. pytest writes nothing if its process was ended before its output was sent"
                .into(),
        );
    }
    if format_of(&text)? == Format::Pytest {
        return pytest::read(&text);
    }
    let mut lines = Vec::with_capacity(text.bytes().filter(|b| *b == b'\n').count() + 1);
    lines.extend(
        text.split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line)),
    );
    let mut parser = Parser {
        lines,
        at: 0,
        header: None,
        headers: 0,
        runs: Vec::new(),
        room: IN_FULL,
        unseen: 0,
        unseen_not_listed: 0,
        end: 0,
        judged: 0,
        targets_failed: Vec::new(),
        is_built: false,
        is_listed: false,
        binaries: 0,
        doctests: 0,
        stopped_early: false,
        not_compiled: Vec::new(),
        errors: Vec::new(),
        unknown_error: None,
    };
    parser.read()?;
    let report = parser.report()?;
    if report.is_good() {
        gates::check(&text).map_err(|doubt| problem_of(&doubt))?;
    }
    check_for_pytest(&text, report.is_good())?;
    Ok(report)
}

/// Refuses what holds a run of pytest beside that of cargo, before, behind or inside of it. In a run that failed, a
/// test can have printed one: below its title, up to the summary of the binary.
fn check_for_pytest(text: &str, is_good: bool) -> Result<(), Problem> {
    let mut is_printed = false;
    let other = text.lines().find(|line| {
        if line.starts_with("---- ") && line.ends_with(" stdout ----") {
            is_printed = !is_good;
        } else if line.starts_with("test result: ") {
            is_printed = false;
        }
        !is_printed && (pytest::is_sign(line) || pytest::is_end(line))
    });
    let Some(line) = other else {
        return Ok(());
    };
    Err(Problem {
        way_out: ONE_BY_ONE,
        ..Problem::from(&*format!(
            "the input seems to hold a run of pytest too, which writes such a line: {}",
            shown(line)
        ))
    })
}

/// Which program wrote this: the first line that only one of them writes decides. What a test printed can hold lines
/// of the other. This only picks the grammar, and each refuses to call the output of the other good.
fn format_of(text: &str) -> Result<Format, Problem> {
    let mut lines = text.lines();
    let first = lines.find_map(|line| {
        if is_sign_of_cargo(line) {
            Some(Format::Cargo)
        } else {
            pytest::is_sign(line).then_some(Format::Pytest)
        }
    });
    // Cargo's own words come after everything that a test printed. So this is a run behind another one.
    let last = text.lines().rev().find(|line| !line.trim().is_empty());
    if first == Some(Format::Cargo) && last.is_some_and(pytest::is_sign) {
        return Err(Problem {
            way_out: ONE_BY_ONE,
            ..Problem::from("the input seems to hold a run of cargo and one of pytest")
        });
    }
    Ok(first.unwrap_or_default())
}

/// Whether this is the end of a run of cargo in which something failed.
fn is_failure_of_cargo(line: &str) -> bool {
    line.starts_with("test result: FAILED. ")
        || line.starts_with("error: could not compile `")
        || target_failed(line).is_some()
        || targets_failed(line).is_some()
}

/// Whether cargo or libtest writes such a line, and pytest does not.
fn is_sign_of_cargo(line: &str) -> bool {
    const STARTS: [&str; 10] = [
        "   Compiling ",
        "    Finished ",
        "     Running ",
        "   Doc-tests ",
        "    Blocking ",
        "test result: ",
        "error: could not compile ",
        "error: test failed, ",
        "error: doctest failed, ",
        "error: no test target",
    ];
    STARTS.iter().any(|start| line.starts_with(start))
        || targets_failed(line).is_some()
        || line
            .strip_prefix("running ")
            .and_then(|rest| rest.split_once(' '))
            .is_some_and(|(n, word)| n.parse::<u64>().is_ok() && matches!(word, "test" | "tests"))
}

/// Why it does not say that all is well, although it found nothing that failed: what is in the way, who
/// probably wrote it, and what helps.
fn problem_of(doubt: &Doubt) -> Problem {
    let why = match doubt.why {
        Why::Start => {
            "the input does not begin as cargo's output does, with a line such as `Compiling …` or `warning: …`, so something was printed before it or the beginning was cut off"
        }
        Why::CutOff => "the last line has no end, so the output was cut off",
        Why::Unfinished => {
            "the results do not add up to a whole run, so the output was cut off or something is missing"
        }
        Why::Contradiction => {
            "the lines about this test do not fit each other, so something is missing or mixed in"
        }
        Why::Unnamed => {
            "cargo does not name the binary of these tests, as with `-q` or without `2>&1`"
        }
        Why::SecondRun => "this belongs to another run of cargo, and it reads only one at a time",
        Why::Repeated => {
            "with `--show-output`, libtest repeats what the tests printed, and that can be anything"
        }
        Why::Build => "this stands in the messages of the build and could tell of an error",
        Why::Odd => "cargo or libtest wrote this line in a form that a good run does not have",
        Why::Written => "a test or a program it started probably wrote this among the results",
    };
    let start = "it found no failure, but cannot tell whether all is well";
    let reason = match doubt.line {
        "" => format!("{start}: {why}"),
        line => format!("{start}: {why}: {}", shown(line)),
    };
    let mut problem = Problem::from(&*reason);
    match doubt.why {
        Why::SecondRun | Why::Build => problem.way_out = ONE_BY_ONE,
        Why::Start => {
            problem.reason +=
                ". `cargo test` as the first command of the pipe, or `make -s`, avoids that";
        }
        _ => {}
    }
    problem
}

impl<'a> Parser<'a> {
    fn read(&mut self) -> Result<(), Problem> {
        while let Some(line) = self.lines.get(self.at).copied() {
            if line.is_empty() {
                self.at += 1;
                continue;
            }
            if let Some((before, options)) = target_failed(line) {
                self.target_failed(before, options)?;
                self.end = self.at;
                continue;
            }
            match Line::of(line) {
                Line::Header(target) => self.header(target)?,
                Line::Running(tests) => {
                    self.run(tests)?;
                    self.end = self.at;
                    continue;
                }
                Line::Summary(_) => {
                    let reason =
                        "a summary has no tests that belong to it, so the output does not add up";
                    return Err(self.problem(reason.into(), &[]));
                }
                Line::Other => {
                    if let Some(command) = command_of(line) {
                        // Before that, `-v` shows how the binaries are built, and below the header of
                        // doctests how rustdoc is run.
                        let is_doc = |binary: &Binary| binary.is_doc() && !binary.has_run;
                        if self.is_built && !self.header.as_ref().is_some_and(is_doc) {
                            let (source, file) = (None, file_of(program_of(command).0));
                            self.header(Target::Binary { source, file })?;
                        }
                    } else {
                        self.other(line)?;
                        continue;
                    }
                }
            }
            self.at += 1;
        }
        self.needs_no_run()
    }

    fn header(&mut self, target: Target<'a>) -> Result<(), Problem> {
        self.needs_no_run()?;
        self.headers += 1;
        self.end = self.at + 1;
        let label = match target {
            Target::Doctests(name) => format!("doctests of {name}"),
            Target::Binary {
                source: Some(source),
                file,
            } => format!("{source} ({})", name_of(file)),
            Target::Binary { file, .. } => name_of(file).into(),
        };
        self.header = Some(Binary {
            number: self.headers,
            label: shown(&label).into(),
            target,
            has_run: false,
        });
        Ok(())
    }

    fn problem(&self, reason: String, failed: &[&str]) -> Problem {
        let before = self.runs.iter().flat_map(|run| &run.failed);
        let names = before.chain(failed);
        Problem {
            reason,
            failed: names
                .clone()
                .take(IN_FULL)
                .map(|name| shown(name))
                .collect(),
            count: names.count(),
            way_out: WAY_OUT,
        }
    }

    fn label(&self) -> String {
        let label = self.header.as_ref().map(|binary| binary.label.to_string());
        label.unwrap_or_else(|| "a test binary".into())
    }

    /// The binary before has to have said something, unless cargo told how it ended.
    fn needs_no_run(&self) -> Result<(), Problem> {
        match &self.header {
            Some(_) if self.is_listed => Err(LISTED.into()),
            Some(binary) if !binary.has_run => {
                let reason = format!(
                    "{} has no result, so the output was cut off or this binary has a harness of its own",
                    binary.label
                );
                Err(self.problem(reason, &[]))
            }
            _ => Ok(()),
        }
    }

    /// Counts the binary of what comes now. Only doctests can have several runs below one header.
    fn begin(&mut self) -> Result<Option<Binary<'a>>, Problem> {
        if let Some(binary) = &self.header
            && binary.has_run
            && !binary.is_doc()
        {
            let reason = format!(
                "after the tests of {} come others without the name of their binary, so something is missing",
                binary.label
            );
            return Err(self.problem(reason, &[]));
        }
        let is_new = self.header.as_ref().is_none_or(|binary| !binary.has_run);
        if let Some(binary) = &mut self.header {
            binary.has_run = true;
        }
        if is_new {
            if self.header.as_ref().is_some_and(|binary| binary.is_doc()) {
                self.doctests += 1;
            } else {
                self.binaries += 1;
            }
        }
        Ok(self.header.clone())
    }

    /// Why the process of a binary ended, in the lines of cargo after the one at `at`. Cargo leaves that out
    /// for the exit code 101. Also returns the line that follows.
    fn how(&self, at: usize) -> (Option<String>, usize) {
        let how = self.reason_after(at);
        let next = at + if how.is_some() { 4 } else { 1 };
        (how, next)
    }

    /// The command that cargo shows after the line at `at`, if it says why the process ended.
    fn command_after(&self, at: usize) -> Option<&'a str> {
        self.reason_after(at)?;
        let (_, command) = self.lines[at + 3].split_once('`')?;
        Some(command.rsplit_once("` (")?.0)
    }

    /// Checks that a command in the lines of cargo after the one at `at` is that of the last binary, and returns
    /// whether there is one.
    fn is_of_last(&self, at: usize) -> Result<bool, Problem> {
        let Some(binary) = &self.header else {
            return Ok(false);
        };
        let (Target::Binary { file, .. }, Some(command)) = (binary.target, self.command_after(at))
        else {
            return Ok(false);
        };
        let failed = file_of(program_of(command).0);
        if failed == file {
            return Ok(true);
        }
        let reason = format!(
            "cargo says that {} failed, and the last binary in the output is {} in {}, so something is missing",
            shown(failed),
            binary.label,
            shown(file)
        );
        Err(self.problem(reason, &[]))
    }

    fn reason_after(&self, at: usize) -> Option<String> {
        let after = self.lines.get(at + 1..)?;
        let [blank, caused, reason, ..] = after else {
            return None;
        };
        let reason = reason.trim_start();
        if !blank.is_empty()
            || *caused != "Caused by:"
            || !reason.starts_with("process didn't exit successfully: `")
        {
            return None;
        }
        // Without the command, which holds a path.
        let (_, how) = reason.rsplit_once("` (")?;
        Some(shown(how.strip_suffix(')')?))
    }

    /// Cargo says at the current line, outside of any run, that a target failed. If no failed test explains
    /// that, something else went wrong, and it must not get lost.
    fn target_failed(&mut self, before: &'a str, options: &'a str) -> Result<(), Problem> {
        let output = self.lines[self.end.min(self.at)..self.at].iter().copied();
        let (output, lines_cut) = last_lines(output.chain([before]));
        let is_same_file = self.is_of_last(self.at)?;
        let how;
        (how, self.at) = self.how(self.at);
        let crash = |how: Option<String>, otherwise: &str, without_result| Crash {
            binary: None,
            rerun: None,
            how: how.unwrap_or_else(|| otherwise.into()),
            test: None,
            without_result,
            output,
            lines_cut,
        };
        let last = self.header.as_ref().map(|binary| binary.number);
        let new = &self.runs[self.judged..];
        let mut own = new.iter().filter(|run| run.number() == last);
        let is_explained = own.any(Run::is_bad);
        // Without headers, a crash can only belong to the run above if that is the only one.
        let is_known = last.is_some() || new.len() == 1;
        if self.header.as_ref().is_some_and(|binary| !binary.has_run) {
            let binary = self.begin()?;
            self.push_crash(binary, crash(how, "it failed without a result", None));
        } else if is_explained {
            // It can crash after its summary too.
            if how.is_some() && !is_known {
                self.push_crash(None, crash(how, "", None));
            } else if let (Some(_), Some(run)) = (&how, self.runs.last_mut()) {
                run.crash.get_or_insert_with(|| crash(how, "", Some(0)));
            }
        } else if self.header.is_some() && self.runs.len() > self.judged {
            if let Some(run) = self.runs.last_mut() {
                run.crash = Some(crash(how, "it failed after its tests", Some(0)));
            }
        } else {
            // With `-q`, this can be the binary above or one that wrote nothing.
            let otherwise = "it failed after its tests or without a result";
            self.push_crash(None, crash(how, otherwise, None));
        }
        self.judge(options, is_same_file)
    }

    fn push_crash(&mut self, binary: Option<Binary<'a>>, crash: Crash) {
        self.runs.push(Run {
            binary,
            rerun: None,
            counts: [0; 5],
            failed: Vec::new(),
            failures: Vec::new(),
            crash: Some(crash),
        });
    }

    /// Gives the options that cargo named to the runs they belong to.
    fn judge(&mut self, options: &'a str, is_same_file: bool) -> Result<(), Problem> {
        if let Some(run) = self.runs.last()
            && let Some(binary) = &run.binary
            && !binary.may_be(options, run.proof(is_same_file))
        {
            let reason = format!(
                "cargo says `{}` failed, and the last binary in the output is {}, so something is missing",
                shown(options),
                binary.label
            );
            return Err(self.problem(reason, &[]));
        }
        self.stopped_early = true;
        self.targets_failed.push(options);
        let rerun = is_target(options).then_some(options);
        let new = &mut self.runs[self.judged..];
        let last = new.last().and_then(|run| run.number());
        // Without headers, only what went wrong is known to belong to it, and only if that is one run.
        let is_known = last.is_some() || new.iter().filter(|run| run.is_bad()).count() == 1;
        for run in new {
            if is_known && run.number() == last && (last.is_some() || run.is_bad()) {
                run.rerun = rerun;
            }
        }
        self.judged = self.runs.len();
        Ok(())
    }

    /// Cargo's list of all targets that failed. Each of them should have been told before.
    fn check_list(&mut self, count: usize) {
        self.stopped_early = false;
        let targets = std::mem::take(&mut self.targets_failed);
        let mut missing = count.saturating_sub(targets.len());
        let mut told: HashMap<&str, usize> = HashMap::new();
        for options in targets {
            *told.entry(options).or_default() += 1;
        }
        self.at += 1;
        while let Some(options) = self
            .lines
            .get(self.at)
            .and_then(|line| line.strip_prefix("    `")?.strip_suffix('`'))
        {
            self.at += 1;
            match told.get_mut(options) {
                Some(n) if *n > 0 => *n -= 1,
                _ => {
                    missing = missing.saturating_sub(1);
                    self.push_unseen(is_target(options).then_some(options));
                }
            }
        }
        for _ in 0..missing.min(IN_FULL) {
            self.push_unseen(None);
        }
        // The number comes from the input.
        let more = missing.saturating_sub(IN_FULL);
        self.unseen_not_listed = self.unseen_not_listed.saturating_add(more);
        // What comes now belongs to another run of cargo.
        self.judged = self.runs.len();
    }

    fn push_unseen(&mut self, rerun: Option<&'a str>) {
        self.unseen += 1;
        if self.unseen > IN_FULL {
            self.unseen_not_listed = self.unseen_not_listed.saturating_add(1);
            return;
        }
        let how = "cargo lists it as failed, and nothing else in the output tells why";
        let crash = Crash {
            binary: None,
            rerun: None,
            how: how.into(),
            test: None,
            without_result: None,
            output: Vec::new(),
            lines_cut: 0,
        };
        self.push_crash(None, crash);
        if let Some(run) = self.runs.last_mut() {
            run.rerun = rerun;
        }
    }

    /// Lines of cargo and rustc outside of any run. Goes on to the first line that was not used.
    fn other(&mut self, line: &'a str) -> Result<(), Problem> {
        if is_nextest(line) {
            return Err(
                "this looks like the output of `cargo nextest`, which it does not read".into(),
            );
        }
        if let Some((name, result)) = result_of(line) {
            let failed = if result == "FAILED" { &[name][..] } else { &[] };
            let reason = "the result of a test stands outside of any run, so something is missing";
            return Err(self.problem(reason.into(), failed));
        }
        if let Some((name, "FAILED")) = result_behind_noise(line) {
            let reason =
                "a line outside of any run tells that a test failed, so something is missing";
            return Err(self.problem(reason.into(), &[name]));
        }
        if let Some(count) = targets_failed(line) {
            self.check_list(count);
            return Ok(());
        }
        let start = self.at;
        self.at += 1;
        self.is_listed |= is_list(line);
        if line.starts_with("  ") {
            self.is_built |= line.trim_start().starts_with("Finished ");
        } else if let Some(rest) = line.strip_prefix("error: could not compile ") {
            let target = rest.split(" due to ").next().unwrap_or(rest);
            self.not_compiled.push(shown(&target.replace('`', "")));
        } else if let Some(rest) =
            line.strip_prefix("error: failed to run custom build command for `")
        {
            // The path of the package follows its name and version.
            let target = rest.split(" (").next().unwrap_or(rest);
            let target = target.trim_end_matches('`');
            self.not_compiled
                .push(format!("{} (build script)", shown(target)));
            let is_part =
                |line: &&str| line.is_empty() || line.starts_with("  ") || *line == "Caused by:";
            self.at += self.lines[self.at..]
                .iter()
                .take_while(|line| is_part(line))
                .count();
            let mut lines = self.lines[start..self.at].iter();
            let mut message = vec!["the build script failed"];
            if lines.by_ref().any(|line| line.trim() == "--- stderr") {
                message.extend(
                    lines
                        .map(|line| line.trim())
                        .filter(|line| !line.is_empty() && !is_advice(line)),
                );
            }
            let message = Message::of(&message, MESSAGE_LINES);
            self.errors.push(CompileError {
                code: None,
                message,
                label: None,
                place: None,
            });
        } else if line.starts_with("error") {
            self.errors.extend(compile_error(&self.lines[start..]));
            self.unknown_error.get_or_insert(line);
        }
        Ok(())
    }

    /// Reads one run, from `running N tests` to its summary or to where cargo says that it crashed.
    fn run(&mut self, tests: u64) -> Result<(), Problem> {
        let start = self.at + 1;
        let binary = self.begin()?;
        let mut failed: Vec<&'a str> = Vec::new();
        // Those that are told in a line with something else in it, and such a line without a name. A summary
        // corrects both, so they only count if there is none.
        let mut mixed: Vec<&'a str> = Vec::new();
        let mut unnamed = None;
        // The last test that began without a result in the same line.
        let mut open = None;
        let mut slow = BTreeSet::new();
        let (mut passed, mut ignored) = (0, 0);
        // Where the last result ended, and whether something between the results may hide one.
        let mut results_end = start;
        let (mut has_noise, mut is_unsure) = (false, false);
        // Whether each test has a line of its own. With `-q`, a result is only a dot, and any text can hide one.
        let mut has_lines = false;
        // Where libtest repeats what the tests printed. Any line there can be one of a test, also a summary. A
        // test can also write such a heading itself. So it only counts after a failure, or if all tests have a
        // result, because a test that still writes has none.
        let mut sections = None;
        let mut is_repeating = false;
        for at in start..self.lines.len() {
            let line = self.lines[at];
            if line.is_empty() {
                continue;
            }
            if matches!(line, "failures:" | "successes:") && !is_repeating {
                sections = Some(at);
                let is_complete = passed + ignored + failed.len() as u64 == tests;
                let has_failure = !failed.is_empty() || !mixed.is_empty() || unnamed.is_some();
                is_repeating = has_failure || (is_complete && line == "successes:");
                continue;
            }
            let content = Line::of(line);
            if let Line::Summary(summary) = &content
                && summary.is_of(tests)
            {
                if summary.is_ok && failed.is_empty() {
                    self.finish(binary, *summary, Vec::new(), Vec::new(), at);
                    return Ok(());
                }
                let from = sections.unwrap_or(start);
                if !summary.is_ok
                    && !(is_repeating && failed.is_empty() && mixed.is_empty() && unnamed.is_none())
                    && let Some((names, ended)) = self.names(from, at, summary, &failed)
                {
                    let list = at - 2 - names.len();
                    let failures = self.failures(&names, &ended, start..from, from..list);
                    self.finish(binary, *summary, names, failures, at);
                    return Ok(());
                }
            }
            let target = target_failed(line);
            let is_next = matches!(content, Line::Header(..) | Line::Running(_))
                || targets_failed(line).is_some()
                || (self.is_built && command_of(line).is_some());
            if is_repeating {
                // Either a test printed that, or the binary ended here. Then what follows is not of this one.
                if is_next || target.is_some() {
                    let reason = format!(
                        "below the results of {} stands a line of cargo or libtest, from a test or because the binary ended there. So it cannot tell what belongs to this binary: {}",
                        self.label(),
                        shown(line)
                    );
                    return Err(self.problem(reason, &failed));
                }
                continue;
            }
            if is_next {
                failed.extend(mixed);
                return Err(self.unfinished(&slow, &failed));
            }
            let mut is_result = true;
            if let Some((before, options)) = target {
                let is_same_file = self.is_of_last(at)?;
                // The process can also end right after a result.
                let told = result_of(before).or_else(|| result_behind_noise(before));
                match told {
                    Some((name, "FAILED")) => mixed.push(name),
                    Some((_, "ok")) => passed += 1,
                    Some(_) => ignored += 1,
                    None if may_tell_of_failure(before) => unnamed = Some(line),
                    None => {}
                }
                if let Some(line) = unnamed {
                    let reason = format!(
                        "{} crashed, and before that a line tells of a failure without naming the test: {}",
                        self.label(),
                        shown(line)
                    );
                    return Err(self.problem(reason, &[failed, mixed].concat()));
                }
                let mut known: HashSet<&str> = failed.iter().copied().collect();
                failed.extend(mixed.into_iter().filter(|name| known.insert(*name)));
                let before = if told.is_some() { "" } else { before };
                let tail = progress(before);
                if let Some((good, left_out)) = tail {
                    is_unsure |= has_noise;
                    (passed, ignored) = (passed + good, ignored + left_out);
                    results_end = at;
                }
                let noise = &self.lines[results_end..at];
                let mut begun = noise.iter().copied().chain([before]).filter_map(started);
                let begun_first = begun.next();
                let is_text = !before.is_empty() && tail.is_none();
                is_unsure |= !has_lines && begun_first.is_none() && (has_noise || is_text);
                // More than one line without a result: one of them got mixed with something else.
                is_unsure |= begun.next().is_some();
                // Only one test may have been able to run, because with several threads the name and the result
                // of a test that ended are written one after the other, and another test can end the process in
                // between. Rust names a thread whose stack is full, but a test can give any name to a thread of
                // its own.
                let is_alone = tests == 1
                    || self
                        .command_after(at)
                        .is_some_and(|command| is_one_thread(program_of(command).1));
                let thread = noise.iter().find_map(|line| overflowed(line));
                let is_begun = |name: &&str| {
                    slow.contains(name)
                        || noise
                            .iter()
                            .filter_map(|line| started(line))
                            .any(|begun| begun == *name)
                };
                let test = begun_first.filter(|_| is_alone);
                let test = test.or(thread.filter(|name| !is_alone && is_begun(name)));
                let seen = passed + ignored + failed.len() as u64;
                let missing = tests.checked_sub(seen).filter(|_| !is_unsure);
                // Without what is only the beginning of a line of libtest.
                let is_text = |line: &&str| {
                    progress(line).is_none()
                        && started(line).is_none_or(|name| line.len() > name.len() + 10)
                };
                let noise = noise.iter().copied().chain([before]).filter(is_text);
                let (output, lines_cut) = last_lines(noise);
                let (how, next) = self.how(at);
                let mut how = how.unwrap_or_else(|| "it ended without a summary".into());
                if let Some(thread) = thread.filter(|thread| test != Some(thread)) {
                    how += &format!(", after the stack of the thread {} was full", shown(thread));
                }
                let crash = Crash {
                    binary: None,
                    rerun: None,
                    how,
                    test: test.map(shown),
                    without_result: missing,
                    output,
                    lines_cut,
                };
                let mut failures = self.failures(&failed, &failed, start..at, at..at);
                for failure in &mut failures {
                    failure.reason_lost = failure.causes.is_empty();
                }
                self.runs.push(Run {
                    binary,
                    rerun: None,
                    counts: [passed, failed.len() as u64, ignored, 0, 0],
                    failed,
                    failures,
                    crash: Some(crash),
                });
                self.judge(options, is_same_file)?;
                self.at = next;
                return Ok(());
            } else if let Some((name, result)) = result_of(line)
                .filter(|_| is_clean(line))
                .or_else(|| result_behind_noise(line))
            {
                slow.remove(name);
                open = None;
                has_lines |= !line.ends_with(" --- FAILED");
                // A dot of `-q` can be in what stands before it.
                is_unsure |= !is_clean(line) && !has_lines;
                match result {
                    "ok" => passed += 1,
                    "ignored" => ignored += 1,
                    _ if is_clean(line) => failed.push(name),
                    _ => mixed.push(name),
                }
            } else if let Some(name) = open.filter(|_| line == "FAILED") {
                // With one thread, what the test wrote stands between its name and its result.
                open = None;
                mixed.push(name);
            } else if open.is_some() && line == "ok" {
                // It can also be a word of the test.
                open = None;
                passed += 1;
                is_unsure = true;
            } else if let Some(name) = started(line).filter(|_| line.ends_with("FAILED")) {
                open = None;
                mixed.push(name);
            } else if let Some((good, left_out)) = progress(line) {
                (passed, ignored) = (passed + good, ignored + left_out);
            } else if let Some(name) = line
                .strip_prefix("test ")
                .and_then(|rest| rest.strip_suffix(" has been running for over 60 seconds"))
            {
                slow.insert(name);
            } else {
                is_result = false;
                has_noise |= !line.is_empty();
                open = started(line).or(open);
                if may_tell_of_failure(line) {
                    unnamed.get_or_insert(line);
                }
            }
            if is_result {
                is_unsure |= has_noise;
                has_noise = false;
                results_end = at + 1;
            }
        }
        failed.extend(mixed);
        Err(self.unfinished(&slow, &failed))
    }

    /// The names in the list above a summary, and those of them that were seen to fail, in the order in which
    /// they ended. Only if there are as many as the summary says, none of them twice, and each that was seen.
    fn names(
        &self,
        from: usize,
        summary_at: usize,
        summary: &Summary,
        failed: &[&'a str],
    ) -> Option<(Vec<&'a str>, Vec<&'a str>)> {
        let list = self.list_before(from, summary_at)?;
        let names = self.lines[list + 1..summary_at - 1].iter();
        let names: Vec<&str> = names.map(|line| &line[4..]).collect();
        if names.len() as u64 != summary.counts[1] || names.len() < failed.len() {
            return None;
        }
        let known: HashSet<&str> = names.iter().copied().collect();
        if known.len() != names.len() {
            return None;
        }
        let ended = failed
            .iter()
            .map(|reported| listed(reported).find(|name| known.contains(name)));
        let ended = ended.collect::<Option<Vec<_>>>()?;
        Some((names, ended))
    }

    fn unfinished(&self, slow: &BTreeSet<&str>, failed: &[&str]) -> Problem {
        let mut reason = format!(
            "{} has no summary that fits its tests and failures, so the output was cut off, the binary ended early or something else is mixed in",
            self.label()
        );
        if !slow.is_empty() {
            let names: Vec<_> = slow.iter().take(IN_FULL).map(|name| shown(name)).collect();
            reason += &format!(". Still running after 60 seconds: {}", names.join(", "));
        }
        self.problem(reason, failed)
    }

    fn finish(
        &mut self,
        binary: Option<Binary<'a>>,
        summary: Summary,
        failed: Vec<&'a str>,
        failures: Vec<Failure>,
        at: usize,
    ) {
        self.runs.push(Run {
            binary,
            rerun: None,
            counts: summary.counts,
            failed,
            failures,
            crash: None,
        });
        self.at = at + 1;
    }

    /// The line `failures:` above the list of names that ends right before this summary.
    fn list_before(&self, from: usize, summary: usize) -> Option<usize> {
        let end = summary
            .checked_sub(1)
            .filter(|end| self.lines[*end].is_empty())?;
        let list = (from..end)
            .rev()
            .find(|at| !self.lines[*at].starts_with("    "))?;
        (self.lines[list] == "failures:").then_some(list)
    }

    /// What is known of the first of these tests, as many as there is room for. `ended` holds the names in the order of their sections, as far
    /// as it is known. None of them is ever left out, whatever the sections hold.
    fn failures(
        &mut self,
        names: &[&'a str],
        ended: &[&'a str],
        before: Range<usize>,
        sections: Range<usize>,
    ) -> Vec<Failure> {
        let mut place = HashMap::new();
        for name in ended.iter().chain(names) {
            let next = place.len();
            place.entry(*name).or_insert(next);
        }
        let in_order = ended.iter().collect::<HashSet<_>>().len();
        let headers: Vec<(usize, usize)> = sections
            .clone()
            .filter_map(|at| {
                let name = self.lines[at]
                    .strip_prefix("---- ")?
                    .strip_suffix(" stdout ----")?;
                Some((at, *place.get(name)?))
            })
            .collect();
        let mut last = vec![0; place.len()];
        for (at, test) in &headers {
            last[*test] = *at;
        }
        // A test can print the header of another one. Those that ended before that one come first.
        let mut starts = vec![None; place.len()];
        let mut accepted = Vec::new();
        let mut next = 0;
        for (at, test) in headers {
            if starts[test].is_some() || (test < in_order && test < next) {
                continue;
            }
            if test < in_order {
                // Those without another header have none to wait for.
                while next < test && last[next] < at {
                    next += 1;
                }
                if next < test {
                    continue;
                }
                next = test + 1;
            }
            starts[test] = Some(accepted.len());
            accepted.push(at);
        }
        let mut inline: Option<HashMap<&str, Vec<&str>>> = None;
        let mut failures = Vec::new();
        for name in names.iter().take(self.room) {
            let section = starts[place[name]].map(|n| {
                let end = accepted.get(n + 1).copied().unwrap_or(sections.end);
                &self.lines[accepted[n] + 1..end]
            });
            let mut parts = Parts::of(section.unwrap_or_default(), name);
            if parts.causes.is_empty() {
                // With `--nocapture`, a panic stands where it happened.
                let inline =
                    inline.get_or_insert_with(|| panics_among(&self.lines[before.clone()]));
                let inline = Parts::of(&inline.remove(name).unwrap_or_default(), name);
                parts.causes = inline.causes;
                parts.skipped += inline.skipped;
            }
            failures.push(parts.within_limits(name));
        }
        self.room -= failures.len();
        failures
    }

    fn report(self) -> Result<Report, Problem> {
        let has_errors = !self.not_compiled.is_empty();
        if self.runs.is_empty() && !has_errors {
            if self.is_listed {
                return Err(LISTED.into());
            }
            if self
                .lines
                .iter()
                .any(|line| line.starts_with("  Executable "))
            {
                return Err(BUILT.into());
            }
            let mut reason = String::from(
                "this is no output of `cargo test` that it knows: neither a summary nor a target that did not compile. It is none of `pytest` either",
            );
            if let Some(line) = self.unknown_error {
                reason += &format!(". It says: {}", shown(line));
            }
            return Err(reason.as_str().into());
        }
        let mut report = Report {
            v: 1,
            skill: "test-failures",
            format: Format::Cargo,
            binaries: self.binaries,
            doctests: self.doctests,
            stopped_early: self.stopped_early,
            ..Report::default()
        };
        let has_run = !self.runs.is_empty();
        for run in self.runs {
            let [passed, failed, ignored, measured, filtered_out] = run.counts;
            // The numbers come from the input.
            report.passed = report.passed.saturating_add(passed);
            report.failed = report.failed.saturating_add(failed);
            report.ignored = report.ignored.saturating_add(ignored);
            report.measured = report.measured.saturating_add(measured);
            report.filtered_out = report.filtered_out.saturating_add(filtered_out);
            let binary = || run.binary.as_ref().map(|binary| binary.label.to_string());
            let rerun = || run.rerun.map(str::to_owned);
            let mut others = run.failed.iter().skip(run.failures.len());
            for mut failure in run.failures {
                failure.name.binary = binary();
                failure.name.rerun = rerun();
                report.failures.push(failure);
            }
            let room = NAMED - report.more_failures.len();
            report
                .more_failures
                .extend(others.by_ref().take(room).map(|name| Name {
                    name: shown(name),
                    binary: binary(),
                    rerun: rerun(),
                    phase: None,
                }));
            report.failures_not_listed = report.failures_not_listed.saturating_add(others.count());
            if let Some(crash) = run.crash {
                if report.crashed.len() < IN_FULL {
                    report.crashed.push(Crash {
                        binary: binary(),
                        rerun: rerun(),
                        ..crash
                    });
                } else {
                    report.crashed_not_listed = report.crashed_not_listed.saturating_add(1);
                }
            }
        }
        let more = report.crashed_not_listed;
        report.crashed_not_listed = more.saturating_add(self.unseen_not_listed);
        if has_errors {
            // A crate is compiled once for itself and once for its tests. Cargo does both at the same time, in
            // any order.
            let targets: BTreeSet<_> = self.not_compiled.iter().collect();
            report.not_compiled_not_listed = targets.len().saturating_sub(IN_FULL);
            report.not_compiled = targets.into_iter().take(IN_FULL).cloned().collect();
            let mut seen = HashSet::new();
            let mut errors = self.errors.iter().filter(|error| seen.insert(*error));
            report.errors = errors.by_ref().take(IN_FULL).cloned().collect();
            report.errors_not_listed = errors.count();
        }
        report.result = if has_errors && !has_run {
            Outcome::NotCompiled
        } else if has_errors || report.failed > 0 || !report.crashed.is_empty() {
            Outcome::Failed
        } else {
            Outcome::Passed
        };
        Ok(report)
    }
}

/// The error of rustc that starts with the first of these lines.
fn compile_error(lines: &[&str]) -> Option<CompileError> {
    let (head, message) = lines.first()?.split_once(": ")?;
    let code = match head.strip_prefix("error")? {
        "" => None,
        code => Some(code.strip_prefix('[')?.strip_suffix(']')?),
    };
    if message.starts_with("aborting due to ") {
        return None;
    }
    Some(CompileError {
        code: code.map(shown),
        message: Message::of(&[message], 1),
        label: if message.starts_with("linking with ") {
            not_found(lines)
        } else {
            label_below(lines).map(Cut::of)
        },
        place: place_below(lines).map(shown),
    })
}

/// The lines of the error that starts with the first of these, without that one.
fn block<'a, 'b>(lines: &'b [&'a str]) -> impl Iterator<Item = &'a str> + use<'a, 'b> {
    let rest = lines[1..].iter().copied();
    rest.take_while(|line| !line.is_empty() && !line.starts_with("error"))
}

/// The place that rustc names below the first of these lines.
fn place_below<'a>(lines: &[&'a str]) -> Option<&'a str> {
    block(lines).find_map(|line| line.trim_start().strip_prefix("--> "))
}

/// What rustc writes behind the `^^^` that mark the place.
fn label_below<'a>(lines: &[&'a str]) -> Option<&'a str> {
    block(lines).find_map(|line| {
        let (_, marks) = line.split_once('|')?;
        let start = marks.find('^')?;
        // Nothing but marks may stand before it, or it is a line of code.
        let is_mark = |c: char| " -_|".contains(c);
        let label = marks[start..].trim_start_matches('^');
        // With more marks behind it, the label is somewhere below them.
        let is_label =
            marks[..start].chars().all(is_mark) && !label.trim_start().starts_with(['-', '^', '_']);
        Some(label.trim()).filter(|label| is_label && !label.is_empty())
    })
}

/// What a linker did not find: symbols in the words of ld on macOS, GNU ld and lld, or else a library.
fn not_found(lines: &[&str]) -> Option<Cut> {
    let symbols = block(lines).filter_map(|line| {
        if let Some(symbol) = line.trim().strip_suffix("\", referenced from:") {
            return symbol.strip_prefix('"');
        }
        let (_, symbol) = line
            .split_once("undefined reference to `")
            .or_else(|| line.split_once("undefined symbol: "))?;
        Some(symbol.trim_end_matches('\''))
    });
    let symbols: BTreeSet<_> = symbols.collect();
    if symbols.is_empty() {
        let is_library = |line: &&str| {
            line.contains("ld")
                && ["library '", "cannot find -l", "unable to find library"]
                    .iter()
                    .any(|text| line.contains(text))
        };
        return block(lines)
            .find(is_library)
            .map(|line| Cut::of(line.trim()));
    }
    let names: Vec<_> = symbols.iter().take(CAUSES).copied().collect();
    let more = match symbols.len() - names.len() {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Some(Cut::of(&format!("undefined: {}{more}", names.join(", "))))
}

/// The thread in the line that Rust writes when a stack is full. libtest gives the name of a test to its thread.
fn overflowed(line: &str) -> Option<&str> {
    let (thread, rest) = line.strip_prefix("thread '")?.split_once('\'')?;
    (rest.ends_with(" has overflowed its stack") && !matches!(thread, "main" | "<unknown>"))
        .then_some(thread)
}

/// The last of these lines without the empty ones, and how many come before them.
fn last_lines<'a>(lines: impl Iterator<Item = &'a str>) -> (Vec<Cut>, usize) {
    let lines = lines.filter(|line| !line.trim().is_empty() && !is_advice(line));
    let lines: Vec<_> = lines.collect();
    let from = lines.len().saturating_sub(OUTPUT_LINES);
    (
        lines[from..].iter().map(|line| Cut::of(line)).collect(),
        from,
    )
}

/// The hint that libtest gives with the first panic of a process.
fn is_advice(line: &str) -> bool {
    line.starts_with("note: run with `RUST_BACKTRACE=")
}

/// The thread and the place in the first line of a panic.
fn panic_of(line: &str) -> Option<(&str, &str)> {
    let (thread, place) = line
        .strip_prefix("thread '")?
        .rsplit_once(" panicked at ")?;
    let place = place.strip_suffix(':')?;
    // Newer versions name the number of the thread too.
    let thread = match thread.rsplit_once(" (") {
        Some((name, id)) if id.trim_end_matches(')').parse::<u64>().is_ok() => name,
        _ => thread,
    };
    Some((thread.strip_suffix('\'')?, place))
}

/// Whether this place is in the file into which rustdoc puts the doctests of an edition together, such as
/// `/tmp/rustdoctestZOLFS0/doctest_bundle_2024.rs:6:1`. The file is gone when they have run.
fn is_bundle(place: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let mut parts = place.rsplitn(3, ':');
    let is_place = parts.by_ref().take(2).all(is_number);
    let mut folders = parts.next().unwrap_or_default().rsplit(['/', '\\']);
    let edition = folders
        .next()
        .and_then(|file| file.strip_prefix("doctest_bundle_")?.strip_suffix(".rs"));
    let is_temporary = |folder: &str| folder.starts_with("rustdoctest");
    // It is in a folder of the system, and never right at the start of a path.
    is_place
        && edition.is_some_and(is_number)
        && folders.next().is_some_and(is_temporary)
        && folders.next().is_some()
}

/// One thing that went wrong, with all of its lines.
#[derive(Default)]
struct Block<'a> {
    place: Option<&'a str>,
    thread: Option<&'a str>,
    message: Vec<&'a str>,
}

/// Whether libtest wrote the start of a line, as it does when a test begins or ends: `test a::b ... ` and
/// whatever follows, or the notice after 60 seconds. A message can begin with `test ` too.
fn is_of_libtest(line: &str) -> bool {
    let slow = line.strip_prefix("test ");
    let slow = slow.and_then(|rest| rest.strip_suffix(" has been running for over 60 seconds"));
    // A line that was cut or trimmed has no space at the end.
    slow.or_else(|| started(line)).is_some_and(gates::is_name)
}

/// The lines of the panics among the results of a run, by the name of their thread. That is the name of the
/// test. Nothing tells where a message ends, so all that comes before the next line of libtest is part of it.
fn panics_among<'a>(lines: &[&'a str]) -> HashMap<&'a str, Vec<&'a str>> {
    let mut panics: HashMap<_, Vec<_>> = HashMap::new();
    let mut thread = None;
    for line in lines.iter().copied() {
        if let Some((name, _)) = panic_of(line) {
            thread = Some(name);
        } else if is_advice(line) || is_of_libtest(line) || matches!(line, "ok" | "FAILED") {
            thread = None;
        }
        if let Some(thread) = thread {
            panics.entry(thread).or_default().push(line);
        }
    }
    panics
}

/// The section of a test, taken apart.
#[derive(Default)]
struct Parts<'a> {
    causes: Vec<Block<'a>>,
    output: Vec<&'a str>,
    /// Lines of backtraces.
    skipped: usize,
}

impl<'a> Parts<'a> {
    fn of(section: &[&'a str], name: &str) -> Self {
        let mut parts = Self::default();
        let mut lines = trimmed(section);
        if let Some(("Couldn't compile the test.", rest)) =
            lines.split_last().map(|(last, rest)| (*last, rest))
        {
            parts.doctest_errors(rest);
            return parts;
        }
        let is_doctest = lines
            .first()
            .is_some_and(|line| line.starts_with("Test executable failed ("));
        let reason = lines.first().copied().filter(|_| is_doctest);
        if is_doctest {
            lines = &lines[1..];
        }
        let mut is_backtrace = false;
        for line in lines.iter().copied() {
            if is_backtrace {
                let frame = line.trim_start();
                let is_frame = frame.starts_with("at ")
                    || frame
                        .split_once(": ")
                        .is_some_and(|(n, _)| n.parse::<u32>().is_ok());
                is_backtrace = is_frame && line.starts_with(' ');
                if is_backtrace || line.starts_with("note: Some details are omitted") {
                    parts.skipped += 1;
                    continue;
                }
            }
            if line == "stack backtrace:" {
                is_backtrace = true;
                parts.skipped += 1;
            } else if let Some((thread, place)) = panic_of(line) {
                let is_own = thread == name || (is_doctest && thread == "main");
                let is_kept = !(is_doctest && is_bundle(place));
                parts.causes.push(Block {
                    place: is_kept.then_some(place),
                    thread: (!is_own).then_some(thread),
                    message: Vec::new(),
                });
            } else if is_advice(line) || (is_doctest && matches!(line, "stderr:" | "stdout:")) {
            } else if let Some(cause) = parts.causes.last_mut() {
                cause.message.push(line);
            } else {
                parts.output.push(line);
            }
        }
        if parts.causes.is_empty() {
            parts.end_without_panic();
        }
        if let (Some(reason), true) = (reason, parts.causes.is_empty()) {
            // Nothing else tells why, such as a signal.
            parts.causes.push(Block {
                message: vec![reason],
                ..Block::default()
            });
        }
        parts
    }

    /// A test can also fail because it did not panic, or because it returned an error.
    fn end_without_panic(&mut self) {
        let last = trimmed(&self.output).last().copied().unwrap_or_default();
        if let Some(place) = last.strip_prefix("note: test did not panic as expected at ") {
            self.causes.push(Block {
                place: Some(place),
                thread: None,
                message: vec!["test did not panic as expected"],
            });
            let end = self.output.iter().rposition(|line| *line == last);
            self.output.truncate(end.unwrap_or_default());
        } else if let Some(at) = self
            .output
            .iter()
            .rposition(|line| line.starts_with("Error: "))
        {
            let message = self.output.split_off(at);
            self.causes.push(Block {
                message,
                ..Block::default()
            });
        }
    }

    /// The errors of a doctest that did not compile. Its code and the help stay as output.
    fn doctest_errors(&mut self, lines: &[&'a str]) {
        for (at, line) in lines.iter().enumerate() {
            if compile_error(&lines[at..]).is_some() {
                self.causes.push(Block {
                    place: place_below(&lines[at..]),
                    thread: None,
                    message: vec![line],
                });
            } else if !line.starts_with("error: aborting due to ")
                && !line.starts_with("For more information about ")
                && !line.trim_start().starts_with("--> ")
            {
                self.output.push(line);
            }
        }
    }

    fn within_limits(mut self, name: &str) -> Failure {
        let mut lines_cut = self.skipped;
        if self.causes.len() > CAUSES {
            // The first ones say how it began, and the last one ended the test.
            let more = self.causes.drain(CAUSES - 1..self.causes.len() - 1);
            lines_cut += more
                .map(|cause| 1 + trimmed(&cause.message).len())
                .sum::<usize>();
        }
        let mut left = MESSAGE_LINES;
        let count = self.causes.len();
        let mut causes = Vec::new();
        for (i, cause) in self.causes.iter().enumerate() {
            let limit = share_of(left, MESSAGE_LINES, count, i);
            let message = Message::of(trimmed(&cause.message), limit);
            left = left.saturating_sub(message.lines().len());
            lines_cut += message.left_out;
            causes.push(Cause {
                place: cause.place.map(shown),
                thread: cause.thread.map(shown),
                message,
            });
        }
        let output = trimmed(&self.output);
        let from = output.len().saturating_sub(OUTPUT_LINES);
        lines_cut += from;
        let output: Vec<_> = output[from..].iter().map(|line| Cut::of(line)).collect();
        let messages = causes.iter().map(|cause| &cause.message);
        let messages = messages.flat_map(|message| message.start.iter().chain(&message.end));
        let characters_cut = messages.chain(&output).map(|line| line.more).sum();
        Failure {
            name: Name {
                name: shown(name),
                binary: None,
                rerun: None,
                phase: None,
            },
            causes,
            output,
            reason_lost: false,
            lines_cut,
            characters_cut,
        }
    }
}

fn trimmed<'a, 'b>(lines: &'b [&'a str]) -> &'b [&'a str] {
    let is_text = |line: &&str| !line.trim().is_empty();
    let Some(from) = lines.iter().position(is_text) else {
        return &[];
    };
    let to = lines.iter().rposition(is_text).unwrap_or(from);
    &lines[from..=to]
}

impl Report {
    /// Whether the tests ran and none failed.
    pub fn is_good(&self) -> bool {
        self.result == Outcome::Passed
    }
}

/// What only a recipe asks, and Windows refuses those.
#[cfg(unix)]
impl Report {
    /// The tests were run by this command, and not by somebody who can take away a pipe.
    pub fn set_command(&mut self, command: &[String]) {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "_-./:@+=,".contains(c);
        let file = |word: &String| word.rsplit('/').next().unwrap_or_default().to_owned();
        let end = match self.format {
            Format::Pytest => command
                .iter()
                .position(|word| matches!(file(word).as_str(), "pytest" | "py.test")),
            Format::Cargo => command
                .iter()
                .position(|word| file(word) == "cargo")
                .and_then(|at| {
                    let test = command[at..]
                        .iter()
                        .position(|word| word == "test" || word == "t");
                    test.map(|n| at + n)
                }),
        };
        let words = end.map(|end| &command[..=end]);
        let words = words.filter(|words| words.iter().all(|word| word.chars().all(is_plain)));
        let start = words.map(|words| words.join(" "));
        self.runner = Runner::Recipe(start.filter(|start| start.len() <= 100));
    }

    /// What this exit code of the program means, if that cannot be so when something failed.
    pub fn is_contradicted_by(&self, code: i32) -> Option<&'static str> {
        match (self.format, self.result, code) {
            (Format::Pytest, Outcome::Failed, 4) => Some("pytest did not understand its arguments"),
            (Format::Pytest, Outcome::Failed, 5) => Some("pytest found no test"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
