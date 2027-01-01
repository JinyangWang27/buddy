//! The two gates that a run of pytest has to pass before it is called good. They share nothing with the reader of
//! failures, and next to nothing with each other: the first looks at each line alone for a mark that pytest, Python
//! or a plugin leaves when something went wrong. The second knows every line that a good run may have, their order,
//! and how the numbers in them depend on each other.

use std::collections::BTreeMap;

use super::coverage;

/// What is in the way of good news.
#[derive(Clone, Debug, PartialEq)]
pub enum Doubt {
    /// The last line has no end.
    CutOff,
    /// A mark of failure stands in this line.
    Mark(String),
    /// A line that no good run has, as far as this knows.
    Unknown(String),
    /// A section with text that anything can stand in, such as that of a plugin.
    Section(String),
    /// Numbers that contradict each other.
    Numbers(String),
    /// No line says how far the run was. If a test ends the run, pytest leaves that out, and says so only behind the
    /// last line.
    NoProgress,
    /// No test has a result, although nothing went wrong.
    Nothing,
    /// The lines end before the run does, or it begins somewhere in the middle.
    Unfinished,
}

/// Looks at all of the output, without colors. `text` has at least one line.
pub fn check(text: &str) -> Result<(), Doubt> {
    if !text.ends_with('\n') {
        return Err(Doubt::CutOff);
    }
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    if let Some(line) = lines.iter().find(|line| is_mark(line)) {
        return Err(Doubt::Mark((*line).to_owned()));
    }
    only_known_lines(&lines)
}

/// Whether a line shows that something went wrong. Text that a test chose can only be behind something else in a
/// good run, such as spaces or the name of a file, so only the places count in which pytest puts such a mark.
pub fn is_mark(line: &str) -> bool {
    const STARTS: [&str; 15] = [
        "FAILED ",
        "ERROR ",
        "ERROR:",
        "SUBFAILED ",
        "SUBFAILED(",
        "SUBFAILED[",
        "FAIL ",
        "INTERNALERROR",
        "!!!",
        "E  ",
        ">  ",
        "Traceback (",
        "____",
        "worker '",
        "replacing crashed worker",
    ];
    // pytest-cov frames its heading as pytest does that of a traceback.
    let is_start = |start: &&str| line.starts_with(*start) && !coverage::is_heading(line);
    if STARTS.iter().any(is_start) || line == "E" {
        return true;
    }
    if ["Fatal Python error", "node down: "]
        .iter()
        .any(|mark| line.contains(mark))
    {
        return true;
    }
    if line.starts_with('=') {
        let title = line.trim_matches(['=', ' ']);
        if title == "FAILURES" || title == "ERRORS" || title.starts_with("FAIL") {
            return true;
        }
    }
    // The last line of a run: numbers with words, in one of its two forms.
    let end = line.trim_matches(['=', ' ']);
    if !line.starts_with(' ') && end.starts_with(|c: char| c.is_ascii_digit()) {
        let words = end.split([',', ' ']).filter(|word| !word.is_empty());
        if words
            .clone()
            .any(|word| matches!(word, "failed" | "error" | "errors"))
        {
            return true;
        }
    }
    // The result of one test, with or without how far the run is.
    let body = without_progress(line).0;
    let last = body.rsplit(' ').next().unwrap_or_default();
    let is_result = |word: &str| {
        ["FAILED", "ERROR", "SUBFAILED"].iter().any(|bad| {
            word.strip_prefix(bad)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['(', '[']))
        })
    };
    if !line.starts_with(' ') && is_result(last) {
        return true;
    }
    if body.contains("::")
        && [" SUBFAILED(", " SUBFAILED["]
            .iter()
            .any(|bad| body.contains(bad))
    {
        return true;
    }
    // xdist writes it behind the worker and how far the run is.
    if ["] FAILED ", "] ERROR ", "] SUBFAILED"]
        .iter()
        .any(|bad| line.contains(bad))
    {
        return true;
    }
    // Characters for results, of which one is bad. `u` stands for a subtest that failed or passed, which only the last
    // line tells.
    let is_characters =
        |word: &str| !word.is_empty() && word.bytes().all(|b| b".FEsxXuyR,-".contains(&b));
    // The first word is the file, and yet none has only such a name.
    let is_bad = |word: &str| is_characters(word) && word.contains(['F', 'E', 'R']);
    !line.starts_with(' ') && is_characters(last) && body.split(' ').any(is_bad)
}

