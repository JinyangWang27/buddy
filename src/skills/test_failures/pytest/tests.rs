//! Looks for a changed output of a failed run that is told as passed. Everything here is tried, and nothing is drawn
//! at random, so that a fault is found each time.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use super::super::tests::{check_text, try_all};
use super::super::{Format, cargo::gates as cargo_gates, format_of, read, without_colors};
use super::gates;

/// The recorded outputs, with whether pytest ended well. They are not in the published package, and then there are
/// none.
fn fixtures() -> Vec<(String, String, bool)> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/pytest_output");
    let mut all = Vec::new();
    if !folder.exists() {
        println!("skipped: the published package has no recorded outputs in `tests/pytest_output`");
        return all;
    }
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "txt") {
            continue;
        }
        let text = String::from_utf8(fs::read(&path).unwrap()).unwrap();
        // Every reader gets the text without them.
        let text = without_colors(text.into()).into_owned();
        let code = fs::read_to_string(path.with_extension("code")).unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        all.push((name, text.replace("\r\n", "\n"), code.trim() == "0"));
    }
    all.sort();
    assert!(all.len() > 80, "{}", all.len());
    all
}

/// Those that did not end well.
fn failed() -> Vec<(String, String)> {
    let all = fixtures().into_iter().filter(|(.., is_good)| !is_good);
    all.map(|(name, text, _)| (name, text)).collect()
}

/// Those that Buddy calls good.
fn good() -> Vec<(String, String)> {
    let all = fixtures().into_iter();
    all.filter(|(_, text, _)| is_good(text))
        .map(|(name, text, _)| (name, text))
        .collect()
}

fn is_good(text: &str) -> bool {
    read(text.as_bytes()).is_ok_and(|report| report.is_good())
}

/// Every place in a text, or in a long one that is much like another only some and all around the ends of its
/// lines.
fn cuts(name: &str, text: &str) -> Vec<usize> {
    let near: HashSet<usize> = text
        .match_indices('\n')
        .flat_map(|(at, _)| at.saturating_sub(3)..=at + 3)
        .collect();
    (0..=text.len())
        .filter(|at| text.is_char_boundary(*at))
        .filter(|at| {
            let is_whole = text.len() < 3000 || name == "failures" || name == "failures_quiet";
            let step = if text.len() < 20_000 { 9 } else { 200 };
            is_whole || near.contains(at) || at.is_multiple_of(step)
        })
        .collect()
}

#[test]
fn what_did_not_end_well_is_never_good() {
    let mut count = 0;
    for (name, text, is_well) in fixtures() {
        assert!(is_well || !is_good(&text), "{name}");
        count += usize::from(!is_well);
    }
    println!("{count} runs that did not end well");
}

#[test]
fn no_cut_through_a_failed_run_is_told_as_passed() {
    try_all("pytest, cuts", &failed(), |name, text| {
        let mut wrong = Vec::new();
        let cuts = cuts(name, text);
        for at in &cuts {
            for part in [&text[..*at], &text[*at..]] {
                // The only word about the end stands behind the last line, and with `-v` nothing is missing before it.
                let is_gone = name == "stops_after_all_verbose"
                    && part.ends_with(" in 0.05s ===============================\n")
                    && text[*at..].starts_with("!!!");
                if is_good(part) && !is_gone {
                    wrong.push(format!("{at}: {part}"));
                }
            }
        }
        (2 * cuts.len(), wrong)
    });
}

#[test]
fn no_failed_run_with_lines_missing_is_told_as_passed() {
    try_all("pytest, missing lines", &failed(), |name, text| {
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let (mut tried, mut wrong) = (0, Vec::new());
        // One is six times as long as the others, with the lines of one traceback again and again.
        let step = if text.len() < 30_000 { 1 } else { 7 };
        for from in (0..lines.len()).step_by(step) {
            for count in 1..=5.min(lines.len() - from) {
                let part = [&lines[..from], &lines[from + count..]].concat().concat();
                tried += 1;
                // The one word about the exit code is that of a plugin, and it is gone as a whole.
                let words = match name {
                    "late_exit_code" => &["a section of a plugin", "Required coverage"][..],
                    // Version 7 of pytest-cov says it in two places, and version 4 in one line.
                    "cov_old_not_met" | "cov_old_not_met_silent" | "cov_old_not_met_durations" => {
                        &["FAIL", "Required"]
                    }
                    "stops_after_all_verbose" => &["!!!", "Exit"],
                    _ => &[],
                };
                let is_gone = !words.is_empty() && words.iter().all(|word| !part.contains(word));
                if is_good(&part) && !is_gone {
                    wrong.push(format!("without {count} from {from}: {part}"));
                }
            }
        }
        (tried, wrong)
    });
}

/// Whether anything in this still says that something went wrong. Written without the parts of the parser on purpose.
fn tells(text: &str) -> bool {
    const WORDS: [&str; 12] = [
        "FAILED",
        "ERROR",
        "FAILURES",
        " failed",
        " error",
        "!!",
        "E  ",
        "__",
        "Fatal",
        ">  ",
        "node down",
        "crashed",
    ];
    // pytest-cov lists the files of a made-up project, and some have the name of a failure. Another project says
    // something about itself in the head, and a part of that can look like results.
    let is_of_project = |line: &&str| line.starts_with("fruit/") || line.starts_with("shop: ");
    text.lines()
        .filter(|line| !is_of_project(line))
        .any(|line| {
            let results = line.split(" [").next().unwrap_or_default().trim_end();
            let results = results.rsplit(' ').next().unwrap_or_default();
            let has_bad = results.contains(['F', 'E', 'u']);
            let is_results =
                !results.is_empty() && results.bytes().all(|b| b".FEsxXu".contains(&b));
            WORDS.iter().any(|word| line.contains(word)) || (has_bad && is_results)
        })
}

