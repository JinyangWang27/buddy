//! The proof that a run passed. Two gates look at the whole output and one at its first line, and a run only
//! passed if all let it through.
//!
//! They share nothing with the parser beside them, and nothing with each other except the exact form of a few
//! lines. The parser looks for what failed. The gates look for anything that is not known to be good. So what
//! the parser overlooks is a refusal here, and never good news.

use std::collections::{HashMap, HashSet};

/// Pieces of what cargo, rustc, libtest and Rust write when something went wrong, in small letters. They are
/// short, so that a line that was cut or mixed with another one still holds one of them.
const MARKERS: [&str; 11] = [
    "failed",
    "failure",
    "error:",
    "error[",
    "panicked",
    "caused by",
    "signal:",
    "exit successfully",
    "to rerun pass",
    "aborting",
    "overflowed its stack",
];

/// What is searched in a path without a space. The other markers hold a space or are words that a file may be
/// named after.
const IN_PATHS: [&str; 5] = ["error:", "error[", "signal:", "failed:", "failures:"];

/// What is searched in the reason for which a test is ignored. That is a sentence of its author, and libtest
/// ends the line right after it.
const IN_REASONS: [&str; 5] = ["error:", "error[", "to rerun pass", "signal:", "caused by"];

/// What is searched before cargo says that the build is finished. Warnings quote any code there, and no test
/// has run yet. An error of the build is also at the start of its line.
const IN_BUILD: [&str; 9] = [
    // Cargo writes this as a warning, after the error of one crate while others still build.
    "build failed, waiting for",
    "panicked at",
    "to rerun pass",
    "could not compile",
    "exit successfully",
    "target failed:",
    "targets failed:",
    "... failed",
    "test result:",
];

/// How a line there must not begin. `Caused by:` is missing on purpose, because cargo writes it below a warning
/// about its own cache too, and goes on.
const BUILD_LINES: [&str; 3] = ["error", "fatal runtime error:", "make: ***"];

/// Returns why the output does not show that all is well. Colors have to be taken out before.
pub fn check(text: &str) -> Result<(), Doubt<'_>> {
    no_trace_of_failure(text)?;
    begins_as_cargo(text)?;
    only_known_lines(text)
}

/// What is in the way.
#[derive(Debug, PartialEq)]
pub struct Doubt<'a> {
    pub why: Why,
    /// The line, if it is one.
    pub line: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// The first line is not one that cargo begins with.
    Start,
    /// The last line has no end.
    CutOff,
    /// A binary, its tests or its summary did not come.
    Unfinished,
    /// The lines about one test do not fit each other.
    Contradiction,
    /// The tests of a binary without its header.
    Unnamed,
    /// A second run of cargo, or the rest of an earlier one.
    SecondRun,
    /// What `--show-output` repeats.
    Repeated,
    /// Something in the messages of the build.
    Build,
    /// A line of cargo or libtest that is not as it should be.
    Odd,
    /// Any other text among the results.
    Written,
}

/// The first gate. It knows no order, except that a build comes before the tests.
pub(super) fn no_trace_of_failure(text: &str) -> Result<(), Doubt<'_>> {
    if !text.ends_with('\n') {
        return Err(doubt(Why::CutOff, ""));
    }
    let mut is_build = text.lines().any(is_built);
    for line in text.lines().filter(|line| !line.is_empty()) {
        if is_build && !is_built(line) {
            let small = line.to_ascii_lowercase();
            let is_start = BUILD_LINES.iter().any(|start| small.starts_with(start));
            let is_heading = matches!(small.trim(), "failed" | "failures:");
            if is_start || is_heading || holds(&small, &IN_BUILD) {
                return Err(doubt(Why::Build, line));
            }
            continue;
        }
        is_build = false;
        let is_trace = if good_summary(line).is_some() {
            // `0 failed`, and all the rest of it are numbers.
            false
        } else if let Some(result) = result(line) {
            holds(result.item, &MARKERS) || holds(result.reason, &IN_REASONS)
        } else if is_named_binary(line) {
            holds(line, &IN_PATHS)
        } else {
            holds(line, &MARKERS)
        };
        if is_trace {
            return Err(doubt(who_wrote(line), line));
        }
    }
    Ok(())
}

fn doubt(why: Why, line: &str) -> Doubt<'_> {
    Doubt { why, line }
}