/// The line without what pytest puts at its end about how far the run is, and that.
fn without_progress(line: &str) -> (&str, Option<&str>) {
    let trimmed = line.trim_end();
    if let Some(body) = trimmed.strip_suffix(']')
        && let Some((body, progress)) = body.rsplit_once(" [")
        && !progress.is_empty()
        && progress
            .bytes()
            .all(|b| b.is_ascii_digit() || b" /%".contains(&b))
        && (progress.ends_with('%') || progress.contains('/'))
    {
        return (body.trim_end(), Some(progress));
    }
    (trimmed, None)
}

/// The numbers and words of the last line, without its frame and its time.
fn end_of_run(line: &str) -> Option<(bool, Vec<(u64, &str)>)> {
    let is_framed = line.starts_with('=');
    let inner = if is_framed {
        line.trim_matches('=')
            .strip_prefix(' ')?
            .strip_suffix(' ')?
    } else {
        line
    };
    let (counts, time) = inner.rsplit_once(" in ")?;
    let (seconds, long) = match time.split_once(' ') {
        Some((seconds, long)) => (seconds, Some(long)),
        None => (time, None),
    };
    let (whole, part) = seconds.strip_suffix('s')?.split_once('.')?;
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let is_clock = |text: &str| {
        text.strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'))
            .is_some_and(|text| {
                text.bytes()
                    .all(|b| b.is_ascii_digit() || b" :days,".contains(&b))
                    && text.contains(':')
            })
    };
    if !is_number(whole) || !is_number(part) || part.len() != 2 || !long.is_none_or(is_clock) {
        return None;
    }
    let mut all = Vec::new();
    for part in counts.split(", ") {
        let (n, word) = part.split_once(' ')?;
        all.push((n.parse().ok()?, word));
    }
    Some((is_framed, all))
}

/// The words of the last line of a good run, in the order in which pytest writes them.
const WORDS: [&str; 7] = [
    "passed",
    "skipped",
    "deselected",
    "xfailed",
    "xpassed",
    "warnings",
    "subtests passed",
];

/// The test, its result and the reason behind it, in a line of `-v`. The result is the last one that fits, because
/// a name can hold anything.
fn good_result(body: &str) -> Option<(&str, &'static str, &str)> {
    let mut found = None;
    for word in ["PASSED", "SKIPPED", "XFAIL", "XPASS", "SUBPASSED"] {
        let with_space = format!(" {word}");
        for (at, _) in body.match_indices(&with_space) {
            let rest = &body[at + with_space.len()..];
            let is_reason = rest.is_empty()
                || (rest.starts_with(" (") && rest.ends_with(')') && word != "PASSED")
                || (word == "SUBPASSED"
                    && rest.starts_with(['(', '['])
                    && rest.ends_with([')', ']']));
            if is_reason
                && found
                    .is_none_or(|(before, ..): (usize, &str, &str)| at > before || rest.is_empty())
            {
                found = Some((at, word, rest));
            }
        }
    }
    let (at, word, rest) = found?;
    // The reason of a test can hold a result too, and only the first one that a reason follows is that of pytest.
    let first = ["SKIPPED", "XFAIL", "XPASS"]
        .iter()
        .filter_map(|word| body.find(&format!(" {word} (")).map(|at| (at, *word)))
        .min();
    if let Some((early, word)) = first
        && early < at
        && body.ends_with(')')
        && body[..early].contains("::")
    {
        return Some((
            &body[..early],
            word_of(word),
            &body[early + word.len() + 1..],
        ));
    }
    Some((&body[..at], word_of(word), rest))
}

fn word_of(word: &str) -> &'static str {
    match word {
        "PASSED" => "passed",
        "SKIPPED" => "skipped",
        "XFAIL" => "xfailed",
        "XPASS" => "xpassed",
        _ => "",
    }
}

/// What was counted from the lines of the tests.
#[derive(Default)]
struct Seen {
    counts: BTreeMap<&'static str, u64>,
    subtests: u64,
    /// How far the run was after so many tests, as pytest wrote it.
    progress: Vec<(u64, bool, String)>,
    /// Lines with results and without that.
    without_progress: usize,
}

impl Seen {
    fn tests(&self) -> u64 {
        self.counts.values().sum()
    }

    fn add(&mut self, word: &'static str) {
        if word.is_empty() {
            self.subtests += 1;
        } else {
            *self.counts.entry(word).or_default() += 1;
        }
    }

    fn line(&mut self, is_subtest: bool, progress: Option<&str>) {
        match progress {
            Some(progress) => self
                .progress
                .push((self.tests(), is_subtest, progress.to_owned())),
            None => self.without_progress += 1,
        }
    }
}

