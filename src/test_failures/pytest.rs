//! What the output of `pytest` says about the tests that failed.
//!
//! The same rule holds as for cargo: never say that a run passed if pytest said that something failed, and refuse if
//! that cannot be told. pytest helps with that, because its last line counts everything. So a run without such a line
//! is no answer, and what is read here only finds the names and reasons of as many failures as it says. That nothing
//! failed is only said if the whole output passes the two gates in `gates`, which do not rely on this.

use std::collections::HashMap;

use super::{
    Block, Crash, Cut, Failure, Format, IN_FULL, NAMED, Name, OUTPUT_LINES, Outcome, Parts,
    Problem, Report, counted, shown, trimmed,
};

mod coverage;
mod gates;

use gates::Doubt;

/// Told if the output does not say how the run ended.
const WAY_OUT: &str = ". If only one pytest ran in the pipe, its exit code tells: `${PIPESTATUS[0]}` in bash or `${pipestatus[1]}` in zsh, right after the pipe. Or run the tests once more without the pipe, and read the exit code of that command";

/// What pytest counts and cargo does not.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct Counts {
    /// Errors before or after a test, or while its file was read. They are not in `failed`.
    pub errors: u64,
    pub xfailed: u64,
    pub xpassed: u64,
    pub warnings: u64,
    pub subtests_passed: u64,
    /// What pytest-cov says, if it is there.
    pub coverage: Option<Coverage>,
    /// What pytest said about why it stopped before the end.
    pub stopped: Option<String>,
}

/// How much of the code ran, in percent.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Coverage {
    pub total: f64,
    pub required: Option<f64>,
    /// pytest ends with 1 then, although no test failed.
    pub is_too_low: bool,
}

/// The last line of a run.
struct End {
    at: usize,
    failed: u64,
    errors: u64,
    passed: u64,
    skipped: u64,
    deselected: u64,
    xfailed: u64,
    xpassed: u64,
    warnings: u64,
    subtests_passed: u64,
    is_empty: bool,
    is_collection: bool,
}

fn problem(reason: impl Into<String>) -> Problem {
    Problem {
        reason: reason.into(),
        failed: Vec::new(),
        count: 0,
        way_out: WAY_OUT,
    }
}

fn heading(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('=')?.strip_suffix('=')?;
    inner.trim_matches('=').strip_prefix(' ')?.strip_suffix(' ')
}

/// Whether pytest writes such a line, and cargo does not. It decides only which grammar looks at the input. Each
/// refuses the output of the other.
pub fn is_sign(line: &str) -> bool {
    const TITLES: [&str; 5] = [
        "test session starts",
        "FAILURES",
        "ERRORS",
        "short test summary info",
        "warnings summary",
    ];
    if heading(line).is_some_and(|title| TITLES.contains(&title)) {
        return true;
    }
    if line.starts_with("INTERNALERROR> ")
        || line.starts_with("ERROR: file or directory not found: ")
        || (line.starts_with("ERROR: usage: ") && line.contains("pytest"))
        || line
            .strip_prefix("pytest ")
            .is_some_and(|version| version.starts_with(|c: char| c.is_ascii_digit()))
    {
        return true;
    }
    // Results with how far the run is.
    let progress = line
        .strip_suffix("%]")
        .and_then(|line| line.rsplit_once(" ["));
    let is_progress = progress.is_some_and(|(before, percent)| {
        let word = before.trim_end().rsplit(' ').next().unwrap_or_default();
        percent.trim().parse::<u8>().is_ok()
            && !line.starts_with(' ')
            && !word.is_empty()
            && word.bytes().all(|b| b".FEsxXuyR,-".contains(&b))
    });
    is_progress || end_of(line, 0).is_some()
}

/// Whether pytest ends with such a line.
pub fn is_end(line: &str) -> bool {
    end_of(line, 0).is_some()
}

/// Reads `=== 1 failed, 2 passed in 0.01s ===`, with or without the frame.
fn end_of(line: &str, at: usize) -> Option<End> {
    let inner = if line.starts_with('=') {
        heading(line)?
    } else {
        line
    };
    let (counts, time) = inner.rsplit_once(" in ")?;
    let time = time.split_once(" (").map_or(time, |(time, _)| time);
    if !time
        .strip_suffix('s')?
        .bytes()
        .all(|b| b.is_ascii_digit() || b == b'.')
        || !time.contains('.')
    {
        return None;
    }
    let mut end = End {
        at,
        failed: 0,
        errors: 0,
        passed: 0,
        skipped: 0,
        deselected: 0,
        xfailed: 0,
        xpassed: 0,
        warnings: 0,
        subtests_passed: 0,
        is_empty: false,
        is_collection: false,
    };
    if counts == "no tests ran" {
        end.is_empty = true;
        return Some(end);
    }
    let is_collection = |text: &str| {
        text.ends_with(" tests collected")
            || text.ends_with(" test collected")
            || text.contains(" tests collected (")
    };
    if is_collection(counts) {
        end.is_collection = true;
        return Some(end);
    }
    for part in counts.split(", ") {
        let (n, word) = part.split_once(' ')?;
        let n: u64 = n.parse().ok()?;
        match word {
            "failed" => end.failed = n,
            "error" | "errors" => end.errors = n,
            "passed" => end.passed = n,
            "skipped" => end.skipped = n,
            "deselected" => end.deselected = n,
            "xfailed" => end.xfailed = n,
            "xpassed" => end.xpassed = n,
            "warning" | "warnings" => end.warnings = n,
            "subtests passed" => end.subtests_passed = n,
            // Plugins add words of their own.
            word if word.bytes().all(|b| b.is_ascii_lowercase() || b == b' ') => {}
            _ => return None,
        }
    }
    Some(end)
}