fn holds(text: &str, markers: &[&str]) -> bool {
    let small = text.to_ascii_lowercase();
    !text.is_empty() && markers.iter().any(|marker| small.contains(marker))
}

/// Why a line is in the way that is not known in its place.
fn who_wrote(line: &str) -> Why {
    let is_of_cargo = ["     Running ", "   Doc-tests ", "test "];
    if matches!(line, "successes:" | "failures:") {
        Why::Repeated
    } else if is_built(line) || line.starts_with("   Compiling ") {
        Why::SecondRun
    } else if is_of_cargo.iter().any(|start| line.starts_with(start)) {
        Why::Odd
    } else {
        Why::Written
    }
}

/// What has to come next.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    /// Cargo builds. Anything but the lines of a run can come.
    Build,
    /// Right after the build, the first line of a notice of cargo or a header.
    Start,
    /// The second line of that notice.
    Hint,
    /// The first header.
    Binary,
    /// A header, or the end if there was a run.
    Header,
    /// The tests of a binary.
    Tests,
    /// The tests of the doctests, and before them the command of rustdoc.
    Doctests,
    /// Results, until the summary.
    Results,
    /// More doctests of the same crate, a header or the end.
    MoreDoctests,
}

/// What cargo can say first before tests. It puts the end of the verb in column 12. A run never began with
/// `note: `, but one that failed can hold such a line.
const FIRST: [&str; 14] = [
    "    Blocking ",
    "   Compiling ",
    "       Dirty ",
    "   Doc-tests ",
    "  Downloaded ",
    " Downloading ",
    "    Finished ",
    "       Fresh ",
    "     Locking ",
    "     Running ",
    "      Timing ",
    "    Updating ",
    "warning: ",
    // Rustup, if it first has to install the toolchain.
    "info: syncing channel updates for ",
];

/// The gate at the start. If the beginning was cut off, the rest of a line about a failure can stand there, too
/// short for the first gate, and a good run of cargo can follow.
pub(super) fn begins_as_cargo(text: &str) -> Result<(), Doubt<'_>> {
    let first = text.lines().find(|line| !line.is_empty()).unwrap_or("");
    // Without the lines of cargo, `running 3 tests` is the first. The second gate knows a better reason then.
    if FIRST.iter().any(|start| first.starts_with(start)) || announced(first).is_some() {
        Ok(())
    } else {
        Err(doubt(Why::Start, first))
    }
}

/// The second gate. Every line after the build has to be known, in its place, and the numbers have to fit.
pub(super) fn only_known_lines(text: &str) -> Result<(), Doubt<'_>> {
    // The output may begin after the build.
    let has_build = text.lines().any(is_built);
    let mut next = if has_build { Next::Build } else { Next::Start };
    let mut is_doc = false;
    // Announced, passed and ignored in this run.
    let (mut tests, mut passed, mut ignored) = (0_u64, 0_u64, 0_u64);
    // The tests with a result in this run, and those that libtest called slow and that have none yet.
    let (mut ended, mut slow) = (HashSet::new(), HashMap::new());
    for line in text.lines().filter(|line| !line.is_empty()) {
        let is_header = matches!(
            next,
            Next::Start | Next::Binary | Next::Header | Next::MoreDoctests
        );
        next = match next {
            Next::Build if is_built(line) => Next::Start,
            // The start of the output is that of another run.
            Next::Build if is_of_run(line) => return Err(doubt(Why::SecondRun, line)),
            Next::Build => Next::Build,
            _ if is_header && is_binary(line) => {
                is_doc = false;
                Next::Tests
            }
            _ if is_header && is_doctests(line) => {
                is_doc = true;
                Next::Doctests
            }
            Next::Start if line.starts_with(NOTICE) => Next::Hint,
            Next::Hint if is_hint(line) => Next::Binary,
            Next::MoreDoctests if is_time_of_doctests(line) => Next::Header,
            Next::Doctests if command(line).is_some() => Next::Tests,
            Next::Tests | Next::Doctests | Next::MoreDoctests if announced(line).is_some() => {
                (tests, passed, ignored) = (announced(line).unwrap_or_default(), 0, 0);
                (ended, slow) = (HashSet::new(), HashMap::new());
                Next::Results
            }
            Next::Start | Next::Binary | Next::Header if announced(line).is_some() => {
                return Err(doubt(Why::Unnamed, line));
            }
            Next::Results => {
                if let Some(counts) = good_summary(line) {
                    if counts != [passed, ignored, 0] || passed + ignored != tests {
                        return Err(doubt(Why::Unfinished, line));
                    }
                    // The one that comes first in the output, so that the answer is always the same.
                    if let Some(line) = slow.into_values().min_by_key(|line: &&str| line.as_ptr()) {
                        return Err(doubt(Why::Contradiction, line));
                    }
                    slow = HashMap::new();
                    if is_doc {
                        Next::MoreDoctests
                    } else {
                        Next::Header
                    }
                } else {
                    // The header tells which kind of tests these are, and not the look of their names.
                    if let Some(result) = result(line).filter(|result| result.may_be_in(is_doc)) {
                        // A macro can make two doctests of the same name from one line, but never two tests.
                        let is_new = ended.insert(result.name) || is_doc;
                        // A test that is ignored never runs.
                        let was_slow = slow.remove(result.name).is_some();
                        if !is_new || (was_slow && !result.is_ok) {
                            return Err(doubt(Why::Contradiction, line));
                        }
                        if result.is_ok {
                            passed += 1;
                        } else {
                            ignored += 1;
                        }
                    } else if let Some(name) =
                        slow_name(line).filter(|name| is_doctest(name) == is_doc)
                    {
                        // If it has already ended, it gets no other result, and the summary shows that.
                        if slow.insert(name, line).is_some() && !is_doc {
                            return Err(doubt(Why::Contradiction, line));
                        }
                    } else {
                        return Err(doubt(who_wrote(line), line));
                    }
                    Next::Results
                }
            }
            _ => return Err(doubt(who_wrote(line), line)),
        };
    }
    // Both come only after a summary, so at least one binary ran.
    if matches!(next, Next::Header | Next::MoreDoctests) {
        Ok(())
    } else {
        Err(doubt(Why::Unfinished, ""))
    }
}

