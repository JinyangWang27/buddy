//! The two gates that a run of pytest has to pass before it is called good. They share nothing with the reader of
//! failures, and next to nothing with each other: the first looks at each line alone for a mark that pytest, Python
//! or a plugin leaves when something went wrong. The second knows every line that a good run may have, their order,
//! and how the numbers in them depend on each other.

use std::collections::BTreeMap;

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
    if STARTS.iter().any(|start| line.starts_with(start)) || line == "E" {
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
    if let Some(rest) = line.strip_prefix("[gw")
        && let Some((_, rest)) = rest.split_once("] ")
    {
        let rest = rest.trim_start();
        let rest = if rest.starts_with('[') {
            rest.split_once("] ").map_or("", |(_, rest)| rest)
        } else {
            rest
        };
        if is_result(rest.split(' ').next().unwrap_or_default()) || rest.starts_with("SUBFAILED") {
            return true;
        }
    }
    // Characters for results, of which one is bad. `u` stands for a subtest that failed, and in some settings for
    // one that passed.
    let is_characters =
        |word: &str| !word.is_empty() && word.bytes().all(|b| b".FEsxXuyR,-".contains(&b));
    !line.starts_with(' ') && is_characters(last) && last.contains(['F', 'E', 'u', 'R'])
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
        if !line.ends_with('=') {
            return None;
        }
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
    progress: Vec<(u64, String)>,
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

    fn line(&mut self, progress: Option<&str>) {
        match progress {
            Some(progress) => self.progress.push((self.tests(), progress.to_owned())),
            None => self.without_progress += 1,
        }
    }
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
            || !name.contains("::")
        {
            return false;
        }
        seen.add(known);
        seen.line(Some(progress));
        return true;
    }
    if body.contains("::") {
        if let Some((name, word, _)) = good_result(body) {
            if !name.contains("::") {
                return false;
            }
            seen.add(word);
            seen.line(progress);
            return true;
        }
        // xdist says which test begins, with a space at the end.
        return progress.is_none() && line.ends_with(' ') && !line.starts_with(' ');
    }
    let (path, characters) = body.rsplit_once(' ').unwrap_or(("", body));
    let is_path =
        path.is_empty() || (path.contains('.') && !path.starts_with(' ') && !path.ends_with(' '));
    if characters.is_empty() || !is_path || !characters.bytes().all(|b| b".sxX".contains(&b)) {
        return false;
    }
    for character in characters.bytes() {
        seen.add(match character {
            b'.' => "passed",
            b's' => "skipped",
            b'x' => "xfailed",
            _ => "xpassed",
        });
    }
    seen.line(progress);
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

/// Lines that `uv run` writes before it starts the program.
fn is_of_uv(line: &str) -> bool {
    let words = [
        "Installed ",
        "Resolved ",
        "Prepared ",
        "Uninstalled ",
        "Audited ",
        "Checked ",
    ];
    let is_count = words.iter().any(|word| {
        line.strip_prefix(word).is_some_and(|rest| {
            rest.starts_with(|c: char| c.is_ascii_digit())
                && rest.contains(" package")
                && rest.ends_with('s')
        })
    });
    is_count
        || line.starts_with("Using CPython ")
        || line.starts_with("Creating virtual environment at: ")
        || [" + ", " - ", " ~ "].iter().any(|start| {
            line.strip_prefix(start)
                .is_some_and(|rest| rest.contains("==") && !rest.contains(' '))
        })
}

fn unknown(line: &str) -> Doubt {
    Doubt::Unknown(line.to_owned())
}

/// Reads the whole run line by line. Whatever has no place in it ends that.
#[expect(clippy::too_many_lines, reason = "the order of the lines is the rule")]
fn only_known_lines(lines: &[&str]) -> Result<(), Doubt> {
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
            if count > 40 || line.starts_with('=') || end_of_run(line).is_some() || is_result {
                return Err(unknown(line));
            }
        }
        while lines
            .next_if(|line| {
                ["run-last-failure: ", "stepwise: ", "scheduling tests via "]
                    .iter()
                    .any(|start| line.starts_with(start))
                    || line.is_empty()
            })
            .is_some()
        {}
    } else {
        while lines
            .next_if(|line| line.is_empty() || *line == "bringing up nodes...")
            .is_some()
        {}
    }

    // The tests.
    let mut seen = Seen::default();
    while let Some(line) = lines.peek() {
        if line.is_empty() {
            lines.next();
            continue;
        }
        if line.starts_with('=') || end_of_run(line).is_some() {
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
        match title_of(line) {
            Some("warnings summary" | "warnings summary (final)") => loop {
                let line = lines.next().ok_or(Doubt::Unfinished)?;
                if line.starts_with("-- Docs: https://docs.pytest.org/") {
                    break;
                }
                let is_place = line.contains("::")
                    || line
                        .split_once(": ")
                        .is_some_and(|(_, rest)| rest.ends_with(" warnings"))
                    || line.ends_with(".py")
                    || line.contains(".py:");
                if line.starts_with(['=', '-'])
                    || !(line.is_empty() || line.starts_with("  ") || is_place)
                {
                    return Err(unknown(line));
                }
            },
            // Only their titles are written if no test printed anything.
            Some(title @ ("PASSES" | "XPASSES" | "XFAILURES")) => {
                if !lines.peek().is_some_and(|line| line.starts_with('=')) {
                    return Err(Doubt::Section(title.to_owned()));
                }
            }
            Some(title) if title == "slowest durations" || is_slowest(title) => {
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
                        "PASSED" => ("passed", Some(1)),
                        "XFAIL" => ("xfailed", Some(1)),
                        "XPASS" => ("xpassed", Some(1)),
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

fn is_slowest(title: &str) -> bool {
    title
        .strip_prefix("slowest ")
        .and_then(|rest| rest.strip_suffix(" durations"))
        .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
}

fn is_duration(line: &str) -> bool {
    if line.starts_with('(') && line.ends_with("hidden.  Use -vv to show these durations.)") {
        return true;
    }
    let Some((time, rest)) = line.split_once("s ") else {
        return false;
    };
    time.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && ["setup ", "call ", "teardown "]
            .iter()
            .any(|when| rest.starts_with(when))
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
        if found != count(word) {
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
    if tests + early == 0 {
        return Err(Doubt::Unfinished);
    }
    if !seen.progress.is_empty() && seen.without_progress > 0 {
        return wrong("some lines say how far the run was, and others do not".into());
    }
    for (done, progress) in &seen.progress {
        let is_right = match progress.split_once('/') {
            Some((n, all)) => n.trim().parse() == Ok(*done) && all.trim().parse() == Ok(tests),
            None => {
                let percent = u128::from(*done) * 100 / u128::from(tests.max(1));
                progress
                    .trim()
                    .strip_suffix('%')
                    .and_then(|n| n.parse().ok())
                    == Some(percent)
            }
        };
        if !is_right {
            return wrong(format!("[{progress}] does not fit {done} of {tests} tests"));
        }
    }
    if let Some((done, _)) = seen.progress.last()
        && *done != tests
    {
        return Err(Doubt::Unfinished);
    }
    Ok(())
}
