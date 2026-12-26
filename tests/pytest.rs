//! Runs the real binary to check `buddy run test-failures` on output that pytest 9.2.0, 8.4.2 and 7.4.4 wrote for
//! small made-up projects. In `pytest_output/`, each `.txt` is such an output, with `/work/` for the folder of the
//! projects, and `.code` the exit code of pytest. The `.out` and `.json` beside it are what the skill says about it, or
//! the `.err` if it refuses. The README there tells how they were recorded.

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::Value;

/// Far more than any input takes, and far less than one that takes the square of its size.
const LIMIT: Duration = Duration::from_secs(30);

fn read(mut pipe: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut all = Vec::new();
        pipe.read_to_end(&mut all).unwrap();
        all
    })
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/pytest_output")
}

fn recorded(name: &str) -> String {
    let text = fs::read_to_string(folder().join(name)).unwrap();
    text.replace("\r\n", "\n")
}

/// The exit code, stdout and stderr.
fn buddy(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .args(["run", "test-failures"])
        .args(args)
        .env("BUDDY_HOME", "/nowhere")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = input.as_bytes().to_vec();
    let writer = thread::spawn(move || stdin.write_all(&input));
    let stdout = read(child.stdout.take().unwrap());
    let stderr = read(child.stderr.take().unwrap());
    // It never gets to run for longer than the test.
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("it took too long");
        }
        thread::sleep(Duration::from_millis(2));
    };
    writer.join().unwrap().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (
        status.code().unwrap(),
        text(stdout.join().unwrap()),
        text(stderr.join().unwrap()),
    )
}

fn text(input: &str) -> (i32, String, String) {
    buddy(&[], input)
}

fn json(input: &str) -> Value {
    serde_json::from_str(&buddy(&["--json"], input).1).unwrap()
}

fn refused(input: &str) -> String {
    let (code, said, errors) = text(input);
    assert_eq!((code, said.as_str()), (2, ""), "{errors}");
    assert_eq!(errors.lines().count(), 1, "{errors}");
    errors
}

/// The outputs, each with the exit code of pytest.
fn fixtures() -> Vec<(String, i32)> {
    let mut all = Vec::new();
    for entry in fs::read_dir(folder()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|kind| kind == "code") {
            let name = path.file_stem().unwrap().to_str().unwrap();
            let code = fs::read_to_string(&path).unwrap().trim().parse().unwrap();
            all.push((name.to_owned(), code));
        }
    }
    assert!(all.len() > 80);
    all.sort();
    all
}

#[test]
fn each_recorded_run_gives_its_answer_byte_for_byte() {
    for (name, pytest) in fixtures() {
        let input = recorded(&format!("{name}.txt"));
        let (code, said, errors) = text(&input);
        match code {
            2 => assert_eq!(errors, recorded(&format!("{name}.err")), "{name}"),
            _ => {
                assert_eq!(said, recorded(&format!("{name}.out")), "{name}");
                let (_, said, _) = buddy(&["--json"], &input);
                assert_eq!(said, recorded(&format!("{name}.json")), "{name}");
            }
        }
        // Good news only if pytest had it too, and a failure only if pytest did not end well.
        assert!(code != 0 || pytest == 0, "{name}");
        assert!(code != 1 || pytest != 0, "{name}");
    }
}

/// Every line pytest prints in the list at the end has to be told by name, in every way to write the output.
#[test]
fn every_failure_that_pytest_names_is_named() {
    let names = [
        "more/test_store.py::StoreTest::test_is_closed",
        "more/test_store.py::TestShelf::TestTop::test_reach",
        "test_cart.py::test_two_apples",
        "test_cart.py::test_odd_ids[1 - 2]",
        "test_cart.py::test_odd_ids[x] - y]",
        "test_cart.py::test_odd_ids[[z]",
        "test_cart.py::test_odd_ids[\\n]",
        "test_cart.py::test_odd_ids[p::q]",
        "test_cart.py::test_odd_ids['; ls; ']",
        "test_cart.py::test_strict",
        "test_cart.py::test_explicit",
        "test_cart.py::test_needs_till",
        "test_cart.py::test_leaves_till",
        "test_cart.py::test_leaves_till_and_fails",
    ];
    for name in [
        "failures",
        "failures_ci",
        "failures_color",
        "failures_eight",
        "failures_line",
        "failures_long",
        "failures_native",
        "failures_no_traceback",
        "failures_quiet",
        "failures_seven",
        "failures_short",
        "failures_verbose",
        "failures_verbose_twice",
        "failures_xdist",
        "failures_xdist_verbose",
    ] {
        let answer = json(&recorded(&format!("{name}.txt")));
        let mut told = Vec::new();
        for key in ["failures", "more_failures"] {
            for failure in answer[key].as_array().unwrap() {
                told.push(failure["name"].as_str().unwrap().to_owned());
            }
        }
        assert_eq!(
            (told.len(), &answer["failures_not_listed"]),
            (24, &0.into()),
            "{name}"
        );
        for wanted in names {
            assert!(
                told.iter().any(|told| told == wanted),
                "{name}: {wanted} of {told:?}"
            );
        }
        assert_eq!(
            (&answer["failed"], &answer["pytest"]["errors"]),
            (&21.into(), &3.into())
        );
    }
}