/// What pytest writes between exclamation marks: that it stopped, and why.
fn stopped(line: &str) -> Option<&str> {
    let inner = line.strip_prefix("!!")?.strip_suffix("!!")?;
    inner.trim_matches('!').strip_prefix(' ')?.strip_suffix(' ')
}

/// One failure as the list at the end names it, or a title above its traceback.
struct Listed<'a> {
    id: &'a str,
    /// `(number=1)` for a subtest.
    part: &'a str,
    is_error: bool,
    /// What stands behind the ID, all or the beginning of it.
    reason: Option<&'a str>,
}

/// Reads the output of a pytest run, without colors. `text` has something in it.
pub fn read(text: &str) -> Result<Report, Problem> {
    let mut lines = Vec::new();
    lines.extend(
        text.split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line)),
    );
    let Some(end) = lines
        .iter()
        .enumerate()
        .rev()
        .find_map(|(at, line)| end_of(line, at))
    else {
        return without_end(&lines);
    };
    let inner = one_run(&lines, end.at)?;
    // pytest says that it gave up right behind the last line of tracebacks, or behind the last line of all.
    let from = lines[..end.at]
        .iter()
        .rposition(|line| heading(line).is_some())
        .unwrap_or_default();
    let stop = lines[from..].iter().find_map(|line| stopped(line));
    let internal = lines
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("INTERNALERROR> "));
    if end.is_collection {
        return Err(problem(
            "these tests were only collected, as with `--collect-only`, and none of them ran",
        ));
    }
    let coverage = coverage_of(&lines[..end.at]);
    if end.failed.saturating_add(end.errors) == 0 {
        return good_or_nothing(text, &lines, &end, coverage, stop, internal);
    }
    check_behind(&lines[end.at + 1..])?;
    let mut report = report_of(&end, Outcome::Failed);
    if let Some(pytest) = &mut report.pytest {
        pytest.coverage = coverage.0.filter(|_| coverage.1);
        pytest.stopped = stop.map(shown).or_else(|| {
            internal.map(|error| format!("an error of pytest or a plugin: {}", shown(error)))
        });
        report.stopped_early = pytest.stopped.is_some();
    }
    name_failures(&lines, inner, &end, &mut report)?;
    let is_stopped = stop.is_some() || internal.is_some();
    check_results(&lines, &end, is_stopped)?;
    Ok(report)
}

fn report_of(end: &End, result: Outcome) -> Report {
    Report {
        v: 1,
        skill: "test-failures",
        format: Format::Pytest,
        result,
        passed: end.passed,
        failed: end.failed,
        ignored: end.skipped,
        filtered_out: end.deselected,
        pytest: Some(Counts {
            errors: end.errors,
            xfailed: end.xfailed,
            xpassed: end.xpassed,
            warnings: end.warnings,
            subtests_passed: end.subtests_passed,
            coverage: None,
            stopped: None,
        }),
        ..Report::default()
    }
}

/// Nothing failed, as the last line says. That can be good news, or no news.
fn good_or_nothing(
    text: &str,
    lines: &[&str],
    end: &End,
    (coverage, fits): (Option<Coverage>, bool),
    stop: Option<&str>,
    internal: Option<&str>,
) -> Result<Report, Problem> {
    if let Some(error) = internal {
        let error = shown(error);
        return Err(problem(format!(
            "pytest or a plugin of it had an error of its own: {error}"
        )));
    }
    if let Some(stop) = stop {
        let stop = shown(stop);
        return Err(problem(format!(
            "the run was stopped before its end: {stop}"
        )));
    }
    if end.is_empty || end.passed + end.skipped + end.xfailed + end.xpassed == 0 {
        let missing = lines
            .iter()
            .find(|line| line.starts_with("ERROR: "))
            .map_or(String::new(), |line| format!(". It says: {}", shown(line)));
        let left_out = match end.deselected {
            0 => String::new(),
            n => format!(", and {n} were left out by the selection"),
        };
        return Err(problem(format!("no test ran{left_out}{missing}")));
    }
    if let Some(line) = lines.iter().find(|line| super::is_sign_of_cargo(line)) {
        return Err(several(format!(
            "nothing failed in pytest, but cargo writes such a line: {}",
            shown(line)
        )));
    }
    let is_too_low = coverage.is_some_and(|coverage| coverage.is_too_low);
    if is_too_low && !fits {
        return Err(problem_of(&Doubt::Numbers(
            "the coverage in the table and in the line about the required one".into(),
        )));
    }
    if is_too_low {
        check_behind(&lines[end.at + 1..])?;
        check_results(lines, end, false)?;
    } else {
        gates::check(text).map_err(|doubt| problem_of(&doubt))?;
    }
    let result = if is_too_low {
        Outcome::Failed
    } else {
        Outcome::Passed
    };
    let mut report = report_of(end, result);
    if let Some(pytest) = &mut report.pytest {
        pytest.coverage = coverage;
    }
    Ok(report)
}

