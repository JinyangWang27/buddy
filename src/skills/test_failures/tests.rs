//! What the tests of both formats share, and that the text of a report fits and counts what it leaves out.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::thread;

use super::answer::{BETWEEN, BUDGET};
use super::{Report, read};

/// The recorded outputs of runs that cargo ended well, or of the others. They are not in the published package,
/// and then there are none.
pub(super) fn fixtures(is_passed: bool) -> Vec<(String, String)> {
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut all = Vec::new();
    if !tests.exists() {
        println!("skipped: the published package has no recorded outputs in `tests/cargo_test`");
        return all;
    }
    let folder = tests.join("cargo_test");
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|kind| kind != "txt") {
            continue;
        }
        let text = String::from_utf8(fs::read(&path).unwrap()).unwrap();
        let text = text.replace("\r\n", "\n");
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let ended_well = [
            "pass",
            "quiet_pass",
            "verbose_pass",
            "show_output_pass",
            "slow",
            "awkward",
            "future_rust",
            "nothing_ran",
            "list",
            "no_run",
        ];
        if ended_well.contains(&name.as_str()) == is_passed {
            all.push((name, text));
        }
    }
    all.sort();
    assert!(all.len() >= 8);
    all
}

/// Runs the check for each fixture at the same time. It returns how many inputs it tried and which of them
/// got a wrong answer.
pub(super) fn try_all(
    what: &str,
    fixtures: &[(String, String)],
    check: impl Fn(&str, &str) -> (usize, Vec<String>) + Sync,
) {
    let results: Vec<_> = thread::scope(|scope| {
        let check = &check;
        let threads: Vec<_> = fixtures
            .iter()
            .map(|(name, text)| scope.spawn(move || check(name, text)))
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect()
    });
    let tried: usize = results.iter().map(|(tried, _)| tried).sum();
    let mut found = BTreeMap::new();
    for ((name, _), (_, wrong)) in fixtures.iter().zip(&results) {
        if !wrong.is_empty() {
            found.insert(name, (wrong.len(), &wrong[0]));
        }
    }
    let count: usize = found.values().map(|(count, _)| count).sum();
    println!("{what}: tried {tried}, wrong {count}");
    assert_eq!(
        count, 0,
        "{what}: of {tried}, by fixture with the first one: {found:#?}"
    );
}

/// How much of a run found room in the text, counted from the text alone.
#[derive(Default)]
pub(super) struct Room {
    pub size: usize,
    pub listed: usize,
    pub in_full: usize,
}

/// The number in front of or between these words, in the only line that has them.
fn number_in(text: &str, before: &str, after: &str) -> usize {
    let mut numbers = text
        .lines()
        .filter_map(|line| line.strip_prefix(before)?.strip_suffix(after)?.parse().ok());
    let number = numbers.next().unwrap_or(0);
    assert!(numbers.next().is_none(), "{text}");
    number
}

/// Many readers see only the end, because they cut the answer with `tail`. Whoever sees the last 20 lines knows how
/// the run ended and how much stands above, and the names of all tests that are named at all, if they are of one
/// binary. Each binary more takes two lines at most, besides those for its names.
fn check_end(report: &Report, lines: &[&str], told: usize, listed: usize) {
    let end = &lines[lines.len().saturating_sub(20)..];
    let last = end.last().unwrap();
    let above = format!("Above this: {}", super::counted(lines.len() - 1, "line"));
    let names: Vec<_> = report
        .failures
        .iter()
        .map(|failure| &failure.name)
        .collect();
    let names: Vec<_> = names.into_iter().chain(&report.more_failures).collect();
    let failed = names.len() + report.failures_not_listed;
    let what = match report.result {
        super::Outcome::Passed => panic!("nothing failed"),
        super::Outcome::NotCompiled => "NOT COMPILED: ".to_owned(),
        super::Outcome::Failed => {
            let counts = [
                (report.passed, "passed"),
                (report.failed, "failed"),
                (report.ignored, "ignored"),
            ];
            let mut counts = counts.map(|(n, what)| format!("{n} {what}")).to_vec();
            if let Some(pytest) = &report.pytest {
                counts[2] = format!("{} skipped", report.ignored);
                if pytest.errors > 0 {
                    let errors = usize::try_from(pytest.errors).unwrap();
                    counts.insert(2, super::counted(errors, "error"));
                }
            }
            format!("FAILED: {}", counts.join(", "))
        }
    };
    let all = |n: usize| {
        if n == failed {
            "all".to_owned()
        } else {
            format!("{n} of {failed}")
        }
    };
    let why = match (failed, told) {
        (0, _) => String::new(),
        (1, 1) => ", with its name and why it failed".into(),
        (1, _) if listed == 1 => ", with its name, but not why it failed".into(),
        (_, 0) => format!(
            ", with the names of {}, but not why they failed",
            all(listed)
        ),
        _ => format!(
            ", with the names of {} and why {} failed",
            all(listed),
            all(told)
        ),
    };
    let ending = above + &why;
    assert!(
        last.starts_with(&what) && last.ends_with(&format!(". {ending}")),
        "{last}"
    );
    for (n, what) in [
        (report.crashed.len() + report.crashed_not_listed, "crashed"),
        (
            report.not_compiled.len() + report.not_compiled_not_listed,
            "target",
        ),
    ] {
        assert!(n == 0 || last.contains(&format!("{n} {what}")), "{last}");
    }
    let named: Vec<_> = names[..listed]
        .iter()
        .map(|name| (&name.binary, &name.rerun))
        .collect();
    if named.windows(2).all(|pair| pair[0] == pair[1]) {
        for name in &names[..listed] {
            let is_there = end.iter().any(|line| line.contains(&name.label()));
            assert!(
                is_there,
                "{} is not in the last 20 of {} lines",
                name.name,
                lines.len()
            );
        }
    }
    if failed > 1 && listed > 0 {
        let start = &lines[..lines.len().min(50)];
        assert!(
            start
                .iter()
                .any(|line| line.ends_with(" that failed are at the end"))
        );
    }
}