/// Two runs of which a piece is missing in the middle. The rest can be a good run if nothing in it tells of the
/// failure any more.
#[test]
fn a_hole_between_a_failed_run_and_a_good_one_hides_nothing_that_is_left() {
    // One of each way to write results. The rest differs only in what stands behind them.
    let of = |all: Vec<(String, String)>, names: &[&str]| -> Vec<(String, String)> {
        let is_one = |(name, _): &(String, String)| names.contains(&name.as_str());
        all.into_iter().filter(is_one).collect()
    };
    let good = of(
        good(),
        &[
            "pass",
            "pass_quiet",
            "pass_verbose",
            "pass_xdist",
            "cov",
            "cov_old_met",
        ],
    );
    let failed = [
        "failures",
        "failures_quiet",
        "failures_verbose",
        "failures_xdist",
        "failures_xdist_verbose",
        "interrupted",
        "given_up",
        "internal_error",
        "not_collected",
        "not_collected_short",
        "exit_in_a_test",
        "subtests",
        "late_exit_code",
        "nothing_selected",
        "no_such_file",
        "cov_not_met",
        "cov_not_met_silent",
        "cov_old_not_met",
    ];
    // Around the end of each line, and at every thirteenth byte.
    let places = |text: &str| -> Vec<usize> {
        let ends: HashSet<usize> = text
            .match_indices('\n')
            .flat_map(|(at, _)| at.saturating_sub(1)..=at + 2)
            .collect();
        let is_one =
            |at: &usize| text.is_char_boundary(*at) && (ends.contains(at) || at.is_multiple_of(13));
        (0..=text.len()).filter(is_one).collect()
    };
    try_all(
        "pytest, holes",
        &of(self::failed(), &failed),
        |name, text| {
            let has_table = name.starts_with("cov");
            let (mut tried, mut wrong) = (0, Vec::new());
            let ends: Vec<usize> = places(text).into_iter().filter(|at| *at < 1200).collect();
            // The table only meets another one, or this takes minutes.
            for (name, good) in good
                .iter()
                .filter(|(name, _)| name.starts_with("cov") == has_table)
            {
                for end in &ends {
                    for start in places(good) {
                        let both = format!("{}{}", &text[..*end], &good[start..]);
                        tried += 1;
                        if is_good(&both) && tells(&text[..*end]) {
                            wrong.push(format!("{end} and {name} from {start}: {both}"));
                        }
                    }
                }
            }
            (tried, wrong)
        },
    );
}

/// What pytest, Python and plugins write when something went wrong.
const MARKERS: [&str; 24] = [
    "FAILED test_a.py::test_b - no",
    "ERROR test_a.py - no",
    "SUBFAILED(n=1) test_a.py::test_b - no",
    "test_a.py::test_b FAILED",
    "test_a.py::test_b ERROR",
    "test_a.py::test_b SUBFAILED(n=1)",
    "test_a.py::test_b FAILED                            [ 50%]",
    "[gw0] [ 50%] FAILED test_a.py::test_b ",
    "test_a.py F",
    "test_a.py .E.                                       [ 50%]",
    "F",
    "E       assert 1 == 2",
    ">       assert 1 == 2",
    "____ test_b ____",
    "= FAILURES =",
    "=================================== ERRORS ====================================",
    "!!! stopping after 1 failures !!!",
    "INTERNALERROR> boom",
    "Fatal Python error: Aborted",
    "Traceback (most recent call last):",
    "=== 1 failed, 2 passed in 0.01s ===",
    "1 error in 0.01s",
    "FAIL Required test coverage of 90% not reached",
    "[gw0] node down: Not properly terminated",
];

/// Where such a word may stand in a good run, because somebody else than pytest chose the text there. Written without
/// the parts of the parser on purpose. `line` is the line with the marker in it, which began at `at`.
fn may_hold(marker: &str, line: &str, at: usize, section: &str, is_head: bool) -> bool {
    let before = &line[..at];
    // Fatal errors and lost workers count wherever they stand.
    if marker.starts_with("Fatal") || marker.starts_with("[gw0] node") {
        return false;
    }
    // A letter more in the name of a file is another file.
    let results = line.split(" [").next().unwrap_or_default().trim_end();
    let is_in_file = results
        .get(at + 1..)
        .is_some_and(|rest| rest.contains([' ', ':']));
    if marker == "F" && is_in_file {
        return true;
    }
    match section {
        "" => before.starts_with("Creating virtual environment at: "),
        // Where pytest and pytest-cov wrote a file to.
        _ if before.contains(" generated xml file: ") => true,
        _ if before.starts_with("Coverage ") && before.contains(" written to ") => true,
        // Text of a warning is indented, or stands behind the place of it.
        "warnings summary" => !before.is_empty(),
        // Behind the word that tells what this line is, there is a file and the reason of a test.
        "short test summary info" => ["SKIPPED ", "XFAIL ", "XPASS ", "PASSED "]
            .iter()
            .any(|word| before.starts_with(word)),
        "slowest 3 durations" => before.contains("s ") && before.len() > 9,
        // The project and its plugins say what they want there, but nothing that looks like a result.
        _ if is_head => !before.is_empty() || (marker == "F" && line.len() > 1),
        // The name of a test and the reason behind its result can hold anything.
        _ => line.contains("::"),
    }
}