/// What pytest-cov says, from the last lines before the list of failures or the last line, and whether its numbers fit
/// each other. Everything that a test printed stands before other titles.
fn coverage_of(lines: &[&str]) -> (Option<Coverage>, bool) {
    let end = lines
        .iter()
        .rposition(|line| heading(line) == Some("short test summary info"))
        .unwrap_or(lines.len());
    let end = before_durations(&lines[..end]);
    let mut last = lines[..end]
        .iter()
        .rev()
        .filter(|line| !line.is_empty())
        .peekable();
    // It is the last thing that the plugin writes.
    let told = last.peek().and_then(|line| required(line));
    let (mut total, mut is_plugin) = (None, false);
    for line in last {
        if let Some(rest) = line.strip_prefix("TOTAL ") {
            let numbers = rest.trim_end().strip_suffix('%');
            total = numbers.and_then(|rest| number(rest.rsplit(' ').next()?));
        }
        is_plugin = coverage::is_heading(line);
        if is_plugin || line.starts_with('=') {
            break;
        }
    }
    let total = total.filter(|_| is_plugin);
    let Some(told) = told else {
        let coverage = total.map(|total| Coverage {
            total,
            required: None,
            is_too_low: false,
        });
        return (coverage, true);
    };
    let is_same = total.is_none_or(|total| (total - told.total).abs() <= 1.0);
    let is_low = told.required.is_none_or(|required| told.total <= required);
    (Some(told), is_same && (is_low || !told.is_too_low))
}

/// Where the section of `--durations` begins, if it is the last one. pytest writes it behind that of the plugin.
fn before_durations(lines: &[&str]) -> usize {
    let title = lines.iter().rposition(|line| heading(line).is_some());
    title
        .filter(|at| heading(lines[*at]).is_some_and(gates::is_slowest))
        .filter(|at| {
            let mut rest = lines[at + 1..].iter();
            rest.all(|line| line.is_empty() || gates::is_duration(line))
        })
        .unwrap_or(lines.len())
}

fn number(text: &str) -> Option<f64> {
    text.parse().ok().filter(|n: &f64| n.is_finite())
}

/// Reads `FAIL Required test coverage of 90% not reached. Total coverage: 56.25%`. Version 7 also writes a line with
/// `ERROR` behind the results. That one alone leads to a refusal.
fn required(line: &str) -> Option<Coverage> {
    let is_too_low = line.starts_with("FAIL ");
    let rest = line.strip_prefix("FAIL ").unwrap_or(line);
    let (required, rest) = rest
        .strip_prefix("Required test coverage of ")?
        .split_once(if is_too_low {
            "% not reached. "
        } else {
            "% reached. "
        })?;
    Some(Coverage {
        total: number(rest.strip_prefix("Total coverage: ")?.strip_suffix('%')?)?,
        required: Some(number(required)?),
        is_too_low,
    })
}

fn problem_of(doubt: &Doubt) -> Problem {
    problem(match doubt {
        Doubt::CutOff => "the last line has no end, so the output was cut off".to_owned(),
        Doubt::Mark(line) => format!(
            "the last line tells of no failure, but this looks like one, or like text of a test: {}",
            shown(line)
        ),
        Doubt::Unknown(line) => format!(
            "nothing failed as far as it can tell, but this is no line that it knows from a good run, so a plugin, a test with `-s` or something else wrote it: {}",
            shown(line)
        ),
        Doubt::Section(title) => format!(
            "nothing failed as far as it can tell, but it does not know what the section `{}` says, which a plugin or `-rA` or `-rP` adds. Run pytest without it, for a plugin with `-p no:NAME` or without its options",
            shown(title)
        ),
        Doubt::Numbers(what) => format!(
            "nothing failed as far as it can tell, but the numbers do not fit each other, so something is missing or mixed in: {}",
            shown(what)
        ),
        Doubt::NoProgress => "nothing failed as far as it can tell, but no line says how far the run was, such as `[100%]`. A run that a test ended before the others looks the same, so add `--capture=fd -o console_output_style=progress`, which also overrides the settings of the project".to_owned(),
        Doubt::Nothing => "no test ran, because whole files were skipped".to_owned(),
        Doubt::Unfinished => {
            "the results do not add up to a whole run, so the output was cut off or something is missing".to_owned()
        }
    })
}

/// Behind its last line, pytest only says that a test called `pytest.exit`. Anything else can be a second run. In a
/// good run, the gates look at that too.
fn check_behind(lines: &[&str]) -> Result<(), Problem> {
    let other = lines
        .iter()
        .find(|line| !line.trim().is_empty() && stopped(line).is_none());
    other.map_or(Ok(()), |line| {
        Err(several(format!(
            "behind the last line stands something that pytest does not write there, so it can be another run: {}",
            shown(line)
        )))
    })
}

const SEVERAL: &str = "the input seems to hold several runs, or the output of one that was cut off";

fn several(reason: impl Into<String>) -> Problem {
    Problem {
        way_out: ". Run each of them in a pipe of its own. The exit code of a pipe with several tells only how the last one ended",
        ..problem(reason)
    }
}