/// Whether this can name a test. Only its parameters can hold a space.
fn is_id(text: &str) -> bool {
    text.split_once("::").is_some_and(|(path, rest)| {
        let name = rest.split('[').next().unwrap_or_default();
        !path.is_empty() && !path.contains(' ') && !name.is_empty() && !name.contains(' ')
    })
}

/// What a line of the tests is. Nothing else may stand between the head and the end of a run.
fn result_line(line: &str, seen: &mut Seen) -> bool {
    let (body, progress) = without_progress(line);
    if let Some(rest) = line.strip_prefix("[gw") {
        // xdist: `[gw0] [ 12%] PASSED tests/test_a.py::test_b `
        let parts = rest.split_once("] [").and_then(|(worker, rest)| {
            let (progress, rest) = rest.split_once("] ")?;
            let (word, name) = rest.split_once(' ')?;
            Some((worker, progress, word, name))
        });
        let Some((worker, progress, word, name)) = parts else {
            return false;
        };
        let is_subtest = word.starts_with("SUBPASSED") || rest.contains("] SUBPASSED");
        let known = word_of(word);
        if !worker.bytes().all(|b| b.is_ascii_digit())
            || (known.is_empty() && !is_subtest)
            || !is_id(name.trim_end())
        {
            return false;
        }
        seen.add(known);
        seen.line(is_subtest, Some(progress));
        return true;
    }
    if body.contains("::") {
        if let Some((name, word, _)) = good_result(body) {
            if !is_id(name) {
                return false;
            }
            seen.add(word);
            seen.line(word.is_empty(), progress);
            return true;
        }
        // xdist says which test begins, with a space at the end.
        return progress.is_none() && line.ends_with(' ') && is_id(body);
    }
    let (path, characters) = body.rsplit_once(' ').unwrap_or(("", body));
    // A file with a space in its path is not known, because results that a hole pushed together look like that.
    let is_name = !path.bytes().all(|b| b".FEsxXuyR,-".contains(&b)) && !path.contains(' ');
    let is_path = path.is_empty() || (is_name && path.contains('.'));
    if characters.is_empty() || !is_path || !characters.bytes().all(|b| b".sxXu".contains(&b)) {
        return false;
    }
    for character in characters.bytes() {
        seen.add(match character {
            b'.' => "passed",
            b's' => "skipped",
            b'x' => "xfailed",
            b'X' => "xpassed",
            // A subtest, and the last line has to say that it passed.
            _ => "",
        });
    }
    seen.line(characters.ends_with('u'), progress);
    true
}

/// The title of a line such as `=== warnings summary ===`.
fn title_of(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('=')?.strip_suffix('=')?;
    inner.trim_matches('=').strip_prefix(' ')?.strip_suffix(' ')
}

/// How many tests pytest said that it found, and what of them is left out.
#[derive(Default)]
struct Collected {
    items: u64,
    deselected: u64,
    skipped: u64,
}

/// Reads `collected 8 items / 5 deselected / 1 skipped / 3 selected`.
fn collected(line: &str) -> Option<Collected> {
    let line = line.strip_prefix("collecting ... ").unwrap_or(line);
    let mut parts = line.strip_prefix("collected ")?.split(" / ");
    let (items, word) = parts.next()?.split_once(' ')?;
    let mut all = Collected {
        items: items.parse().ok()?,
        ..Collected::default()
    };
    if !matches!(word, "item" | "items") {
        return None;
    }
    let mut selected = None;
    for part in parts {
        let (n, word) = part.split_once(' ')?;
        let n: u64 = n.parse().ok()?;
        match word {
            "deselected" => all.deselected = n,
            "skipped" => all.skipped = n,
            "selected" => selected = Some(n),
            _ => return None,
        }
    }
    let left = all.items.checked_sub(all.deselected)?;
    selected.is_none_or(|n| n == left).then_some(all)
}

/// How many tests are to run, if this is the line that says so.
pub fn selected(line: &str) -> Option<u64> {
    collected(line).map(|all| all.items - all.deselected)
}

/// What `--lf` and `--ff` say about the run before. Its words speak of failures, so only these are known.
fn is_of_last_failed(line: &str) -> bool {
    let Some(text) = line.strip_prefix("run-last-failure: ") else {
        return false;
    };
    if text == "no previously failed tests, not deselecting items." {
        return true;
    }
    let text = match text.split_once(" (skipped ") {
        Some((text, files)) if is_counted(files, &[" file)", " files)"]) => text,
        Some(_) => return false,
        None => text,
    };
    is_counted(text, &[" known failures not in selected tests"])
        || text.strip_prefix("rerun previous ").is_some_and(|text| {
            let text = text.strip_suffix(" first").unwrap_or(text);
            is_counted(text, &[" failure", " failures"])
        })
}