#[test]
fn a_failure_outside_of_the_test_says_when_it_was() {
    let answer = json(&recorded("failures_xdist.txt"));
    let phase = |name: &str| -> Vec<Value> {
        ["failures", "more_failures"]
            .iter()
            .flat_map(|key| answer[*key].as_array().unwrap())
            .filter(|failure| failure["name"] == name)
            .map(|failure| failure["phase"].clone())
            .collect()
    };
    assert_eq!(phase("test_cart.py::test_needs_till"), ["setup"]);
    assert_eq!(phase("test_cart.py::test_leaves_till"), ["teardown"]);
    // It failed twice, once in itself.
    assert_eq!(
        phase("test_cart.py::test_leaves_till_and_fails"),
        [Value::Null, "teardown".into()]
    );
    let answer = json(&recorded("not_collected.txt"));
    assert_eq!(answer["failures"][0]["phase"], "collection");
    assert_eq!(
        answer["failures"][0]["causes"][0]["place"],
        "test_import.py:1"
    );
}

/// What a test printed can hold a whole run of pytest.
#[test]
fn what_a_test_printed_is_no_line_of_pytest() {
    let (code, said, _) = text(&recorded("fake.txt"));
    assert_eq!(code, 1);
    assert!(said.contains(
        "  FAILED test_fake.py::test_a_prints_all_of_it | test_fake.py::test_b_is_honest\n"
    ));
    // The real message is there, also if a made-up one is too.
    assert!(said.contains("    assert 1 == 2\n"), "{said}");
    // With `CI`, a reason has all of its lines, and one can look like another failure.
    let run = "=== test session starts ===\ncollected 1 item\n\ntest_a.py F  [100%]\n\n=== FAILURES ===\n\
               ____ test_a ____\nE   no\ntest_a.py:1: E\n=== short test summary info ===\n\
               FAILED test_a.py::test_a - no\nFAILED test_a.py::test_other - a lie\n=== 1 failed in 0.01s ===\n";
    let answer = json(run);
    assert_eq!(answer["failures"].as_array().unwrap().len(), 1, "{answer}");
    assert_eq!(answer["failures"][0]["name"], "test_a.py::test_a");
}

/// Not recorded on Windows: this only puts its line ends and its paths into the output of macOS.
#[test]
fn line_ends_and_paths_of_windows_change_nothing_else() {
    let on_windows = |name: &str| {
        let text = recorded(name).replace('\n', "\r\n");
        // IDs have slashes there too.
        let text = text.replace("deep/test_price.py ", "deep\\test_price.py ");
        text.replace("more/test_store.py ", "more\\test_store.py ")
            .replace("\nmore/test_store.py:1", "\nmore\\test_store.py:1")
            .replace("\nmore/test_store.py:2", "\nmore\\test_store.py:2")
    };
    let (code, said, _) = text(&on_windows("pass.txt"));
    assert_eq!((code, said), (0, recorded("pass.out")));
    let (code, said, _) = text(&on_windows("failures.txt"));
    let expected = recorded("failures.out").replace("at more/", "at more\\");
    assert_eq!((code, said), (1, expected));
}