#[test]
fn no_run_with_a_word_of_failure_is_told_as_passed() {
    try_all("pytest, words of failure", &good(), |name, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        // The long ones have nothing but more of the same.
        if text.len() > 4000 {
            return (0, wrong);
        }
        for marker in MARKERS {
            // Before the part of pytest-cov, these are as the others.
            let from = if name.starts_with("cov") {
                text.find("%]").unwrap_or(0)
            } else {
                0
            };
            for at in (from..=text.len()).filter(|at| text.is_char_boundary(*at)) {
                // In the middle of a line, and as a line of its own.
                for with in [
                    marker.to_owned(),
                    format!("{marker}\n"),
                    format!("\n{marker}\n"),
                ] {
                    // As a line of its own, it only matters between two lines and somewhere inside of one.
                    let is_near = text[..at].ends_with('\n') || at.is_multiple_of(5);
                    if with.len() > marker.len() && !is_near {
                        continue;
                    }
                    let changed = format!("{}{with}{}", &text[..at], &text[at..]);
                    tried += 1;
                    if !is_good(&changed) {
                        continue;
                    }
                    let at = at + usize::from(with.starts_with('\n'));
                    let start = changed[..at].rfind('\n').map_or(0, |at| at + 1);
                    let end = changed[at..].find('\n').map_or(changed.len(), |n| at + n);
                    let mut titles = changed[..start]
                        .lines()
                        .filter(|line| line.starts_with("==="));
                    let section = titles
                        .next_back()
                        .unwrap_or_default()
                        .trim_matches(['=', ' ']);
                    let is_head = section == "test session starts"
                        && !changed[..start].contains("collected ");
                    if !may_hold(marker, &changed[start..end], at - start, section, is_head) {
                        wrong.push(format!(
                            "{name}: {marker:?} at {at}: {:?}",
                            &changed[start..end]
                        ));
                    }
                }
            }
        }
        (tried, wrong)
    });
}

/// Each number and each result of a good run, changed. Times and texts are left alone.
#[test]
fn no_run_that_contradicts_itself_is_told_as_passed() {
    try_all("pytest, contradictions", &good(), |name, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let mut check = |what: String, changed: String| {
            tried += 1;
            // xdist does not say how many files skipped themselves, so more skipped tests can be right. With `-q`,
            // nothing else says how many were left out by the selection.
            let end = changed
                .lines()
                .rfind(|line| line.contains(" in 0."))
                .unwrap_or_default();
            let told = |word: &str| -> usize {
                let part = end
                    .trim_matches(['=', ' '])
                    .split(", ")
                    .find(|part| part.contains(word));
                part.and_then(|part| part.split(' ').next()?.parse().ok())
                    .unwrap_or(0)
            };
            let result = |line: &&str| line.trim_end().ends_with("%]");
            let seen: usize = changed
                .lines()
                .filter(result)
                .map(|line| {
                    let results = line.split(" [").next().unwrap_or_default().trim_end();
                    results
                        .rsplit(' ')
                        .next()
                        .unwrap_or_default()
                        .matches('s')
                        .count()
                        + usize::from(line.contains("SKIPPED"))
                })
                .sum();
            // Neither does `-q`, which has no head at all.
            let has_no_word =
                name.contains("xdist") || !changed.lines().any(|line| line.contains("collected "));
            let is_allowed = (has_no_word && told("skipped") >= seen && told("skipped") > 0)
                || (name == "pass_subtests_quiet" && what.ends_with("deselected"));
            if is_good(&changed) && is_allowed {
                return;
            }
            if is_good(&changed) {
                wrong.push(format!("{what}: {changed}"));
            }
        };
        let mut start = 0;
        let mut section = String::new();
        for line in text.split_inclusive('\n') {
            let (before, after) = (&text[..start], &text[start + line.len()..]);
            start += line.len();
            if line.starts_with("===") {
                section = line.trim_matches(['=', ' ', '\n']).to_owned();
            }
            let is_end =
                line.contains(" in 0.") && (line.contains("passed") || line.contains("skipped"));
            let is_collected = line.contains("collected ") || line.contains(" workers [");
            let is_result = line.trim_end().ends_with("%]") || line.trim_end().ends_with("/300]");
            let has_other_numbers = |at: usize| {
                // The time, the words about workers and warnings, and the names of tests.
                let rest = &line[at..];
                (is_end
                    && (line[..at].contains(" in ")
                        || rest.contains("warning")
                            && !rest[..rest.find("warning").unwrap()].contains(',')))
                    || (line.contains("::")
                        && !line.starts_with("[gw")
                        && at < line.rfind('[').unwrap_or(0))
                    || (line.starts_with("[gw") && (at < 4 || line[..at].contains("%]")))
                    || (line.contains(" workers [") && at < 2)
                    || (line.contains('.') && is_result && line[..at].is_empty())
            };
            if is_end || is_collected || is_result {
                for (at, _) in line.match_indices(|c: char| c.is_ascii_digit()) {
                    if has_other_numbers(at) || (is_result && !line[..at].contains('[')) {
                        continue;
                    }
                    for digit in '0'..='9' {
                        if line[at..].starts_with(digit) {
                            continue;
                        }
                        let changed = format!("{}{digit}{}", &line[..at], &line[at + 1..]);
                        // One of the workers more is another run, and `00` is `0`.
                        check(
                            format!(
                                "{digit} at {at}, {}",
                                line[at + 1..].split([',', ' ']).nth(1).unwrap_or_default()
                            ),
                            format!("{before}{changed}{after}"),
                        );
                    }
                }
            }
            if is_result && section != "short test summary info" {
                check(
                    "a line of results is missing".into(),
                    format!("{before}{after}"),
                );
                check(
                    "a line of results is there twice".into(),
                    format!("{before}{line}{line}{after}"),
                );
            }
            // The characters behind the file, one by one.
            let results = line.split(" [").next().unwrap_or_default().trim_end();
            let from = results.rfind(' ').map_or(0, |at| at + 1);
            if is_result && !line.contains("::") && text.len() < 4000 {
                for at in from..results.len() {
                    for other in [".", "s", "x", "X", "F", "E", "u", "", ".."] {
                        if results[at..].starts_with(other) && !other.is_empty() && other != ".." {
                            continue;
                        }
                        let changed = format!("{}{other}{}", &line[..at], &line[at + 1..]);
                        check(
                            format!("{other:?} at {at}"),
                            format!("{before}{changed}{after}"),
                        );
                    }
                }
            }
        }
        (tried, wrong)
    });
}