fn is_built(line: &str) -> bool {
    line.starts_with("    Finished `")
}

/// What cargo says after the build about dependencies that a later Rust refuses. The packages behind it are
/// searched for traces of a failure like any other text.
const NOTICE: &str = "warning: the following packages contain code that will be rejected by a future version of Rust: ";

/// The line of cargo after that.
fn is_hint(line: &str) -> bool {
    let hint = "note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id ";
    let id = line.strip_prefix(hint).and_then(|id| id.strip_suffix('`'));
    id.is_some_and(|id| number(id).is_some())
}

/// Whether a line belongs to a run of tests, and never to a build.
fn is_of_run(line: &str) -> bool {
    let is_header = is_doctests(line) || (is_binary(line) && command(line).is_none());
    is_header || announced(line).is_some() || line.starts_with("test ")
}

/// `     Running tests/a.rs (target/debug/deps/a-0123456789abcdef)`, or the command with `-v`.
fn is_binary(line: &str) -> bool {
    let binary = line.strip_prefix("     Running ");
    let is_named = binary.is_some_and(|binary| binary.contains(" (") && binary.ends_with(')'));
    is_named || command(line).is_some()
}

/// The same without the command, and with no space in either path. Every line about a failure has some.
fn is_named_binary(line: &str) -> bool {
    let Some(binary) = line.strip_prefix("     Running ") else {
        return false;
    };
    let binary = binary.strip_prefix("unittests ").unwrap_or(binary);
    binary.split_once(" (").is_some_and(|(source, file)| {
        is_word(source) && file.strip_suffix(')').is_some_and(is_word)
    })
}

fn command(line: &str) -> Option<&str> {
    line.strip_prefix("     Running `")?.strip_suffix('`')
}

fn is_doctests(line: &str) -> bool {
    line.strip_prefix("   Doc-tests ").is_some_and(is_word)
}

/// `running 3 tests`
fn announced(line: &str) -> Option<u64> {
    let (n, noun) = line.strip_prefix("running ")?.split_once(' ')?;
    let n = number(n)?;
    (noun == if n == 1 { "test" } else { "tests" }).then_some(n)
}

/// The line of a test that is `ok` or `ignored`.
struct TestResult<'a> {
    is_ok: bool,
    /// Without how it is run, because the notice about a slow test leaves that out.
    name: &'a str,
    /// How it is run, such as ` - should panic`.
    mode: &'a str,
    /// What a doctest belongs to, if that is more than a path of Rust, such as `Foo<T>::get`. This is where a
    /// name can hold anything, so it is searched like any other text.
    item: &'a str,
    /// Why it is ignored.
    reason: &'a str,
}