/// Refuses the output of several runs. A test can print a whole run too, and that stands below the title for captured
/// output, in front of another title. Wherever else a last line stands, it is that of a run before this one, or
/// nobody can tell. Returns the line behind the last one that a test printed.
fn one_run(lines: &[&str], end: usize) -> Result<usize, Problem> {
    let mut has_failures = false;
    let mut is_captured = false;
    let mut inner = 0;
    // With `-qq`, a run has no last line. So its results, or its list, stand in front of what begins the next one.
    let (mut has_head, mut has_results, mut has_list) = (false, false, false);
    let mut open = 0_usize;
    for (at, line) in lines[..end].iter().enumerate() {
        has_failures |= matches!(heading(line), Some("FAILURES" | "ERRORS" | "PASSES"));
        is_captured |= has_failures && captured(line).is_some();
        // After that, pytest runs nothing, so what has a last line is another run.
        if !is_captured && line.starts_with("ERROR: usage: ") {
            return Err(several(SEVERAL));
        }
        let section = heading(line);
        // The one of a run that ended in the middle of a line has the next one behind it.
        if line.ends_with('=') && line.contains("= test session starts =") {
            if (has_results || has_head || !line.starts_with('=')) && !is_captured {
                return Err(several(SEVERAL));
            }
            has_head = true;
            open += usize::from(is_captured);
        }
        if !is_captured {
            if has_list && section.is_some() {
                return Err(several(SEVERAL));
            }
            has_list |= section == Some("short test summary info");
            // A wrong argument is told in front of the head.
            let is_early = line.starts_with("ERROR: file or directory not found: ")
                || section == Some("test session starts");
            has_results |= (is_sign(line) && !is_early)
                || failed_in_line(line).is_some()
                || letters(line, b'F') + letters(line, b'E') > 0;
        }
        if end_of(line, at).is_some() {
            open = open.saturating_sub(1);
            let next = lines[at + 1..end]
                .iter()
                .find(|line| !line.trim().is_empty());
            let is_title = |line: &&&str| {
                let is_section = matches!(
                    heading(line),
                    Some(
                        "FAILURES"
                            | "PASSES"
                            | "warnings summary"
                            | "short test summary info"
                            | "tests coverage"
                    )
                );
                is_section || title(line).is_some() || captured(line).is_some()
            };
            if !is_captured || next.filter(is_title).is_none() {
                return Err(several(SEVERAL));
            }
            inner = at + 1;
        }
        // A run of cargo that failed before anything that a test of this one printed.
        if !is_captured && super::is_failure_of_cargo(line) {
            return Err(several(SEVERAL));
        }
    }
    // Below what a test printed began a run that has no end of its own. So the last line is that of this one.
    if open > 0 {
        return Err(several(SEVERAL));
    }
    Ok(inner)
}

/// Refuses if the results show more failures than the last line counts, or if that has fewer tests than were
/// collected. They are those of a run before it, which had no last line of its own.
fn check_results(lines: &[&str], end: &End, is_stopped: bool) -> Result<(), Problem> {
    let is_title = |line: &str| {
        matches!(
            heading(line),
            Some("FAILURES" | "ERRORS" | "short test summary info")
        )
    };
    let results = lines[..end.at].iter().take_while(|line| !is_title(line));
    let (mut failed, mut errors, mut selected) = (0_u64, 0_u64, 0);
    for line in results {
        failed += letters(line, b'F');
        errors += letters(line, b'E');
        match failed_in_line(line) {
            Some(listed) if listed.is_error => errors += 1,
            Some(listed) if listed.part.is_empty() => failed += 1,
            _ => {}
        }
        selected = gates::selected(line).unwrap_or(selected);
    }
    let all = [
        end.passed,
        end.skipped,
        end.xfailed,
        end.xpassed,
        end.failed,
        end.errors,
    ];
    let all = all.into_iter().fold(0, u64::saturating_add);
    // A subtest that failed counts too, but has a letter of its own.
    let list = lines[..end.at]
        .iter()
        .rev()
        .take_while(|line| heading(line).is_none());
    let parts = list.filter(|line| line.starts_with("SUBFAILED")).count() as u64;
    if failed > end.failed.saturating_sub(parts) || errors > end.errors {
        return Err(several(
            "more tests failed than the last line counts, so the input seems to hold several runs",
        ));
    }
    // If a file could not be read, the head says so too, and then it is not one that `selected` knows.
    let first = lines[..end.at].iter().find_map(|line| title(line));
    if selected > 0 && first.is_some_and(|first| first.starts_with("ERROR collecting ")) {
        return Err(several(SEVERAL));
    }
    if all < selected && !is_stopped {
        return Err(several(format!(
            "{selected} tests were to run, and the last line counts {all}, so the input seems to hold several runs"
        )));
    }
    Ok(())
}

/// How often this letter stands in a line of results, such as `test_a.py .F.E   [ 40%]`.
fn letters(line: &str, letter: u8) -> u64 {
    let line = line
        .strip_suffix(']')
        .and_then(|line| line.rsplit_once(" ["))
        .map_or(line, |(line, _)| line)
        .trim_end();
    let (file, results) = line.rsplit_once(' ').unwrap_or(("", line));
    let is_file = file.is_empty() || (file.contains('.') && !file.contains(' '));
    if !is_file || !results.bytes().all(|b| b".FEsxXuyR".contains(&b)) {
        return 0;
    }
    results.bytes().map(|b| u64::from(b == letter)).sum()
}

/// Why there is no last line. A crash of the interpreter leaves its own word.
fn without_end(lines: &[&str]) -> Result<Report, Problem> {
    const FATAL: &str = "Fatal Python error: ";
    if let Some((at, before, how)) = lines.iter().enumerate().find_map(|(at, line)| {
        let (before, how) = line.split_once(FATAL)?;
        Some((at, before, how))
    }) {
        return Ok(crashed(lines, at, before, how));
    }
    let failed: Vec<_> = lines
        .iter()
        .filter_map(|line| failed_in_line(line))
        .map(|listed| shown(listed.id))
        .collect();
    let first = |start: &str| lines.iter().find(|line| line.starts_with(start));
    let reason = if let Some(error) = lines
        .iter()
        .rev()
        .find_map(|line| line.strip_prefix("INTERNALERROR> "))
    {
        format!(
            "pytest or a plugin of it had an error of its own: {}",
            shown(error)
        )
    } else if let Some(usage) = lines.iter().find_map(|line| line.split_once(": error: ")) {
        format!(
            "pytest did not understand its arguments: {}",
            shown(usage.1)
        )
    } else if let Some(line) = first("ERROR: ") {
        format!("pytest ran nothing. It says: {}", shown(line))
    } else {
        "there is no last line such as `1 failed, 2 passed in 0.12s`, which `-qq` leaves out. So the output was cut off, or the process ended in the middle of a test, as with `os._exit`"
            .to_owned()
    };
    Err(Problem {
        count: failed.len(),
        failed: failed.into_iter().take(IN_FULL).collect(),
        ..problem(reason)
    })
}