/// Each grammar refuses to call the output of the other good, also if it gets that by mistake.
#[test]
fn no_output_is_judged_by_the_grammar_of_the_other() {
    let of_cargo = super::super::tests::fixtures(true);
    let mut count = 0;
    for (name, text) in &of_cargo {
        assert!(format_of(text) == Ok(Format::Cargo), "{name}");
        assert!(gates::check(text).is_err(), "{name}");
        assert!(super::read(text).is_err(), "{name}");
        count += 1;
    }
    for (name, text, _) in fixtures() {
        assert!(cargo_gates::check(&text).is_err(), "{name}");
        // Only the output that is no run at all has no sign of either.
        assert!(
            format_of(&text) == Ok(Format::Pytest) || !is_good(&text),
            "{name}: {:?}",
            format_of(&text)
        );
    }
    println!("pytest and cargo: tried {count}, wrong 0");
}

/// Two runs in one input are never good, whichever comes first, and also if one ran while the other did: each output
/// is put into each other one, in front of each line and behind the last.
#[test]
fn no_run_inside_of_another_one_is_told_as_passed() {
    let mut of_cargo = super::super::tests::fixtures(true);
    of_cargo.extend(super::super::tests::fixtures(false));
    let all: Vec<_> = fixtures()
        .into_iter()
        .map(|(name, text, _)| (name, text))
        .collect();
    try_all("pytest and cargo in each other", &all, |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let mut check = |outer: &str, inner: &str, what: &str| {
            let mut start = 0;
            for line in outer.split_inclusive('\n').chain([""]) {
                let (before, after) = outer.split_at(start);
                tried += 1;
                if is_good(&format!("{before}{inner}{after}")) {
                    wrong.push(format!("{what}, at {start}"));
                }
                start += line.len();
            }
        };
        for (other, run) in &of_cargo {
            // In a run that failed, there is nothing to miss.
            if is_good(run) {
                check(run, text, &format!("in {other}"));
            }
            if is_good(text) {
                check(text, run, &format!("with {other} in it"));
            }
        }
        (tried, wrong)
    });
}

#[test]
fn the_text_of_each_recorded_run_fits_and_counts_what_is_missing() {
    let (mut count, mut largest) = (0, 0);
    for (_, text, _) in fixtures() {
        let Ok(report) = read(text.as_bytes()) else {
            continue;
        };
        if report.is_good() {
            continue;
        }
        let room = check_text(&report);
        count += 1;
        largest = largest.max(room.size);
    }
    println!("pytest: {count} answers, the largest with {largest} bytes");
}

/// A run in which `count` tests fail, with messages of 1 to 200 lines.
fn many_failures(count: usize, style: usize) -> String {
    let (name, width, printed, letter) = [
        (15, 30, 0, "m"),
        (45, 320, 15, "m"),
        (120, 150, 12, "é"),
        (400, 320, 30, "漢"),
    ][style];
    let names: Vec<_> = (0..count)
        .map(|n| format!("{:a<1$}", format!("test_{n:03}_"), name))
        .collect();
    let mut text = format!(
        "{0} test session starts {0}\ncollected {count} items\n\n",
        "=".repeat(28)
    );
    text += &format!(
        "test_a.py {}\n\n{1} FAILURES {1}\n",
        "F".repeat(count),
        "=".repeat(35)
    );
    for (n, name) in names.iter().enumerate() {
        let lines = if n < 20 {
            (count * 7 + n * 67) % 200 + 1
        } else {
            1
        };
        text += &format!("____ {name} ____\n\n    def {name}():\n>       assert False\n");
        for line in 0..lines {
            text += &format!("E       line {line} {}\n", letter.repeat(width));
        }
        text += &format!("\ntest_a.py:{}: AssertionError\n", n + 1);
        if printed > 0 {
            text += "---- Captured stdout call ----\n";
        }
        for line in 0..printed {
            text += &format!("out {line} {}\n", letter.repeat(width));
        }
    }
    text += &format!("{0} short test summary info {0}\n", "=".repeat(27));
    for name in &names {
        text += &format!("FAILED test_a.py::{name} - line 0\n");
    }
    text + &format!("{0} {count} failed in 0.01s {0}\n", "=".repeat(30))
}

#[test]
fn the_text_of_any_number_of_failures_fits_and_counts_what_is_missing() {
    let (mut count, mut largest) = (0, 0);
    for n in (1..=60).chain((67..=300).step_by(7)) {
        for style in 0..4 {
            let report = read(many_failures(n, style).as_bytes()).unwrap();
            let room = check_text(&report);
            count += 1;
            largest = largest.max(room.size);
            if style == 0 {
                assert!(room.listed >= n.min(180), "{n}: {}", room.listed);
                let least = if n <= 20 { n } else { 8 };
                assert!(room.in_full >= least, "{n}: {}", room.in_full);
            }
        }
    }
    println!("pytest: {count} built answers, the largest with {largest} bytes");
}