/// Compares the text with the report it is made from: it fits, no name is lost without a number, and what each
/// failure does not show is counted exactly.
pub(super) fn check_text(report: &Report) -> Room {
    let text = report.text();
    assert!(text.len() <= BUDGET, "{} bytes:\n{text}", text.len());
    let names: Vec<_> = report
        .failures
        .iter()
        .map(|failure| &failure.name)
        .collect();
    let names: Vec<_> = names.into_iter().chain(&report.more_failures).collect();
    let total = names.len() + report.failures_not_listed;
    let not_listed = number_in(&text, "", " more failed and are not listed");
    let listed = total - not_listed;
    let lines: Vec<&str> = text.lines().collect();
    let title = lines
        .iter()
        .position(|line| line.ends_with(" that failed:") && !line.starts_with(' '));
    if let Some(title) = title {
        let told: Vec<_> = lines[title + 1..]
            .iter()
            .filter(|line| !line.starts_with("In "))
            .map_while(|line| line.strip_prefix("  FAILED "))
            .flat_map(|line| line.split(BETWEEN))
            .collect();
        let expected: Vec<_> = names[..listed].iter().map(|name| name.label()).collect();
        assert_eq!(told, expected, "{text}");
    } else {
        // Without a list and without tracebacks, pytest names none.
        assert!((total <= 1 && listed == total) || listed == 0, "{text}");
    }

    let starts = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.starts_with("FAILED "));
    let starts: Vec<usize> = starts.map(|(at, _)| at).collect();
    let mut is_all = listed == starts.len();
    let mut told = 0;
    let mut failures = report.failures.iter();
    for at in &starts {
        // In the same order, but one with a long name can be missing in between.
        let is_it = |name: &str| {
            let rest = lines[*at]["FAILED ".len()..].strip_prefix(name);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(" at "))
        };
        let failure = failures
            .find(|failure| is_it(&failure.name.label()))
            .unwrap();
        let block = lines[at + 1..].iter().copied();
        let block: Vec<_> = block
            .take_while(|line| line.is_empty() || line.starts_with(' '))
            .collect();
        // Its place or any text of it, unless it says itself that there is none.
        let has_text = block.iter().any(|line| line.starts_with("    "));
        let is_lost = block.contains(&"    the binary crashed before it printed why");
        let has_place = lines[*at].contains(" at ");
        told += usize::from(!is_lost && (has_text || has_place));
        let held = failure.causes.iter().flat_map(|cause| {
            let message = &cause.message;
            message.start.iter().chain(&message.end)
        });
        let held: Vec<_> = held.chain(&failure.output).collect();
        let mut rest = held.iter();
        let (mut shown, mut characters, mut lines_out, mut characters_out) = (0, 0, 0, 0);
        for line in block {
            if let Some(cut) = line.strip_prefix("  left out: ") {
                for part in cut.split(" and ") {
                    let (n, what) = part.split_once(' ').unwrap();
                    let n: usize = n.parse().unwrap();
                    match what.trim_end_matches('s') {
                        "line" => lines_out = n,
                        "character" => characters_out = n,
                        _ => panic!("{line}"),
                    }
                }
                continue;
            }
            let is_own = line.starts_with("  then")
                || line == "  output:"
                || line == "    the binary crashed before it printed why"
                || (line.starts_with("    … ") && line.ends_with(" left out here"));
            if is_own {
                continue;
            }
            // The next line held that begins like this one. Those before it were left out.
            let said = line.strip_prefix("    ").unwrap_or(line);
            let is_same = |held: &&&super::Cut| {
                let whole = held.text.trim_end();
                if held.more == 0 && said == whole {
                    return true;
                }
                let Some((start, more)) = said.rsplit_once("… (") else {
                    return false;
                };
                let more = more.strip_suffix(" more characters)");
                let more = more.and_then(|n| n.parse::<usize>().ok());
                let all = held.text.chars().count() + held.more;
                held.text.starts_with(start) && more == Some(all - start.chars().count())
            };
            let found = rest.find(is_same);
            let found = found.unwrap_or_else(|| panic!("{line:?} is not in its place:\n{text}"));
            shown += 1;
            if said != found.text.trim_end() || found.more > 0 {
                let more = said.rsplit_once("… (").unwrap().1;
                characters += more.split(' ').next().unwrap().parse::<usize>().unwrap();
            }
        }
        assert_eq!(shown + lines_out, held.len() + failure.lines_cut, "{text}");
        assert_eq!(characters, characters_out, "{text}");
        is_all &= lines_out + characters_out == 0;
    }
    let by_name = number_in(&text, "", " more failed, of which only the names are below");
    let more = report.more_failures.len() + report.failures.len();
    assert_eq!(starts.len() + by_name, listed.min(more), "{text}");
    let has_command = text.contains("\nTo see all of a test, run it without the pipe");
    assert_eq!(has_command, !is_all && listed > 0, "{text}");

    check_end(report, &lines, told, listed);

    let crashed = lines
        .iter()
        .filter(|line| line.starts_with("CRASHED "))
        .count();
    let more = number_in(&text, "", " more crashed and are not listed");
    assert_eq!(
        crashed + more,
        report.crashed.len() + report.crashed_not_listed,
        "{text}"
    );
    let errors = lines
        .iter()
        .filter(|line| line.starts_with("ERROR"))
        .count();
    let more = number_in(&text, "", " more errors not shown")
        + number_in(&text, "", " more error not shown");
    assert_eq!(
        errors + more,
        report.errors.len() + report.errors_not_listed,
        "{text}"
    );
    Room {
        size: text.len(),
        listed,
        in_full: starts.len(),
    }
}