/// The interpreter itself died. It writes the functions that were running, the innermost first.
fn crashed(lines: &[&str], at: usize, before: &str, how: &str) -> Report {
    let mut end = End {
        at,
        failed: 0,
        errors: 0,
        passed: 0,
        skipped: 0,
        deselected: 0,
        xfailed: 0,
        xpassed: 0,
        warnings: 0,
        subtests_passed: 0,
        is_empty: false,
        is_collection: false,
    };
    // What the lines of results say, as far as the run came.
    let mut names = Vec::new();
    for line in lines[..at].iter().copied().chain([before]) {
        if let Some(listed) = failed_in_line(line) {
            names.push(listed.id);
        }
        if line.contains("::") {
            for (word, count) in [
                (" PASSED", &mut end.passed),
                (" FAILED", &mut end.failed),
                (" ERROR", &mut end.errors),
                (" SKIPPED", &mut end.skipped),
            ] {
                *count += u64::from(line.contains(word) && line.trim_end().ends_with("%]"));
            }
            continue;
        }
        let body = line
            .strip_suffix("%]")
            .and_then(|line| line.rsplit_once(" ["))
            .map_or(line, |(body, _)| body);
        let characters = body.trim_end().rsplit(' ').next().unwrap_or_default();
        if !line.starts_with(' ') && characters.bytes().all(|b| b".FEsxX".contains(&b)) {
            for character in characters.bytes() {
                *match character {
                    b'.' => &mut end.passed,
                    b'F' => &mut end.failed,
                    b'E' => &mut end.errors,
                    b's' => &mut end.skipped,
                    b'x' => &mut end.xfailed,
                    _ => &mut end.xpassed,
                } += 1;
            }
        }
    }
    let stack = &lines[at + 1..];
    let frame = stack.iter().find_map(|line| {
        let (file, function) = line.trim().strip_prefix("File \"")?.rsplit_once(" in ")?;
        let (file, place) = file.split_once("\", line ")?;
        let file = file.rsplit(['/', '\\']).next().unwrap_or(file);
        function
            .starts_with("test")
            .then(|| format!("{function} at {file}:{place}"))
    });
    let running = before.trim_end();
    let test = if running.contains("::") {
        Some(shown(running))
    } else {
        frame.map(|frame| shown(&frame))
    };
    let stack: Vec<_> = stack
        .iter()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let mut report = report_of(&end, Outcome::Failed);
    let known: Vec<_> = names
        .iter()
        .take(IN_FULL + NAMED)
        .map(|id| name_of(id, None))
        .collect();
    report.failures_not_listed = usize::try_from(end.failed.saturating_add(end.errors))
        .unwrap_or(usize::MAX)
        .saturating_sub(known.len());
    report.more_failures = known;
    report.crashed.push(Crash {
        binary: None,
        rerun: None,
        how: shown(&format!("Fatal Python error: {how}")),
        test,
        without_result: None,
        output: stack
            .iter()
            .take(OUTPUT_LINES)
            .map(|line| Cut::of(line))
            .collect(),
        lines_cut: stack.len().saturating_sub(OUTPUT_LINES),
    });
    report
}

/// The test that failed according to a line of `-v`, with or without xdist.
fn failed_in_line(line: &str) -> Option<Listed<'_>> {
    if line.starts_with(' ') {
        return None;
    }
    let of = |id, part, is_error| {
        Some(Listed {
            id,
            part,
            is_error,
            reason: None,
        })
    };
    if let Some(rest) = line.strip_prefix("[gw") {
        let (_, rest) = rest.split_once("%] ")?;
        let (word, id) = rest.split_once(' ')?;
        return match word {
            "FAILED" => of(id.trim_end(), "", false),
            "ERROR" => of(id.trim_end(), "", true),
            _ => subtest(rest).and_then(|(part, id)| of(id.trim_end(), part, false)),
        };
    }
    let body = line
        .strip_suffix("%]")
        .and_then(|line| line.rsplit_once(" ["))
        .map(|(body, _)| body.trim_end())?;
    if !body.contains("::") {
        return None;
    }
    if let Some(id) = body.strip_suffix(" FAILED") {
        return of(id, "", false);
    }
    if let Some(id) = body.strip_suffix(" ERROR") {
        return of(id, "", true);
    }
    let (id, part) = body.split_once(" SUBFAILED")?;
    of(id, part, false)
}

/// Splits `SUBFAILED[part] (number=2) test_a.py::test_b` into the part and the rest.
fn subtest(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("SUBFAILED")?;
    // The description ends before the last space in front of the first `::`, because no path begins behind it.
    let test = rest.find("::")?;
    let at = rest[..test].rfind(' ')?;
    Some((rest[..at].trim(), &rest[at + 1..]))
}

