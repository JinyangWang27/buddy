//! The skill `test-failures`: what the output of `cargo test` says about the tests that failed.
//!
//! Everything here is a pure function of that output. It comes from the code under test, so nothing in it is
//! trusted: it is only shown, cleaned and within limits, and never decides anything outside this report. The
//! text format of libtest is not a stable interface. So whatever does not add up is an error, and never a run
//! without failures.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::Serialize;

use crate::events::clean;

/// Failures and compiler errors that are told in full.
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
    format: &'static str,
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
    not_compiled: Vec<String>,
    errors: Vec<CompileError>,
    errors_not_listed: usize,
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
    output: Vec<String>,
    lines_cut: usize,
    characters_cut: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Name {
    name: String,
    binary: Option<String>,
    /// The options with which cargo runs only this binary, as it said itself.
    rerun: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Cause {
    place: Option<String>,
    /// Only if it is not the thread of the test.
    thread: Option<String>,
    message: String,
}

#[derive(Debug, PartialEq, Serialize)]
struct Crash {
    binary: Option<String>,
    rerun: Option<String>,
    how: String,
    /// The test that was running, if the output tells.
    test: Option<String>,
    without_result: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
struct CompileError {
    code: Option<String>,
    message: String,
    place: Option<String>,
}

/// Why there is no report.
#[derive(Debug, PartialEq)]
pub struct Problem {
    reason: String,
    /// Tests that had failed before that.
    failed: Vec<String>,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)?;
        if self.failed.is_empty() {
            return Ok(());
        }
        let names: Vec<_> = self.failed.iter().take(IN_FULL).map(|n| shown(n)).collect();
        write!(
            f,
            ". {} had failed by then: ",
            counted(self.failed.len(), "test")
        )?;
        f.write_str(&names.join(", "))?;
        match self.failed.len() - names.len() {
            0 => Ok(()),
            more => write!(f, " and {more} more"),
        }
    }
}

impl From<&str> for Problem {
    fn from(reason: &str) -> Self {
        Self {
            reason: reason.into(),
            failed: Vec::new(),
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
    cut(text, &mut 0)
}

fn cut(text: &str, characters_cut: &mut usize) -> String {
    match text.char_indices().nth(LINE) {
        None => cleaned(text),
        Some((end, _)) => {
            let more = text[end..].chars().count();
            *characters_cut += more;
            format!("{}… ({more} more characters)", cleaned(&text[..end]))
        }
    }
}

/// Takes out the colors that cargo, rustc and libtest use. Any other escape sequence stays, and is cleaned
/// later.
fn without_colors(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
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
    plain + rest
}

/// What cargo or libtest says in one line.
enum Line<'a> {
    /// The binary that runs next, and whether these are doctests.
    Header(String, bool),
    /// `running 3 tests`
    Running(u64),
    Summary(Summary),
    /// A target failed, with the options that run it again.
    TargetFailed(Option<&'a str>),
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
                    return Some(Self::Header(format!("doctests of {name}"), true));
                }
                let (what, path) = line.strip_prefix("Running ")?.rsplit_once(" (")?;
                let file = path.strip_suffix(')')?.rsplit(['/', '\\']).next()?;
                let file = file.strip_suffix(".exe").unwrap_or(file);
                let name = file.rsplit_once('-').map_or(file, |(name, _)| name);
                return Some(Self::Header(format!("{what} ({name})"), false));
            }
            target_failed(line)
                .filter(|(before, _)| before.is_empty())
                .map(|(_, rerun)| Self::TargetFailed(rerun))
        };
        read().unwrap_or(Self::Other)
    }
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

/// Finds the line of cargo about a target that failed. It can follow the name of the test that was running.
fn target_failed(line: &str) -> Option<(&str, Option<&str>)> {
    let marks = [
        "error: test failed, to rerun pass `",
        "error: doctest failed, to rerun pass `",
    ];
    let (at, mark) = marks
        .iter()
        .find_map(|mark| Some((line.find(mark)?, mark)))?;
    let options = line[at + mark.len()..].strip_suffix('`')?;
    Some((
        &line[..at],
        Some(options).filter(|options| is_target(options)),
    ))
}