/// Whether this is a number with one of these endings.
fn is_counted(text: &str, endings: &[&str]) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    endings
        .iter()
        .any(|ending| text.strip_suffix(ending).is_some_and(is_number))
}

/// Lines that `uv run` writes before it starts the program.
fn is_of_uv(line: &str) -> bool {
    let words = [
        "Installed ",
        "Resolved ",
        "Prepared ",
        "Uninstalled ",
        "Audited ",
    ];
    let is_count = words.iter().any(|word| {
        let parts = line
            .strip_prefix(word)
            .and_then(|rest| rest.split_once(" in "));
        parts.is_some_and(|(count, time)| {
            is_counted(count, &[" package", " packages"])
                && time.ends_with('s')
                && time
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b".ms".contains(&b))
        })
    });
    let is_version = |text: &str| text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    is_count
        || line.strip_prefix("Using CPython ").is_some_and(|rest| {
            is_version(
                rest.split_once(" interpreter at: ")
                    .map_or(rest, |(version, _)| version),
            )
        })
        || line.starts_with("Creating virtual environment at: ")
}

fn unknown(line: &str) -> Doubt {
    // Plugins frame the titles of their sections too.
    match dashed(line) {
        Some(title) => Doubt::Section(title.to_owned()),
        None => Doubt::Unknown(line.to_owned()),
    }
}

/// What `--junitxml` adds, which belongs to pytest itself.
fn is_junit(line: &str) -> bool {
    dashed(line).is_some_and(|title| title.starts_with("generated xml file: "))
}

/// The title of a line such as `--- generated xml file: /work/report.xml ---`.
fn dashed(line: &str) -> Option<&str> {
    let inner = line.strip_prefix('-')?.strip_suffix('-')?;
    inner.trim_matches('-').strip_prefix(' ')?.strip_suffix(' ')
}

