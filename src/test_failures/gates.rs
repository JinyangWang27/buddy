//! The proof that a run passed. Two gates look at the whole output, and a run only passed if both let it through.
//!
//! They share nothing with the parser beside them, and nothing with each other except the exact form of a
//! result and of a summary. The parser looks for what failed. The gates look for anything that is not known
//! to be good. So what the parser overlooks is a refusal here, and never good news.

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

/// Returns why the output does not show that all is well. Colors have to be taken out before.
pub fn check(text: &str) -> Result<(), Doubt<'_>> {
    no_trace_of_failure(text)?;
    only_known_lines(text)
}

pub enum Doubt<'a> {
    /// The last line has no end.
    CutOff,
    /// A line holds this marker.
    Marker(&'static str, &'a str),
    /// A line that a good run does not have there.
    Unknown(&'a str),
    /// A binary, its tests or its summary did not come.
    Unfinished,
}

/// The first gate. It knows no order and no state.
fn no_trace_of_failure(text: &str) -> Result<(), Doubt<'_>> {
    if !text.ends_with('\n') {
        return Err(Doubt::CutOff);
    }
    for line in text.lines().filter(|line| !line.is_empty()) {
        // These are the only places in which a good run has such words: `0 failed` and the name of a test.
        if good_summary(line).is_some() {
            continue;
        }
        let told = match result(line) {
            Some(Outcome::Ok) => continue,
            Some(Outcome::Ignored(reason)) => reason,
            None => line,
        };
        let small = told.to_ascii_lowercase();
        if let Some(marker) = MARKERS.iter().find(|marker| small.contains(*marker)) {
            return Err(Doubt::Marker(marker, line));
        }
    }
    Ok(())
}

/// What has to come next.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    /// Cargo builds. Anything but the lines of a run can come.
    Build,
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

/// The second gate. Every line after the build has to be known, in its place, and the numbers have to fit.
fn only_known_lines(text: &str) -> Result<(), Doubt<'_>> {
    // The output may begin after the build.
    let has_build = text.lines().any(is_built);
    let mut next = if has_build { Next::Build } else { Next::Header };
    let mut runs = 0_usize;
    let mut is_doc = false;
    // Announced, passed and ignored in this run.
    let (mut tests, mut passed, mut ignored) = (0_u64, 0_u64, 0_u64);
    for line in text.lines().filter(|line| !line.is_empty()) {
        let is_header = matches!(next, Next::Header | Next::MoreDoctests);
        next = match next {
            Next::Build if is_built(line) => Next::Header,
            // The start of the output is that of another run.
            Next::Build if is_of_run(line) => return Err(Doubt::Unknown(line)),
            Next::Build => Next::Build,
            _ if is_header && is_binary(line) => {
                is_doc = false;
                Next::Tests
            }
            _ if is_header && is_doctests(line) => {
                is_doc = true;
                Next::Doctests
            }
            Next::MoreDoctests if is_time_of_doctests(line) => Next::Header,
            Next::Doctests if command(line).is_some() => Next::Tests,
            Next::Tests | Next::Doctests | Next::MoreDoctests if announced(line).is_some() => {
                (tests, passed, ignored) = (announced(line).unwrap_or_default(), 0, 0);
                Next::Results
            }
            Next::Results => {
                if let Some(counts) = good_summary(line) {
                    if counts != [passed, ignored, 0] || passed + ignored != tests {
                        return Err(Doubt::Unknown(line));
                    }
                    runs += 1;
                    if is_doc {
                        Next::MoreDoctests
                    } else {
                        Next::Header
                    }
                } else {
                    match result(line) {
                        Some(Outcome::Ok) => passed += 1,
                        Some(Outcome::Ignored(_)) => ignored += 1,
                        None if is_slow(line) => {}
                        None => return Err(Doubt::Unknown(line)),
                    }
                    Next::Results
                }
            }
            _ => return Err(Doubt::Unknown(line)),
        };
    }
    if runs > 0 && matches!(next, Next::Header | Next::MoreDoctests) {
        Ok(())
    } else {
        Err(Doubt::Unfinished)
    }
}

fn is_built(line: &str) -> bool {
    line.starts_with("    Finished `")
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

enum Outcome<'a> {
    Ok,
    /// With the reason that the test gives.
    Ignored(&'a str),
}

/// `test a::b ... ok` or `test a::b ... ignored, why`, and nothing else in the line.
fn result(line: &str) -> Option<Outcome<'_>> {
    let (name, result) = line.strip_prefix("test ")?.split_once(" ... ")?;
    let outcome = match result {
        "ok" => Outcome::Ok,
        "ignored" => Outcome::Ignored(""),
        _ => Outcome::Ignored(result.strip_prefix("ignored, ")?),
    };
    is_name(name).then_some(outcome)
}

/// `test a::b has been running for over 60 seconds`
fn is_slow(line: &str) -> bool {
    let name = line.strip_prefix("test ");
    let name = name.and_then(|name| name.strip_suffix(" has been running for over 60 seconds"));
    name.is_some_and(is_name)
}

/// The path of a test, or `src/lib.rs - a::b (line 3)` for a doctest, and how it is run.
pub fn is_name(name: &str) -> bool {
    let modes = [" - should panic", " - compile fail", " - compile"];
    let name = modes
        .iter()
        .find_map(|mode| name.strip_suffix(mode))
        .unwrap_or(name);
    let Some((file, item)) = name.split_once(" - ") else {
        return is_path(name);
    };
    let line = item
        .strip_suffix(')')
        .and_then(|item| item.rsplit_once("(line "));
    is_word(file)
        && !file.contains([':', '['])
        && line.is_some_and(|(item, line)| {
            let item = item.strip_suffix(' ').unwrap_or(item);
            number(line).is_some() && (item.is_empty() || is_path(item))
        })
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