impl TestResult<'_> {
    /// Whether it can stand in a run of doctests, or else in one of a binary. rustdoc gives no reasons, and a
    /// test of a binary always has to compile.
    fn may_be_in(&self, is_doc: bool) -> bool {
        let is_usual = if is_doc {
            self.reason.is_empty()
        } else {
            matches!(self.mode, "" | " - should panic")
        };
        is_usual && is_doctest(self.name) == is_doc
    }
}

/// Whether a name without its mode is that of a doctest. The path of a test has no space.
fn is_doctest(name: &str) -> bool {
    name.contains(" - ")
}

/// `test a::b ... ok` or `test a::b ... ignored, why`, and nothing else in the line.
fn result(line: &str) -> Option<TestResult<'_>> {
    let (name, result) = line.strip_prefix("test ")?.split_once(" ... ")?;
    let (is_ok, reason) = match result {
        "ok" => (true, ""),
        "ignored" => (false, ""),
        _ => (false, result.strip_prefix("ignored, ")?),
    };
    let item = item_of(name)?;
    let (name, mode) = name.split_at(without_mode(name).len());
    Some(TestResult {
        is_ok,
        name,
        mode,
        item,
        reason,
    })
}

/// The name in `test a::b has been running for over 60 seconds`.
fn slow_name(line: &str) -> Option<&str> {
    let name = line.strip_prefix("test ")?;
    let name = name.strip_suffix(" has been running for over 60 seconds")?;
    is_name(name).then(|| without_mode(name))
}

/// A name without what libtest writes behind it in a result.
fn without_mode(name: &str) -> &str {
    let modes = [" - should panic", " - compile fail", " - compile"];
    let mut names = modes.iter().filter_map(|mode| name.strip_suffix(mode));
    names.next().unwrap_or(name)
}

/// Whether this is the path of a test, or `src/lib.rs - a::b (line 3)` for a doctest, and how it is run.
pub fn is_name(name: &str) -> bool {
    item_of(name).is_some()
}

/// The part of such a name that can be any text, or nothing if it is only a path.
fn item_of(name: &str) -> Option<&str> {
    let name = without_mode(name);
    let Some((file, item)) = name.split_once(" - ") else {
        return is_path(name).then_some("");
    };
    let (item, line) = item.strip_suffix(')')?.rsplit_once("(line ")?;
    number(line)?;
    if !is_word(file) || file.contains([':', '[']) || item.contains(char::is_control) {
        return None;
    }
    let item = item.strip_suffix(' ').unwrap_or(item);
    Some(if is_path(item) { "" } else { item })
}

/// Names of Rust with `::` between them. So neither `error:` nor `error[` can be in it.
fn is_path(text: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '#');
    let is_name = |name: &str| !name.is_empty() && name.chars().all(is_part);
    text.split("::").all(is_name)
}

fn is_word(text: &str) -> bool {
    !text.is_empty() && !text.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// Only digits, without a sign.
fn number(text: &str) -> Option<u64> {
    let is_number = text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok())?
}

/// The passed, ignored and measured tests of a summary without failures, if the line is that and no more.
fn good_summary(line: &str) -> Option<[u64; 3]> {
    let (passed, rest) = line
        .strip_prefix("test result: ok. ")?
        .split_once(" passed; 0 failed; ")?;
    let (ignored, rest) = rest.split_once(" ignored; ")?;
    let (measured, rest) = rest.split_once(" measured; ")?;
    let (filtered_out, time) = rest.split_once(" filtered out; finished in ")?;
    number(filtered_out)?;
    is_time(time).then_some([number(passed)?, number(ignored)?, number(measured)?])
}

/// `0.12s`
fn is_time(text: &str) -> bool {
    let parts = text.strip_suffix('s').and_then(|text| text.split_once('.'));
    parts.is_some_and(|(whole, part)| number(whole).is_some() && number(part).is_some())
}

/// `all doctests ran in 0.48s; merged doctests compilation took 0.10s`
fn is_time_of_doctests(line: &str) -> bool {
    let times = line.strip_prefix("all doctests ran in ");
    let times = times.and_then(|times| times.split_once("; merged doctests compilation took "));
    times.is_some_and(|(all, build)| is_time(all) && is_time(build))
}
