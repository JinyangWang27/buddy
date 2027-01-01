//! The skill `test-failures`: what the output of `cargo test` or `pytest` says about the tests that failed. Each of the
//! two has a grammar and gates of its own, in `cargo` and in `pytest`. Both give the same kind of report.
//!
//! Everything here is a pure function of that output. It comes from the code under test, so nothing in it is
//! trusted: it is only shown, cleaned and within limits, and never decides anything outside this report. The
//! text these programs write is not a stable interface. So whatever does not add up is an error.
//!
//! One rule stands above all others: never say that a run passed if the program said that something failed, and
//! refuse if that cannot be told.

use std::borrow::Cow;
use std::fmt;

use serde::{Serialize, Serializer};

use crate::base::text::clean;

mod answer;
mod cargo;
mod parts;
mod pytest;

use cargo::is_sign_of_cargo;

/// Failures, crashes, compiler errors and targets that did not compile, each told in full up to this many.
const IN_FULL: usize = 20;
/// Of the rest, this many are named.
const NAMED: usize = 200;
/// Lines of all messages of one failure, and of what else its test printed.
const MESSAGE_LINES: usize = 20;
const OUTPUT_LINES: usize = 10;
/// Panics of one failure, the last one included.
const CAUSES: usize = 3;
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

/// Reads the output of one or several runs of `cargo test`, or of one of `pytest`.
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
    cargo::read(&text)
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