/// The lines of `short test summary info` that name a failure.
fn in_summary<'a>(lines: &[&'a str]) -> Vec<Listed<'a>> {
    let mut all = Vec::new();
    for line in lines {
        let (part, rest, is_error) = if let Some(rest) = line.strip_prefix("FAILED ") {
            ("", rest, false)
        } else if let Some(rest) = line.strip_prefix("ERROR ") {
            ("", rest, true)
        } else if let Some((part, rest)) = subtest(line) {
            (part, rest, false)
        } else {
            continue;
        };
        all.push(Listed {
            id: rest,
            part,
            is_error,
            reason: None,
        });
    }
    all
}

/// The title above the traceback of a failure, without its frame.
fn title(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('_')?.strip_suffix('_')?;
    let inner = inner.trim_matches('_');
    // A name can begin or end with that character too. pytest puts spaces around it.
    inner.strip_prefix(' ')?.strip_suffix(' ')
}

/// How the title above the traceback names a test: without its file, and with dots between classes.
fn as_title(id: &str) -> String {
    let (path, rest) = id.split_once("::").unwrap_or(("", id));
    let (function, parameters) = rest
        .split_once('[')
        .map_or((rest, None), |(a, b)| (a, Some(b)));
    let name = function.replace("::", ".");
    match parameters {
        Some(parameters) => format!("{name}[{parameters}"),
        None if path.is_empty() => id.to_owned(),
        None => name,
    }
}

fn name_of(id: &str, phase: Option<String>) -> Name {
    Name {
        name: shown(id),
        binary: None,
        rerun: None,
        phase,
    }
}

/// Finds a name and a reason for each failure that the last line counts.
fn name_failures(
    lines: &[&str],
    inner: usize,
    end: &End,
    report: &mut Report,
) -> Result<(), Problem> {
    let expected = usize::try_from(end.failed.saturating_add(end.errors)).unwrap_or(usize::MAX);
    let body = &lines[..end.at];
    // The last such title is that of pytest, because everything that a test printed stands before it. Without a list,
    // as with `-rN`, it can be that of a run that a test printed.
    let summary = body
        .iter()
        .rposition(|line| heading(line) == Some("short test summary info"))
        .filter(|at| *at >= inner);
    let tracebacks = &body[..summary.unwrap_or(body.len())];
    let titles = titles(tracebacks);
    let mut listed = summary.map_or_else(Vec::new, |at| in_summary(&body[at..]));
    split_reasons(&mut listed, &titles);
    if listed.len() > expected {
        // With `-vv` or `CI`, a reason has all of its lines, and one can look like a name.
        listed.retain(|failure| titles.contains_key(title_for(failure).as_str()));
    }
    if listed.len() != expected {
        let verbose: Vec<_> = body
            .iter()
            .filter_map(|line| failed_in_line(line))
            .collect();
        if verbose.len() == expected {
            listed = verbose;
        }
    }
    if listed.len() > expected {
        let mut names = listed.iter().map(|failure| shown(failure.id));
        return Err(Problem {
            count: listed.len(),
            failed: names.by_ref().take(IN_FULL).collect(),
            ..problem(format!(
                "the last line counts {}, and the list above it names more, so something is mixed in",
                counted(expected, "failure")
            ))
        });
    }
    if listed.len() < expected {
        // Without a list, as with `-rN`, only the titles are left.
        let ordered = in_titles(tracebacks);
        if ordered.len() == expected {
            listed = ordered;
        }
    }
    // The first traceback is always that of a failure that the list has. If not, the list is that of a run that a
    // test printed, and the end of the real one is missing.
    let first = in_titles(tracebacks).first().map(|failure| failure.id);
    let is_listed = |first: &str| {
        listed
            .iter()
            .any(|failure| titles_of(failure).iter().any(|(_, name)| name == first))
    };
    if !listed.is_empty() && !first.is_none_or(is_listed) {
        return Err(problem(format!(
            "the list of failures does not have the first one with a traceback, so the output was cut off or something is mixed in: {}",
            shown(first.unwrap_or_default())
        )));
    }
    // With `-v`, each failure is named twice.
    let mut named = body
        .iter()
        .take_while(|line| heading(line).is_none_or(|title| title == "test session starts"));
    let is_missing = |line: &&str| {
        failed_in_line(line).is_some_and(|seen| listed.iter().all(|failure| failure.id != seen.id))
    };
    if listed.len() == expected && named.any(is_missing) {
        return Err(several(SEVERAL));
    }
    let blocks = blocks(tracebacks, &listed);
    for (failure, block) in listed.iter().zip(blocks) {
        let (phase, section) = block.unwrap_or_default();
        let phase = phase.map(str::to_owned).or_else(|| phase_of(failure));
        if report.failures.len() < IN_FULL {
            let mut parts = parts_of(section);
            if let (true, Some(reason)) = (parts.causes.is_empty(), failure.reason) {
                parts.causes.push(Block {
                    message: vec![reason],
                    ..Block::default()
                });
            }
            let told: Failure = parts.within_limits(failure.id);
            report.failures.push(Failure {
                name: name_of(failure.id, phase.map(|phase| shown(&phase))),
                ..told
            });
        } else if report.more_failures.len() < NAMED {
            let phase = phase.map(|phase| shown(&phase));
            report.more_failures.push(name_of(failure.id, phase));
        }
    }
    let held = report.failures.len() + report.more_failures.len();
    report.failures_not_listed = expected - held;
    Ok(())
}

/// When something failed, if that was not in the test itself.
fn phase_of(failure: &Listed) -> Option<String> {
    if !failure.part.is_empty() {
        return Some(format!("subtest {}", failure.part));
    }
    failure.is_error.then(|| {
        if failure.id.contains("::") {
            "setup or teardown".into()
        } else {
            "collection".into()
        }
    })
}