/// Each rule of the first gate has a line of its own.
#[test]
fn the_first_gate_finds_each_mark() {
    for line in MARKERS.into_iter().chain([
        "ERROR: file not found",
        "SUBFAILED[part] test_a.py::test_b - no",
        "SUBFAILED test_a.py::test_b",
        "E",
        "worker 'gw0' crashed while running 'x'",
        "replacing crashed worker gw0",
        "=== FAIL Required ===",
        "2 errors in 0.01s",
        "test_a.py::test_b SUBFAILED[part] (number=2)            [ 33%]",
        "[gw0] [ 50%] ERROR test_a.py::test_b ",
        "[gw0] [ 50%] SUBFAILED(n='1') test_a.py::test_b ",
        "test_a.py ..R",
        "test_a.py F ..",
        "x Fatal Python error: Aborted",
    ]) {
        assert!(gates::is_mark(line), "{line}");
    }
    for line in [
        "",
        "test_FAILED.py ....                       [100%]",
        "test_a.py::test_b[FAILED] PASSED          [100%]",
        "test_a.py::test_b[1 failed in 0.01s] PASSED",
        "test_a.py::test_b SKIPPED (FAILED before, 1 failed ...) [100%]",
        "  /work/test_a.py:12: UserWarning: 3 failed attempts, ERROR",
        "XFAIL test_a.py::test_b - the error is known",
        "=== 3 passed in 0.01s ===",
        "rootdir: /work/failed",
        "EFGH/test_a.py ..",
    ] {
        assert!(!gates::is_mark(line), "{line}");
    }
}