/// It is meant for a shell, and the parameters of a test can hold anything.
#[test]
fn the_command_for_one_test_is_harmless() {
    let command = |id: &str| {
        let title = id.split_once("::").unwrap().1;
        let run = format!(
            "=== test session starts ===\ncollected 1 item\n\ntest_a.py F  [100%]\n\n=== FAILURES ===\n\
             ____ {title} ____\n    def x():\nE   no\n\na.py:1: E\n=== short test summary info ===\n\
             FAILED {id} - no\n=== 1 failed in 0.01s ===\n"
        );
        let (_, said, _) = text(&run);
        let line = said
            .lines()
            .find(|line| line.starts_with("To see all"))
            .unwrap();
        line.split_once("without the pipe").unwrap().1.to_owned()
    };
    // Two failures of one name have two tracebacks, and the second belongs to the second.
    let twice = "=== test session starts ===\ncollected 1 item\n\na.py FF  [100%]\n\n=== FAILURES ===\n____ test_a ____\n\
                 E   first\n____ test_a ____\nE   second\n=== short test summary info ===\nFAILED a.py::test_a\n\
                 FAILED b.py::test_a\n=== 2 failed in 0.01s ===\n";
    let answer = json(twice);
    let message = |n: usize| answer["failures"][n]["causes"][0]["message"].clone();
    assert_eq!([message(0), message(1)], ["first", "second"]);
    for (id, wanted) in [
        ("a.py::test_a", ", as with: pytest a.py::test_a"),
        ("a.py::test_a[1-x]", ", as with: pytest 'a.py::test_a[1-x]'"),
        ("a.py::test_a[a b]", ", as with: pytest 'a.py::test_a[a b]'"),
        ("a.py::test_a[$(id)]", ", as with: pytest a.py::test_a"),
        ("a.py::test_a['; id; ']", ", as with: pytest a.py::test_a"),
        ("a.py::test_a[`id`]", ", as with: pytest a.py::test_a"),
        ("a.py::test_a[a\\nb]", ", as with: pytest a.py::test_a"),
        ("$(id).py::test_a", ": pytest and its name in quotes"),
        ("-p.py::test_a", ": pytest and its name in quotes"),
        ("a;b.py::test_a", ": pytest and its name in quotes"),
    ] {
        assert_eq!(command(id), wanted, "{id}");
    }
}

#[test]
fn a_refusal_says_what_is_in_the_way() {
    let of = |name: &str| refused(&recorded(&format!("{name}.txt")));
    for (name, reason) in [
        ("nothing_collected", "no test ran. "),
        (
            "nothing_selected",
            "no test ran, and 8 were left out by the selection",
        ),
        (
            "all_skipped",
            "no test ran, because whole files were skipped",
        ),
        (
            "no_such_file",
            "no test ran. It says: ERROR: file or directory not found: test_missing.py",
        ),
        (
            "usage",
            "did not understand its arguments: unrecognized arguments: --no-such-option",
        ),
        ("collect_only", "were only collected"),
        (
            "interrupted",
            "was stopped before its end: KeyboardInterrupt",
        ),
        (
            "given_up",
            "was stopped before its end: _pytest.outcomes.Exit: no more today",
        ),
        (
            "internal_error",
            "had an error of its own: RuntimeError: the hook of the project is broken",
        ),
        ("late_exit_code", "the section `a section of a plugin`"),
        ("after_the_end", "something after the end"),
        ("pass_quiet_twice", "which `-qq` leaves out"),
        (
            "exit_in_a_test_unbuffered",
            "1 test had failed by then: test_crash.py::test_fails_before",
        ),
    ] {
        let errors = of(name);
        assert!(errors.contains(reason), "{name}: {errors}");
        assert!(errors.contains("${PIPESTATUS[0]}"), "{name}: {errors}");
    }
    // A section of a plugin is named, with what to do about it.
    let with = recorded("pass.txt").replace("\n====", "\n---- benchmark: 1 tests ----\n====");
    let errors = refused(&with);
    assert!(
        errors.contains("the section `benchmark: 1 tests`"),
        "{errors}"
    );
    assert!(
        errors.contains("with `-p no:NAME` or without its options"),
        "{errors}"
    );
    // Two runs, of the same program or not.
    let (bad, good) = (recorded("failures.txt"), recorded("pass.txt"));
    let cargo = fs::read_to_string(folder().join("../cargo_test/pass.txt")).unwrap();
    for both in [
        format!("{good}{bad}"),
        format!("{bad}{good}"),
        format!("{good}{good}"),
        format!("{cargo}{bad}"),
        format!("{bad}{cargo}"),
    ] {
        assert!(
            refused(&both).contains("each of them in a pipe of its own")
                || refused(&both).contains("in a pipe of its own"),
            "{}",
            refused(&both)
        );
    }
}