/// Separates the ID from the reason behind it. An ID can hold ` - ` itself, so the titles above the tracebacks
/// decide. Without them, as with `--tb=no`, parameters end at the first bracket with a usual reason behind it, or
/// else at the last one: a name with a part of the reason is better than a part of a name.
fn split_reasons<'a>(listed: &mut [Listed<'a>], titles: &HashMap<&'a str, Vec<usize>>) {
    /// Places that are looked at in one line. No name has more.
    const MOST: usize = 50;
    for failure in listed {
        let line = failure.id;
        let is_known = |id: &str| {
            let title = as_title(id);
            [
                "",
                "ERROR at setup of ",
                "ERROR at teardown of ",
                "ERROR collecting ",
                "[doctest] ",
            ]
            .iter()
            .any(|start| titles.contains_key(format!("{start}{title}").as_str()))
        };
        let mut cuts: Vec<usize> = line
            .match_indices(" - ")
            .map(|(at, _)| at)
            .take(MOST)
            .collect();
        cuts.push(line.len());
        let known = cuts.iter().find(|at| is_known(&line[..**at]));
        let parameters = line
            .find("::")
            .and_then(|at| line[at..].find('[').map(|n| at + n));
        let ends = |at: &&usize| line[..**at].ends_with(']');
        let cut = known.or_else(|| match parameters {
            Some(from) if cuts[0] > from => cuts
                .iter()
                .filter(ends)
                .find(|at| line.get(**at + 3..).is_none_or(is_reason))
                .or_else(|| cuts.iter().rev().find(ends)),
            _ => cuts.first(),
        });
        let at = cut.copied().unwrap_or(line.len());
        failure.id = line[..at].trim_end();
        failure.reason = line
            .get(at + 3..)
            .filter(|reason| !reason.trim().is_empty());
    }
}

/// Whether this begins as the message of an error does, such as `ValueError: no` or `assert 1 == 2`.
fn is_reason(text: &str) -> bool {
    let is_word = |c: char| c.is_ascii_alphanumeric() || "_.".contains(c);
    text.starts_with("assert ")
        || text
            .split_once(':')
            .is_some_and(|(word, _)| !word.is_empty() && word.chars().all(is_word))
}

/// All lines that look like the title of a traceback, and where they are.
fn titles<'a>(lines: &[&'a str]) -> HashMap<&'a str, Vec<usize>> {
    let mut all: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, line) in lines.iter().enumerate() {
        if let Some(title) = title(line) {
            all.entry(title).or_default().push(at);
        }
    }
    all
}

fn title_for(failure: &Listed) -> String {
    let title = as_title(failure.id);
    if failure.part.is_empty() {
        title
    } else {
        format!("{title} {}", failure.part)
    }
}

/// The failures that the titles name, if there is no list. A title has no file.
fn in_titles<'a>(lines: &[&'a str]) -> Vec<Listed<'a>> {
    let from = lines
        .iter()
        .position(|line| matches!(heading(line), Some("FAILURES" | "ERRORS")));
    let titles = lines[from.unwrap_or(lines.len())..]
        .iter()
        .filter_map(|line| title(line));
    titles
        .map(|title| Listed {
            id: title,
            part: "",
            is_error: title.starts_with("ERROR "),
            reason: None,
        })
        .collect()
}

