//! What pytest-cov adds to a good run: a title, the table of coverage, the files it wrote and whether the required
//! coverage was reached. A part of the second gate. Every line has to be one that the plugin writes, and the numbers
//! have to fit each other.

use std::iter::Peekable;

/// Whether the plugin begins with this line. Version 7 has the title of a section above it.
pub fn is_heading(line: &str) -> bool {
    ['_', '-'].into_iter().any(|frame| {
        line.starts_with(frame)
            && line.ends_with(frame)
            && line
                .trim_matches(frame)
                .strip_prefix(" coverage: platform ")
                .and_then(|rest| rest.strip_suffix(' '))
                .and_then(|rest| rest.split_once(", python "))
                .is_some_and(|(platform, version)| {
                    let is_word = |c: char| c.is_ascii_alphanumeric() || "._-+".contains(c);
                    platform.chars().all(is_word) && version.chars().all(is_word)
                })
    })
}

/// Whether this is the line about the required coverage, which stands at the end and can be alone.
pub fn is_last(line: &str) -> bool {
    line.starts_with("Required test coverage of ")
}

/// One row of the table: statements, those that did not run, and the same for branches if they were counted.
struct Row {
    statements: u64,
    missed: u64,
    branches: Option<(u64, u64)>,
    cover: String,
}

/// Reads all lines of the plugin, from behind its heading. Returns the first line that does not fit.
pub fn read<'a>(lines: &mut Peekable<impl Iterator<Item = &'a str>>) -> Result<(), String> {
    skip_blank(lines);
    let mut total = None;
    if let Some(head) = lines.next_if(|line| line.starts_with("Name ")) {
        total = Some(table(head, lines)?);
    }
    loop {
        skip_blank(lines);
        let is_file = |line: &&str| {
            [
                "Coverage HTML written to dir ",
                "Coverage XML written to file ",
                "Coverage JSON written to file ",
                "Coverage LCOV written to file ",
            ]
            .iter()
            .any(|start| line.starts_with(start))
        };
        if lines.next_if(is_file).is_none() {
            break;
        }
    }
    if let Some(line) = lines.next_if(|line| is_last(line)) {
        is_reached(line, total.as_ref()).ok_or(line)?;
    }
    Ok(())
}

fn skip_blank<'a>(lines: &mut Peekable<impl Iterator<Item = &'a str>>) {
    while lines.next_if(|line| line.is_empty()).is_some() {}
}

fn table<'a>(
    head: &'a str,
    lines: &mut Peekable<impl Iterator<Item = &'a str>>,
) -> Result<Row, String> {
    let columns: Vec<&str> = head.split_whitespace().collect();
    let (has_branches, has_missing) = match columns[..] {
        ["Name", "Stmts", "Miss", "Cover"] => (false, false),
        ["Name", "Stmts", "Miss", "Cover", "Missing"] => (false, true),
        ["Name", "Stmts", "Miss", "Branch", "BrPart", "Cover"] => (true, false),
        [
            "Name",
            "Stmts",
            "Miss",
            "Branch",
            "BrPart",
            "Cover",
            "Missing",
        ] => (true, true),
        _ => return Err(head.into()),
    };
    // Every column is as wide as in the head, so that a row in which something is missing or added stands out.
    let width = head
        .find("Cover")
        .map_or(0, |at| head[..at].chars().count())
        + "Cover".len();
    let is_rule = |line: &&str| line.len() == head.len() && line.bytes().all(|b| b == b'-');
    let rule = lines.next().unwrap_or_default();
    if !is_rule(&rule) {
        return Err(rule.into());
    }
    let mut sums = [0_u64; 4];
    let mut has_rows = false;
    let last = loop {
        let line = lines.next().ok_or("")?;
        if is_rule(&line) && has_rows {
            break lines.next().ok_or("")?;
        }
        if !has_rows && line.starts_with("TOTAL ") {
            break line;
        }
        let row = row(line, width, has_branches, has_missing).ok_or(line)?;
        let (branches, partial) = row.branches.unwrap_or_default();
        for (sum, n) in sums
            .iter_mut()
            .zip([row.statements, row.missed, branches, partial])
        {
            *sum = sum.checked_add(n).ok_or(line)?;
        }
        has_rows = true;
    };
    let total = last
        .starts_with("TOTAL ")
        .then(|| row(last, width, has_branches, false))
        .flatten()
        .ok_or(last)?;
    // Files without a gap can be left out of the table, and then they only add what did run.
    let mut is_complete = true;
    while lines.peek().is_some_and(|line| line.is_empty()) {
        lines.next();
        let is_note = |line: &&str| {
            let Some((n, rest)) = line.split_once(' ') else {
                return false;
            };
            n.parse::<u64>().is_ok()
                && matches!(
                    rest,
                    "file skipped due to complete coverage."
                        | "files skipped due to complete coverage."
                        | "empty file skipped."
                        | "empty files skipped."
                )
        };
        if let Some(note) = lines.next_if(is_note) {
            is_complete &= note.contains("empty");
        }
    }
    let (branches, partial) = total.branches.unwrap_or_default();
    let is_sum = |sum: u64, all: u64| sum == all || (!is_complete && sum < all);
    let fits = is_sum(sums[0], total.statements)
        && sums[1] == total.missed
        && is_sum(sums[2], branches)
        && sums[3] == partial;
    if fits { Ok(total) } else { Err(last.into()) }
}