/// Reads the whole run line by line. Whatever has no place in it ends that.
#[expect(clippy::too_many_lines, reason = "the order of the lines is the rule")]
pub fn only_known_lines(lines: &[&str]) -> Result<(), Doubt> {
    let mut lines = lines.iter().copied().peekable();
    while lines
        .next_if(|line| line.is_empty() || is_of_uv(line))
        .is_some()
    {}

    // The head.
    let mut total = None;
    let mut is_parallel = false;
    let mut is_framed = false;
    if lines
        .next_if(|line| title_of(line) == Some("test session starts"))
        .is_some()
    {
        is_framed = true;
        let mut count = 0;
        loop {
            let line = lines.next().ok_or(Doubt::Unfinished)?;
            count += 1;
            if let Some(found) = collected(line) {
                total = Some(found);
                break;
            }
            if let Some((workers, rest)) = line
                .split_once(" workers [")
                .or_else(|| line.split_once(" worker ["))
                && workers.bytes().all(|b| b.is_ascii_digit())
            {
                let items = rest
                    .strip_suffix(" items]")
                    .or_else(|| rest.strip_suffix(" item]"))
                    .and_then(|n| n.parse().ok());
                let items = items.ok_or_else(|| unknown(line))?;
                is_parallel = true;
                total = Some(Collected {
                    items,
                    ..Collected::default()
                });
                break;
            }
            // A plugin or the project can say anything about itself here, but no results and no titles.
            let is_result = result_line(line, &mut Seen::default()) && !line.contains(": ");
            // Such a line can also be the rest of one that was cut in the middle.
            let is_torn = line.contains("===")
                || line.contains("::")
                || line.contains(".py ")
                || line.starts_with("collect")
                || (count == 1) != line.starts_with("platform ");
            if count > 40 || is_torn || end_of_run(line).is_some() || is_result {
                return Err(unknown(line));
            }
        }
        while lines
            .next_if(|line| {
                line.is_empty()
                    || line.starts_with("scheduling tests via ")
                    || is_of_last_failed(line)
                    || *line == "stepwise: no previously failed tests, not skipping."
            })
            .is_some()
        {}
    } else {
        while let Some(line) =
            lines.next_if(|line| line.is_empty() || *line == "bringing up nodes...")
        {
            is_parallel |= !line.is_empty();
        }
    }

    // The tests.
    let mut seen = Seen::default();
    while let Some(line) = lines.peek() {
        if line.is_empty() {
            lines.next();
            continue;
        }
        let is_other = is_junit(line) || coverage::is_heading(line) || coverage::is_last(line);
        if line.starts_with('=') || end_of_run(line).is_some() || is_other {
            break;
        }
        if !result_line(line, &mut seen) {
            return Err(unknown(line));
        }
        lines.next();
    }

    // What follows, up to the last line.
    let mut listed: BTreeMap<&str, u64> = BTreeMap::new();
    let end = loop {
        let line = lines.next().ok_or(Doubt::Unfinished)?;
        if line.is_empty() {
            continue;
        }
        if let Some((framed, counts)) = end_of_run(line) {
            if framed != is_framed {
                return Err(unknown(line));
            }
            break counts;
        }
        if coverage::is_heading(line) {
            coverage::read(&mut lines).map_err(|line| unknown(&line))?;
            continue;
        }
        if coverage::is_last(line) {
            // Without a report, version 4 writes nothing else.
            if !coverage::is_good_end(line) {
                return Err(unknown(line));
            }
            continue;
        }
        if is_junit(line) {
            continue;
        }
        match title_of(line) {
            Some("warnings summary" | "warnings summary (final)") => loop {
                let line = lines.next().ok_or(Doubt::Unfinished)?;
                if line.starts_with("-- Docs: https://docs.pytest.org/") {
                    break;
                }
                let is_file = |text: &str| !text.contains(' ') && text.contains(".py");
                let is_place = is_id(line)
                    || is_file(line)
                    || line.split_once(": ").is_some_and(|(file, rest)| {
                        is_file(file) && is_counted(rest, &[" warnings"])
                    });
                if line.starts_with(['=', '-'])
                    || !(line.is_empty() || line.starts_with("  ") || is_place)
                {
                    return Err(unknown(line));
                }
            },
            Some(title @ "tests coverage") => {
                while lines.next_if(|line| line.is_empty()).is_some() {}
                let is_known = |line: &&str| coverage::is_heading(line) || coverage::is_last(line);
                if !lines.peek().is_some_and(is_known) {
                    return Err(Doubt::Section(title.to_owned()));
                }
            }
            // Only their titles are written if no test printed anything.
            Some(title @ ("PASSES" | "XPASSES" | "XFAILURES")) => {
                let is_end = |line: &&str| line.starts_with('=') || is_junit(line);
                if !lines.peek().is_some_and(is_end) {
                    return Err(Doubt::Section(title.to_owned()));
                }
            }
            Some(title) if is_slowest(title) => {
                while let Some(line) =
                    lines.next_if(|line| !line.starts_with('=') && end_of_run(line).is_none())
                {
                    if !(line.is_empty() || is_duration(line)) {
                        return Err(unknown(line));
                    }
                }
            }
            Some("short test summary info") => {
                while let Some(line) =
                    lines.next_if(|line| !line.starts_with('=') && end_of_run(line).is_none())
                {
                    let (word, rest) = line.split_once(' ').ok_or_else(|| unknown(line))?;
                    let (key, n) = match word {
                        "SKIPPED" => {
                            let n = rest
                                .strip_prefix('[')
                                .and_then(|rest| rest.split_once("] "));
                            // Without folding, each has a line of its own.
                            ("skipped", n.map_or(Some(1), |(n, _)| n.parse().ok()))
                        }
                        "PASSED" if is_listed(rest) => ("passed", Some(1)),
                        "XFAIL" if is_listed(rest) => ("xfailed", Some(1)),
                        "XPASS" if is_listed(rest) => ("xpassed", Some(1)),
                        _ => return Err(unknown(line)),
                    };
                    *listed.entry(key).or_default() += n.ok_or_else(|| unknown(line))?;
                }
            }
            Some(title) => return Err(Doubt::Section(title.to_owned())),
            None => return Err(unknown(line)),
        }
    };
    if let Some(line) = lines.find(|line| !line.is_empty()) {
        return Err(unknown(line));
    }
    numbers(&end, &seen, &listed, total, is_parallel)
}

/// Whether this is a test with or without a reason, as in `test_a.py::test_b - not yet`.
fn is_listed(text: &str) -> bool {
    let text = ["at setup of ", "at teardown of "]
        .iter()
        .find_map(|when| text.strip_prefix(when))
        .unwrap_or(text);
    is_id(text.split(" - ").next().unwrap_or_default().trim_end())
}

