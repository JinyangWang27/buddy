//! What the output of `cargo test` says about the tests that failed. The text format of libtest is not a stable
//! interface.
//!
//! What is read here finds failures. That there are none is only said if the whole output passes the two gates in
//! `gates`, which do not rely on what is read here.

mod errors;
pub(super) mod gates;
mod lines;
mod panics;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use super::parts::Parts;
use super::pytest;
use super::{
    CompileError, Crash, Failure, Format, IN_FULL, MESSAGE_LINES, Message, NAMED, Name, ONE_BY_ONE,
    Outcome, Problem, Report, WAY_OUT, shown,
};

use errors::compile_error;
use gates::{Doubt, Why};
use lines::{
    Line, Summary, Target, command_of, file_of, is_clean, is_list, is_nextest, is_one_thread,
    is_target, listed, may_tell_of_failure, name_of, program_of, progress, result_behind_noise,
    result_of, started, target_failed, targets_failed,
};
use panics::{is_advice, last_lines, overflowed, panics_among};

const LISTED: &str = "these tests were only listed, as with `--list`, and none of them ran";
const BUILT: &str = "these tests were only built, as with `--no-run`, and none of them ran";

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

/// Reads the output of one or several runs of `cargo test`, without colors.
pub(super) fn read(text: &str) -> Result<Report, Problem> {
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
        gates::check(text).map_err(|doubt| problem_of(&doubt))?;
    }
    check_for_pytest(text, report.is_good())?;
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

/// Whether this is the end of a run of cargo in which something failed.
pub(super) fn is_failure_of_cargo(line: &str) -> bool {
    line.starts_with("test result: FAILED. ")
        || line.starts_with("error: could not compile `")
        || target_failed(line).is_some()
        || targets_failed(line).is_some()
}

/// Whether cargo or libtest writes such a line, and pytest does not.
pub(super) fn is_sign_of_cargo(line: &str) -> bool {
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

#[cfg(test)]
mod tests;
