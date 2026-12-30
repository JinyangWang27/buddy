//! The names of the tests that failed and why they did, from the list at the end and the tracebacks above it.

use std::collections::HashMap;

use super::super::parts::{Block, Parts, trimmed};
use super::super::{Failure, IN_FULL, NAMED, Name, Problem, Report, counted, shown};
use super::{End, SEVERAL, coverage, heading, problem, several};

/// One failure as the list at the end names it, or a title above its traceback.
pub(super) struct Listed<'a> {
    pub(super) id: &'a str,
    /// `(number=1)` for a subtest.
    pub(super) part: &'a str,
    pub(super) is_error: bool,
    /// What stands behind the ID, all or the beginning of it.
    reason: Option<&'a str>,
}

/// The test that failed according to a line of `-v`, with or without xdist.
pub(super) fn failed_in_line(line: &str) -> Option<Listed<'_>> {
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
pub(super) fn title(line: &str) -> Option<&str> {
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

pub(super) fn name_of(id: &str, phase: Option<String>) -> Name {
    Name {
        name: shown(id),
        binary: None,
        rerun: None,
        phase,
    }
}

/// Finds a name and a reason for each failure that the last line counts.
pub(super) fn name_failures(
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
pub(super) fn captured(line: &str) -> Option<&str> {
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
