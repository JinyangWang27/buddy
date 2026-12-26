//! Looks for a changed output of a failed run that is told as passed. Everything here is tried, and nothing is
//! drawn at random, so that a fault is found each time.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::thread;

use super::gates::{Doubt, Why, begins_as_cargo, check, no_trace_of_failure, only_known_lines};
use super::{Report, read};

/// What cargo, libtest and Rust write when something failed.
const MARKERS: [&str; 24] = [
    "warning: build failed, waiting for other jobs to finish...",
    "fatal runtime error: stack overflow",
    "error: test failed, to rerun pass `--lib`",
    "error: 1 target failed:",
    "error: 2 targets failed:",
    "error[E0308]: mismatched types",
    "error: could not compile `a` (lib) due to 1 previous error",
    "thread 'a' (7) has overflowed its stack",
    "failure",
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
    let last = text.lines().rfind(|line| !line.is_empty());
    text.ends_with('\n')
        && last.is_some_and(|line| is_summary(line) || line.starts_with("all doctests ran in "))
        && runs == summaries
        && headers + commands + doctests <= summaries
        && announced == results
        && !text.lines().any(|line| !is_summary(line) && is_trace(line))
}

/// Whether a line tells of a failure, by a wider choice of words than that of the gates.
fn is_trace(line: &str) -> bool {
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
}

/// The one beginning of a failed run that nobody can know from that of a good one. If one crate does not compile,
/// cargo lets the others end, and their warnings come last. A cut right before such a warning leaves nothing of
/// the failure.
fn is_only_warnings(text: &str, from: usize) -> bool {
    let rest = &text[from..];
    let is_whole_line = from == 0 || rest.starts_with('\n') || text[..from].ends_with('\n');
    let rest = rest.trim_start_matches('\n');
    is_whole_line && rest.starts_with("warning: ") && !rest.lines().any(is_trace)
}

/// The messages of a build may hold most words of failure. So a run that failed must not pass for them, also
/// if its start or some of its lines are missing.
#[test]
fn a_failed_run_before_a_good_one_is_never_taken_for_its_build() {
    const BLOCK: usize = 5;
    let good = fixtures(true).into_iter().find(|(name, _)| name == "pass");
    let good = good.map_or_else(String::new, |(_, text)| text);
    try_all("earlier runs", &fixtures(false), |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let mut check = |input: &[u8], is_wrong: bool, what: &dyn Fn() -> String| {
            tried += 1;
            if is_wrong && is_good(input) {
                wrong.push(what());
            }
        };
        let with_good = |rest: &[u8]| [rest, good.as_bytes()].concat();
        // Cut off at the start, also in the middle of a line or a letter. Whatever is left is of a run that
        // failed, so only empty lines may pass, and warnings after all that tells of the failure.
        for from in 0..=text.len() {
            let rest = &text.as_bytes()[from..];
            let is_empty = rest.iter().all(|byte| *byte == b'\n');
            let what = || format!("from {from}");
            let is_letter = text.is_char_boundary(from);
            let is_wrong = !is_empty && !(is_letter && is_only_warnings(text, from));
            check(&with_good(rest), is_wrong, &what);
            check(rest, true, &what);
        }
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        for from in 0..lines.len() {
            for to in from + 1..=lines.len().min(from + BLOCK) {
                let rest = [&lines[..from], &lines[to..]].concat().concat();
                let is_wrong = rest.lines().any(is_trace);
                let what = || format!("without {:?}", &lines[from..to]);
                check(&with_good(rest.as_bytes()), is_wrong, &what);
            }
        }
        for w in &wrong {
            println!("E {w}");
        }
        (tried, wrong)
    });
}

/// The one rest of a failure that can pass for messages of a build. `text` is all of the failed run, and
/// `from` is where it goes on after a hole.
///
/// The beginning of the last `error: ` of cargo is gone, so only what follows it is left, and warnings of other
/// crates may follow. That holds no piece that is searched for in a build.
fn is_rest_of_the_last_word(text: &str, from: usize) -> bool {
    let last = text.rfind("error: ").or_else(|| text.rfind("error\u{1b}"));
    let rest = String::from_utf8_lossy(&text.as_bytes()[from..]).to_lowercase();
    let pieces = [
        "panicked at",
        "to rerun pass",
        "could not compile",
        "exit successfully",
        "target failed:",
        "targets failed:",
        "... failed",
        "test result:",
        "build failed, waiting for",
    ];
    last.is_some_and(|last| from > last) && !pieces.iter().any(|piece| rest.contains(piece))
}