/// Each rule of the second gate has an input of its own, and the first gate does not see it.
#[test]
fn the_second_gate_knows_each_line() {
    const HEAD: &str =
        "=== test session starts ===\nplatform x -- y\nrootdir: /work\ncollected 3 items\n\n";
    const GOOD: &str = "=== test session starts ===\nplatform x -- y\nrootdir: /work\ncollected 3 items\n\n\
                        test_a.py .s                              [ 66%]\n\
                        test_b.py .                               [100%]\n\n\
                        === short test summary info ===\nSKIPPED [1] test_a.py:3: no\n\
                        === 2 passed, 1 skipped in 0.01s ===\n";
    let known = |text: &str| gates::only_known_lines(&text.split('\n').collect::<Vec<_>>());
    assert_eq!(known(GOOD), Ok(()));
    let with = |old: &str, new: &str| {
        assert!(GOOD.contains(old), "{old}");
        GOOD.replacen(old, new, 1)
    };
    let good = [
        with(" in 0.01s", " in 75.01s (0:01:15)"),
        with("rootdir: /work", "rootdir: /work\nanything a plugin says"),
        // As pytest-randomly, pytest-asyncio and pytest-timeout write them. These were never recorded.
        with(
            "rootdir: /work",
            "Using --randomly-seed=1234567\nrootdir: /work",
        ),
        with(
            "rootdir: /work",
            "rootdir: /work\nasyncio: mode=Mode.STRICT, debug=False, asyncio_default_fixture_loop_scope=None",
        ),
        with(
            "rootdir: /work",
            "rootdir: /work\ntimeout: 60.0s\ntimeout method: signal\ntimeout func_only: False",
        ),
        with(
            "=== short",
            "--- generated xml file: /work/report.xml ---\n=== short",
        ),
        with("platform x -- y\nrootdir: /work\n", ""),
        with("=== test", "Installed 3 packages in 1.2s\n=== test"),
        with(
            "=== test",
            "Using CPython 3.13.1 interpreter at: /usr/bin/python\n=== test",
        ),
        with("3 items", "4 items / 1 deselected / 3 selected")
            .replace("1 skipped in", "1 skipped, 1 deselected in"),
        with("3 items", "3 items / 1 skipped")
            .replace("[1]", "[2]")
            .replace("1 skipped in", "2 skipped in"),
        with(
            "items\n",
            "items\nrun-last-failure: rerun previous 2 failures first (skipped 1 file)\n",
        ),
        with(
            "=== short",
            "=== slowest durations ===\n0.01s call     test_a.py::a\n\n(2 durations < 0.005s hidden.  Use -vv to show these durations.)\n=== short",
        ),
        with("=== short", "=== XPASSES ===\n=== short"),
    ];
    for text in good {
        assert_eq!(known(&text), Ok(()), "{text}");
    }
    let bad = [
        // The head.
        with("platform x -- y", "hello"),
        with("rootdir: /work", "platform x -- y"),
        with("rootdir: /work", "...   [ 10%]"),
        with("rootdir: /work", "rootdir: /work=== test session"),
        with("rootdir: /work", "test_c.py ..   [ 10%]"),
        with("rootdir: /work", "2 passed in 0.01s"),
        with("rootdir: /work", "test_c.py::a"),
        with("rootdir: /work", "x test_c.py x"),
        with("rootdir: /work", "collected 3 it"),
        with("rootdir: /work", &"a\n".repeat(41)),
        with("3 items", "3 items / 1 error"),
        with("3 items", "3 things"),
        with("3 items", "3 items / 0 deselected / 2 selected"),
        with(
            "items\n",
            "items\nrun-last-failure: rerun previous 2 disasters\n",
        ),
        with(
            "items\n",
            "items\nrun-last-failure: rerun previous 2 failures (skipped them)\n",
        ),
        with("=== test", "Installed 3 things in 1s\n=== test"),
        with("=== test", "Installed 3 packages in time\n=== test"),
        with("=== test", "Installed 3 packages in 12\n=== test"),
        with("=== test", "Using CPython three\n=== test"),
        with("=== test", "something\n=== test"),
        // The tests.
        with("test_a.py .s", "test_a.py .?"),
        with("test_a.py .s", "a test_a.py .s"),
        with("test_a.py .s", "sxX.. .s"),
        with("test_a.py .s", "nothing .s"),
        with("test_a.py .s", "test_a.py"),
        with("test_a.py .s ", "test_a.py .s. "),
        with("test_a.py .s ", "test_a.py s. x"),
        with("test_a.py .s", "test_a.py s"),
        with("test_a.py .s", "test_a.py xs"),
        with("[ 66%]", "[ 67%]"),
        with("[ 66%]", "[1/3]"),
        with("[ 66%]", ""),
        with(
            "test_b.py .                               [100%]",
            "test_b.py .   [ 99%]",
        ),
        with("test_b.py .                               [100%]\n", ""),
        // What follows.
        with("=== short", "=== coverage ===\n=== short"),
        with("=== short", "=== PASSES ===\ntext\n=== short"),
        with("=== short", "=== slowest 3 durations ===\ntext\n=== short"),
        with(
            "=== short",
            "=== slowest durations ===\n0.01s nothing test_a.py::a\n=== short",
        ),
        with(
            "=== short",
            "=== warnings summary ===\ntext\n\n-- Docs: https://docs.pytest.org/x\n=== short",
        ),
        with(
            "=== short",
            "=== warnings summary ===\ntest_a.py::a\n  text\n=== short",
        ),
        with("=== short", "text\n=== short"),
        with(
            "=== short",
            "=== XPASSES ===\n=== warnings summary ===\n-- Docs: https://docs.pytest.org/x\ntext\n=== short",
        ),
        with("test_a.py .s", "test_a.py .?")
            .replace("1 skipped in", "1 xpassed in")
            .replace("SKIPPED [1] test_a.py:3: no\n", ""),
        with("[ 66%]", "").replace("[100%]", "\n   "),
        // Titles of pytest-html and pytest-benchmark, as far as known.
        with(
            "=== short",
            "--- Generated html report: file:///work/report.html ---\n=== short",
        ),
        with("=== short", "--- benchmark: 1 tests ---\n=== short"),
        with("SKIPPED [1]", "SKIPPED [2]"),
        with("SKIPPED [1]", "SKIPPED [a]"),
        with("SKIPPED", "DROPPED"),
        with("SKIPPED [1] test_a.py:3: no", "PASSED test_a.py::a"),
        with("SKIPPED [1] test_a.py:3: no", "XPASS nothing"),
        // The last line.
        with(
            "=== 2 passed, 1 skipped in 0.01s ===",
            "2 passed, 1 skipped in 0.01s",
        ),
        with(
            "=== 2 passed, 1 skipped in 0.01s ===",
            "=== 2 passed, 1 skipped in 0.01s",
        ),
        with("=== 2 passed, 1 skipped in 0.01s ===\n", ""),
        with("2 passed", "3 passed"),
        with("1 skipped in", "2 skipped in"),
        with("2 passed, 1 skipped", "1 skipped, 2 passed"),
        with("1 skipped in", "1 skipped, 1 skipped in"),
        with("1 skipped in", "1 skipped, 0 xfailed in"),
        with("1 skipped in", "1 skipped, 1 rerun in"),
        with("1 skipped in", "1 skipped, 1 deselected in"),
        with("1 skipped in", "1 skipped, 1 xfailed in"),
        with(" in 0.01s", " in 0.1s"),
        with(" in 0.01s", " in a while"),
        with(" in 0.01s", " in x.01s"),
        with(" in 0.01s", " in 0.01s (soon)"),
        format!("{GOOD}text\n"),
        with("3 items", "4 items"),
        with("3 items", "4 items / 1 deselected / 3 selected"),
        format!("{HEAD}=== 1 deselected in 0.01s ===\n"),
        String::new(),
    ];
    for text in bad {
        assert!(known(&text).is_err(), "{text}");
        assert!(
            !text.lines().any(gates::is_mark),
            "the first gate finds it too: {text}"
        );
    }
    // With `-v`.
    let verbose = "=== test session starts ===\nplatform x\ncollecting ... collected 2 items\n\n\
                   test_a.py::a[1 - 2] PASSED   [ 50%]\ntest_a.py::b XFAIL (see SKIPPED (3))   [100%]\n\n\
                   === 1 passed, 1 xfailed in 0.01s ===\n";
    assert_eq!(known(verbose), Ok(()));
    for name in [
        "a b.py::a",
        "test_a.py::a test_a.py::b",
        "::a",
        "test_a.py::",
    ] {
        assert!(
            known(&verbose.replace("test_a.py::a[1 - 2]", name)).is_err(),
            "{name}"
        );
    }
    // Without the last line end, nobody knows whether more was to come.
    assert_eq!(gates::check(GOOD), Ok(()));
    assert_eq!(gates::check(GOOD.trim_end()), Err(gates::Doubt::CutOff));
    // xdist, with the worker and the name in other places, and subtests.
    let parallel = "=== test session starts ===\nplatform x\ncreated: 2/2 workers\n2 workers [2 items]\n\n\
                    scheduling tests via LoadScheduling\n\ntest_a.py::a \n[gw0] [ 50%] SUBPASSED(n='1') test_a.py::a \n\
                    [gw0] [ 50%] PASSED test_a.py::a \ntest_a.py::b \n[gw1] [100%] XFAIL test_a.py::b \n\n\
                    === 1 passed, 1 xfailed, 1 subtests passed in 0.01s ===\n";
    assert_eq!(known(parallel), Ok(()));
    for (old, new) in [
        ("2 workers [2 items]", "2 workers [3 items]"),
        ("2 workers [2 items]", "2 workers [two items]"),
        ("[gw0] [ 50%] PASSED", "[gwx] [ 50%] PASSED"),
        ("[gw0] [ 50%] PASSED", "[gw0] [ 50%] DONE"),
        ("[gw0] [ 50%] PASSED", "[gw0] PASSED"),
        ("[gw0] [ 50%] PASSED", "[gw0] [ 10%] PASSED"),
        ("PASSED test_a.py::a \n", "PASSED nothing\n"),
        ("test_a.py::b \n[gw1]", "test_a.py::b\n[gw1]"),
        ("test_a.py::b \n[gw1]", "text \n[gw1]"),
        ("1 subtests", "2 subtests"),
        ("SUBPASSED(n='1')", "DONE"),
        ("test_a.py::b \n[gw1]", "a b.py::b \n[gw1]"),
        ("test_a.py::b \n[gw1]", "test_a.py::b [ 50%] \n[gw1]"),
        (
            "[ 50%] SUBPASSED(n='1') test_a.py::a \n[gw0] [ 50%]",
            "[ 90%] SUBPASSED(n='1') test_a.py::a \n[gw0] [ 60%]",
        ),
    ] {
        assert!(parallel.contains(old), "{old}");
        assert!(known(&parallel.replacen(old, new, 1)).is_err(), "{new}");
    }
}