/// Reads a row from its end, because the name of a file can hold spaces and numbers.
fn row(line: &str, width: usize, has_branches: bool, has_missing: bool) -> Option<Row> {
    let end = line
        .char_indices()
        .nth(width)
        .map_or(line.len(), |(at, _)| at);
    let (numbers, missing) = line.split_at(end);
    let numbers = numbers
        .strip_suffix('%')
        .filter(|_| line.chars().count() >= width)?;
    // Which lines did not run, as in `3, 5-7, 9->11, 12->exit`.
    let is_missing = |c: char| c.is_ascii_digit() || " ,->exit".contains(c);
    let is_right = missing.is_empty() || (has_missing && missing.starts_with("   "));
    if !is_right || !missing.chars().all(is_missing) {
        return None;
    }
    let mut words = numbers.rsplit(' ').filter(|word| !word.is_empty());
    let cover = words.next()?.to_owned();
    let mut number = || words.next()?.parse::<u64>().ok();
    let branches = if has_branches {
        let partial = number()?;
        Some((number()?, partial))
    } else {
        None
    };
    let missed = number()?;
    let statements = number()?;
    // The name.
    words.next()?;
    let row = Row {
        statements,
        missed,
        branches,
        cover,
    };
    row.fits().then_some(row)
}

impl Row {
    /// How many of all statements and branches ran, at least and at most. The table does not say how many branches
    /// were missed, only in how many places.
    fn covered(&self) -> Option<(u64, u64, u64)> {
        let ran = self.statements.checked_sub(self.missed)?;
        let (branches, partial) = self.branches.unwrap_or_default();
        let most = ran.checked_add(branches.checked_sub(partial)?)?;
        Some((ran, most, self.statements.checked_add(branches)?))
    }

    fn fits(&self) -> bool {
        let precision = self.cover.split_once('.').map_or(0, |(_, part)| part.len());
        let Some((least, most, all)) = self.covered() else {
            return false;
        };
        let Ok(told) = self.cover.parse::<f64>() else {
            return false;
        };
        // As it stands there, so that `054` is no number.
        if precision > 10 || format!("{told:.precision$}") != self.cover {
            return false;
        }
        let at = |n| percent(n, all, precision).parse::<f64>();
        at(least).is_ok_and(|least| least <= told) && at(most).is_ok_and(|most| told <= most)
    }
}

#[expect(clippy::cast_precision_loss, reason = "coverage divides floats too")]
fn share(n: u64, all: u64) -> f64 {
    if all == 0 {
        100.0
    } else {
        100.0 * n as f64 / all as f64
    }
}

/// Writes a part of a whole as coverage does: never 0 or 100 unless that is exact.
fn percent(n: u64, all: u64, precision: usize) -> String {
    let exact = share(n, all);
    let least = 10_f64.powi(-i32::try_from(precision).unwrap_or(i32::MAX));
    let shown = if exact > 0.0 && exact < least {
        least
    } else if exact < 100.0 && exact > 100.0 - least {
        100.0 - least
    } else {
        exact
    };
    format!("{shown:.precision$}")
}

/// Whether this line alone says that the required coverage was reached.
pub fn is_good_end(line: &str) -> bool {
    is_reached(line, None).is_some()
}

/// `Required test coverage of 80% reached. Total coverage: 81.25%`
fn is_reached(line: &str, total: Option<&Row>) -> Option<()> {
    let rest = line.strip_prefix("Required test coverage of ")?;
    let (required, told) = rest.split_once("% reached. Total coverage: ")?;
    let told = told.strip_suffix('%')?;
    let is_number = |text: &str| text.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if !is_number(required) || !is_number(told) || told.split_once('.')?.1.len() != 2 {
        return None;
    }
    let (required, value): (f64, f64) = (required.parse().ok()?, told.parse().ok()?);
    if value < required {
        return None;
    }
    if let Some(total) = total {
        let (least, most, all) = total.covered()?;
        // Always with two digits, and without the care for what is nearly nothing or everything.
        let near = |n| format!("{:.2}", share(n, all)).parse::<f64>().ok();
        if value < near(least)? || value > near(most)? {
            return None;
        }
        // Where branches were counted, only the total of the table is as exact as it looks.
        let table: f64 = total.cover.parse().ok()?;
        if (table - value).abs() > 1.0 {
            return None;
        }
    }
    Some(())
}