/// A hole in the middle of the input leaves the first line as it was. This says exactly what can pass then.
#[test]
fn a_hole_in_a_failed_run_before_a_good_one_hides_only_its_last_word() {
    let good = fixtures(true).into_iter().find(|(name, _)| name == "pass");
    let good = good.map_or_else(String::new, |(_, text)| text);
    try_all("holes", &fixtures(false), |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let line = text.find('\n').unwrap_or(0);
        // The hole begins within the first line and right after it.
        for end in [line / 2, line + 1] {
            for from in end..=text.len() {
                let rest = &text.as_bytes()[from..];
                let is_empty = rest.iter().all(|byte| *byte == b'\n');
                tried += 1;
                let input = [&text.as_bytes()[..end], rest, good.as_bytes()].concat();
                if is_good(&input) && !is_empty && !is_rest_of_the_last_word(text, from) {
                    wrong.push(format!(
                        "{end}..{from}: {:?}",
                        String::from_utf8_lossy(rest)
                    ));
                }
            }
        }
        (tried, wrong)
    });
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

/// Every place where a good run may hold a marker, and which. Nothing else is let through.
///
/// `line` is the line with the marker in it, and `at` the place of the marker there.
fn may_hold(marker: &str, line: &str, at: usize, is_build: bool) -> bool {
    // One word can be a part of any name. The other markers have a space, `:` or `[`.
    let is_word = matches!(marker, "failed" | "failure" | "panicked" | "aborting");
    if is_build {
        // No test ran yet, and warnings quote any code. Cargo's word about a failure is still searched, an
        // error of the build stands at the start of its line, and the lines of a run have no place here.
        let small = line.to_lowercase();
        let words = [
            "panicked at",
            "to rerun pass",
            "could not compile",
            "exit successfully",
            "target failed:",
            "targets failed:",
            "... failed",
            "test result:",
        ];
        return !small.starts_with("error")
            && !small.starts_with("fatal runtime error:")
            && !small.contains("build failed, waiting for")
            && !matches!(small.trim(), "failed" | "failures:")
            && !line.starts_with("test ")
            && !line.starts_with("running ")
            && !words.iter().any(|word| small.contains(word));
    }
    if let Some((name, result)) = line
        .strip_prefix("test ")
        .and_then(|rest| rest.split_once(" ... "))
    {
        let reason = line.len() - result.len() + "ignored, ".len();
        if let Some(text) = result.strip_prefix("ignored, ")
            && at + (marker.len() - marker.trim_start().len()) >= reason
        {
            // The reason is a sentence of the author, and the line ends with it.
            let small = text.to_lowercase();
            let words = ["error:", "error[", "to rerun pass", "signal:", "caused by"];
            return !words.iter().any(|word| small.contains(word));
        }
        // A path of Rust, or the file of a doctest.
        let is_generic = name.split_once(" - ").is_some_and(|(file, item)| {
            at > "test ".len() + file.len() && item.contains(['<', '[', '&'])
        });
        return is_word && at + marker.len() <= "test ".len() + name.len() && !is_generic;
    }
    // The two paths in the header of a binary, if they have no space.
    let paths = line.strip_prefix("     Running ");
    let paths = paths.map(|paths| paths.strip_prefix("unittests ").unwrap_or(paths));
    is_word
        && paths.is_some_and(|paths| {
            let words: Vec<&str> = paths.split(' ').collect();
            matches!(words[..], [_, file] if file.starts_with('(') && file.ends_with(')'))
        })
}

