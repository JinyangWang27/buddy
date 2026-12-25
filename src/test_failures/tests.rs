//! Looks for a changed output of a failed run that is told as passed. Everything here is tried, and nothing is
//! drawn at random, so that a fault is found each time.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::thread;

use super::{Report, read};

/// What cargo, libtest and Rust write when something failed.
const MARKERS: [&str; 19] = [
    "error: test failed, to rerun pass `--lib`",
    "error: 1 target failed:",
    "error: 2 targets failed:",
    "error[E0308]: mismatched types",
    "error:",
    "error[",
    " FAILED",
    "failed",
    "panicked",
    "failures:",
    "target failed",
    "targets failed",
    "Caused by",
    "signal:",
    "process didn't exit successfully",
    "aborting",
    "test a ... FAILED",
    "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
    "thread 'a' panicked at src/lib.rs:1:1:",
];

fn is_good(input: &[u8]) -> bool {
    read(input).is_ok_and(|report| report.is_good())
}

/// The recorded outputs of runs that cargo ended well, or of the others. They are not in the published package,
/// and then there are none.
fn fixtures(is_passed: bool) -> Vec<(String, String)> {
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
fn try_all(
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

/// Whether nothing at all in this shows that something failed: each binary has its good summary, and no other
/// line tells of a failure. That is the one case that nobody can notice.
///
/// This is written without the parts of the parser on purpose. It decides which inputs the tests below let pass.
fn holds_no_trace(text: &str) -> bool {
    let count = |is: &dyn Fn(&str) -> bool| text.lines().filter(|line| is(line)).count();
    let is_summary = |line: &str| line.starts_with("test result: ok. ");
    let summaries = count(&is_summary);
    let headers = count(&|line| line.starts_with("     Running ") && line.ends_with(')'));
    let commands = count(&|line| line.contains("/out/") && line.starts_with("     Running `/work"));
    let doctests = count(&|line| line.starts_with("   Doc-tests "));
    let runs = count(&|line| line.starts_with("running "));
    let announced: usize = text
        .lines()
        .filter_map(|line| {
            line.strip_prefix("running ")?
                .split(' ')
                .next()?
                .parse::<usize>()
                .ok()
        })
        .sum();
    let results = count(&|line| line.starts_with("test ") && line.contains(" ... "));
    let is_trace = |line: &str| {
        let line = line.to_lowercase();
        let words = [
            "fail",
            "error:",
            "error[",
            "panicked",
            "caused by",
            "signal:",
            "exit",
            "abort",
        ];
        words.iter().any(|word| line.contains(word))
    };
    let last = text.lines().rfind(|line| !line.is_empty());
    text.ends_with('\n')
        && last.is_some_and(|line| is_summary(line) || line.starts_with("all doctests ran in "))
        && runs == summaries
        && headers + commands + doctests <= summaries
        && announced == results
        && !text.lines().any(|line| !is_summary(line) && is_trace(line))
}

#[test]
fn no_cut_through_a_failed_run_is_told_as_passed() {
    try_all("cuts", &fixtures(false), |_, text| {
        let wrong = (0..=text.len()).filter(|end| {
            let part = &text.as_bytes()[..*end];
            is_good(part) && !holds_no_trace(&String::from_utf8_lossy(part))
        });
        (
            text.len() + 1,
            wrong.map(|end| format!("cut at {end}")).collect(),
        )
    });
}

#[test]
fn no_failed_run_with_lines_missing_is_told_as_passed() {
    const BLOCK: usize = 5;
    try_all("missing lines", &fixtures(false), |_, text| {
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let (mut tried, mut wrong) = (0, Vec::new());
        for from in 0..lines.len() {
            for to in from + 1..=lines.len().min(from + BLOCK) {
                let rest = [&lines[..from], &lines[to..]].concat().concat();
                tried += 1;
                let is_word_gone = lines[from..to]
                    .iter()
                    .any(|line| line.contains(", to rerun pass"));
                if is_good(rest.as_bytes()) && !(is_word_gone && holds_no_trace(&rest)) {
                    wrong.push(format!("without {:?}", &lines[from..to]));
                }
            }
        }
        (tried, wrong)
    });
}

#[test]
fn no_run_with_a_word_of_failure_is_told_as_passed() {
    try_all("words of failure", &fixtures(true), |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let mut check = |input: String, what: &dyn Fn() -> String| {
            tried += 1;
            if is_good(input.as_bytes()) {
                wrong.push(what());
            }
        };
        for marker in MARKERS {
            // Anywhere, so also at the start, in the middle and at the end of each line.
            for at in (0..=text.len()).filter(|at| text.is_char_boundary(*at)) {
                let start = text[..at].rfind('\n').map_or(0, |start| start + 1);
                let end = text[at..].find('\n').map_or(text.len(), |end| at + end);
                // Within the name of a test that ended well, a word is only another name.
                let is_name = marker.chars().all(|c| c.is_ascii_alphanumeric())
                    && text[start..end].starts_with("test ")
                    && text[start..end]
                        .find(" ... ")
                        .is_some_and(|name| (start + 5..=start + name).contains(&at));
                if !is_name {
                    let input = format!("{}{marker}{}", &text[..at], &text[at..]);
                    check(input, &|| format!("{marker:?} at {at}"));
                }
                if at == start {
                    let input = format!("{}{marker}\n{}", &text[..at], &text[at..]);
                    check(input, &|| format!("{marker:?} as a line at {at}"));
                }
            }
            // Cut off at the end of the input.
            for length in (1..marker.len()).filter(|length| marker.is_char_boundary(*length)) {
                for before in ["", "last words ", "last words"] {
                    let input = format!("{text}{before}{}", &marker[..length]);
                    check(input, &|| {
                        format!("{before}{} at the end", &marker[..length])
                    });
                }
            }
        }
        (tried, wrong)
    });
}

/// The tests that failed and the binaries that crashed, each with its binary and the options for it.
type Told = Vec<(Option<String>, Option<String>, Option<String>)>;

fn told(report: &Report) -> Told {
    let names = report.failures.iter().map(|failure| &failure.name);
    let names = names.chain(&report.more_failures);
    let failures = names.map(|name| {
        (
            Some(name.name.clone()),
            name.binary.clone(),
            name.rerun.clone(),
        )
    });
    let crashes = report.crashed.iter();
    let crashes = crashes.map(|crash| (None, crash.binary.clone(), crash.rerun.clone()));
    failures.chain(crashes).collect()
}

/// The answer may name no binary, or be a refusal. It may not name a wrong one, or leave out a failure.
#[test]
fn a_failure_is_never_told_of_another_binary() {
    const BLOCK: usize = 5;
    try_all("wrong binaries", &fixtures(false), |name, text| {
        let whole = if name == "hostile" {
            // As a whole, it is refused.
            let own = |test: &str| {
                let binary = "unittests src/lib.rs (hostile)";
                (Some(test.into()), Some(binary.into()), Some("--lib".into()))
            };
            ["a_fake_summary", "b_long", "z_last"].map(own).into()
        } else {
            read(text.as_bytes()).map_or_else(|_| Vec::new(), |report| told(&report))
        };
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let (mut tried, mut wrong) = (0, Vec::new());
        for from in 0..lines.len() {
            for to in from + 1..=lines.len().min(from + BLOCK) {
                let rest = [&lines[..from], &lines[to..]].concat().concat();
                tried += 1;
                let Ok(report) = read(rest.as_bytes()) else {
                    continue;
                };
                if report.is_good() {
                    // Another test looks at these.
                    continue;
                }
                let part = told(&report);
                let is_same = |a: &Option<String>, b: &Option<String>| a.is_none() || a == b;
                let is_right = part.iter().all(|(test, binary, rerun)| {
                    whole.iter().any(|(own_test, own_binary, own_rerun)| {
                        (test == own_test || test.is_none())
                            && is_same(binary, own_binary)
                            && is_same(rerun, own_rerun)
                    })
                });
                let is_complete = whole.iter().all(|(test, own, _)| {
                    let Some(name) = test else { return true };
                    !rest.contains(&format!("{name} ... FAILED"))
                        || part.iter().any(|(test, binary, _)| {
                            test.as_ref() == Some(name) && is_same(binary, own)
                        })
                });
                if !is_right || !is_complete {
                    wrong.push(format!("without {:?}: {part:?}", &lines[from..to]));
                }
            }
        }
        (tried, wrong)
    });
}