#[test]
fn the_text_of_each_recorded_run_fits_and_counts_what_is_missing() {
    let mut count = 0;
    let mut largest = 0;
    for (name, text) in fixtures(false) {
        let Ok(report) = read(text.as_bytes()) else {
            continue;
        };
        let room = check_text(&report);
        assert_eq!(
            room.listed,
            usize::try_from(report.failed).unwrap(),
            "{name}"
        );
        count += 1;
        largest = largest.max(room.size);
    }
    println!("{count} answers, the largest with {largest} bytes");
}

/// A run in which `count` tests fail, and how many lines each of them printed. Over all counts, the sizes of the
/// messages go through all from 1 to 200 lines.
fn many_failures(count: usize, style: usize) -> (String, Vec<usize>) {
    // Characters of a name, of a line of the message, and lines of other output.
    let (name, width, printed, letter) = [
        (15, 30, 0, "m"),
        (15, 320, 15, "m"),
        (45, 90, 4, "m"),
        (120, 150, 12, "é"),
        (400, 320, 30, "漢"),
    ][style];
    let name = |n: usize| format!("{:a<1$}", format!("t::{n:03}_"), name);
    let names: Vec<_> = (0..count).map(name).collect();
    let mut text = format!("\nrunning {count} tests\n");
    for name in &names {
        text += &format!("test {name} ... FAILED\n");
    }
    text += "\nfailures:\n\n";
    let mut sizes = Vec::new();
    for (n, name) in names.iter().enumerate() {
        let lines = match n {
            0 if count == 1 => 200,
            // The report holds only the names of these.
            super::IN_FULL.. => 1,
            _ => (count * 7 + n * 67) % 200 + 1,
        };
        text += &format!("---- {name} stdout ----\n");
        for line in 0..printed {
            text += &format!("out {line} {}\n", letter.repeat(width));
        }
        text += &format!("thread '{name}' (1) panicked at src/lib.rs:{n}:1:\n");
        for line in 0..lines {
            text += &format!("line {line} {}\n", letter.repeat(width));
        }
        text += "\n";
        sizes.push(printed + lines);
    }
    text += "\nfailures:\n";
    for name in &names {
        text += &format!("    {name}\n");
    }
    text += &format!(
        "\ntest result: FAILED. 0 passed; {count} failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n"
    );
    (text, sizes)
}