/// pytest ends with 1 if the coverage is too low, and its last line says that all passed.
#[test]
fn a_run_with_too_little_coverage_is_a_failed_one() {
    for name in [
        "cov_not_met",
        "cov_not_met_silent",
        "cov_not_met_quiet",
        "cov_not_met_xdist",
        "cov_old_not_met",
        "cov_old_not_met_silent",
    ] {
        let input = recorded(&format!("{name}.txt"));
        let (code, said, _) = text(&input);
        let counts = "2 passed, 0 failed, 0 skipped, coverage 56.25% (TOO LOW, required: 90%)";
        assert_eq!(
            (code, said),
            (
                1,
                format!("{counts}\nFAILED: {counts}. Above this: 1 line\n")
            ),
            "{name}"
        );
        let coverage = json(&input)["pytest"]["coverage"].clone();
        let expected = serde_json::json!({"total": 56.25, "required": 90.0, "is_too_low": true});
        assert_eq!(coverage, expected, "{name}");
    }
    // The table and the line below it have to say the same.
    let input = recorded("cov_not_met.txt");
    for (old, new) in [
        ("Total coverage: 56.25%", "Total coverage: 81.25%"),
        ("7    56%", "7    81%"),
        ("Total coverage: 56.25%", "Total coverage: 96.25%"),
    ] {
        assert!(input.contains(old));
        assert!(
            refused(&input.replace(old, new)).contains("the coverage in the table"),
            "{new}"
        );
    }
    // One of the two places in which version 7 says so is enough, but no answer without the figure.
    let without = |word: &str| -> String {
        input
            .split_inclusive('\n')
            .filter(|line| !line.contains(word))
            .collect()
    };
    assert!(
        refused(&without("FAIL Required")).contains("ERROR: Coverage failure: total of 56 is less")
    );
    assert_eq!(text(&without("ERROR: Coverage")).0, 1);
}

#[test]
fn coverage_is_told_with_the_counts() {
    for (name, code, counts) in [
        ("cov", 0, "2 passed, 0 failed, 0 skipped, coverage 56%"),
        (
            "cov_old_xdist",
            0,
            "2 passed, 0 failed, 0 skipped, coverage 56%",
        ),
        (
            "cov_met",
            0,
            "4 passed, 0 failed, 0 skipped, coverage 81.25% (required: 80%)",
        ),
        ("cov_silent", 0, "2 passed, 0 failed, 0 skipped"),
        (
            "cov_failed",
            1,
            "2 passed, 1 failed, 0 skipped, coverage 56%",
        ),
        ("cov_failed_no_report", 1, "2 passed, 1 failed, 0 skipped"),
        (
            "cov_not_met_and_failed",
            1,
            "2 passed, 1 failed, 0 skipped, coverage 56.25% (TOO LOW, required: 90%)",
        ),
    ] {
        let (ended, said, _) = text(&recorded(&format!("{name}.txt")));
        assert_eq!(
            (ended, said.lines().next().unwrap()),
            (code, counts),
            "{name}"
        );
    }
    // What a failed test printed is not that of the plugin.
    for printed in [
        "FAIL Required test coverage of 90% not reached. Total coverage: 1.00%",
        "TOTAL       3      1    66%",
    ] {
        let run = recorded("failures_few.txt").replace("weighing two apples", printed);
        assert!(run.contains(&format!("\n{printed}\n")));
        let (_, said, _) = text(&run);
        assert!(!said.lines().next().unwrap().contains("coverage"), "{said}");
    }
}