pub fn is_slowest(title: &str) -> bool {
    title == "slowest durations"
        || title
            .strip_prefix("slowest ")
            .and_then(|rest| rest.strip_suffix(" durations"))
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
}

pub fn is_duration(line: &str) -> bool {
    let is_number =
        |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    let hidden = line
        .strip_prefix('(')
        .and_then(|line| line.strip_suffix("s hidden.  Use -vv to show these durations.)"))
        .and_then(|line| line.split_once(" durations < "));
    if let Some((n, least)) = hidden {
        return is_number(n) && is_number(least);
    }
    line.split_once("s ").is_some_and(|(time, rest)| {
        let id = ["setup ", "call ", "teardown "]
            .iter()
            .find_map(|when| rest.strip_prefix(when));
        is_number(time) && id.is_some_and(|id| is_id(id.trim_start()))
    })
}

/// Compares every number with those that say the same in another way.
fn numbers(
    end: &[(u64, &str)],
    seen: &Seen,
    listed: &BTreeMap<&str, u64>,
    total: Option<Collected>,
    is_parallel: bool,
) -> Result<(), Doubt> {
    let wrong = |text: String| Err(Doubt::Numbers(text));
    let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
    let mut place = 0;
    for (n, word) in end {
        let word = if *n == 1 && *word == "warning" {
            "warnings"
        } else {
            *word
        };
        let at = WORDS.iter().position(|known| *known == word);
        let Some(at) = at.filter(|at| *at >= place && *n > 0) else {
            return Err(Doubt::Unknown(format!("{n} {word}")));
        };
        place = at + 1;
        counts.insert(word, *n);
    }
    let count = |word: &str| counts.get(word).copied().unwrap_or_default();
    let collected = total.as_ref();
    // A file that is skipped as a whole has no character.
    let early = collected.map_or(0, |all| all.skipped);
    for word in ["passed", "skipped", "xfailed", "xpassed"] {
        let found = seen.counts.get(word).copied().unwrap_or_default();
        let found = if word == "skipped" {
            found.saturating_add(early)
        } else {
            found
        };
        // Only a head tells that a file skipped itself. `-q` has none, and that of xdist leaves it out.
        let is_early =
            (is_parallel || collected.is_none()) && word == "skipped" && found < count(word);
        if found != count(word) && !is_early {
            return wrong(format!(
                "the last line says {} {word}, and {found} can be seen",
                count(word)
            ));
        }
        if listed.get(word).is_some_and(|n| *n != count(word)) {
            return wrong(format!(
                "the list at the end does not have {} {word}",
                count(word)
            ));
        }
    }
    if seen.subtests > 0 && seen.subtests != count("subtests passed") {
        return wrong(format!("{} subtests can be seen", seen.subtests));
    }
    let tests = seen.tests();
    if let Some(all) = collected {
        if all.items.checked_sub(all.deselected) != Some(tests) {
            return wrong(format!(
                "{} tests were collected, and {tests} have a result",
                all.items
            ));
        }
        if all.deselected != count("deselected") && !is_parallel {
            return wrong(format!("{} tests were deselected", all.deselected));
        }
    }
    // A file that skips itself is no test, and pytest ends with 5 then.
    if tests == 0 {
        return Err(Doubt::Nothing);
    }
    if seen.progress.is_empty() {
        return Err(Doubt::NoProgress);
    }
    if seen.without_progress > 0 {
        return wrong("some lines say how far the run was, and others do not".into());
    }
    // A test counts from its first subtest on, and xdist runs several tests at once.
    let mut before = 0;
    for (done, is_subtest, progress) in &seen.progress {
        let after = |done: u64| match progress.split_once('/') {
            Some(_) => done,
            None => u64::try_from(u128::from(done) * 100 / u128::from(tests)).unwrap_or(u64::MAX),
        };
        let told = match progress.split_once('/') {
            Some((told, all)) if all.trim().parse() == Ok(tests) => told,
            Some(_) => return wrong(format!("[{progress}] does not fit {tests} tests")),
            None => progress.trim_end_matches('%'),
        };
        let told: Option<u64> = told.trim().parse().ok();
        let exact = after(done + u64::from(*is_subtest));
        let is_right = told == Some(exact)
            || (is_parallel
                && seen.subtests > 0
                && told.is_some_and(|told| told > exact && told >= before));
        if !is_right {
            return wrong(format!("[{progress}] does not fit {done} of {tests} tests"));
        }
        before = told.unwrap_or(before);
    }
    Ok(())
}