/// Every number of failures up to 300, alone and with crashes and errors of the compiler that need room too.
#[test]
fn the_text_of_any_number_of_failures_fits_and_counts_what_is_missing() {
    let compiler: String = (0..30)
        .map(|n| {
            let message = "e".repeat(n * 20 + 1);
            format!(
                "error[E0308]: {message}\n --> src/{n}.rs:1:1\n  |\n1 | x\n  | ^ {message}\n\n\
                 error: could not compile `{message}{n}` (lib) due to 1 previous error\n"
            )
        })
        .collect();
    let crash = "error: test failed, to rerun pass `-p some_crate_of_a_workspace --lib`\n";
    let workers = thread::available_parallelism().map_or(4, usize::from);
    let check = |worker: usize| {
        let (mut runs, mut largest) = (0, 0);
        for count in (1..=300).skip(worker).step_by(workers) {
            for style in 0..5 {
                let (run, sizes) = many_failures(count, style);
                let whole = [run.clone(), format!("{compiler}{run}{}", crash.repeat(30))];
                for (at, input) in whole.iter().enumerate() {
                    let report = read(input.as_bytes()).unwrap_or_else(|e| panic!("{count}: {e}"));
                    assert_eq!(report.failed, count as u64);
                    for (failure, size) in report.failures.iter().zip(&sizes) {
                        let message = &failure.causes[0].message;
                        let held = message.start.len() + message.end.len() + failure.output.len();
                        assert_eq!(held + failure.lines_cut, *size);
                    }
                    let room = check_text(&report);
                    runs += 1;
                    largest = largest.max(room.size);
                    // Names of a usual length all have room, and the first failures are told with a reason.
                    if style < 2 {
                        assert_eq!(room.listed, count.min(220));
                    }
                    if style < 3 {
                        assert!(room.listed >= count.min(100), "{count}: {}", room.listed);
                    }
                    if at == 0 {
                        // All of them, unless their names or characters are unusually long.
                        let least = if count <= 20 && style < 3 { count } else { 1 };
                        assert!(room.in_full >= least, "{count} {style}: {}", room.in_full);
                    }
                }
            }
        }
        (runs, largest)
    };
    let (mut runs, mut largest) = (0, 0);
    thread::scope(|scope| {
        let check = &check;
        let all: Vec<_> = (0..workers)
            .map(|n| scope.spawn(move || check(n)))
            .collect();
        for part in all {
            let part = part.join().unwrap();
            runs += part.0;
            largest = largest.max(part.1);
        }
    });
    assert_eq!(runs, 300 * 5 * 2);
    println!("{runs} answers, the largest with {largest} bytes");
}

/// The last line must not promise what is not there: one failure, and no room for its reason beside the crashes.
#[test]
fn a_reason_that_found_no_room_is_not_promised() {
    let long = "漢".repeat(300);
    let crash: String = (0..10).map(|n| format!("{n}{long}\n")).collect();
    let crash = format!("{crash}error: test failed, to rerun pass `--lib`\n").repeat(20);
    let input = format!(
        "\nrunning 1 test\ntest {long} ... FAILED\n\nfailures:\n\n---- {long} stdout ----\n\
         thread 'other{long}' (1) panicked at {long}:1:1:\nboom\n\n\nfailures:\n    {long}\n\n\
         test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n{crash}"
    );
    let report = read(input.as_bytes()).unwrap();
    let room = check_text(&report);
    assert_eq!((room.listed, room.in_full), (1, 0));
    assert!(
        report
            .text()
            .ends_with(", with its name, but not why it failed")
    );
    // The same alone, if even its shortest form is too long. Then its name still has to be in a list.
    let panics: String = (0..3)
        .map(|n| format!("thread 'other{n}{long}' (1) panicked at {n}{long}:1:1:\nboom\n\n"))
        .collect();
    let input = format!(
        "     Running tests/{long}.rs (target/debug/deps/a-0123456789abcdef)\n\nrunning 1 test\n\
         test {long} ... FAILED\n\nfailures:\n\n---- {long} stdout ----\n{panics}\nfailures:\n    {long}\n\n\
         test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n"
    );
    let report = read(input.as_bytes()).unwrap();
    let room = check_text(&report);
    assert_eq!((room.listed, room.in_full), (1, 0));
    assert!(report.text().contains(&format!("\n  FAILED {long}\n")));
}