/// A test can print titles as pytest writes them, and whole runs. The list at the end has the names, and each reason
/// tells which traceback belongs to it.
#[test]
fn what_a_test_of_a_plugin_printed_is_not_taken_for_the_truth() {
    let reasons = [
        ("test_a_prints_a_title", "ValueError: the first"),
        ("test_b_has_its_own_reason", "KeyError: 'the second'"),
        ("test_c_runs_pytest", "ValueError: the third"),
        ("test_d_runs_pytest_quietly", "ValueError: the fourth"),
    ];
    for name in ["inner", "inner_quiet", "inner_verbose_twice"] {
        let input = recorded(&format!("{name}.txt"));
        let answer = json(&input);
        let failures = answer["failures"].as_array().unwrap();
        assert_eq!(failures.len(), 4, "{name}");
        for (failure, (test, reason)) in failures.iter().zip(reasons) {
            assert_eq!(failure["name"], format!("test_plugin.py::{test}"), "{name}");
            assert_eq!(failure["causes"][0]["message"], reason, "{name}");
        }
        // Cut right behind a run that a test printed, its last line would be the last one.
        for (at, _) in input.match_indices(" failed in 0.0") {
            let end = at + input[at..].find('\n').unwrap() + 1;
            assert!(refused(&input[..end]).contains("cut off"), "{name}");
        }
        // If no traceback fits, only the reason in the list is told.
        let other = input.replace("E       KeyError: 'the second'", "E       OSError: another");
        let failure = json(&other)["failures"][1].clone();
        assert_eq!(
            failure["causes"][0]["message"], "KeyError: 'the second'",
            "{name}"
        );
        assert_eq!(failure["causes"][0]["place"], Value::Null, "{name}");
    }
    // Without a list, nobody can tell a run that a test printed from the real one.
    assert!(refused(&recorded("inner_no_list.txt")).contains("several runs"));
    assert!(refused(&recorded("inner_quiet_twice.txt")).contains("behind the last line"));
}

/// Without a list, the only list is that of the run inside, and it has the right number of names.
#[test]
fn the_list_of_a_printed_run_is_not_that_of_the_real_one() {
    let input = "=== test session starts ===\ncollected 1 item\n\na.py F  [100%]\n\n=== FAILURES ===\n____ test_outer ____\n\
                 E   outer\n--- Captured stdout call ---\n=== FAILURES ===\n____ test_inside ____\nE   inside\n\
                 === short test summary info ===\nFAILED b.py::test_inside - inside\n=== 1 failed in 0.01s ===\n\
                 --- Captured stderr call ---\ntext\n=== 1 failed in 0.02s ===\n";
    let answer = json(input);
    assert_eq!(answer["failed"], 1);
    assert!(
        !answer["failures"].to_string().contains("test_inside"),
        "{answer}"
    );
}

/// The end of a run stands in front of a title, but nothing says that a test printed it.
#[test]
fn a_run_before_the_title_of_a_section_is_refused() {
    let input = "=== test session starts ===\ncollected 1 item\n\na.py F  [100%]\n\n=== 1 failed in 0.01s ===\n\
                 === FAILURES ===\n____ test_b ____\nE   no\n=== short test summary info ===\nFAILED b.py::test_b - no\n\
                 === 1 failed in 0.02s ===\n";
    assert!(refused(input).contains("several runs"));
}

#[test]
fn a_line_of_cargo_in_a_run_of_pytest_is_refused() {
    let failed = "error: could not compile `shop` (lib) due to 1 previous error";
    let good = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s";
    for (name, line, says) in [
        ("failures_few.txt", failed, "several runs"),
        ("pass.txt", failed, "several runs"),
        ("pass.txt", good, "cargo writes such a line"),
    ] {
        let run = recorded(name);
        let (first, rest) = run.split_once('\n').unwrap();
        let both = format!("{first}\n{line}\n{rest}");
        assert!(refused(&both).contains(says), "{name}");
    }
}

/// A run of cargo that failed is not all if pytest ended in front of its first failure. A test can print a run too.
#[test]
fn a_run_of_pytest_in_a_failed_one_of_cargo_counts_only_if_a_test_printed_it() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cargo_test/backtrace.txt");
    let cargo = fs::read_to_string(path).unwrap();
    let title = "---- tests::two_apples stdout ----\n";
    let (before, after) = cargo.split_once(title).unwrap();
    let run = recorded("failures_few.txt");
    assert!(refused(&format!("{before}{run}{title}{after}")).contains("a run of pytest too"));
    let (code, said, _) = text(&format!("{before}{title}{run}{after}"));
    assert_eq!(code, 1);
    assert!(said.contains("FAILED tests::two_apples"), "{said}");
}

/// Of xdist, the last line can count more skipped tests than there are characters, but never fewer.
#[test]
fn xdist_shows_no_more_skipped_tests_than_it_counts() {
    let run = recorded("pass_xdist_skipped_file_quiet.txt");
    let more = run.replace("\n..s ", "\n..sss ");
    assert_ne!(run, more);
    assert!(refused(&more).contains("do not fit"));
}