/// Each number of the table of pytest-cov, changed, and each of its lines gone or there twice.
#[test]
fn no_table_of_coverage_that_contradicts_itself_is_told_as_passed() {
    let good: Vec<_> = good()
        .into_iter()
        .filter(|(_, text)| text.contains("\nTOTAL "))
        .collect();
    assert!(good.len() >= 10 || good.is_empty(), "{}", good.len());
    try_all("pytest-cov, contradictions", &good, |name, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let mut check = |what: String, changed: String| {
            tried += 1;
            if is_good(&changed) {
                wrong.push(format!("{what}: {changed}"));
            }
        };
        let from = text.find("\nName ").unwrap() + 1;
        let end = text.rfind(" passed in ").unwrap();
        let end = text[..end].rfind('\n').unwrap() + 1;
        let mut start = from;
        let head = text[from..].lines().next().unwrap();
        // Behind that column stand the lines that did not run, which say nothing about the numbers.
        let width = head.find("Cover").unwrap() + 5;
        for line in text[from..end].split_inclusive('\n') {
            let (before, after) = (&text[..start], &text[start + line.len()..]);
            start += line.len();
            let is_row = line.contains('%') && !line.starts_with("Required");
            if is_row || line.starts_with("---") || line.starts_with("Name ") {
                // A file without statements adds nothing. One that is complete can be missing if others were left out.
                let is_empty = line.contains("     0      0 ");
                let is_skipped = text.contains("skipped due to complete");
                if !is_empty && !is_skipped {
                    check("a line is missing".into(), format!("{before}{after}"));
                    check(
                        "a line is there twice".into(),
                        format!("{before}{line}{line}{after}"),
                    );
                }
            }
            for (at, _) in line.match_indices(|c: char| c.is_ascii_digit()) {
                let is_number = if is_row {
                    // Not in the name, and with branches the table does not hold all that the last column depends on.
                    at < width
                        && !line[at..].contains(".py")
                        && !(name == "cov_branch" && at > width - 6)
                } else {
                    line.contains("Total coverage: ") && line[..at].contains("Total coverage: ")
                };
                for digit in
                    ('0'..='9').filter(|digit| is_number && !line[at..].starts_with(*digit))
                {
                    let changed = format!("{}{digit}{}", &line[..at], &line[at + 1..]);
                    check(
                        format!("{digit} at {at} of {line:?}"),
                        format!("{before}{changed}{after}"),
                    );
                }
            }
        }
        (tried, wrong)
    });
}

/// The answer names only what the last run says. So two runs in one input are no answer, whatever stands between them.
#[test]
fn no_failure_of_a_run_before_the_last_one_is_left_out() {
    let failed = failed();
    let all: Vec<_> = fixtures()
        .into_iter()
        .filter(|(_, text, _)| text.len() < 3000)
        .collect();
    let first: Vec<_> = failed
        .into_iter()
        .filter(|(_, text)| text.len() < 3000 && text.lines().any(super::is_sign))
        .collect();
    assert!(first.len() > 20 || first.is_empty());
    try_all("pytest, runs before the last one", &first, |first, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        for (name, second, _) in &all {
            for between in ["", "\n", "== second\n", "$ pytest -q\n\n"] {
                let both = format!("{text}{between}{second}");
                tried += 1;
                // The first one died in the middle of a line, and other text took its last letter away. That of the
                // second one counts a subtest too, so there is one failure more than letters.
                let is_unreadable = first == "exit_in_a_test"
                    && name == "subtests_quiet"
                    && !between.trim().is_empty();
                if !is_unreadable && read(both.as_bytes()).is_ok() {
                    wrong.push(format!("{name} behind {between:?}: {both}"));
                }
            }
        }
        (tried, wrong)
    });
}

