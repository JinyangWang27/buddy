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
    one_run(&lines, end.at)?;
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
    let mut report = report_of(&end, Outcome::Failed);
    if let Some(pytest) = &mut report.pytest {
        pytest.coverage = coverage.0.filter(|_| coverage.1);
        pytest.stopped = stop.map(shown).or_else(|| {
            internal.map(|error| format!("an error of pytest or a plugin: {}", shown(error)))
        });
        report.stopped_early = pytest.stopped.is_some();
    }
    name_failures(&lines, &end, &mut report)?;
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
    let is_too_low = coverage.is_some_and(|coverage| coverage.is_too_low);
    if is_too_low && !fits {
        return Err(problem_of(&Doubt::Numbers(
            "the coverage in the table and in the line about the required one".into(),
        )));
    }
    if !is_too_low {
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
        Doubt::Nothing => "no test ran, because whole files were skipped".to_owned(),
        Doubt::Unfinished => {
            "the results do not add up to a whole run, so the output was cut off or something is missing".to_owned()
        }
    })
}

/// Refuses the output of several runs. What a test printed can look like that too, and then nobody can tell.
fn one_run(lines: &[&str], end: usize) -> Result<(), Problem> {
    let next = |at: usize| lines[at + 1..].iter().find(|line| !line.trim().is_empty());
    let starts_run = |line: &&&str| {
        heading(line) == Some("test session starts") || super::is_sign_of_cargo(line)
    };
    let is_second = (0..=end)
        .any(|at| end_of(lines[at], at).is_some() && next(at).filter(starts_run).is_some());
    if is_second {
        return Err(Problem {
            way_out: ". Run each of them in a pipe of its own. The exit code of a pipe with several tells only how the last one ended",
            ..problem("the input seems to hold several runs")
        });
    }
    Ok(())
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
fn name_failures(lines: &[&str], end: &End, report: &mut Report) -> Result<(), Problem> {
    let expected = usize::try_from(end.failed.saturating_add(end.errors)).unwrap_or(usize::MAX);
    let body = &lines[..end.at];
    // The last such title is that of pytest, because everything that a test printed stands before it.
    let summary = body
        .iter()
        .rposition(|line| heading(line) == Some("short test summary info"));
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

/// The lines below the title of each of these failures, and whether it says when that was.
fn blocks<'b, 'a>(lines: &'b [&'a str], listed: &[Listed]) -> Vec<Option<Section<'b, 'a>>> {
    let titles = titles(lines);
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut found = Vec::new();
    let mut last = 0;
    // The sections of tracebacks come in the order in which the tests ended, and so does the list. What a test
    // printed can hold the title of another one, so the first one that comes after the title before is taken.
    for failure in listed {
        let title = title_for(failure);
        let mut names: Vec<(Option<&'static str>, String)> = Vec::new();
        if failure.is_error {
            names.push((Some("setup"), format!("ERROR at setup of {title}")));
            names.push((Some("teardown"), format!("ERROR at teardown of {title}")));
            names.push((Some("collection"), format!("ERROR collecting {title}")));
            names.push((Some("setup"), failure.id.to_owned()));
        } else {
            names.push((None, title.clone()));
            names.push((None, format!("[doctest] {title}")));
            // xdist has only the file of a test whose worker died.
            let file = failure.id.split("::").next().unwrap_or_default();
            names.push((None, file.to_owned()));
        }
        let place = names.into_iter().find_map(|(phase, name)| {
            let places = titles.get(name.as_str())?;
            let from = used.get(&name).copied().unwrap_or_default();
            let later = places[from.min(places.len())..]
                .iter()
                .position(|at| *at >= last);
            let n = from + later.unwrap_or(0);
            let at = *places.get(n)?;
            used.insert(name, n + 1);
            Some((phase, at))
        });
        if let Some((_, at)) = place {
            last = at;
        }
        found.push(place);
    }
    let mut starts: Vec<usize> = found.iter().flatten().map(|(_, at)| *at).collect();
    starts.sort_unstable();
    let ends: Vec<usize> = (0..lines.len())
        .filter(|at| {
            matches!(
                heading(lines[*at]),
                Some("FAILURES" | "warnings summary" | "PASSES")
            )
        })
        .collect();
    found
        .into_iter()
        .map(|place| {
            let (phase, at) = place?;
            let next = starts[starts.partition_point(|start| *start <= at)..]
                .first()
                .copied();
            let next = next.unwrap_or(lines.len());
            // The title of a section ends the last block of the one before. A test can print that too, so only the
            // last one counts.
            let section = ends[..ends.partition_point(|end| *end < next)]
                .last()
                .filter(|end| **end > at);
            Some((phase, &lines[at + 1..section.copied().unwrap_or(next)]))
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