#[test]
fn no_run_with_a_word_of_failure_is_told_as_passed() {
    try_all("words of failure", &fixtures(true), |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        let built = text.find("    Finished `").unwrap_or(0);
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
                let line = format!("{}{marker}{}", &text[start..at], &text[at..end]);
                if !may_hold(marker, &line, at - start, end < built) {
                    let input = format!("{}{marker}{}", &text[..at], &text[at..]);
                    check(input, &|| format!("{marker:?} at {at}"));
                }
                if at == start && !may_hold(marker, marker, 0, at <= built && built > 0) {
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

/// A run in which each rule of the gates has something to look at.
const GOOD: &str = "   Compiling x v0.1.0 (/work/x)
warning: unused variable: `failed`
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.17s
warning: the following packages contain code that will be rejected by a future version of Rust: old v0.1.0
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
     Running unittests src/lib.rs (target/debug/deps/x-0123456789abcdef)

running 3 tests
test a::it_failed ... ok
test a::b ... ignored, the server failed
test a::c has been running for over 60 seconds
test a::c - should panic ... ok

test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 3 filtered out; finished in 0.00s

     Running tests/failed_login.rs (target/debug/deps/failed_login-0123456789abcdef)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests x

running 1 test
test src/lib.rs - A<'a,T>::x (line 3) - compile fail ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

all doctests ran in 0.41s; merged doctests compilation took 0.10s
";

/// Replaces something that is there exactly once.
fn changed(from: &str, to: &str) -> String {
    assert_eq!(GOOD.matches(from).count(), 1, "{from}");
    GOOD.replacen(from, to, 1)
}

#[test]
fn all_gates_have_to_agree() {
    assert_eq!(check(GOOD), Ok(()));
    // Only the first one refuses this, and only the second one that.
    let failed = changed("old v0.1.0", "failed v0.1.0");
    assert_eq!(only_known_lines(&failed), Ok(()));
    assert!(check(&failed).is_err());
    let written = changed(
        "test a::it_failed ... ok",
        "hello\ntest a::it_failed ... ok",
    );
    assert_eq!(no_trace_of_failure(&written), Ok(()));
    let line = "hello";
    assert_eq!(
        check(&written),
        Err(Doubt {
            why: Why::Written,
            line
        })
    );
}

/// Each rule of the first gate alone. The second one and the parser do not get to see these.
#[test]
fn the_first_gate_finds_each_trace() {
    let why = |text: &str| no_trace_of_failure(text).map_err(|doubt| doubt.why);
    assert_eq!(why(GOOD), Ok(()));
    assert_eq!(why(GOOD.trim_end()), Err(Why::CutOff));
    // Written out here, so that a piece that goes missing there is noticed.
    for marker in [
        "failed",
        "failure",
        "error:",
        "error[",
        "panicked",
        "caused by",
        "signal:",
        "exit successfully",
        "to rerun pass",
        "aborting",
        "overflowed its stack",
    ] {
        for marker in [marker.to_owned(), marker.to_uppercase()] {
            let written = changed(
                "\nrunning 0 tests",
                &format!("\nsome {marker} text\nrunning 0 tests"),
            );
            assert_eq!(why(&written), Err(Why::Written), "{marker}");
            let item = changed("A<'a,T>::x", &format!("A<{marker}>::x"));
            assert_eq!(why(&item), Err(Why::Odd), "{marker}");
            let summary = changed("; 3 filtered out", &format!("; 3 filtered out {marker}"));
            assert!(why(&summary).is_err(), "{marker}");
        }
    }
    for marker in ["error:", "error[", "to rerun pass", "signal:", "caused by"] {
        let reason = changed("the server failed", &format!("the {marker} server"));
        assert_eq!(why(&reason), Err(Why::Odd), "{marker}");
    }
    for marker in [
        "build failed, waiting for",
        "panicked at",
        "to rerun pass",
        "could not compile",
        "exit successfully",
        "target failed:",
        "targets failed:",
        "... FAILED",
        "test result:",
    ] {
        let build = changed("unused variable", &format!("unused {marker} variable"));
        assert_eq!(why(&build), Err(Why::Build), "{marker}");
    }
    let warning = "warning: unused variable: `failed`";
    for line in [
        "Error: x",
        "fatal runtime error: stack overflow",
        "make: *** [test] Error 101",
        "FAILED",
        " FAILED",
        "failures:",
    ] {
        assert_eq!(why(&changed(warning, line)), Err(Why::Build), "{line}");
    }
    // Lines of a warning, and what cargo writes below one of its own.
    for line in [
        "  |     failures: u32,",
        "  = note: make: *** is no word",
        "it FAILED once",
        "x error: y",
        "Caused by:",
    ] {
        assert_eq!(why(&changed(warning, line)), Ok(()), "{line}");
    }
    // The build ends once.
    let late = changed(
        "\nrunning 0 tests",
        "\nit failed\n    Finished `test`\nrunning 0 tests",
    );
    assert_eq!(why(&late), Err(Why::Written));
    // Without that line, there is no build.
    let start = GOOD.find("warning: the following").unwrap();
    assert_eq!(why(&GOOD[start..]), Ok(()));
    assert!(why(&format!("a failed variable\n{}", &GOOD[start..])).is_err());
    for marker in ["error:", "error[", "signal:", "failed:", "failures:"] {
        for path in ["tests/failed_login.rs", "deps/failed_login-"] {
            let header = changed(path, &format!("{marker}{path}"));
            assert_eq!(why(&header), Err(Why::Odd), "{marker}");
        }
    }
    for header in [
        "     Running tests/failed login.rs (target/x-0123456789abcdef)",
        "     Running tests/failed_login.rs (target/my x-0123456789abcdef)",
        "     Running tests/failed_login.rs (target/x-0",
        "     Running tests/failed_login.rs",
        "    Running tests/failed_login.rs (target/x-0123456789abcdef)",
    ] {
        let known =
            "     Running tests/failed_login.rs (target/debug/deps/failed_login-0123456789abcdef)";
        assert!(why(&changed(known, header)).is_err(), "{header}");
    }
    // A name with such a word is only let through in the whole line of a result.
    for result in [
        "test a::it_failed ... ok?",
        "test a::it_failed ... ",
        "test a::it_failed: ... ok",
        "test a::::it_failed ... ok",
        "test a it_failed ... ok",
        "atest a::it_failed ... ok",
        "test my src/failed.rs - a (line 3) ... ok",
        "test src:failed.rs - a (line 3) ... ok",
        "test src[failed.rs - a (line 3) ... ok",
        "test src/failed.rs - a (line x) ... ok",
        "test src/failed.rs - a (line 3 ... ok",
        "test src/failed.rs - a\u{7} (line 3) ... ok",
    ] {
        assert!(
            why(&changed("test a::it_failed ... ok", result)).is_err(),
            "{result}"
        );
    }
}

/// The rule about the first line alone. A run whose start was cut off must not hide behind a good one.
#[test]
fn the_input_begins_as_the_output_of_cargo() {
    let first = |line: &str| {
        begins_as_cargo(&format!("\n{line}\nerror\n"))
            .map_err(|doubt| (doubt.why, doubt.line.to_owned()))
    };
    for line in [
        "    Blocking waiting for file lock on package cache",
        "   Compiling x v0.1.0 (/work/x)",
        "       Dirty x v0.1.0 (/work/x): the file `src/lib.rs` has changed",
        "   Doc-tests x",
        "  Downloaded x v0.1.0",
        " Downloading crates ...",
        "    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.00s",
        "       Fresh x v0.1.0 (/work/x)",
        "     Locking 1 package to highest Rust 1.100.1 compatible version",
        "     Running unittests src/lib.rs (target/debug/deps/x-0123456789abcdef)",
        "      Timing report saved to /work/x/target/cargo-timings/cargo-timing.html",
        "    Updating git repository `file:///work/x`",
        "warning: unused variable: `failed`",
        "info: syncing channel updates for nightly-aarch64-apple-darwin",
        "running 2 tests",
    ] {
        assert_eq!(first(line), Ok(()), "{line}");
    }
    for line in [
        "s failed:",
        "    `--lib`",
        "6, SIGABRT: process abort signal)",
        "Caused by:",
        "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
        "error: x",
        "Compiling x v0.1.0 (/work/x)",
        "    Compiling x v0.1.0 (/work/x)",
        "   Compilingx",
        "x    Compiling x v0.1.0 (/work/x)",
        "a warning: x",
        "warning",
        "running",
        "test a ... ok",
        "+ cargo test",
        "info: x",
    ] {
        assert_eq!(first(line), Err((Why::Start, line.to_owned())), "{line}");
    }
    // It is one of the gates, and the others let this through.
    let cut = format!("s failed:\n    `--lib`\n{GOOD}");
    assert_eq!(no_trace_of_failure(&cut), Ok(()));
    assert_eq!(only_known_lines(&cut), Ok(()));
    assert_eq!(
        check(&cut),
        Err(Doubt {
            why: Why::Start,
            line: "s failed:"
        })
    );
}

/// Each rule of the second gate alone.
#[test]
fn the_second_gate_knows_each_line() {
    let why = |text: &str| only_known_lines(text).map_err(|doubt| doubt.why);
    assert_eq!(why(GOOD), Ok(()));
    let doctests = "   Doc-tests x\n";
    let rustdoc = "   Doc-tests x\n     Running `rustdoc --test`\n";
    assert_eq!(why(&changed(doctests, rustdoc)), Ok(()));
    assert_eq!(why(&changed("unused variable", "it is Finished")), Ok(()));
    let named =
        "     Running tests/failed_login.rs (target/debug/deps/failed_login-0123456789abcdef)\n";
    assert_eq!(
        why(&changed(
            named,
            "     Running `target/x-0123456789abcdef`\n"
        )),
        Ok(())
    );
    // A macro can make two doctests from one line. That was seen in a real run. Each run has tests of its own.
    let doctest = "test src/lib.rs - A<'a,T>::x (line 3) - compile fail ... ok\n";
    let two = changed("running 1 test\n", "running 2 tests\n").replace(doctest, &doctest.repeat(2));
    let two = two.replace("ok. 1 passed", "ok. 2 passed");
    assert_eq!(why(&two), Ok(()));
    let noticed = "test src/lib.rs - A<'a,T>::x (line 3) has been running for over 60 seconds\n";
    assert_eq!(
        why(&two.replacen(doctest, &format!("{noticed}{doctest}"), 1)),
        Ok(())
    );
    let again = format!(
        "{named}\nrunning 1 test\ntest a::it_failed ... ok\n\n{}\n",
        "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"
    );
    assert_eq!(why(&changed(named, &format!("{again}{named}"))), Ok(()));
    let summary = "test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 3 filtered out; finished in 0.00s";
    let passed = "test a::it_failed ... ok\n";
    let ignored = "test a::b ... ignored, the server failed\n";
    let built = "    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.17s\n";
    let first = "     Running unittests src/lib.rs (target/debug/deps/x-0123456789abcdef)\n";
    let time = "all doctests ran in 0.41s; merged doctests compilation took 0.10s\n";
    let line = |start: &str| {
        GOOD.split_inclusive('\n')
            .find(|line| line.starts_with(start))
            .unwrap()
    };
    let (notice, hint) = (line("warning: the following"), line("note: to see"));
    let slow = "test a::c has been running for over 60 seconds\n";
    let twice = |line: &str| changed(line, &line.repeat(2));
    let before = |line: &str, new: &str| changed(line, &format!("{new}{line}"));
    let end = |start: &str| GOOD[..GOOD.find(start).unwrap()].to_owned();
    for (rule, text, expected) in [
        // The numbers.
        ("a result is missing", changed(passed, ""), Why::Unfinished),
        (
            "an ignored one is missing",
            changed(ignored, ""),
            Why::Unfinished,
        ),
        (
            "a result too many",
            before(passed, "test a::d ... ok\n"),
            Why::Unfinished,
        ),
        // Where the lines stand, and not only how they look.
        (
            "a doctest in a binary",
            changed(passed, "test src/lib.rs - add (line 3) ... ok\n"),
            Why::Odd,
        ),
        (
            "a slow doctest in a binary",
            changed(
                slow,
                "test src/lib.rs - add (line 3) has been running for over 60 seconds\n",
            ),
            Why::Odd,
        ),
        (
            "a test among doctests",
            changed(doctest, "test a::x ... ok\n"),
            Why::Odd,
        ),
        (
            "a slow test among doctests",
            before(doctest, "test a::x has been running for over 60 seconds\n"),
            Why::Odd,
        ),
        (
            "a test that need not compile",
            changed(passed, "test a::x - compile fail ... ok\n"),
            Why::Odd,
        ),
        (
            "a doctest with a reason",
            changed(
                doctest,
                "test src/lib.rs - x (line 3) ... ignored, the server\n",
            ),
            Why::Odd,
        ),
        (
            "a header without spaces among results",
            before(passed, "     Running tests/b.rs (b)\n"),
            Why::Odd,
        ),
        (
            "only the first line of the notice",
            changed(hint, ""),
            Why::Odd,
        ),
        (
            "only the second line of the notice",
            changed(notice, ""),
            Why::Written,
        ),
        ("the first line twice", twice(notice), Why::Written),
        ("the second line twice", twice(hint), Why::Written),
        (
            "both lines twice",
            changed(hint, &format!("{hint}{notice}{hint}")),
            Why::Written,
        ),
        (
            "tests right after the notice",
            changed(first, ""),
            Why::Unnamed,
        ),
        (
            "nothing after the notice",
            end("     Running unittests"),
            Why::Unfinished,
        ),
        // The lines about one test.
        ("a result twice", twice(passed), Why::Contradiction),
        (
            "a name twice",
            changed(
                ignored,
                "test a::it_failed ... ignored, the server failed\n",
            ),
            Why::Contradiction,
        ),
        (
            "a name twice, once with its mode",
            changed(ignored, "test a::it_failed - should panic ... ok\n"),
            Why::Contradiction,
        ),
        (
            "a slow test without a result",
            changed("test a::c - should", "test a::d - should"),
            Why::Contradiction,
        ),
        (
            "a slow test that is ignored",
            changed("- should panic ... ok", "... ignored"),
            Why::Contradiction,
        ),
        (
            "a slow test that had ended",
            changed(
                slow,
                "test a::it_failed has been running for over 60 seconds\n",
            ),
            Why::Contradiction,
        ),
        ("a slow test twice", twice(slow), Why::Contradiction),
        (
            "a slow doctest without a result",
            before(
                "test src/lib.rs - A",
                "test src/lib.rs - b (line 1) has been running for over 60 seconds\n",
            ),
            Why::Contradiction,
        ),
        (
            "more announced",
            changed("running 3 tests", "running 4 tests"),
            Why::Unfinished,
        ),
        (
            "passed for ignored",
            changed(
                "2 passed; 0 failed; 1 ignored",
                "3 passed; 0 failed; 0 ignored",
            ),
            Why::Unfinished,
        ),
        (
            "measured",
            changed("1 ignored; 0 measured", "1 ignored; 1 measured"),
            Why::Unfinished,
        ),
        // The form of the summary.
        (
            "a failure",
            changed(
                "2 passed; 0 failed; 1 ignored",
                "2 passed; 1 failed; 1 ignored",
            ),
            Why::Odd,
        ),
        (
            "filtered out",
            changed("3 filtered", "x filtered"),
            Why::Odd,
        ),
        (
            "a time",
            changed(summary, &summary.replace("0.00s", "soon")),
            Why::Odd,
        ),
        (
            "a time without its end",
            changed(summary, &summary.replace("0.00s", "0.00")),
            Why::Odd,
        ),
        (
            "a time without a part",
            changed(summary, &summary.replace("0.00s", "0s")),
            Why::Odd,
        ),
        (
            "a sign",
            changed("2 passed; 0 failed; 1", "+2 passed; 0 failed; 1"),
            Why::Odd,
        ),
        (
            "text behind it",
            changed(summary, &format!("{summary} x")),
            Why::Odd,
        ),
        (
            "no time",
            changed(summary, &summary.replace("; finished in 0.00s", "")),
            Why::Odd,
        ),
        // The end.
        ("no run", end("     Running unittests"), Why::Unfinished),
        ("no line", String::new(), Why::Unfinished),
        ("no result", end("test a::it_failed"), Why::Unfinished),
        (
            "no summary",
            end("test result: ok. 2 passed; 0 failed; 1"),
            Why::Unfinished,
        ),
        (
            "no tests of the next binary",
            end("running 0 tests"),
            Why::Unfinished,
        ),
        ("no doctests", end("running 1 test\n"), Why::Unfinished),
        // The order.
        (
            "a run in the build",
            before(built, "running 0 tests\n"),
            Why::SecondRun,
        ),
        (
            "a result in the build",
            before(built, "test a ... ok\n"),
            Why::SecondRun,
        ),
        (
            "a header in the build",
            before(
                built,
                "     Running tests/a.rs (target/a-0123456789abcdef)\n",
            ),
            Why::SecondRun,
        ),
        (
            "doctests in the build",
            before(built, doctests),
            Why::SecondRun,
        ),
        ("a second build", twice(built), Why::SecondRun),
        ("a build after a run", before(named, built), Why::SecondRun),
        ("no header", changed(first, ""), Why::Unnamed),
        ("no header of a later one", changed(named, ""), Why::Unnamed),
        ("a header twice", twice(named), Why::Odd),
        ("doctests twice", twice(doctests), Why::Odd),
        (
            "the command twice",
            changed(doctests, &format!("{rustdoc}     Running `x`\n")),
            Why::Odd,
        ),
        ("the time twice", twice(time), Why::Written),
        (
            "the time before the doctests",
            before(doctests, time),
            Why::Written,
        ),
        (
            "the notice after a run",
            before(
                named,
                "warning: the following packages contain code that will be rejected by a future version of Rust: x\n",
            ),
            Why::Written,
        ),
        ("a header among results", before(passed, named), Why::Odd),
        (
            "a run among results",
            before(passed, "running 1 test\n"),
            Why::Written,
        ),
        // The form of the lines.
        (
            "a header with only an end",
            changed(named, "     Running tests/failed_login.rs)\n"),
            Why::Odd,
        ),
        ("no crate", changed(doctests, "   Doc-tests \n"), Why::Odd),
        (
            "a reason without a comma",
            changed("ignored, the", "ignored the"),
            Why::Odd,
        ),
        (
            "text before a summary",
            changed(summary, &format!("hello {summary}")),
            Why::Written,
        ),
        (
            "text for seconds",
            changed(summary, &summary.replace("0.00s", "x.00s")),
            Why::Odd,
        ),
        (
            "text for a part of them",
            changed(summary, &summary.replace("0.00s", "0.xs")),
            Why::Odd,
        ),
        (
            "a header without its end",
            changed(
                "failed_login-0123456789abcdef)",
                "failed_login-0123456789abcdef",
            ),
            Why::Odd,
        ),
        (
            "a header without a file",
            changed(named, "     Running tests/failed_login.rs\n"),
            Why::Odd,
        ),
        (
            "a crate with a space",
            changed(doctests, "   Doc-tests x y\n"),
            Why::Odd,
        ),
        (
            "one tests",
            changed("running 1 test\n", "running 1 tests\n"),
            Why::Written,
        ),
        (
            "a number with a sign",
            changed("running 3 tests", "running +3 tests"),
            Why::Written,
        ),
        (
            "a slow name",
            changed("test a::c has been", "test a c has been"),
            Why::Odd,
        ),
        (
            "the time of doctests",
            changed("ran in 0.41s", "ran in no time"),
            Why::Written,
        ),
        (
            "the time of their build",
            changed("took 0.10s", "took long"),
            Why::Written,
        ),
        (
            "the number of the report",
            changed("--id 1`", "--id x`"),
            Why::Written,
        ),
        (
            "the notice cut",
            changed("code that will be rejected by", "code that is rejected by"),
            Why::Written,
        ),
        // Anything else.
        (
            "text among results",
            before(passed, "hello\n"),
            Why::Written,
        ),
        (
            "text before a result",
            changed(passed, &format!("hello {passed}")),
            Why::Written,
        ),
        ("text after a run", before(named, "hello\n"), Why::Written),
        (
            "text before the tests",
            before("running 0 tests\n", "hello\n"),
            Why::Written,
        ),
        ("text at the end", format!("{GOOD}hello\n"), Why::Written),
        (
            "text after the build",
            changed(built, &format!("{built}hello\n")),
            Why::Written,
        ),
        (
            "repeated output",
            before(summary, "successes:\n"),
            Why::Repeated,
        ),
    ] {
        assert_eq!(why(&text), Err(expected), "{rule}");
    }
}

/// The one change of a result that nobody can notice. A new name contradicts nothing if it is one for this kind
/// of run, unless libtest said that the test still ran. And two doctests can have the same name, if a macro makes
/// both from the same line.
fn is_possible_name(old: &str, new: &str, run: &str, is_doc: bool) -> bool {
    let is_doctest = new.contains(" - ") && new.contains(" (line ");
    let is_awaited = run.contains(&format!(
        "test {old} has been running for over 60 seconds\n"
    ));
    let is_taken = run.contains(&format!("test {new} ... "));
    is_doctest == is_doc && !is_awaited && (!is_taken || is_doc)
}

/// The lines of a run that passed have to fit each other. Each result is removed, repeated and given other
/// names, also those of all other runs, and so are the notices after 60 seconds. It is moved to all other runs too.
/// The numbers are changed, and a doctest is put into a run of a binary with numbers that fit, and the other way.
#[test]
fn no_run_that_contradicts_itself_is_told_as_passed() {
    try_all("contradictions", &fixtures(true), |_, text| {
        let (mut tried, mut wrong) = (0, Vec::new());
        if !is_good(text.as_bytes()) {
            return (0, wrong);
        }
        let mut check = |from: usize, old: &str, new: &str| {
            tried += 1;
            let input = format!("{}{new}{}", &text[..from], &text[from + old.len()..]);
            if is_good(input.as_bytes()) {
                wrong.push(format!("{old:?} as {new:?}"));
            }
        };
        let mut at = 0;
        let mut run = "";
        let mut is_doc = false;
        let result = |line: &str| {
            line.strip_prefix("test ")?
                .split_once(" ... ")
                .map(|(name, _)| name.to_owned())
        };
        let all: Vec<String> = text.lines().filter_map(result).collect();
        for line in text.split_inclusive('\n') {
            let from = at;
            at += line.len();
            // With `-v`, the command of rustdoc stands below the header of doctests.
            let is_binary = line.starts_with("     Running ") && !line.contains("rustdoc");
            is_doc = line.starts_with("   Doc-tests ") || (is_doc && !is_binary);
            if line.starts_with("running ") {
                let end = text[from..].find("\ntest result: ").unwrap();
                run = &text[from..from + end + 1];
                // The numbers fit in all of these.
                let summary = text[from + end + 1..].lines().next().unwrap();
                let whole = format!("{run}{summary}");
                let is_result = |line: &&str| line.contains(" ... ");
                let count = run.lines().filter(is_result).count();
                let foreign = ["test other ... ok", "test src/lib.rs - add (line 3) ... ok"];
                let foreign = text.lines().filter(is_result).chain(foreign);
                for foreign in foreign.filter(|line| line.contains(" (line ") != is_doc) {
                    let word = if foreign.ends_with(" ... ok") {
                        "passed"
                    } else {
                        "ignored"
                    };
                    let more = |line: &str| {
                        let tests = format!("running {count} test");
                        let old = line.split([' ', ';']).collect::<Vec<_>>();
                        let at = old.iter().position(|part| *part == word).unwrap_or(0);
                        if line.starts_with(&tests) {
                            format!(
                                "running {} test{}\n",
                                count + 1,
                                if count == 0 { "" } else { "s" }
                            )
                        } else if line.starts_with("test result: ") {
                            let n: usize = old[at - 1].parse().unwrap();
                            line.replace(&format!("{n} {word}"), &format!("{} {word}", n + 1))
                        } else {
                            format!("{line}\n")
                        }
                    };
                    let lines: Vec<String> = whole.lines().map(more).collect();
                    let (first, rest) = lines.split_first().unwrap();
                    check(
                        from,
                        &whole,
                        &format!("{first}{foreign}\n{}", rest.concat()),
                    );
                    if count > 0 && !run.contains(" ... ignored") && word == "passed" {
                        let same = whole
                            .lines()
                            .map(|line| if is_result(&line) { foreign } else { line });
                        check(from, &whole, &same.collect::<Vec<_>>().join("\n"));
                    }
                }
            }
            if line.starts_with("running ") || line.starts_with("test result: ") {
                let end = line.find("filtered").unwrap_or(line.len());
                let mut numbers = line[..end]
                    .match_indices(|c: char| c.is_ascii_digit())
                    .map(|(digit, _)| digit)
                    .collect::<Vec<_>>();
                // How many were filtered out is told nowhere else.
                if end < line.len() {
                    numbers.pop();
                }
                for digit in numbers {
                    let n: u8 = line[digit..=digit].parse().unwrap();
                    let new = format!("{}{}{}", &line[..digit], (n + 1) % 10, &line[digit + 1..]);
                    check(from, line, &new);
                }
            } else if let Some((name, end)) = line
                .strip_prefix("test ")
                .and_then(|rest| rest.split_once(" ... "))
            {
                check(from, line, "");
                check(from, line, &line.repeat(2));
                let name = name.strip_suffix(" - should panic").unwrap_or(name);
                for new in all
                    .iter()
                    .map(String::as_str)
                    .chain([
                        "other",
                        "src/other.rs - other (line 3)",
                        "src/other.rs - A<u8>::x (line 3) - compile fail",
                        "other - compile fail",
                    ])
                    .filter(|new| new.strip_suffix(" - should panic").unwrap_or(new) != name)
                {
                    if !is_possible_name(name, new, run, is_doc) {
                        check(from, line, &format!("test {new} ... {end}"));
                    }
                }
            } else if let Some(name) = line.strip_suffix(" has been running for over 60 seconds\n")
            {
                check(from, line, &line.repeat(2));
                check(from, line, &line.replace(name, "test other"));
                // It has already ended, or is told to have.
                let result = run
                    .lines()
                    .find(|line| line.starts_with(name) && line.contains(" ... "))
                    .unwrap();
                let from = text.find(result).unwrap();
                check(from, result, &result.replace(" ... ok", " ... ignored"));
                let late = format!("{result}\n{line}");
                let result = format!("{result}\n");
                check(from, &result, &late);
            }
        }
        (tried, wrong)
    });
}