/// A test counts as done from its first subtest on, also if the line ends there.
#[test]
fn a_line_can_end_between_the_subtests_of_a_test() {
    let run = |progress: &str| {
        format!("uuu   [{progress}]\n..   [100%]\n2 passed, 3 subtests passed in 0.00s\n")
    };
    assert_eq!(text(&run(" 50%")).0, 0);
    assert!(refused(&run("  0%")).contains("do not fit"));
}

/// Between two failures there is no other section, so a title there is something that a test printed.
#[test]
fn a_printed_title_of_a_section_does_not_end_what_a_test_printed() {
    let input = "=== test session starts ===\ncollected 2 items\n\na.py FF  [100%]\n\n=== FAILURES ===\n____ test_a ____\n\
                 E   first\n--- Captured stdout call ---\n=== warnings summary ===\nstill printed\n____ test_b ____\n\
                 E   second\n=== short test summary info ===\nFAILED a.py::test_a - first\nFAILED a.py::test_b - second\n\
                 === 2 failed in 0.01s ===\n";
    let (code, said, _) = text(input);
    assert_eq!(code, 1);
    assert!(said.contains("still printed"), "{said}");
}

/// The first test printed the title of the third, and the list has no reasons that could tell them apart.
#[test]
fn a_printed_title_before_the_failure_in_front_is_passed_over() {
    let input = "=== test session starts ===\ncollected 3 items\n\na.py FFF  [100%]\n\n=== FAILURES ===\n____ test_a ____\n\
                 E   first\n--- Captured stdout call ---\n____ test_c ____\nE   printed\n____ test_b ____\nE   second\n\
                 ____ test_c ____\nE   third\n=== short test summary info ===\nFAILED a.py::test_a\nFAILED a.py::test_b\n\
                 FAILED a.py::test_c\n=== 3 failed in 0.01s ===\n";
    let answer = json(input);
    let messages = [0, 1, 2].map(|n| answer["failures"][n]["causes"][0]["message"].clone());
    assert_eq!(messages, ["first", "second", "third"]);
}

/// The line about the required coverage has to agree with itself and with the table.
#[test]
fn a_line_about_coverage_that_does_not_fit_is_not_told() {
    let run = recorded("cov_not_met.txt");
    let other = run.replace("coverage of 90% not", "coverage of 50% not");
    assert_ne!(run, other);
    assert!(refused(&other).contains("coverage"));
    let run = recorded("cov_not_met_and_failed.txt");
    let other = run.replace("Total coverage: 56.25%", "Total coverage: 80.25%");
    assert_ne!(run, other);
    let counts = |input: &str| text(input).1.lines().next().unwrap().to_owned();
    assert!(counts(&run).contains("coverage 56.25%"));
    assert!(!counts(&other).contains("coverage"));
}

/// The list has one name more than the last line counts, and all of them have a traceback.
#[test]
fn a_list_with_more_names_than_failures_is_refused() {
    let run = |count: usize| {
        let mut text = String::from(
            "=== test session starts ===\ncollected 2 items\n\na.py FF  [100%]\n\n=== FAILURES ===\n",
        );
        for name in ["test_a", "test_b"] {
            text += &format!("____ {name} ____\nE   no\n\na.py:1: E\n");
        }
        text +=
            "=== short test summary info ===\nFAILED a.py::test_a - no\nFAILED a.py::test_b - no\n";
        text + &format!("=== {count} failed in 0.01s ===\n")
    };
    assert_eq!(text(&run(2)).0, 1);
    assert!(
        refused(&run(1))
            .contains("the last line counts 1 failure, and the list above it names more")
    );
}

/// The interpreter died in a test, and its last words name it.
#[test]
fn a_crash_of_the_interpreter_is_told_with_its_test() {
    let (code, said, _) = text(&recorded("segfault.txt"));
    assert_eq!(code, 1);
    let start = "1 passed, 1 failed, 0 skipped, 1 crashed\n\
                 CRASHED Fatal Python error: Segmentation fault\n    while it ran test_segfault at test_crash.py:20\n";
    assert!(said.starts_with(start), "{said}");
    let (_, said, _) = text(&recorded("segfault_verbose.txt"));
    assert!(
        said.contains("    while it ran test_crash.py::test_segfault\n"),
        "{said}"
    );
}