/// Whether these are options of cargo that only choose a target. Someone may copy them into a shell.
fn is_target(options: &str) -> bool {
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

/// What is said about a test in the list of failures, given its name in the line of its result.
fn is_same(listed: &str, reported: &str) -> bool {
    let rest = reported.strip_prefix(listed);
    rest.is_some_and(|rest| {
        matches!(
            rest,
            "" | " - should panic" | " - compile" | " - compile fail"
        )
    })
}

#[derive(Clone)]
struct Binary {
    label: String,
    is_doc: bool,
    has_run: bool,
}

/// One `running N tests` with all that follows from it.
struct Run {
    binary: Option<Binary>,
    rerun: Option<String>,
    counts: [u64; 5],
    failures: Vec<Failure>,
    crash: Option<Crash>,
}

struct Parser<'a> {
    lines: Vec<&'a str>,
    at: usize,
    header: Option<Binary>,
    runs: Vec<Run>,
    binaries: usize,
    doctests: usize,
    stopped_early: bool,
    not_compiled: Vec<String>,
    errors: Vec<CompileError>,
}

/// Reads the output of one or several runs of `cargo test`.
pub fn read(output: &[u8]) -> Result<Report, Problem> {
    let text = without_colors(&String::from_utf8_lossy(output));
    if text.trim().is_empty() {
        return Err(
            "the input is empty. Cargo writes compiler errors to stderr, so use `cargo test 2>&1`"
                .into(),
        );
    }
    let lines = text.split('\n');
    let mut parser = Parser {
        lines: lines
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect(),
        at: 0,
        header: None,
        runs: Vec::new(),
        binaries: 0,
        doctests: 0,
        stopped_early: false,
        not_compiled: Vec::new(),
        errors: Vec::new(),
    };
    parser.read()?;
    parser.report()
}

impl<'a> Parser<'a> {
    fn read(&mut self) -> Result<(), Problem> {
        while let Some(line) = self.lines.get(self.at).copied() {
            match Line::of(line) {
                Line::Header(label, is_doc) => {
                    self.needs_no_run()?;
                    self.header = Some(Binary {
                        label: shown(&label),
                        is_doc,
                        has_run: false,
                    });
                }
                Line::Running(tests) => {
                    self.run(tests)?;
                    continue;
                }
                Line::Summary(_) => {
                    let reason =
                        "a summary has no tests that belong to it, so the output does not add up";
                    return Err(self.problem(reason.into(), &[]));
                }
                Line::TargetFailed(rerun) => self.target_failed(rerun),
                Line::Other => self.other(line),
            }
            self.at += 1;
        }
        self.needs_no_run()
    }

    fn problem(&self, reason: String, failed: &[&str]) -> Problem {
        let before = self.runs.iter().flat_map(|run| &run.failures);
        let before = before.map(|failure| failure.name.name.clone());
        Problem {
            reason,
            failed: before
                .chain(failed.iter().map(|name| (*name).into()))
                .collect(),
        }
    }

    fn label(&self) -> String {
        let label = self.header.as_ref().map(|binary| binary.label.clone());
        label.unwrap_or_else(|| "a test binary".into())
    }