type Section<'b, 'a> = (Option<&'static str>, &'b [&'a str]);

/// What the title above the traceback of a failure can be, and what that says about when it failed.
fn titles_of(failure: &Listed) -> Vec<(Option<&'static str>, String)> {
    let title = title_for(failure);
    if failure.is_error {
        vec![
            (Some("setup"), format!("ERROR at setup of {title}")),
            (Some("teardown"), format!("ERROR at teardown of {title}")),
            (Some("collection"), format!("ERROR collecting {title}")),
            (Some("setup"), failure.id.to_owned()),
        ]
    } else {
        // xdist has only the file of a test whose worker died.
        let file = failure.id.split("::").next().unwrap_or_default().to_owned();
        vec![
            (None, title.clone()),
            (None, format!("[doctest] {title}")),
            (None, file),
        ]
    }
}

/// Whether the traceback below this title is that of a failure with this reason. The list has the beginning of the
/// first line, with dots at its end if it was too long.
fn has_reason(lines: &[&str], reason: Option<&str>) -> bool {
    let Some(reason) = reason else {
        return true;
    };
    let reason = reason.trim_end();
    let reason = reason.strip_suffix("...").unwrap_or(reason).trim_end();
    let is_there = |line: &&str| line.contains(reason);
    parts_of(lines)
        .causes
        .iter()
        .any(|cause| cause.message.iter().any(is_there))
}

/// The lines below the title of each of these failures, and whether it says when that was. `None` if there is none
/// that fits the reason in the list, and then that reason is all there is to tell.
fn blocks<'b, 'a>(lines: &'b [&'a str], listed: &[Listed]) -> Vec<Option<Section<'b, 'a>>> {
    /// Titles of one name that are looked at for one failure. A test that prints more of them gets no traceback.
    const MOST: usize = 20;
    let titles = titles(lines);
    let mut places: Vec<usize> = titles.values().flatten().copied().collect();
    places.sort_unstable();
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut found = Vec::new();
    let mut last = 0;
    // The sections of tracebacks come in the order in which the tests ended, and so does the list. What a test
    // printed can hold the title of another one, so the first one behind the title before is taken that has the
    // reason of the list below it.
    for failure in listed {
        let place = titles_of(failure).into_iter().find_map(|(phase, name)| {
            let own = titles.get(name.as_str())?;
            let from = used.get(&name).copied().unwrap_or_default().min(own.len());
            let later = from + own[from..].partition_point(|at| *at < last);
            let fits = |n: &usize| {
                let at = own[*n];
                let next = places.get(places.partition_point(|place| *place <= at));
                has_reason(
                    &lines[at + 1..next.copied().unwrap_or(lines.len())],
                    failure.reason,
                )
            };
            let n = (later..own.len())
                .take(MOST)
                .find(fits)
                .or_else(|| (from..later).take(MOST).find(fits))?;
            used.insert(name, n + 1);
            Some((phase, own[n]))
        });
        if let Some((_, at)) = place {
            last = at;
        }
        found.push(place);
    }
    let mut starts: Vec<usize> = found.iter().flatten().map(|(_, at)| *at).collect();
    starts.sort_unstable();
    // The title of a section ends the last block of the one before. A test can print that too, so only the last one
    // in front of the next failure counts.
    let is_end = |line: &str, is_error: bool| match heading(line) {
        Some("FAILURES") => is_error,
        Some(title) => {
            matches!(title, "warnings summary" | "PASSES" | "tests coverage")
                || title.starts_with("slowest ")
        }
        None => coverage::is_heading(line) || line.starts_with("- generated xml file: "),
    };
    found
        .into_iter()
        .zip(listed)
        .map(|(place, failure)| {
            let (phase, at) = place?;
            let next = starts[starts.partition_point(|start| *start <= at)..]
                .first()
                .copied();
            let is_last = next.is_none();
            let below = &lines[at + 1..next.unwrap_or(lines.len())];
            // Between two failures of one section there is nothing else.
            let end = below
                .iter()
                .rposition(|line| is_end(line, failure.is_error))
                .filter(|_| is_last || failure.is_error);
            Some((phase, &below[..end.unwrap_or(below.len())]))
        })
        .collect()
}

/// Whether this line begins what a test wrote, such as `--- Captured stdout call ---`.
fn captured(line: &str) -> Option<&str> {
    let inner = line.strip_prefix("--")?.strip_suffix("--")?;
    let title = inner
        .trim_matches('-')
        .strip_prefix(' ')?
        .strip_suffix(' ')?;
    title.starts_with("Captured ").then_some(title)
}

/// The place in `path.py:12: ValueError` or `path.py:12: in function`.
fn place_in(line: &str) -> Option<&str> {
    if line.starts_with([' ', '>', 'E']) && !line.starts_with("E/") {
        return None;
    }
    for (at, _) in line.match_indices(": ") {
        let (place, rest) = line.split_at(at);
        let number = place.rsplit(':').next()?;
        let is_number = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
        let word = rest[2..].split(' ').next().unwrap_or_default();
        let is_end = rest.len() == 2 || word == "in" || rest[2..].trim_end() == word;
        if is_number && place.len() > number.len() + 1 && is_end {
            return Some(place);
        }
    }
    None
}

/// Takes apart what stands below the title of one failure.
fn parts_of<'a>(section: &[&'a str]) -> Parts<'a> {
    let mut parts = Parts::default();
    let section = trimmed(section);
    let output = section
        .iter()
        .position(|line| captured(line).is_some())
        .unwrap_or(section.len());
    parts.output = section[output..]
        .iter()
        .map(|line| captured(line).unwrap_or(line))
        .collect();
    let is_link = |line: &&str| {
        *line == "The above exception was the direct cause of the following exception:"
            || *line == "During handling of the above exception, another exception occurred:"
    };
    for segment in section[..output].split(is_link) {
        // xdist says which worker ran it.
        let segment: Vec<&str> = segment
            .iter()
            .copied()
            .filter(|line| !(line.starts_with("[gw") && line.contains("] ")))
            .collect();
        if trimmed(&segment).is_empty() {
            continue;
        }
        let place = segment.iter().rev().find_map(|line| place_in(line));
        let is_message = |line: &&&str| line.starts_with("E  ") || **line == "E";
        let mut message: Vec<&str> = segment
            .iter()
            .filter(is_message)
            .map(|line| &line[1..])
            .collect();
        let is_text = |line: &&str| !line.trim().is_empty();
        let mut used = message.len() + usize::from(place.is_some());
        if message.is_empty() {
            let native = segment
                .iter()
                .rposition(|line| line.trim_start().starts_with("File \""));
            let is_native = segment
                .iter()
                .any(|line| line.starts_with("Traceback (most recent call last)"));
            // The words of the error stand behind the last frame, at the start of a line. Everything else that is
            // no traceback is a message as a whole.
            let from = match native.filter(|_| is_native) {
                Some(at) => {
                    at + segment[at..]
                        .iter()
                        .position(|line| !line.starts_with(' '))
                        .unwrap_or(0)
                }
                None => 0,
            };
            message = segment[from..]
                .iter()
                .copied()
                .filter(|line| place_in(line).is_none())
                .collect();
            used =
                message.iter().filter(|line| is_text(line)).count() + usize::from(place.is_some());
        } else {
            let indent = |line: &&str| line.len() - line.trim_start().len();
            let least = message
                .iter()
                .filter(|line| is_text(line))
                .map(indent)
                .min()
                .unwrap_or(0);
            for line in &mut message {
                *line = line.get(least..).unwrap_or_default();
            }
        }
        let all = segment.iter().filter(|line| is_text(line)).count();
        parts.skipped += all.saturating_sub(used);
        parts.causes.push(Block {
            place,
            thread: None,
            message,
        });
    }
    parts
}

#[cfg(test)]
mod tests;
