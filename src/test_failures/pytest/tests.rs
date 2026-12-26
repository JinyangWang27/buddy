//! Looks for a changed output of a failed run that is told as passed. Everything here is tried, and nothing is drawn
//! at random, so that a fault is found each time.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use super::super::tests::{check_text, try_all};
use super::super::{Format, format_of, gates as cargo_gates, read, without_colors};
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

/// Every beginning of these, or every hundredth byte of a long one and all around the ends of its lines.
fn cuts(text: &str) -> Vec<usize> {
    let near: HashSet<usize> = text
        .match_indices('\n')
        .flat_map(|(at, _)| at.saturating_sub(3)..=at + 3)
        .collect();
    (0..=text.len())
        .filter(|at| text.is_char_boundary(*at))
        .filter(|at| text.len() < 20_000 || near.contains(at) || at % 100 == 0)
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
    try_all("pytest, cuts", &failed(), |_, text| {
        let mut wrong = Vec::new();
        let cuts = cuts(text);
        for at in &cuts {
            for part in [&text[..*at], &text[*at..]] {
                if is_good(part) {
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
        for from in 0..lines.len() {
            for count in 1..=5.min(lines.len() - from) {
                let part = [&lines[..from], &lines[from + count..]].concat().concat();
                tried += 1;
                // The one word about the exit code is that of a plugin, and it is gone as a whole.
                let is_gone = name == "late_exit_code"
                    && !part.contains("a section of a plugin")
                    && !part.contains("Required coverage");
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
    text.lines().any(|line| {
        let results = line.split(" [").next().unwrap_or_default().trim_end();
        let results = results.rsplit(' ').next().unwrap_or_default();
        let has_bad = results.contains(['F', 'E', 'u']);
        let is_results = !results.is_empty() && results.bytes().all(|b| b".FEsxXu".contains(&b));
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
        &["pass", "pass_quiet", "pass_verbose", "pass_xdist"],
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
    ];
    // Around the end of each line, and at every seventh byte.
    let places = |text: &str| -> Vec<usize> {
        let ends: HashSet<usize> = text
            .match_indices('\n')
            .flat_map(|(at, _)| at.saturating_sub(1)..=at + 2)
            .collect();
        let is_one =
            |at: &usize| text.is_char_boundary(*at) && (ends.contains(at) || at.is_multiple_of(7));
        (0..=text.len()).filter(is_one).collect()
    };
    try_all("pytest, holes", &of(self::failed(), &failed), |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let ends: Vec<usize> = places(text).into_iter().filter(|at| *at < 1200).collect();
        for (name, good) in &good {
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
    });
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
            for at in (0..=text.len()).filter(|at| text.is_char_boundary(*at)) {
                // In the middle of a line, and as a line of its own.
                for with in [
                    marker.to_owned(),
                    format!("{marker}\n"),
                    format!("\n{marker}\n"),
                ] {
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
    try_all("pytest, contradictions", &good(), |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let mut check = |what: String, changed: String| {
            tried += 1;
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
                            format!("{digit} at {at}"),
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
        // Two runs in one input are refused, whichever comes first.
        for (other, run) in &of_cargo {
            for both in [format!("{run}{text}"), format!("{text}{run}")] {
                assert!(!is_good(&both), "{name} and {other}");
                count += 1;
            }
        }
    }
    println!("pytest and cargo: tried {count}, wrong 0");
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