/// Each takes a second or less on a fast machine. If the time grew with the square of the size, it would be minutes.
#[test]
fn the_worst_inputs_take_time_in_proportion_to_their_size() {
    const SIZE: usize = 8 * 1024 * 1024 - 1000;
    let start = "=== test session starts ===\ncollected 9 items\n\n=== FAILURES ===\n";
    let end = "=== 9 failed in 0.01s ===\n";
    let with = |line: &str| format!("{start}{}\n{end}", line.repeat((SIZE - 200) / line.len()));
    let list = |line: &str| {
        let half = line.repeat(SIZE / 2 / line.len());
        format!(
            "{start}{half}=== short test summary info ===\n{}{end}",
            half.replace("____", "FAILED a.py::")
        )
    };
    for (what, input) in [
        ("titles", with("____ a ____\n")),
        ("messages", with("E   a\n")),
        ("ends", with("1 failed in 0.01s\n")),
        ("names", with("a.py::a FAILED [ 1%]\n")),
        ("captured", with("--- Captured a ---\n")),
        ("list", list("____ a - b - c ____\n")),
        (
            "cuts in one line",
            format!(
                "{start}=== short test summary info ===\nFAILED a::b[{}\n{end}",
                " - x".repeat(SIZE / 4 - 100)
            ),
        ),
        (
            "results in one line",
            format!("{}\n1 passed in 0.01s\n", " PASSED".repeat(SIZE / 7)),
        ),
        (
            "characters",
            format!("{}\n{SIZE} passed in 0.01s\n", ".".repeat(SIZE)),
        ),
        ("places", with("a:1: a:1: a:1: a:1: b c\n")),
        (
            "one long place",
            format!("{start}____ a ____\n{}\n{end}", "a:1: b ".repeat(SIZE / 7)),
        ),
        ("many brackets", with("a.py::a[ PASSED ( PASSED (]\n")),
    ] {
        let began = Instant::now();
        let (code, ..) = text(&input);
        println!("{what}: {:?}, {code}", began.elapsed());
    }
}

/// The section of `--durations` stands behind that of pytest-cov, whichever version.
#[test]
fn coverage_is_told_with_the_slowest_tests_behind_it() {
    for version in ["cov", "cov_old"] {
        let counts = |name: &str| text(&recorded(&format!("{version}_{name}.txt")));
        let (code, said, _) = counts("durations");
        assert_eq!(
            (code, said.trim_end()),
            (0, "2 passed, 0 failed, 0 skipped, coverage 56%")
        );
        for name in ["not_met_durations", "not_met_and_failed_durations"] {
            let (code, said, _) = counts(name);
            assert_eq!(code, 1, "{version} {name}");
            assert!(
                said.contains("coverage 56.25% (TOO LOW, required: 90%)"),
                "{said}"
            );
        }
    }
    // Anything else in that section can be from a test.
    let run = recorded("cov_durations.txt");
    let other = run.replace("s hidden.  Use -vv", "s hidden. Use -vv");
    assert_ne!(run, other);
    refused(&other);
}

/// A test can print such a section too, with whatever it wants in front of it.
#[test]
fn the_slowest_tests_are_told_line_by_line() {
    let run = recorded("pass_durations.txt");
    let (at, _) = run.match_indices("s call ").next().unwrap();
    let end = at + run[at..].find('\n').unwrap();
    refused(&format!(
        "{}s call     words of a test{}",
        &run[..at],
        &run[end..]
    ));

    let printed = "FAIL Required test coverage of 90% not reached. Total coverage: 1.00%\n\
                   === slowest 2 durations ===\nnot one of these";
    let run = recorded("failures_few.txt");
    let (before, list) = run
        .split_once("=========================== short test summary info")
        .unwrap();
    let (code, said, _) = text(&format!(
        "{before}{printed}\n=========================== short test summary info{list}"
    ));
    assert_eq!(code, 1);
    assert!(!said.contains("TOO LOW"), "{said}");
}

/// Each of these runs in front of another one is noticed in only one way.
#[test]
fn each_rule_about_a_run_in_front_of_another_one_counts() {
    let list = "=== short test summary info ===\nFAILED b.py::test_b - no\n";
    let quiet = format!("F   [100%]\n{list}1 failed in 0.01s\n");
    let framed = format!(
        "=== test session starts ===\nplatform x\ncollected 1 item\n\nb.py F    [100%]\n\n{list}=== 1 failed in 0.01s ===\n"
    );
    assert_eq!((text(&quiet).0, text(&framed).0), (1, 1));
    for (first, second, says) in [
        ("..   [100%]\n", &framed, "several runs"),
        ("text", &framed, "several runs"),
        (
            "=== short test summary info ===\nERROR a.py - no\n",
            &quiet,
            "several runs",
        ),
        (".E   [100%]\n", &quiet, "more tests failed"),
        // The second one ran with `-s`, so a test printed something in the line of its letter.
        (
            "a.py::test_a FAILED   [100%]\n",
            &quiet.replace("F   [100%]", "text F"),
            "several runs",
        ),
    ] {
        let said = refused(&format!("{first}{second}"));
        assert!(said.contains(says), "{first}: {said}");
    }
}