    /// The binary before has to have said something, unless cargo told how it ended.
    fn needs_no_run(&self) -> Result<(), Problem> {
        match &self.header {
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

    /// Counts the binary of what comes now.
    fn begin(&mut self) -> Option<Binary> {
        let is_new = self.header.as_ref().is_none_or(|binary| !binary.has_run);
        if let Some(binary) = &mut self.header {
            binary.has_run = true;
        }
        if is_new {
            if self.header.as_ref().is_some_and(|binary| binary.is_doc) {
                self.doctests += 1;
            } else {
                self.binaries += 1;
            }
        }
        self.header.clone()
    }

    /// Why the process of a binary ended, in the lines of cargo after the one at `at`.
    fn how(&self, at: usize) -> Option<String> {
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

    fn target_failed(&mut self, rerun: Option<&str>) {
        self.stopped_early = true;
        let how = self.how(self.at);
        let has_run = self.header.as_ref().is_none_or(|binary| binary.has_run);
        if !has_run {
            // It never said how many tests it has.
            let binary = self.begin();
            self.runs.push(Run {
                rerun: None,
                counts: [0; 5],
                failures: Vec::new(),
                crash: Some(Crash {
                    binary: binary.as_ref().map(|binary| binary.label.clone()),
                    rerun: None,
                    how: how.unwrap_or_else(|| "it failed without a result".into()),
                    test: None,
                    without_result: 0,
                }),
                binary,
            });
        } else if let (Some(how), Some(run)) = (how, self.runs.last_mut()) {
            // After its summary, for example in a destructor.
            run.crash.get_or_insert_with(|| Crash {
                binary: run.binary.as_ref().map(|binary| binary.label.clone()),
                rerun: None,
                how,
                test: None,
                without_result: 0,
            });
        }
        if let Some(run) = self.runs.last_mut() {
            let rerun = rerun.map(String::from);
            run.rerun = run.rerun.take().or(rerun);
        }
    }

    /// Lines of cargo and rustc outside of any run.
    fn other(&mut self, line: &'a str) {
        let is_list = line
            .strip_prefix("error: ")
            .and_then(|rest| rest.split_once(' '))
            .is_some_and(|(n, rest)| {
                n.parse::<u64>().is_ok() && matches!(rest, "target failed:" | "targets failed:")
            });
        if is_list {
            self.stopped_early = false;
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
            let mut lines = self.lines[self.at..]
                .iter()
                .take_while(|line| !line.starts_with("warning: "));
            let said = lines.by_ref().any(|line| line.trim() == "--- stderr");
            let mut message = vec!["the build script failed"];
            if said {
                message.extend(
                    lines
                        .map(|line| line.trim())
                        .filter(|line| !line.is_empty() && !is_advice(line)),
                );
            }
            let (message, _) = within(&message, MESSAGE_LINES, &mut 0);
            self.errors.push(CompileError {
                code: None,
                message,
                place: None,
            });
        } else if let Some(error) = compile_error(&self.lines[self.at..]) {
            self.errors.push(error);
        }
    }

    /// Reads one run, from `running N tests` to its summary or to where cargo says that it crashed.
    fn run(&mut self, tests: u64) -> Result<(), Problem> {
        let start = self.at + 1;
        let binary = self.begin();
        let mut failed: Vec<&'a str> = Vec::new();
        let mut slow: Vec<&'a str> = Vec::new();
        let (mut passed, mut ignored) = (0, 0);
        let mut at = start;
        // Until libtest repeats what the tests printed, nothing of theirs should be here. Something can be
        // with `--nocapture`, or if a test starts a program.
        loop {
            let Some(line) = self.lines.get(at).copied() else {
                return Err(self.unfinished(&slow, &failed));
            };
            if matches!(line, "failures:" | "successes:") {
                break;
            }
            if let Some((name, result)) = result_of(line) {
                slow.retain(|test| *test != name);
                match result {
                    "ok" => passed += 1,
                    "ignored" => ignored += 1,
                    _ => failed.push(name),
                }
            } else if let Some(name) = line
                .strip_prefix("test ")
                .and_then(|rest| rest.strip_suffix(" has been running for over 60 seconds"))
            {
                slow.push(name);
            } else if let Some((before, rerun)) = target_failed(line) {
                let before = before
                    .strip_prefix("test ")
                    .and_then(|test| test.strip_suffix(" ... "));
                self.stopped_early = true;
                let seen = passed + ignored + failed.len() as u64;
                let crash = Crash {
                    binary: binary.as_ref().map(|binary| binary.label.clone()),
                    rerun: None,
                    how: self
                        .how(at)
                        .unwrap_or_else(|| "it ended without a summary".into()),
                    test: before.map(shown),
                    without_result: tests.saturating_sub(seen),
                };
                let failures = self.failures(&failed, &failed, start..at, at..at);
                self.runs.push(Run {
                    binary,
                    rerun: rerun.map(Into::into),
                    counts: [passed, failed.len() as u64, ignored, 0, 0],
                    failures,
                    crash: Some(crash),
                });
                self.at = at + 1;
                return Ok(());
            } else {
                match Line::of(line) {
                    Line::Summary(summary)
                        if summary.is_of(tests) && summary.is_ok && failed.is_empty() =>
                    {
                        self.finish(binary, summary, Vec::new(), at);
                        return Ok(());
                    }
                    Line::Header(..) | Line::Running(_) => {
                        return Err(self.unfinished(&slow, &failed));
                    }
                    _ => {}
                }
            }
            at += 1;
        }
        // From here on, any line can be one that a test printed, also a summary. Only one that fits all that
        // is known of this run ends it.
        let sections = at;
        for at in sections..self.lines.len() {
            let Line::Summary(summary) = Line::of(self.lines[at]) else {
                continue;
            };
            if !summary.is_of(tests) {
                continue;
            }
            if summary.is_ok {
                if failed.is_empty() {
                    self.finish(binary, summary, Vec::new(), at);
                    return Ok(());
                }
                continue;
            }
            let Some(list) = self.list_before(sections, at) else {
                continue;
            };
            let names: Vec<&str> = self.lines[list + 1..at - 1]
                .iter()
                .map(|line| &line[4..])
                .collect();
            if names.len() as u64 != summary.counts[1] {
                continue;
            }
            // In the order in which they ended, which is that of their sections.
            let known: HashSet<&str> = names.iter().copied().collect();
            let ended: Option<Vec<&str>> = failed
                .iter()
                .map(|reported| {
                    let ends = [reported.len()]
                        .into_iter()
                        .chain(reported.rmatch_indices(" - ").map(|(i, _)| i));
                    let mut listed = ends.map(|end| &reported[..end]);
                    listed.find(|listed| known.contains(listed) && is_same(listed, reported))
                })
                .collect();
            let Some(ended) = ended else {
                continue;
            };
            let failures = self.failures(&names, &ended, start..sections, sections..list);
            self.finish(binary, summary, failures, at);
            return Ok(());
        }
        Err(self.unfinished(&slow, &failed))
    }

    fn unfinished(&self, slow: &[&str], failed: &[&str]) -> Problem {
        let mut reason = format!(
            "{} has no summary that fits its tests, so the output was cut off or the binary ended early",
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
        binary: Option<Binary>,
        summary: Summary,
        failures: Vec<Failure>,
        at: usize,
    ) {
        self.runs.push(Run {
            binary,
            rerun: None,
            counts: summary.counts,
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
        (self.lines[list] == "failures:" && list + 1 < end).then_some(list)
    }

    /// What is known of each of these tests. `ended` holds the names in the order of their sections, as far
    /// as it is known. No name is ever left out, whatever the sections hold.
    fn failures(
        &self,
        names: &[&'a str],
        ended: &[&'a str],
        before: std::ops::Range<usize>,
        sections: std::ops::Range<usize>,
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
            let is_early = test < in_order && (next..test).any(|skipped| last[skipped] > at);
            if starts[test].is_some() || (test < in_order && test < next) || is_early {
                continue;
            }
            if test < in_order {
                next = test + 1;
            }
            starts[test] = Some(accepted.len());
            accepted.push(at);
        }
        let mut inline: Option<HashMap<&str, Vec<Block>>> = None;
        let mut failures = Vec::new();
        for name in names {
            let section = starts[place[name]].map(|n| {
                let end = accepted.get(n + 1).copied().unwrap_or(sections.end);
                &self.lines[accepted[n] + 1..end]
            });
            let mut parts = Parts::of(section.unwrap_or_default(), name);
            if parts.causes.is_empty() {
                // With `--nocapture`, a panic stands where it happened.
                let inline =
                    inline.get_or_insert_with(|| panics_among(&self.lines[before.clone()]));
                parts.causes = inline.remove(name).unwrap_or_default();
            }
            failures.push(parts.within_limits(name));
        }
        failures
    }

    fn report(self) -> Result<Report, Problem> {
        let has_errors = !self.not_compiled.is_empty();
        if self.runs.is_empty() && !has_errors {
            return Err("this is no output of `cargo test` that it knows: neither a summary nor a target that did not compile".into());
        }
        let mut report = Report {
            v: 1,
            skill: "test-failures",
            format: "cargo test",
            binaries: self.binaries,
            doctests: self.doctests,
            stopped_early: self.stopped_early,
            not_compiled: self.not_compiled,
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
            let binary = run.binary.map(|binary| binary.label);
            for mut failure in run.failures {
                failure.name.binary.clone_from(&binary);
                failure.name.rerun.clone_from(&run.rerun);
                if report.failures.len() < IN_FULL {
                    report.failures.push(failure);
                } else if report.more_failures.len() < NAMED {
                    report.more_failures.push(failure.name);
                } else {
                    report.failures_not_listed += 1;
                }
            }
            if let Some(crash) = run.crash {
                report.crashed.push(Crash {
                    rerun: run.rerun,
                    ..crash
                });
            }
        }
        if has_errors {
            // A crate is compiled once for itself and once for its tests.
            let mut seen = HashSet::new();
            let mut errors = self.errors;
            errors.retain(|error| seen.insert(error.clone()));
            report.errors_not_listed = errors.len().saturating_sub(IN_FULL);
            errors.truncate(IN_FULL);
            report.errors = errors;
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
        message: shown(message),
        place: place_below(lines).map(shown),
    })
}

/// The place that rustc names below the first of these lines.
fn place_below<'a>(lines: &[&'a str]) -> Option<&'a str> {
    let below = lines[1..]
        .iter()
        .take_while(|line| !line.is_empty() && !line.starts_with("error"));
    below
        .map(|line| line.trim_start())
        .find_map(|line| line.strip_prefix("--> "))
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

/// One thing that went wrong, with all of its lines.
#[derive(Default)]
struct Block<'a> {
    place: Option<&'a str>,
    thread: Option<&'a str>,
    message: Vec<&'a str>,
}

/// The panics among the results of a run, by the name of their thread. That is the name of the test.
fn panics_among<'a>(lines: &[&'a str]) -> HashMap<&'a str, Vec<Block<'a>>> {
    let mut panics: HashMap<_, Vec<_>> = HashMap::new();
    for (at, line) in lines.iter().enumerate() {
        if let Some((thread, place)) = panic_of(line) {
            let message = lines[at + 1..].iter().copied();
            let message = message.take_while(|line| {
                !line.is_empty()
                    && !is_advice(line)
                    && !line.starts_with("test ")
                    && panic_of(line).is_none()
            });
            let block = Block {
                place: Some(place),
                thread: None,
                message: message.take(MESSAGE_LINES).collect(),
            };
            panics.entry(thread).or_default().push(block);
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
                parts.causes.push(Block {
                    place: Some(place),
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
        let mut characters_cut = 0;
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
            // Every cause that follows gets room for a few lines.
            let reserved = 4 * (count - 1 - i);
            let (message, cut) = within(
                trimmed(&cause.message),
                left - reserved,
                &mut characters_cut,
            );
            left -= message.lines().count().min(left - reserved);
            lines_cut += cut;
            causes.push(Cause {
                place: cause.place.map(shown),
                thread: cause.thread.map(shown),
                message,
            });
        }
        let output = trimmed(&self.output);
        let from = output.len().saturating_sub(OUTPUT_LINES);
        lines_cut += from;
        Failure {
            name: Name {
                name: shown(name),
                binary: None,
                rerun: None,
            },
            causes,
            output: output[from..]
                .iter()
                .map(|line| cut(line, &mut characters_cut))
                .collect(),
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

/// Joins lines, at most `limit` of them, and tells how many were left out. The end stays, because `left` and
/// `right` stand there.
fn within(lines: &[&str], limit: usize, characters_cut: &mut usize) -> (String, usize) {
    let mut keep = |lines: &[&str]| -> Vec<String> {
        lines.iter().map(|line| cut(line, characters_cut)).collect()
    };
    if lines.len() <= limit {
        return (keep(lines).join("\n"), 0);
    }
    let end = 3.min(limit.saturating_sub(1));
    // One line says what is missing.
    let start = (limit - end).saturating_sub(1);
    let more = lines.len() - start - end;
    let mut kept = keep(&lines[..start]);
    kept.push(format!("… {} left out here", counted(more, "line")));
    kept.extend(keep(&lines[lines.len() - end..]));
    (kept.join("\n"), more)
}

impl Report {
    /// Whether the tests ran and none failed.
    pub fn is_good(&self) -> bool {
        self.result == Outcome::Passed
    }

    /// The report for a person or an agent. Text from the input is never at the start of a line, so it cannot
    /// pass for a line of this report.
    pub fn text(&self) -> String {
        let mut lines = Vec::new();
        let indented = |text: &str, depth: usize| -> Vec<String> {
            text.lines()
                .map(|line| format!("{:depth$}{line}", "").trim_end().to_owned())
                .collect()
        };
        if !self.not_compiled.is_empty() {
            lines.push(format!("Did not compile: {}", self.not_compiled.join(", ")));
            let count = self.errors.len() + self.errors_not_listed;
            lines.push(match count {
                0 => "No error of the compiler was recognized".into(),
                _ => format!("{}, without their code and help", counted(count, "error")),
            });
            for error in &self.errors {
                let code = error.code.iter().map(|code| format!(" {code}"));
                let place = error.place.iter().map(|place| format!(" at {place}"));
                lines.push(format!("ERROR{}", code.chain(place).collect::<String>()));
                lines.extend(indented(&error.message, 4));
            }
            if self.errors_not_listed > 0 {
                lines.push(format!(
                    "{} not shown",
                    counted(self.errors_not_listed, "more error")
                ));
            }
        }
        if self.result != Outcome::NotCompiled {
            lines.push(self.counts());
            if self.passed == 0 && self.failed == 0 && self.measured == 0 && self.crashed.is_empty()
            {
                lines.push("No test ran".into());
            }
        }
        let mut binary = None;
        for failure in &self.failures {
            let of = (&failure.name.binary, &failure.name.rerun);
            if binary.replace(of) != Some(of) {
                lines.extend(heading(of.0.as_deref(), of.1.as_deref()));
            }
            lines.extend(failure.text(indented));
        }
        if !self.more_failures.is_empty() {
            lines.push(format!(
                "{} more failed, by name only:",
                self.more_failures.len()
            ));
            let mut binary = None;
            for name in &self.more_failures {
                let of = (&name.binary, &name.rerun);
                if binary.replace(of) != Some(of) {
                    lines.extend(heading(of.0.as_deref(), of.1.as_deref()));
                }
                lines.push(format!("FAILED {}", name.name));
            }
        }
        if self.failures_not_listed > 0 {
            lines.push(format!(
                "{} more failed and are not listed",
                self.failures_not_listed
            ));
        }
        for crash in &self.crashed {
            lines.extend(heading(crash.binary.as_deref(), crash.rerun.as_deref()));
            lines.push(format!("CRASHED {}", crash.how));
            if let Some(test) = &crash.test {
                lines.push(format!("    while it ran {test}"));
            }
            if crash.without_result > 0 {
                let n = usize::try_from(crash.without_result).unwrap_or(usize::MAX);
                lines.push(format!("    {} without a result", counted(n, "test")));
            }
        }
        if self.stopped_early {
            lines.push(
                "Cargo stopped at the first binary that failed, so others may not have run".into(),
            );
        }
        lines.join("\n")
    }

    fn counts(&self) -> String {
        let mut text = format!(
            "{} passed, {} failed, {} ignored",
            self.passed, self.failed, self.ignored
        );
        for (n, what) in [
            (self.measured, "measured"),
            (self.filtered_out, "filtered out"),
        ] {
            if n > 0 {
                text += &format!(", {n} {what}");
            }
        }
        let binaries = match self.binaries {
            1 => "1 test binary".into(),
            n => format!("{n} test binaries"),
        };
        text += &match (self.binaries, self.doctests) {
            (0, _) => " in".to_owned(),
            (_, 0) => format!(" in {binaries}"),
            _ => format!(" in {binaries} and"),
        };
        if self.doctests > 0 {
            text += &format!(" the doctests of {}", counted(self.doctests, "crate"));
        }
        if !self.crashed.is_empty() {
            text += &format!(", {} crashed", self.crashed.len());
        }
        text
    }
}

/// The line above the failures of one binary, if anything is known of it.
fn heading(binary: Option<&str>, rerun: Option<&str>) -> Option<String> {
    match (binary, rerun) {
        (Some(binary), Some(rerun)) => Some(format!("In {binary}, rerun with {rerun}:")),
        (Some(binary), None) => Some(format!("In {binary}:")),
        (None, Some(rerun)) => Some(format!("In the binary of {rerun}:")),
        (None, None) => None,
    }
}

impl Failure {
    fn text(&self, indented: impl Fn(&str, usize) -> Vec<String>) -> Vec<String> {
        let place = |cause: &Cause| {
            let place = cause.place.iter().map(|place| format!(" at {place}"));
            let thread = cause
                .thread
                .iter()
                .map(|thread| format!(" in thread {thread}"));
            place.chain(thread).collect::<String>()
        };
        let mut lines = vec![format!("FAILED {}", self.name.name)];
        for (i, cause) in self.causes.iter().enumerate() {
            if i == 0 {
                lines[0] += &place(cause);
            } else {
                lines.push(format!("  then{}", place(cause)));
            }
            lines.extend(indented(&cause.message, 4));
        }
        if !self.output.is_empty() {
            lines.push("  output:".into());
            lines.extend(
                self.output
                    .iter()
                    .map(|line| format!("    {line}").trim_end().to_owned()),
            );
        }
        let cut = [(self.lines_cut, "line"), (self.characters_cut, "character")];
        let cut: Vec<_> = cut
            .iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, what)| counted(*n, what))
            .collect();
        if !cut.is_empty() {
            lines.push(format!("  left out: {}", cut.join(" and ")));
        }
        lines
    }
}