/// Each rule about the table of pytest-cov has an input of its own.
#[test]
fn the_table_of_coverage_is_read_strictly() {
    const HEAD: &str =
        "=== test session starts ===\nplatform x\ncollected 1 item\n\na.py .  [100%]\n\n";
    const GOOD: &str = "=== tests coverage ===\n__ coverage: platform linux, python 3.13.1-final-0 __\n\n\
                        Name     Stmts   Miss  Cover   Missing\n\
                        --------------------------------------\n\
                        a.py       200      1    99%   3, 5-7, 9->exit\n\
                        b.py       200    199     1%   1-3\n\
                        c.py         3      0   100%\n\
                        --------------------------------------\n\
                        TOTAL      403    200    50%\n\
                        Coverage XML written to file coverage.xml\n\
                        Required test coverage of 50% reached. Total coverage: 50.37%\n";
    const END: &str = "=== 1 passed in 0.01s ===\n";
    let known = |text: &str| {
        let text = format!("{HEAD}{text}{END}");
        gates::only_known_lines(&text.split('\n').collect::<Vec<_>>())
    };
    assert_eq!(known(GOOD), Ok(()));
    let with = |old: &str, new: &str| {
        assert!(GOOD.contains(old), "{old}");
        GOOD.replacen(old, new, 1)
    };
    let without_table = "=== tests coverage ===\n__ coverage: platform linux, python 3.13.1-final-0 __\n\n\
                         Name     Stmts   Miss  Cover\n----------------------------\n\
                         TOTAL        3      0   100%\n\n1 file skipped due to complete coverage.\n";
    assert_eq!(known(without_table), Ok(()));
    // More digits than can be written.
    let row = format!("a.py 3 0 100.{}%", "0".repeat(70_000));
    let head = format!("Name Stmts Miss{}Cover", " ".repeat(row.len() - 20));
    let wide = format!(
        "=== tests coverage ===\n__ coverage: platform linux, python 3.13.1 __\n\n{head}\n{}\n{row}\n",
        "-".repeat(head.len())
    );
    let bad = [
        with("platform linux, ", "platform linux or so, "),
        with("python 3.13.1-final-0", "python 3 or so"),
        with(
            "=== tests coverage ===\n__ coverage: platform linux, python 3.13.1-final-0 __\n",
            "=== tests coverage ===\ntext\n",
        ),
        with(
            "Name     Stmts   Miss  Cover   Missing",
            "Name     Stmts   Miss  Other   Missing",
        ),
        with(
            "--------------------------------------\n",
            "-------------------------------------\n",
        ),
        with("--------------------------------------\n", ""),
        with("--------------------------------------\nTOTAL", "TOTAL"),
        with("TOTAL ", "Total "),
        with("a.py       200      1    99%", "a.py    200      1    99%"),
        with(
            "a.py       200      1    99%",
            "a.py       200      1   100%",
        ),
        with(
            "b.py       200    199     1%",
            "b.py       200    199     0%",
        ),
        with(
            "b.py       200    199     1%",
            "b.py       200    199    01%",
        ),
        with(
            "b.py       200    199     1%",
            "b.py       200    201     1%",
        ),
        with("3, 5-7, 9->exit", "3, words"),
        with("   3, 5-7, 9->exit", "3, 5-7"),
        with("c.py         3      0   100%\n", ""),
        with("c.py         3      0   100%\n", "\n"),
        with(
            "c.py         3      0   100%\n",
            "c.py         3      0   100%\nc.py         3      0   100%\n",
        ),
        with(
            "TOTAL      403    200    50%",
            "TOTAL      404    200    50%",
        ),
        with(
            "TOTAL      403    200    50%",
            "TOTAL      403    201    50%",
        ),
        with(
            "TOTAL      403    200    50%\n",
            "TOTAL      404    200    50%\n\n1 empty file skipped.\n",
        ),
        with(
            "TOTAL      403    200    50%\n",
            "TOTAL      402    200    50%\n\n1 file skipped due to complete coverage.\n",
        ),
        with(
            "TOTAL      403    200    50%\n",
            "TOTAL      403    200    50%\n\n1 file skipped, or two.\n",
        ),
        with("coverage.xml\n", "coverage.xml\ntext\n"),
        with("Coverage XML", "Coverage XYZ"),
        with("50% reached", "51% reached"),
        with("50% reached", "5x% reached"),
        with("50% reached", "50% missed"),
        with("50.37%", "50.4%"),
        with("50.37%", "50.36%"),
        with("50.37%", "50.38%"),
        with("50.37%", "+50.37%"),
        without_table.replace("100%\n\n", "100%\n----------------------------\n\n"),
        without_table.replace("TOTAL ", "----------------------------\nTOTAL "),
        without_table.replace("Cover\n", "Cover\na.py         3      0   100%   3\n"),
        with("c.py         3      0   100%", "c.py       3      0   100%"),
        without_table
            .replace(
                "----\nTOTAL        3",
                "----\na.py         3      0   100%\n----------------------------\nTOTAL        4",
            )
            .replace(
                "1 file skipped due to complete coverage.",
                "1 empty file skipped.",
            ),
        wide,
        "=== tests coverage ===\n".into(),
        "Required test coverage of 90% reached. Total coverage: 81.00%\n".into(),
        "Required test coverage of 80% reached. Total coverage: high\n".into(),
        "Required test coverage of 80% reached. Total coverage: 81.0%\n".into(),
        // With branches, both percentages are possible, but not both at once.
        "=== tests coverage ===\n__ coverage: platform linux, python 3.13.1 __\n\n\
         Name    Stmts   Miss Branch BrPart  Cover\n-----------------------------------------\n\
         a.py       16      7      8      3    50%\n-----------------------------------------\n\
         TOTAL      16      7      8      3    50%\n\
         Required test coverage of 50% reached. Total coverage: 57.00%\n"
            .into(),
    ];
    for text in bad {
        assert!(known(&text).is_err(), "{}", &text[..text.len().min(2000)]);
    }
    assert_eq!(
        known("Required test coverage of 80% reached. Total coverage: 81.00%\n"),
        Ok(())
    );
}

/// The same for a run of cargo that failed and one of pytest, also if one ran while the other did. Only where a test
/// can have printed it, the inner one does not count.
#[test]
fn no_failure_of_pytest_beside_a_failed_run_of_cargo_is_left_out() {
    let of_cargo: Vec<_> = super::super::tests::fixtures(false)
        .into_iter()
        .filter(|(_, text)| text.len() < 3000 && read(text.as_bytes()).is_ok())
        .collect();
    let of_pytest: Vec<_> = failed()
        .into_iter()
        .filter(|(_, text)| text.len() < 3000 && text.lines().any(super::is_sign))
        .collect();
    try_all("pytest beside a failed cargo", &of_pytest, |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        for (name, run) in &of_cargo {
            let mut check = |both: String, what: String| {
                tried += 1;
                if read(both.as_bytes()).is_ok() {
                    wrong.push(format!("{name}, {what}: {both}"));
                }
            };
            check(format!("{text}{run}"), "behind".into());
            check(format!("{text}== second\n{run}"), "behind a line".into());
            let from = run.find("\n---- ").map_or(run.len(), |at| at + 1);
            let to = run.rfind("\ntest result: ").map_or(0, |at| at + 1);
            let mut at = 0;
            for line in run.split_inclusive('\n').chain([""]) {
                if at <= from || at > to {
                    let both = format!("{}{text}{}", &run[..at], &run[at..]);
                    check(both, format!("at {at}"));
                }
                at += line.len();
            }
        }
        (tried, wrong)
    });
}