/// With `-qq`, a run ends without a last line. What the runs around it say must not hide its failures.
#[test]
fn a_run_without_a_last_line_beside_another_one_is_refused() {
    let silent = recorded("failures_quiet_twice_no_traceback.txt");
    for other in ["failures_few.txt", "failures_no_list.txt"] {
        assert!(
            refused(&format!("{silent}{}", recorded(other))).contains("several runs"),
            "{other}"
        );
    }
    // Without a list too, only the letters are left.
    let letters = silent.lines().next().unwrap();
    let second = ".F                                    [100%]\n=== short test summary info ===\n\
                  FAILED b.py::test_b - no\n1 failed, 1 passed in 0.01s\n";
    assert_eq!(text(second).0, 1);
    assert!(refused(&format!("{letters}\n{second}")).contains("more tests failed"));
    assert!(refused(&format!(".F.\n{second}")).contains("more tests failed"));
    let framed = "=== test session starts ===\nplatform x\ncollected 1 item\n\nb.py F    [100%]\n\n\
                  === FAILURES ===\n____ test_b ____\nE   no\n=== short test summary info ===\n\
                  FAILED b.py::test_b - no\n=== 1 failed in 0.01s ===\n";
    assert_eq!(text(framed).0, 1);
    assert!(refused(&format!(".F.\n{framed}")).contains("several runs"));
    // The first one shows what its test printed, and both have the same first failure.
    let printed = "F      [100%]\n=== FAILURES ===\n____ test_b ____\nE   no\n--- Captured stdout call ---\ntext\n\
                   === short test summary info ===\nFAILED b.py::test_b - no\nFAILED b.py::test_c - no\n";
    assert!(refused(&format!("{printed}{framed}")).contains("several runs"));

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cargo_test/backtrace.txt");
    let cargo = fs::read_to_string(path).unwrap();
    assert_eq!(text(&cargo).0, 1);
    assert!(refused(&format!("{cargo}{silent}")).contains("a run of pytest too"));
    refused(&format!("{silent}{cargo}"));

    // The interpreter ended in the middle of a test. The coverage of the second run is too low, and it says no more.
    let crashed = recorded("exit_in_a_test.txt");
    let second = recorded("cov_not_met_quiet.txt");
    let says = refused(&format!("{crashed}== second\n{second}"));
    assert!(
        says.contains("3 tests were to run, and the last line counts 2"),
        "{says}"
    );
    // The same with subtests in the second one, which have a letter of their own.
    let second_with_parts = recorded("subtests_quiet.txt");
    let says = refused(&format!("{crashed}{second_with_parts}"));
    assert!(says.contains("more tests failed"), "{says}");
    // After a wrong argument, pytest runs nothing.
    let says = refused(&format!("{}{second}", recorded("usage.txt")));
    assert!(says.contains("several runs"), "{says}");
    // With `-v`, the first run named a failure that the list of the second one does not have.
    let verbose = "a.py::test_a FAILED      [ 50%]\n";
    let says = refused(&format!("{verbose}{}", recorded("failures_quiet.txt")));
    assert!(says.contains("several runs"), "{says}");
    // The first one collected all, and the second one could not.
    let says = refused(&format!(
        "{crashed}\n{}",
        recorded("not_collected_short.txt")
    ));
    assert!(says.contains("several runs"), "{says}");
    // Two runs, and only the first one had failures.
    let says = refused(&format!("{}\n{second}", letters));
    assert!(says.contains("more tests failed"), "{says}");
}

/// The settings of the project can hold them, so the advice has to win over those.
#[test]
fn a_run_without_progress_is_refused_with_what_helps() {
    for name in ["pass_classic.txt", "pass_plain_no_capture.txt"] {
        let said = refused(&recorded(name));
        assert!(
            said.contains("add `--capture=fd -o console_output_style=progress`"),
            "{said}"
        );
    }
}
