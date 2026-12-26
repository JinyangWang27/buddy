//! Runs the real binary to check `buddy run test-failures`, mostly on output that `cargo test` 1.100.1 wrote for
//! small made-up crates. In `cargo_test/`, each `.txt` is such an output, with `/work/` for the folder of the
//! crates. The `.out` and `.json` beside it are what the skill says about it, or the `.err` if it refuses. The
//! README there tells how they were recorded.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use tempfile::tempdir;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cargo_test");
    fs::read(path.join(name)).unwrap()
}

/// As text, also if git changed the line ends.
fn expected(name: &str) -> String {
    String::from_utf8(fixture(name))
        .unwrap()
        .replace("\r\n", "\n")
}

/// Runs `buddy` where it finds no data directory, no other program and no home. Returns the exit code, stdout
/// and stderr.
fn buddy(args: &[&str], input: &[u8]) -> (i32, String, String) {
    let dir = tempdir().unwrap();
    let nothing = dir.path().join("nothing");
    fs::create_dir(&nothing).unwrap();
    // No data directory can be here.
    let file = dir.path().join("file");
    fs::write(&file, "kept").unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .args(args)
        .env("BUDDY_HOME", &file)
        .env("HOME", &nothing)
        .env("PATH", &nothing)
        .current_dir(&nothing)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It can end before it has read everything, if its arguments are wrong.
    let written = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().unwrap();
    if args.starts_with(&["run", "test-failures"]) {
        // Else cargo would end with an error of its own.
        written.unwrap();
    }
    let count = |dir: &Path| fs::read_dir(dir).unwrap().count();
    assert_eq!((count(dir.path()), count(&nothing)), (2, 0), "wrote files");
    assert_eq!(fs::read_to_string(file).unwrap(), "kept");
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (
        output.status.code().unwrap(),
        text(output.stdout),
        text(output.stderr),
    )
}

fn text(input: &[u8]) -> (i32, String, String) {
    buddy(&["run", "test-failures"], input)
}

/// The exit code and the answer.
fn json(input: &[u8]) -> (i32, Value) {
    let (code, said, errors) = buddy(&["run", "test-failures", "--json"], input);
    assert_eq!(errors, "");
    (code, serde_json::from_str(&said).unwrap())
}

/// Checks that there is no answer, and returns why.
fn refused(input: &[u8]) -> String {
    let (code, said, errors) = text(input);
    assert_eq!((code, said.as_str()), (2, ""), "{errors}");
    assert_eq!(errors.lines().count(), 1, "{errors}");
    assert!(errors.starts_with("buddy run: "), "{errors}");
    errors
}

/// A run of one binary in which these tests failed, each with what it printed.
fn failing(tests: &[(&str, &str)]) -> String {
    let n = tests.len();
    let mut text = format!("\nrunning {n} tests\n");
    for (name, _) in tests {
        text += &format!("test {name} ... FAILED\n");
    }
    text += "\nfailures:\n\n";
    for (name, output) in tests {
        text += &format!("---- {name} stdout ----\n{output}\n\n");
    }
    text += "\nfailures:\n";
    for (name, _) in tests {
        text += &format!("    {name}\n");
    }
    text + &format!(
        "\ntest result: FAILED. 0 passed; {n} failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n"
    )
}

const CASES: [(&str, i32); 50] = [
    ("pass", 0),
    ("awkward", 0),
    ("future_rust", 0),
    ("noisy_crash", 1),
    ("noisy_crash_quiet", 1),
    ("doctest_exit", 1),
    ("verbose_filter", 1),
    ("slow", 0),
    ("nothing_ran", 0),
    ("verbose_pass", 0),
    ("failures", 1),
    ("fail_fast", 1),
    ("quiet", 1),
    ("verbose", 1),
    ("nocapture", 1),
    ("nocapture_backtrace", 1),
    ("show_output", 1),
    ("color", 1),
    ("backtrace", 1),
    ("stdout_only", 1),
    ("workspace", 1),
    ("doctests", 1),
    ("doctest_bundle", 1),
    ("doctest_bundle_quiet", 1),
    ("not_compiled", 1),
    ("not_compiled_color", 1),
    ("syntax_error", 1),
    ("build_waits", 1),
    ("build_waits_loud", 1),
    ("build_script", 1),
    ("linker", 1),
    ("crash", 1),
    ("crash_one_thread", 1),
    ("crash_quiet", 1),
    ("stack_overflow", 1),
    ("placed", 1),
    ("placed_bin", 1),
    ("own_harness", 1),
    ("worker", 1),
    ("worker_one_thread", 1),
    ("twins", 1),
    ("twins_verbose", 1),
    ("twins_exit", 1),
    ("twins_exit_main", 1),
    ("own_harness_quiet", 1),
    ("own_harness_quiet_all", 1),
    ("own_harness_verbose", 1),
    ("late_exit", 1),
    ("fake_failures", 1),
    ("fake_failures_nocapture", 1),
];

/// Cargo ended with 0 for all but the last two, and with 101 for these.
const REFUSED: [&str; 6] = [
    "quiet_pass",
    "show_output_pass",
    "list",
    "no_run",
    "no_target",
    "hostile",
];

#[test]
fn each_recorded_run_gives_its_answer_byte_for_byte() {
    for (name, code) in CASES {
        let input = fixture(&format!("{name}.txt"));
        for (args, file) in [
            (&["run", "test-failures"][..], format!("{name}.out")),
            (&["run", "test-failures", "--json"], format!("{name}.json")),
        ] {
            for _ in 0..2 {
                let answer = (code, expected(&file), String::new());
                assert_eq!(buddy(args, &input), answer, "{file}");
            }
        }
    }
}

#[test]
fn colors_line_ends_and_a_missing_last_line_break_change_nothing() {
    for (name, code) in CASES {
        let input = fixture(&format!("{name}.txt"));
        let answer = (code, expected(&format!("{name}.out")), String::new());
        let mut windows = Vec::new();
        for byte in &input {
            if *byte == b'\n' && windows.last() != Some(&b'\r') {
                windows.push(b'\r');
            }
            windows.push(*byte);
        }
        assert_eq!(text(&windows), answer, "{name}");
        let end = input.trim_ascii_end();
        if code == 0 {
            // The rest of the last line could have been anything.
            assert!(refused(end).contains("the last line has no end"), "{name}");
        } else {
            assert_eq!(text(end), answer, "{name}");
        }
    }
    for name in REFUSED {
        assert_eq!(
            refused(&fixture(&format!("{name}.txt"))),
            expected(&format!("{name}.err"))
        );
    }
    let plain = expected("failures.out");
    assert_eq!(expected("color.out"), plain);
    assert_eq!(
        expected("not_compiled_color.out"),
        expected("not_compiled.out")
    );
}

/// The rule that matters most: whatever is missing, a run that failed never passes for a good one.
#[test]
fn output_that_was_cut_off_is_no_good_news() {
    let input = expected("failures.txt");
    let ends =
        |text: &str| -> Vec<usize> { text.match_indices('\n').map(|(at, _)| at + 1).collect() };
    let failed = input.find("... FAILED").unwrap();
    for end in ends(&input) {
        let (code, said, errors) = text(&input.as_bytes()[..end]);
        assert_ne!(code, 0, "{end}: {said}");
        assert_eq!(said.is_empty(), code == 2, "{end}: {said}");
        // What was seen to fail is named even then.
        if code == 2 && end > failed + 20 {
            assert!(errors.contains("tests::reads_a_number"), "{end}: {errors}");
        }
    }
    // A run without failures is only good up to a place where cargo could have ended.
    let input = expected("pass.txt");
    let whole: Vec<usize> = input
        .match_indices("finished in")
        .map(|(at, _)| at)
        .collect();
    for end in ends(&input) {
        let part = &input[..end];
        let (code, ..) = text(part.as_bytes());
        let last = whole.iter().rev().find(|at| **at < end);
        let is_whole = last.is_some_and(|at| {
            let rest = &part[*at..];
            !rest.contains("Running") && !rest.contains("Doc-tests")
        });
        assert_eq!(code, if is_whole { 0 } else { 2 }, "{part}");
    }
    let slow = expected("slow.txt");
    let cut = slow.find("test waits ... ok").unwrap();
    assert!(refused(&slow.as_bytes()[..cut]).contains("Still running after 60 seconds: waits"));
}

#[test]
fn what_it_does_not_know_is_an_error() {
    assert!(refused(b"").contains("empty. Cargo writes compiler errors to stderr"));
    assert!(refused(b" \r\n\n").contains("empty"));
    let unknown = "is no output of `cargo test` that it knows";
    for input in [
        &b"hello\n"[..],
        b"error: no test target named `nothing` in default-run packages\n",
        b"error: something else went wrong\n",
        b"\xff\xfe\x00",
    ] {
        assert!(refused(input).contains(unknown));
    }
    // The last line of pytest alone proves nothing either.
    let alone = refused(b"===== 3 passed in 0.12s =====\n");
    assert!(
        !alone.contains(unknown) && alone.contains("one pytest"),
        "{alone}"
    );
    // A summary alone, one that does not add up, and a binary with a harness of its own.
    let ok = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
    assert!(refused(ok.as_bytes()).contains("does not add up"));
    refused(format!("running 2 tests\n{ok}").as_bytes());
    refused(format!("running 1 test\ntest a ... FAILED\n\n{ok}").as_bytes());
    let own = "     Running tests/own.rs (target/debug/deps/own-0123456789abcdef)\nall fine\n";
    assert!(refused(own.as_bytes()).contains("tests/own.rs (own) has no result"));
}

#[test]
fn a_skill_that_does_not_exist_is_answered_with_where_to_look() {
    // It could be a recipe, but there is no repository.
    let (code, said, errors) = buddy(&["run", "git-summary"], b"");
    assert_eq!((code, said.as_str()), (5, ""));
    let reason = if cfg!(windows) {
        "do not work on Windows"
    } else {
        "not in a git repository"
    };
    assert!(errors.contains(reason), "{errors}");
    for name in ["Test-Failures", "../a", "a/b", "", "a b"] {
        let (code, said, errors) = buddy(&["run", name], b"");
        assert_eq!((code, said.as_str()), (2, ""), "{name}");
        assert!(errors.contains("`buddy skills` lists"), "{name}: {errors}");
    }
    let (code, said, _) = buddy(&["skills"], b"");
    assert!(code == 0 && said.contains("\n  test-failures  "), "{said}");
}

#[test]
fn an_input_beyond_the_limit_is_refused() {
    let mut input = expected("pass.txt").into_bytes();
    input.resize(8 * 1024 * 1024 + 1, b'\n');
    assert!(refused(&input).contains("larger than 8 MiB"));
    input.pop();
    assert_eq!(text(&input).0, 0);
    // It reads the rest, so that the exit code of cargo stays true.
    input.resize(20 * 1024 * 1024, b'\n');
    assert!(refused(&input).contains("${PIPESTATUS[0]}"));
}

#[test]
fn no_failure_is_dropped_beyond_the_limits() {
    let names: Vec<String> = (0..230).map(|n| format!("tests::number_{n:03}")).collect();
    let output = |n: usize| format!("thread '{}' panicked at src/lib.rs:{n}:1:\nboom", names[n]);
    let outputs: Vec<String> = (0..230).map(output).collect();
    let tests: Vec<_> = names
        .iter()
        .zip(&outputs)
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let input = |count: usize| failing(&tests[..count]).into_bytes();
    let (code, answer) = json(&input(230));
    assert_eq!((code, &answer["failed"]), (1, &230.into()));
    let count = |key: &str| answer[key].as_array().unwrap().len();
    assert_eq!((count("failures"), count("more_failures")), (20, 200));
    assert_eq!(answer["failures_not_listed"], 10);
    assert_eq!(answer["more_failures"][0]["name"], names[20]);
    let (_, said, _) = text(&input(230));
    assert!(
        said.contains("\nThe first 220 that failed:\nIn a binary that cargo did not name:\n  FAILED tests::number_000 | tests::number_001 | "),
        "{said}"
    );
    let told: Vec<_> = said
        .lines()
        .filter_map(|line| line.strip_prefix("  FAILED "))
        .flat_map(|line| line.split(" | "))
        .collect();
    assert_eq!(told, names[..220]);
    assert!(!said.contains(&names[220]));
    assert!(
        said.contains("\n10 more failed and are not listed\n"),
        "{said}"
    );
    let (_, said, _) = text(&input(20));
    assert!(said.contains("\nAll that failed:\n"), "{said}");
    assert!(!said.contains("more failed"), "{said}");
    assert!(!said.contains("To see all of a test"), "{said}");
}

/// The command is meant for a shell, and the name comes from the input.
#[test]
fn the_command_for_one_test_holds_only_a_harmless_name() {
    let long: String = (0..40).map(|n| format!("printed {n}\n")).collect();
    let said = |name: &str| {
        let run = failing(&[(name, &long)]);
        let input = format!("{run}error: test failed, to rerun pass `-p shop --lib`\n");
        text(input.as_bytes()).1
    };
    let answer = said("tests::a");
    let command = "\nTo see all of a test, run it without the pipe, as with: cargo test -p shop --lib -- --exact tests::a\n";
    assert!(answer.contains(command), "{answer}");
    let long = "a".repeat(260);
    // Each has one character that a shell or cargo could take for something else, so that none hides another.
    for name in [
        "a;b", "a b", "-a", "a`b", "$(x)", "a$b", "a(b", "a)b", "a'b", "a\"b", "a|b", "a&b", "a>b",
        "a<b", "a*b", "a\\b", "a#b", "é", &long,
    ] {
        let answer = said(name);
        assert!(!answer.contains("as with: "), "{answer}");
        assert!(
            answer.contains("without the pipe: cargo test -- --exact and its name\n"),
            "{answer}"
        );
    }
}

/// The lines of the answer that belong to each line with this beginning.
fn blocks<'a>(answer: &'a str, start: &str) -> Vec<Vec<&'a str>> {
    let lines: Vec<_> = answer.lines().collect();
    let starts = (0..lines.len()).filter(|at| lines[*at].starts_with(start));
    starts
        .map(|at| {
            let block = lines[at + 1..].iter().copied();
            block.take_while(|line| line.starts_with(' ')).collect()
        })
        .collect()
}

/// The number of lines that the only line with this beginning says are missing.
fn missing(block: &[&str], start: &str) -> usize {
    let mut all = block.iter().filter_map(|line| line.strip_prefix(start));
    let number = all
        .next()
        .and_then(|rest| rest.split(' ').next()?.parse().ok());
    assert!(all.next().is_none(), "{block:?}");
    number.unwrap_or_else(|| panic!("no {start:?} in {block:?}"))
}

/// Fifteen failures, each with a message of so many lines.
fn fifteen(lines: usize) -> String {
    let names: Vec<_> = (0..15).map(|n| format!("tests::number_{n:02}")).collect();
    let message: String = (0..lines)
        .map(|n| format!("said {n} {}\n", "m".repeat(150)))
        .collect();
    let said = |name: &String| format!("thread '{name}' panicked at src/lib.rs:1:1:\n{message}");
    let said: Vec<_> = names.iter().map(said).collect();
    let tests: Vec<_> = names
        .iter()
        .zip(&said)
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let run = failing(&tests);
    format!("{run}error: test failed, to rerun pass `--lib`\n")
}

/// The number is written out on purpose. A host cut the middle out of an answer of about 10,000 characters, and
/// the agent never saw two of the fifteen failures. So a larger bound would bring that back.
#[test]
fn a_long_answer_stays_below_what_a_host_cuts() {
    let (_, said, _) = text(fifteen(200).as_bytes());
    assert!((6000..=8000).contains(&said.len()), "{}", said.len());
    assert_eq!(blocks(&said, "FAILED ").len(), 15);
}

/// Agents cut the answer with `tail` by themselves. In a measurement, some saw 8 and 11 of 15 failures that way, and
/// no counts. The numbers here are written out on purpose.
#[test]
fn the_last_twenty_lines_hold_the_counts_and_the_names() {
    for input in [fifteen(200), fifteen(1)] {
        let (_, said, _) = text(input.as_bytes());
        let lines: Vec<_> = said.lines().collect();
        assert!(lines.len() > 30, "{said}");
        let end = &lines[lines.len() - 20..];
        for n in 0..15 {
            let name = format!("tests::number_{n:02}");
            let is_there = end.iter().any(|line| line.contains(&name));
            assert!(is_there, "{name}: {end:?}");
        }
        let last = format!(
            "FAILED: 0 passed, 15 failed, 0 ignored in 1 test binary. Above this: {} lines, with the names of all and \
             why all failed",
            lines.len() - 1
        );
        assert_eq!(end[19], last);
    }
    // One that failed alone keeps its name there too, however long its message is.
    for count in 0..=40 {
        let long: String = (0..count).map(|n| format!("line {n}\n")).collect();
        let run = failing(&[("a b", &format!("Error: {long}"))]);
        let input = format!("{run}error: test failed, to rerun pass `--lib`\n");
        let (_, said, _) = text(input.as_bytes());
        let lines: Vec<_> = said.lines().collect();
        let end = &lines[lines.len().saturating_sub(20)..];
        let is_there = end.iter().any(|line| line.trim_start() == "FAILED a b");
        assert!(is_there, "{count}: {said}");
    }
    // Good news stays as short as it was.
    let (_, said, _) = text(expected("pass.txt").as_bytes());
    assert_eq!(said.lines().count(), 1);
}

/// The report holds 20 lines of a message, and the text has room for fewer.
#[test]
fn a_message_that_is_cut_twice_says_how_much_is_missing_of_the_whole() {
    let input = fifteen(50);
    let (_, answer) = json(input.as_bytes());
    assert_eq!(answer["failures"][0]["lines_cut"], 31);
    let (_, said, _) = text(input.as_bytes());
    for block in blocks(&said, "FAILED ") {
        let shown = block
            .iter()
            .filter(|line| line.starts_with("    said "))
            .count();
        assert!(shown < 19, "{block:?}");
        assert_eq!(shown + missing(&block, "    … "), 50, "{block:?}");
        assert_eq!(shown + missing(&block, "  left out: "), 50, "{block:?}");
    }
}

/// The report holds all of these messages, and only the text has no room for them.
#[test]
fn a_failure_that_is_cut_only_to_fit_has_a_command_too() {
    let input = fifteen(10);
    let (_, answer) = json(input.as_bytes());
    for failure in answer["failures"].as_array().unwrap() {
        assert_eq!(
            (&failure["lines_cut"], &failure["characters_cut"]),
            (&0.into(), &0.into())
        );
    }
    let (_, said, _) = text(input.as_bytes());
    let blocks = blocks(&said, "FAILED ");
    let shown = |block: &[&str]| {
        block
            .iter()
            .filter(|line| line.starts_with("    said "))
            .count()
    };
    assert_eq!(shown(&blocks[0]) + missing(&blocks[0], "  left out: "), 10);
    assert!(
        said.contains("\nTo see all of a test, run it without the pipe, as with: cargo test --lib -- --exact tests::number_00\n"),
        "{said}"
    );
}

#[test]
fn a_crash_says_how_much_of_its_output_is_missing() {
    let printed = |count: usize| -> String {
        (0..count)
            .map(|n| format!("out {n} {}\n", "o".repeat(150)))
            .collect()
    };
    let crash = |count| {
        format!(
            "{}error: test failed, to rerun pass `--lib`\n",
            printed(count)
        )
    };
    let shown = |block: &[&str]| {
        block
            .iter()
            .filter(|line| line.starts_with("    out "))
            .count()
    };
    let (_, said, _) = text(crash(40).as_bytes());
    let alone = blocks(&said, "CRASHED ");
    assert_eq!((alone.len(), shown(&alone[0])), (1, 10), "{said}");
    assert_eq!(missing(&alone[0], "  left out: "), 30, "{said}");
    // The text has no room for ten lines of each.
    let (_, said, _) = text(crash(40).repeat(15).as_bytes());
    let many = blocks(&said, "CRASHED ");
    assert_eq!(many.len(), 15, "{said}");
    assert!(many.iter().any(|block| shown(block) < 10), "{said}");
    for block in many {
        assert_eq!(
            shown(&block) + missing(&block, "  left out: "),
            40,
            "{block:?}"
        );
    }
    // The report holds all ten, and only the text has no room for them.
    let (_, said, _) = text(crash(10).repeat(15).as_bytes());
    let many = blocks(&said, "CRASHED ");
    assert!(many.iter().any(|block| shown(block) < 10), "{said}");
    for block in many.iter().filter(|block| shown(block) < 10) {
        assert_eq!(
            shown(block) + missing(block, "  left out: "),
            10,
            "{block:?}"
        );
    }
}

/// rustdoc takes each word of a name for a filter of its own, so no command runs one doctest.
#[test]
fn for_a_doctest_the_command_runs_those_of_its_crate() {
    let long: String = (0..40).map(|n| format!("printed {n}\n")).collect();
    let run = failing(&[("src/lib.rs - price (line 3)", &long)]);
    let input = format!("{run}error: doctest failed, to rerun pass `-p shop --doc`\n");
    let (_, said, _) = text(input.as_bytes());
    assert!(
        said.contains(", as with: cargo test -p shop --doc\n"),
        "{said}"
    );
}

/// rustdoc puts the doctests of an edition into a file of its own. Any other file has a place worth telling.
#[test]
fn only_a_place_in_the_file_of_rustdoc_is_left_out() {
    let failed = |first: &str, place: &str| {
        let said = format!("{first}thread 'main' (7) panicked at {place}:\nboom");
        let input = failing(&[("src/lib.rs - one (line 3)", &said)]);
        let (_, answer) = json(input.as_bytes());
        let told = answer["failures"][0]["causes"][0]["place"].clone();
        let is_in_text = text(input.as_bytes()).1.contains(&format!(" at {place}"));
        assert_eq!(told.as_str(), is_in_text.then_some(place));
        is_in_text
    };
    let doctest = "Test executable failed (exit status: 101).\n\nstderr:\n\n";
    let bundle = "/tmp/rustdoctestZOLFS0/doctest_bundle_2024.rs:6:1";
    assert!(!failed(doctest, bundle));
    assert!(!failed(
        doctest,
        r"C:\Temp\rustdoctestZOLFS0\doctest_bundle_2024.rs:6:1"
    ));
    assert!(failed("", bundle));
    for place in [
        "src/doctest_bundle_parser.rs:6:1",
        "src/doctest_bundle_2024.rs:6:1",
        "/tmp/rustdoctestZOLFS0/doctest_bundle_parser.rs:6:1",
        "/tmp/rustdoctestZOLFS0/doctest_bundle_.rs:6:1",
        "/tmp/rustdoctestZOLFS0/src/doctest_bundle_2024.rs:6:1",
        "/tmp/rustdoctestZOLFS0/my_doctest_bundle_2024.rs:6:1",
    ] {
        assert!(failed(doctest, place) && failed("", place), "{place}");
    }
}

/// Cargo names the target that failed, and a list of targets only with the option.
#[test]
fn it_names_the_option_only_if_cargo_stopped() {
    let run = failing(&[("a", "")]);
    let hint = "\nCargo stopped at the first binary that failed, so others may not have run. `cargo test --no-fail-fast` runs them all\n";
    let stopped = format!("{run}error: test failed, to rerun pass `--lib`\n");
    assert!(text(stopped.as_bytes()).1.contains(hint));
    let went_on = format!("{stopped}error: 1 target failed:\n    `--lib`\n");
    assert!(!text(went_on.as_bytes()).1.contains("no-fail-fast"));
}

#[test]
fn long_messages_and_output_are_cut_and_it_says_how_much() {
    let lines = |what: &str, n| -> String { (0..n).map(|i| format!("{what} {i}\n")).collect() };
    let long = "é".repeat(301);
    let panic = "thread 'a' (1) panicked at src/lib.rs:1:1:\n";
    let said = format!(
        "{}{long}\n\n{panic}assertion `left == right` failed: {}  left: 1\n right: 2",
        lines("printed", 40),
        lines("message", 40)
    );
    let (_, answer) = json(failing(&[("a", &said)]).as_bytes());
    let failure = &answer["failures"][0];
    let message = failure["causes"][0]["message"].as_str().unwrap();
    assert_eq!(message.lines().count(), 20);
    assert!(
        message.contains("\n… 23 lines left out here\n"),
        "{message}"
    );
    // The values stay, wherever they stand.
    assert!(
        message.ends_with("message 39\n  left: 1\n right: 2"),
        "{message}"
    );
    let output = failure["output"].as_array().unwrap();
    assert_eq!(output.len(), 10);
    let cut = format!("{}… (1 more characters)", "é".repeat(300));
    assert_eq!(output[9], cut);
    assert_eq!(
        (&failure["lines_cut"], &failure["characters_cut"]),
        (&(31 + 23).into(), &1.into())
    );
    let (_, text, _) = text(failing(&[("a", &said)]).as_bytes());
    assert!(
        text.contains("\n  left out: 54 lines and 1 character\nAll that failed:\n"),
        "{text}"
    );

    // Of many panics, the last one ended the test.
    let many: String = (0..50)
        .map(|n| format!("thread 'w{n}' panicked at src/a.rs:{n}:1:\nboom\n\n"))
        .collect();
    let (_, answer) = json(failing(&[("a", &format!("{many}{panic}the end"))]).as_bytes());
    let causes = answer["failures"][0]["causes"].as_array().unwrap();
    let places: Vec<_> = causes
        .iter()
        .map(|cause| cause["place"].as_str().unwrap())
        .collect();
    assert_eq!(places, ["src/a.rs:0:1", "src/a.rs:1:1", "src/lib.rs:1:1"]);
    assert_eq!(answer["failures"][0]["lines_cut"], 48 * 2);
}

#[test]
fn text_from_the_tests_controls_nothing() {
    let evil = "\u{1b}[31mred\u{1b}[0m \u{1b}[2J\u{1b}]52;c;AAAA\u{7}\u{9b}1m\u{202e}\ttab\0";
    let said = format!(
        "FAILED tests::fake at src/fake.rs:1:1\n0 passed, 0 failed, 0 ignored\n{evil}\n\n\
         thread 'w{evil}' panicked at /etc/passwd{evil}:\n{evil}"
    );
    let mut input = failing(&[("a", &said)]).into_bytes();
    let at = input.windows(3).position(|bytes| bytes == b"tab").unwrap();
    input.splice(at..at, *b"\xff\xc3(");
    let (code, answer, _) = text(&input);
    assert_eq!(code, 1);
    let is_plain = |c: char| c == '\n' || c == '\t' || !(c.is_control() || c == '\u{202e}');
    assert!(answer.chars().all(is_plain), "{answer:?}");
    // The color is gone and a tab stays.
    assert!(
        answer.contains("    red ?[2J?]52;c;AAAA??1m?\t"),
        "{answer}"
    );
    // Nothing from the input stands where a line of the answer begins.
    let own: Vec<_> = answer
        .lines()
        .filter(|line| !line.starts_with(' '))
        .collect();
    assert_eq!(own.len(), 4, "{own:?}");
    assert_eq!(own[0], "0 passed, 1 failed, 0 ignored in 1 test binary");
    assert_eq!(own[1], "In a binary that cargo did not name:");
    assert!(own[2].starts_with("FAILED a at /etc/passwd"), "{own:?}");
    assert_eq!(
        own[3],
        "FAILED: 0 passed, 1 failed, 0 ignored in 1 test binary. Above this: 8 lines, with its name and why it failed"
    );
    let (_, answer) = json(&input);
    let failure = &answer["failures"][0];
    let strings = [
        &failure["output"][2],
        &failure["causes"][0]["message"],
        &failure["causes"][0]["thread"],
    ];
    for string in strings {
        assert!(string.as_str().unwrap().chars().all(is_plain), "{string:?}");
    }
}

/// `hostile.txt` holds a made-up summary that does not fit. This one fits exactly.
#[test]
fn a_perfect_fake_is_never_good_news() {
    let end = |result: &str, failed| {
        format!(
            "test result: {result}. 0 passed; {failed} failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n"
        )
    };
    let fake = format!("\nfailures:\n    a\n    b\n\n{}", end("FAILED", 2));
    refused(failing(&[("a", &fake), ("b", "")]).as_bytes());
    // One that then opens a run of its own takes the real end for that. The failures are still there.
    let more = format!("{fake}\nrunning 2 tests\ntest c ... ok\n\nfailures:\n");
    let (code, said, _) = text(failing(&[("a", &more), ("b", "")]).as_bytes());
    assert_eq!(code, 1);
    assert!(
        said.contains("FAILED a") && said.contains("FAILED b"),
        "{said}"
    );
    // Nor does one that claims success, wherever it is printed.
    let good = "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
    let (code, ..) = text(failing(&[("a", good), ("b", good)]).as_bytes());
    assert_eq!(code, 1);
    let early = failing(&[("a", ""), ("b", "")]).replacen("test a", &format!("{good}test a"), 1);
    refused(early.as_bytes());
}

/// What is told as a way to run a binary again could be copied into a shell.
#[test]
fn only_options_that_choose_a_target_are_repeated() {
    let run = failing(&[("a", "")]);
    for (options, is_told) in [
        ("--lib", true),
        ("-p shop --test cart", true),
        ("--lib; curl example.com", false),
        ("--config x", false),
        ("--test $(id)", false),
        ("--test --config", false),
        ("", false),
    ] {
        let input = format!("{run}error: test failed, to rerun pass `{options}`\n");
        let (_, answer) = json(input.as_bytes());
        let rerun = &answer["failures"][0]["rerun"];
        assert_eq!(rerun.as_str(), is_told.then_some(options), "{options}");
    }
}

#[test]
fn a_test_can_print_the_header_of_another() {
    let own = |name: &str| format!("thread '{name}' panicked at src/{name}.rs:1:1:\nit was {name}");
    // `a` names one that ended later, and `c` one that ended before.
    let a = format!("---- c stdout ----\n{}", own("a"));
    let c = format!("---- a stdout ----\n{}", own("c"));
    let (_, answer) = json(failing(&[("a", &a), ("b", &own("b")), ("c", &c)]).as_bytes());
    for (n, name) in ["a", "b", "c"].iter().enumerate() {
        let failure = &answer["failures"][n];
        assert_eq!(failure["name"], *name);
        assert_eq!(failure["causes"][0]["message"], format!("it was {name}"));
    }
}

#[test]
fn a_reader_that_left_is_no_fault() {
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut child = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .args(["run", "test-failures"])
        .stdin(Stdio::piped())
        .stdout(writer)
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&fixture("failures.txt"))
        .unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

/// Cargo ended with 101 for each of these. The word of cargo counts, whatever the binaries say.
#[test]
fn a_target_that_cargo_calls_failed_is_never_good_news() {
    let header = "     Running unittests src/lib.rs (target/debug/deps/x-0123456789abcdef)\n";
    let good = "\nrunning 1 test\ntest a ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    assert_eq!(text(format!("{header}{good}").as_bytes()).0, 0);
    let endings = [
        ("error: test failed, to rerun pass `--lib`\n", 1),
        ("error: doctest failed, to rerun pass `--doc`\n", 1),
        ("error: bench failed, to rerun pass `--bench b`\n", 1),
        ("error: test failed, to rerun pass `--li", 1),
        ("error: test failed, to rerun pass", 1),
        ("last words error: test failed, to rerun pass `--lib`\n", 1),
        ("error: 1 target failed:\n    `--lib`\n", 1),
        ("error: 2 targets failed:\n    `--lib`\n    `--doc`\n", 1),
        ("error: 2 targets failed:\n", 1),
        // Not a line that it knows, so it cannot tell.
        ("error: test failed, to rer", 2),
        ("error: tes", 2),
        ("err", 2),
        ("error: something new\n", 2),
        ("error: could not execute process `x` (never executed)\n", 2),
        ("mixed: test failed, to rerun pass `--lib`\n", 2),
    ];
    for (ending, expected) in endings {
        for start in [header, ""] {
            let (code, said, errors) = text(format!("{start}{good}{ending}").as_bytes());
            // These options belong to no library, so another binary is missing.
            let is_other = ["`--doc`\n", "`--bench b`\n"]
                .iter()
                .any(|options| ending.ends_with(options) && ending.contains("to rerun pass"));
            let expected = if is_other && start == header {
                2
            } else {
                expected
            };
            assert_eq!(code, expected, "{start}{ending}: {said}{errors}");
        }
    }
    // The reason that cargo gives for other exit codes comes along.
    let how = "error: test failed, to rerun pass `--lib`\n\nCaused by:\n  process didn't exit successfully: `'/work/x (a)/x-0123456789abcdef'` (signal: 11, SIGSEGV: invalid memory reference)\n";
    let (_, answer) = json(format!("{header}{good}{how}").as_bytes());
    let crash = &answer["crashed"][0];
    assert_eq!(
        crash["how"],
        "signal: 11, SIGSEGV: invalid memory reference"
    );
    assert_eq!(
        (&crash["rerun"], &crash["without_result"]),
        (&"--lib".into(), &0.into())
    );
    assert_eq!(answer["passed"], 1);
    // Also after a summary that tells of failures.
    let bad = failing(&[("a", "")]);
    let (_, answer) = json(format!("{header}{bad}{how}").as_bytes());
    assert_eq!(
        (&answer["failed"], &answer["crashed"][0]["how"]),
        (&1.into(), &crash["how"])
    );
}

#[test]
fn a_failed_run_with_a_line_missing_is_no_good_news() {
    for name in [
        "own_harness",
        "own_harness_quiet",
        "own_harness_quiet_all",
        "late_exit",
        "fake_failures",
        "fake_failures_nocapture",
        "crash",
        "crash_quiet",
        "doctest_bundle",
    ] {
        let input = expected(&format!("{name}.txt"));
        let lines: Vec<&str> = input.split_inclusive('\n').collect();
        for missing in 0..lines.len() {
            // Without the word of cargo, a late exit looks like a good run.
            if name == "late_exit" && lines[missing].contains("to rerun pass") {
                continue;
            }
            let part = [&lines[..missing], &lines[missing + 1..]].concat().concat();
            let (code, said, _) = text(part.as_bytes());
            assert_ne!(code, 0, "{name} without {:?}: {said}", lines[missing]);
        }
    }
}

/// A panic is the same with and without `--nocapture`, and what is left out is counted in the same way.
#[test]
fn a_long_panic_is_cut_in_the_same_way_wherever_it_stands() {
    let lines: String = (0..40).map(|n| format!("line {n}\n")).collect();
    let panic = format!(
        "thread 'a' (1) panicked at src/lib.rs:1:1:\n{lines}\nafter an empty line\nstack backtrace:\n   \
         0: std::panicking\n             at /rustc/library/std/src/panicking.rs:1:1\n   1: x::a\n\
         note: Some details are omitted, run with `RUST_BACKTRACE=full` for a verbose backtrace.\n"
    );
    let captured = failing(&[("a", panic.trim_end())]);
    let inline = failing(&[("a", "")])
        .replacen("test a ...", &format!("{panic}test a ..."), 1)
        .replace("---- a stdout ----\n\n\n", "");
    let (_, captured) = json(captured.as_bytes());
    let (_, inline) = json(inline.as_bytes());
    assert_eq!(captured["failures"], inline["failures"]);
    let failure = &inline["failures"][0];
    let message = failure["causes"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("\n… 23 lines left out here\n"),
        "{message}"
    );
    assert!(
        message.ends_with("line 39\n\nafter an empty line"),
        "{message}"
    );
    assert_eq!(failure["lines_cut"], 23 + 5);
}

/// The header of a later binary is missing.
#[test]
fn a_binary_without_its_header_is_not_the_one_before() {
    let header = "     Running tests/one.rs (target/debug/deps/one-0123456789abcdef)\n";
    let good = "\nrunning 1 test\ntest b ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let bad = failing(&[("a", "")]);
    for options in ["--test one", "--test two"] {
        let failed = format!("error: test failed, to rerun pass `{options}`\n");
        let errors = refused(format!("{header}{good}{bad}{failed}").as_bytes());
        assert!(
            errors.contains("without the name of their binary"),
            "{errors}"
        );
        // It wrote nothing, so only the options of cargo tell.
        let (code, ..) = text(format!("{header}{good}{failed}").as_bytes());
        assert_eq!(code, if options == "--test one" { 1 } else { 2 });
    }
}

/// The reason fits what is in the way, and says how to know the result without another run.
#[test]
fn a_refusal_says_what_is_in_the_way() {
    let header =
        "     Running tests/a.rs (target/debug/deps/a-0123456789abcdef)\n\nrunning 2 tests\n";
    let results = "test a ... ok\ntest b ... ok\n";
    let ok = "\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let good = format!("{header}{results}{ok}");
    let built = "    Finished `test` profile\n";
    let long = "x".repeat(400);
    for (input, reason) in [
        (
            good.replace(header, &format!("{header}hello\n")),
            "a test or a program it started probably wrote this among the results: hello.",
        ),
        (
            good.replace(header, &format!("{header}it failed\u{7}\n")),
            "probably wrote this among the results: it failed?.",
        ),
        (
            good.replace(header, &format!("{header}{long}\n")),
            "xxx… (100 more characters).",
        ),
        (
            good.replace(results, "test a ... ok\ntest b ... ok <0.001s>\n"),
            "in a form that a good run does not have: test b ... ok <0.001s>.",
        ),
        (
            good.replace(header, "\nrunning 2 tests\n"),
            "as with `-q` or without `2>&1`: running 2 tests.",
        ),
        (
            format!("{built}{good}{built}{good}"),
            "it reads only one at a time:     Finished `test` profile.",
        ),
        (
            format!("Error: x\n{built}{good}"),
            "in the messages of the build and could tell of an error: Error: x.",
        ),
        (
            format!("+ cargo test\n{built}{good}"),
            "so something was printed before it or the beginning was cut off: + cargo test.",
        ),
        (
            good.trim_end().into(),
            "the last line has no end, so the output was cut off.",
        ),
        (
            good.replace("test b ... ok\n", ""),
            "do not add up to a whole run",
        ),
    ] {
        let errors = refused(input.as_bytes());
        assert!(errors.contains(reason), "{reason}: {errors}");
        let is_one = errors.contains("If only one cargo ran in the pipe, its exit code tells: `${PIPESTATUS[0]}` in bash or `${pipestatus[1]}` in zsh")
            && errors.contains("Or run the tests once more without the pipe, and read the exit code of that command");
        let is_several = errors.contains("Run each `cargo test` in a pipe of its own.");
        let may_be_several = ["another run", "of the build"]
            .iter()
            .any(|why| errors.contains(why));
        assert_eq!(
            (is_one, is_several),
            (!may_be_several, may_be_several),
            "{errors}"
        );
        assert_eq!(
            errors.contains("or `make -s`"),
            errors.contains("does not begin"),
            "{errors}"
        );
        assert_eq!(errors.lines().count(), 1, "{errors}");
    }
}

/// The exit code of a pipe with several cargo is that of the last one, so it can say that a failed run passed.
#[test]
fn the_exit_code_of_cargo_is_no_advice_for_several_runs() {
    let good = expected("pass.txt");
    let missing = "error: no test target named `nosuch`\n\n";
    for first in [
        missing,
        good.as_str(),
        "warning: build failed, waiting for other jobs to finish...\n",
    ] {
        let errors = refused(format!("{first}{good}").as_bytes());
        assert!(
            errors.contains("Run each `cargo test` in a pipe of its own"),
            "{errors}"
        );
        assert!(!errors.to_lowercase().contains("pipestatus"), "{errors}");
    }
}

/// A real run that passed, with a damaged cache of cargo. Only the paths are made up.
#[test]
fn a_warning_of_cargo_about_itself_is_no_failure() {
    let warning = "warning: failed to save last-use data\n\
        This may prevent cargo from accurately tracking what is being used in its global cache. This information is used for automatically removing unused data in the cache.\n\n\
        file is not a database\n\n\
        Caused by:\n  Error code 26: file is not a database\n";
    let (code, _, errors) = text(format!("{warning}{}", expected("pass.txt")).as_bytes());
    assert_eq!(code, 0, "{errors}");
}

/// Only whole lines of libtest end the message of a panic, and not each that begins with `test `.
#[test]
fn a_message_may_begin_with_the_word_test() {
    let input = |message: &str, end: &str| {
        format!(
            "\nrunning 2 tests\ntest a ... \nthread 'a' (7) panicked at src/lib.rs:3:5:\n{message}\n{end}FAILED\ntest b ... ok\n\n\
             failures:\n\nfailures:\n    a\n\n\
             test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n\
             error: test failed, to rerun pass `--lib`\n"
        )
    };
    for message in [
        "test database unavailable",
        "test one\ntest two ... three four: five\n",
        "test my own ... ok?",
    ] {
        let first = message.lines().next().unwrap();
        let (code, answer) = json(input(message, "").as_bytes());
        assert_eq!(code, 1);
        let said = answer["failures"][0]["causes"][0]["message"]
            .as_str()
            .unwrap();
        assert!(said.starts_with(first), "{message}: {said}");
    }
    for end in [
        "test c ... \nx\n",
        "test c ... ok\nx\n",
        "test src/lib.rs - c (line 3) ... ok\nx\n",
        "test c has been running for over 60 seconds\nx\n",
    ] {
        let (_, answer) = json(input("boom", end).as_bytes());
        assert_eq!(
            answer["failures"][0]["causes"][0]["message"], "boom",
            "{end}"
        );
    }
}

/// `src/main.rs` and `tests/twins.rs` give binaries of the same name. `twins.txt` is a real run.
#[test]
fn a_binary_of_the_same_name_is_not_taken_for_another() {
    let good = "\nrunning 1 test\ntest a ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let input = |source: &str, options: &str| {
        format!(
            "     Running {source} (target/debug/deps/x-0123456789abcdef)\n{good}error: test failed, to rerun pass `{options}`\n"
        )
    };
    for (source, fitting) in [
        ("unittests src/lib.rs", "--lib"),
        ("unittests src/main.rs", "--bin x"),
        ("unittests src/bin/x.rs", "--bin x"),
        ("unittests src/bin/x/main.rs", "--bin x"),
        ("tests/x.rs", "--test x"),
        ("tests/x/main.rs", "--test x"),
        ("tests\\x.rs", "--test x"),
        ("benches/x.rs", "--bench x"),
        ("unittests benches/x.rs", "--bench x"),
        ("unittests examples/x.rs", "--example x"),
        ("unittests examples/x/main.rs", "--example x"),
    ] {
        for options in [
            "--lib",
            "--bin x",
            "--test x",
            "--bench x",
            "--example x",
            "--doc",
        ] {
            let input = input(source, options);
            if options == fitting {
                assert_eq!(text(input.as_bytes()).0, 1, "{source} {options}");
            } else {
                assert!(
                    refused(input.as_bytes()).contains("something is missing"),
                    "{source} {options}"
                );
            }
        }
    }
    // A manifest can name any file.
    for (source, options) in [
        ("unittests x.rs", "--lib"),
        ("unittests code/x.rs", "--bin x"),
        ("code/x.rs", "--test x"),
        ("code/x.rs", "--bench x"),
        ("unittests src/lib.rs", "-p one --lib"),
        ("unittests tests/lib.rs", "--lib"),
        ("unittests tests/x.rs", "--bin x"),
        ("tests/bin/x.rs", "--test x"),
        ("tests/bin/x.rs", "--bench x"),
        ("src/bin/x.rs", "--test x"),
        ("examples/x.rs", "--test x"),
        ("unittests src/bin/deep/x.rs", "--example x"),
        ("unittests code/src/lib.rs", "--bin x"),
    ] {
        assert_eq!(text(input(source, options).as_bytes()).0, 1, "{source}");
    }
    assert!(refused(input("code/x.rs", "--bin x").as_bytes()).contains("something is missing"));
    // Where cargo looks for targets of another kind, it takes a failed test or the name of the file.
    for (source, options, is_enough) in [
        ("unittests src/bin/x.rs", "--example x", true),
        ("unittests examples/x.rs", "--bin x", true),
        ("unittests examples/x.rs", "--lib", true),
        ("benches/x.rs", "--test x", true),
        ("tests/x.rs", "--bench x", true),
        ("unittests src/lib.rs", "--bin x", false),
        ("unittests src/main.rs", "--example x", false),
    ] {
        let input = input(source, options);
        refused(input.as_bytes());
        let failed = input.replace(good, failing(&[("a", "boom")]).trim_end());
        let failed = failed.replace("finished in 0.00serror", "finished in 0.00s\n\nerror");
        if is_enough {
            let (code, answer) = json(failed.as_bytes());
            assert_eq!(
                (code, &answer["failures"][0]["rerun"]),
                (1, &options.into()),
                "{source}"
            );
        } else {
            refused(failed.as_bytes());
        }
        let how = "\nCaused by:\n  process didn't exit successfully: `/x/x-0123456789abcdef` (signal: 6)\n";
        let (code, answer) = json(format!("{input}{how}").as_bytes());
        assert_eq!(
            (code, &answer["crashed"][0]["rerun"]),
            (1, &options.into()),
            "{source}"
        );
    }
    // With `-v`, only the hash tells them apart.
    for name in ["twins.txt", "twins_verbose.txt"] {
        let whole = expected(name);
        let from = whole
            .find("     Running tests/twins.rs")
            .or_else(|| whole.rfind("     Running `"))
            .unwrap();
        let to = whole.find("error: test failed").unwrap();
        for part in [format!("{}{}", &whole[..from], &whole[to..]), {
            let run = from + whole[from..].find("running").unwrap();
            let before = whole[..from].rfind("\nrunning").unwrap() + 1;
            format!("{}{}", &whole[..before], &whole[run..])
        }] {
            assert!(
                refused(part.as_bytes()).contains("something is missing"),
                "{name}: {part}"
            );
        }
    }
}

/// Cargo puts no quotes around the path of the program. All of these were seen in real runs, but for the names.
#[test]
fn a_path_can_hold_what_cargo_writes_around_it() {
    let hash = "0123456789abcdef";
    let whole = expected("placed_bin.txt");
    let from = whole.find("     Running").unwrap();
    let error = "error: test failed, to rerun pass `--test foo`\n";
    let how = |command: &str| {
        format!(
            "\nCaused by:\n  process didn't exit successfully: `{command}` (signal: 6, SIGABRT: process abort signal)\n"
        )
    };
    let folders = [
        "/work/shop (copy)",
        "/work/it's a -- dir",
        "/work/a.rs (b)",
        "/work/a-0123 b",
        "/work/a-0123456789abcdef",
        "/work/x (signal: 6)",
        "/work/a` (b",
        "C:\\my work",
    ];
    for folder in folders {
        // From another folder, cargo writes the whole path. `placed_bin.txt` with this was the first report.
        let input = whole.replace("(target/debug", &format!("({folder}/target/debug"));
        let (code, answer) = json(input.as_bytes());
        assert_eq!(
            (code, &answer["crashed"][0]["binary"]),
            (1, &"tests/bin/foo.rs (foo)".into()),
            "{folder}"
        );
        let path = format!("{folder}/target/debug/deps/foo-{hash}");
        let command = format!("{path} 'a -b' --test-threads=1");
        let quoted = format!("A='it'\\''s one' B=/x {command}");
        for (header, command, binary) in [
            (
                format!("tests/bin/foo.rs ({path})"),
                &path,
                "tests/bin/foo.rs (foo)",
            ),
            (
                format!("tests/bin/foo.rs (target/debug/deps/foo-{hash})"),
                &command,
                "tests/bin/foo.rs (foo)",
            ),
            (format!("`{command}`"), &command, "foo"),
            (format!("`{quoted}`"), &quoted, "foo"),
        ] {
            let input = format!(
                "{}     Running {header}\n\nrunning 2 tests\ntest a ... {error}{}",
                &whole[..from],
                how(command)
            );
            let (code, answer) = json(input.as_bytes());
            assert_eq!(
                (code, &answer["crashed"][0]["binary"]),
                (1, &binary.into()),
                "{input}"
            );
            assert_eq!(
                answer["crashed"][0]["test"] == "a",
                command.ends_with("=1"),
                "{input}"
            );
        }
        let good =
            expected("pass.txt").replace("(target/debug", &format!("({folder}/target/debug"));
        // A piece of a failure is not let through there, because the path has a space.
        let expected = if folder.contains("signal:") { 2 } else { 0 };
        assert_eq!(text(good.as_bytes()).0, expected, "{folder}");
    }
    let run = |header: &str, options: &str| {
        format!(
            "     Running {header}\n\nrunning 1 test\nerror: test failed, to rerun pass `{options}`\n"
        )
    };
    for (header, options, binary) in [
        (
            format!("tests/odd (x)/a -b.rs (target/odd-{hash})"),
            "--test odd",
            "tests/odd (x)/a -b.rs (odd)",
        ),
        (
            format!("tests/my-cafe.rs (target/my_cafe-{hash})"),
            "--test my-cafe",
            "tests/my-cafe.rs (my_cafe)",
        ),
        // No hash, although it looks a bit like one.
        (
            "tests/my-cafe.rs (target/my-cafe)".into(),
            "--test my-cafe",
            "tests/my-cafe.rs (my-cafe)",
        ),
        (
            format!("code/a.inc (/work (x)/odd-{hash})"),
            "--test odd",
            "code/a.inc (odd)",
        ),
    ] {
        let (_, answer) = json(run(&header, options).as_bytes());
        assert_eq!(answer["crashed"][0]["binary"], binary, "{header}");
    }
    // The name that is shown is cut, and the one that is compared is not.
    let long = "a".repeat(400);
    let header = format!("tests/{long}.rs (target/{long}-{hash})");
    assert_eq!(
        text(run(&header, &format!("--test {long}")).as_bytes()).0,
        1
    );
    refused(run(&header, &format!("--test {long}b")).as_bytes());
    // Only an argument of its own makes libtest run one test after the other.
    for (arguments, is_told) in [
        ("'x --test-threads=1 y'", false),
        ("--test-threads=12", false),
        ("--test-threads 1", true),
        ("a --test-threads=1 b", true),
    ] {
        let input = format!(
            "\nrunning 2 tests\ntest a ... {error}{}",
            how(&format!(
                "/work/x --test-threads=1 y/foo-{hash} {arguments}"
            ))
        );
        assert_eq!(
            json(input.as_bytes()).1["crashed"][0]["test"] == "a",
            is_told,
            "{arguments}"
        );
    }
}

/// The parser takes the summary for true. Only the gates see that a test has no result.
#[test]
fn a_slow_test_without_a_result_is_no_good_news() {
    let input = expected("slow.txt").replace("test waits ... ok", "test other ... ok");
    let errors = refused(input.as_bytes());
    assert!(errors.contains("do not fit each other, so something is missing or mixed in: test waits has been running"), "{errors}");
}

/// A test can give any name to its threads. `worker.txt` and `worker_one_thread.txt` are real runs.
#[test]
fn a_thread_with_a_full_stack_is_not_taken_for_a_test() {
    let crash = |tests: usize, arguments: &str, between: &str| {
        let input = format!(
            "\nrunning {tests} tests\n{between}\nthread 'b' (7) has overflowed its stack\nerror: test failed, to rerun pass `--lib`\n\n\
             Caused by:\n  process didn't exit successfully: `/work/x{arguments}` (signal: 6, SIGABRT: process abort signal)\n"
        );
        let answer = json(
            input
                .replace("running 1 tests", "running 1 test")
                .as_bytes(),
        )
        .1;
        let crash = &answer["crashed"][0];
        let is_told = crash["how"]
            .as_str()
            .unwrap()
            .ends_with(", after the stack of the thread b was full");
        assert_eq!(is_told, crash["test"] != "b");
        crash["test"].clone()
    };
    let slow = "test b has been running for over 60 seconds\n";
    assert_eq!(crash(9, "", ""), Value::Null);
    assert_eq!(crash(9, "", "test b ... ok\n"), Value::Null);
    assert_eq!(crash(9, "", "test a ... "), Value::Null);
    assert_eq!(crash(9, "", "test b ... "), "b");
    assert_eq!(crash(9, "", slow), "b");
    assert_eq!(crash(9, " --test-threads=1", "test a ... "), "a");
    assert_eq!(crash(9, " --test-threads=1", "test b ... "), "b");
    assert_eq!(crash(1, "", "test a ... "), "a");
    assert_eq!(crash(1, "", ""), Value::Null);
}

/// Numbers in the input can be as large as the type that holds them.
#[test]
fn huge_numbers_do_not_overflow() {
    let huge = u64::MAX;
    let targets = format!("error: {huge} targets failed:\n");
    for more in [
        "error: 1 target failed:\n",
        "error: 1 target failed:\n    `--lib`\n",
        &targets,
        &format!(
            "{}error: test failed, to rerun pass `--lib`\n",
            failing(&[("a", "")])
        ),
    ] {
        let input = format!("{targets}{more}");
        let (code, answer) = json(input.as_bytes());
        assert_eq!(code, 1, "{more}");
        assert!(
            answer["crashed_not_listed"].as_u64().unwrap() >= huge - 20,
            "{more}"
        );
        let (code, said, _) = text(input.as_bytes());
        assert!(
            code == 1 && said.contains(&format!("{huge} crashed")),
            "{said}"
        );
    }
    let summary = |passed: u64, filtered: u64| {
        format!(
            "\nrunning {passed} tests\n\ntest result: ok. {passed} passed; 0 failed; 0 ignored; 0 measured; {filtered} filtered out; finished in 0.00s\n\n"
        )
    };
    let input = format!("{0}{0}error: 1 target failed:\n", summary(huge, huge));
    let (code, answer) = json(input.as_bytes());
    assert_eq!(
        (code, &answer["passed"], &answer["filtered_out"]),
        (1, &huge.into(), &huge.into())
    );
    refused(format!("\nrunning {huge} tests\ntest result: ok. {huge} passed; 0 failed; 1 ignored; 0 measured; 0 filtered out\n").as_bytes());
}

/// Without a summary, only the lines of the results tell what failed. Something can be mixed into them.
#[test]
fn a_failure_before_a_crash_is_never_left_out() {
    let failed = "error: test failed, to rerun pass `--lib`\n";
    let run = |results: &str| format!("\nrunning 9 tests\ntest x ... ok\n{results}");
    let doctest = "src/lib.rs - A<'a,T>::x (line 3)";
    for (results, name) in [
        ("noise test a::b ... FAILED\n", "a::b"),
        ("noisetest a ... FAILED\n", "a"),
        ("test b ... noise test a ... FAILED\n", "a"),
        ("test a ... noise FAILED\n", "a"),
        ("test a ... \nnoise\nFAILED\n", "a"),
        ("test a ... noise\nFAILED\n", "a"),
        ("test a ... FAILED", "a"),
        ("noise a --- FAILED\n", "a"),
        (&format!("some noise {doctest} --- FAILED\n"), doctest),
        (&format!("some noise test {doctest} ... FAILED\n"), doctest),
    ] {
        let (code, answer) = json(format!("{}{failed}", run(results)).as_bytes());
        assert_eq!((code, &answer["failed"]), (1, &1.into()), "{results}");
        assert_eq!(answer["failures"][0]["name"], name, "{results}");
        // Cut off, it is named too.
        let errors = refused(run(results).trim_end().as_bytes());
        let is_whole = !results.ends_with("FAILED");
        assert!(!is_whole || errors.contains(name), "{results}: {errors}");
    }
    for results in [
        "noise FAILED\n",
        "test ... FAILED?\n",
        "noiseFAILED\n",
        "test a ... FAILEDnoise\n",
    ] {
        let errors = refused(format!("{}{failed}", run(results)).as_bytes());
        assert!(errors.contains("without naming the test: "), "{errors}");
    }
    // A summary corrects what stands in between.
    let whole = failing(&[("a", "")]).replace("test a ...", "noise test a ...");
    let (_, answer) = json(whole.as_bytes());
    assert_eq!(answer["failures"][0]["name"], "a");
}

/// With several threads, the name can be that of a test that had just ended.
#[test]
fn the_test_that_ran_is_only_named_if_it_is_sure() {
    let crash = |tests: usize, arguments: &str, between: &str| {
        let input = format!(
            "\nrunning {tests} tests\n{between}test a ... error: test failed, to rerun pass `--lib`\n\n\
             Caused by:\n  process didn't exit successfully: `/work/x{arguments}` (signal: 6, SIGABRT: process abort signal)\n"
        );
        json(
            input
                .replace("running 1 tests", "running 1 test")
                .as_bytes(),
        )
        .1["crashed"][0]["test"]
            .clone()
    };
    assert_eq!(crash(9, "", ""), Value::Null);
    assert_eq!(crash(9, " --test-threads=10", ""), Value::Null);
    assert_eq!(crash(9, " --test-threads=1", ""), "a");
    assert_eq!(crash(9, " x --test-threads 1 --nocapture", ""), "a");
    assert_eq!(crash(1, "", ""), "a");
}

#[test]
fn every_target_that_cargo_counts_is_told() {
    let (_, answer) = json(b"error: 3 targets failed:\n    `--lib`\n");
    assert_eq!(answer["crashed"].as_array().unwrap().len(), 3);
    let (code, answer) = json(b"error: 18446744073709551615 targets failed:\n");
    assert_eq!((code, answer["crashed"].as_array().unwrap().len()), (1, 20));
    assert_eq!(answer["crashed_not_listed"], u64::MAX - 20);
    let (_, said, _) = text(b"error: 25 targets failed:\n");
    assert!(said.contains(", 25 crashed\n"), "{said}");
}

#[test]
fn a_binary_is_named_without_its_folder_hash_and_arguments() {
    for command in [
        "/work/out/cart-0123456789abcdef checkout-flow --exact",
        "'/work/my out/cart-0123456789abcdef' 'a -b' c-d",
        "\"C:\\my out\\cart-0123456789abcdef.exe\" checkout-flow",
        "CARGO=/bin/cargo CARGO_PKG_AUTHORS='A B-c' /work/out/cart-0123456789abcdef x-y",
    ] {
        let input = format!(
            "    Finished `test` profile\n     Running `{command}`\n{}error: test failed, to rerun pass `--test cart`\n",
            failing(&[("a", "")])
        );
        let (_, answer) = json(input.as_bytes());
        assert_eq!(answer["failures"][0]["binary"], "cart", "{command}");
    }
}

/// Without the names of the binaries, a failure is only given to a target if no other one is possible.
#[test]
fn a_failure_is_not_given_to_a_target_by_guess() {
    let run = failing(&[("a", "")]);
    let failed = "error: test failed, to rerun pass `--test two`\n";
    let (_, answer) = json(format!("{run}{failed}").as_bytes());
    assert_eq!(answer["failures"][0]["rerun"], "--test two");
    let (_, answer) = json(format!("{run}{run}{failed}").as_bytes());
    for failure in answer["failures"].as_array().unwrap() {
        assert_eq!(failure["rerun"], Value::Null);
    }
    // Another binary failed before, and cargo's word about that is missing. It does not explain this one.
    let header = |name: &str| {
        format!("     Running tests/{name}.rs (target/debug/deps/{name}-0123456789abcdef)\n")
    };
    let good = "\nrunning 1 test\ntest b ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let input = format!("{}{run}{}{good}{failed}", header("one"), header("two"));
    let (_, answer) = json(input.as_bytes());
    assert_eq!(answer["failures"][0]["rerun"], Value::Null);
    assert_eq!(answer["crashed"][0]["binary"], "tests/two.rs (two)");
    assert_eq!(answer["crashed"][0]["rerun"], "--test two");
}

/// A binary that ended while libtest listed its failures must not take the summary of the next one.
#[test]
fn no_summary_is_taken_from_another_binary() {
    let header = |name: &str| {
        format!("     Running tests/{name}.rs (target/debug/deps/{name}-0123456789abcdef)\n")
    };
    let start = format!(
        "{}\nrunning 1 test\ntest a ... FAILED\n\nfailures:\n\n",
        header("one")
    );
    let error = "error: test failed, to rerun pass `--test one`\n";
    let good = "\nrunning 1 test\ntest b ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let bad = failing(&[("b", "")]);
    for next in [good, bad.as_str()] {
        let errors = refused(format!("{start}{error}{}{next}", header("two")).as_bytes());
        assert!(
            errors.contains("cannot tell what belongs to this binary"),
            "{errors}"
        );
        assert!(errors.contains(": a"), "{errors}");
    }
    // One that ended without a word of cargo, and one in which a test wrote `failures:` itself.
    let start = format!("{}\nrunning 1 test\n", header("one"));
    refused(format!("{start}{}{good}", header("two")).as_bytes());
    let start = format!(
        "{}\nrunning 2 tests\ntest a ... FAILED\nfailures:\n",
        header("one")
    );
    let next = "\nrunning 2 tests\ntest a ... FAILED\ntest b ... ok\n\nfailures:\n\nfailures:\n    a\n\n\
                test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n\n";
    refused(format!("{start}{error}{}{next}", header("two")).as_bytes());
}

#[test]
fn the_list_has_as_many_names_as_the_summary_says() {
    let run = |names: &str, passed, failed| {
        format!(
            "\nrunning 2 tests\ntest a ... FAILED\ntest b ... ok\n\nfailures:\n\nfailures:\n{names}\n\
             test result: FAILED. {passed} passed; {failed} failed; 0 ignored; 0 measured; 0 filtered out\n\n"
        )
    };
    assert_eq!(text(run("    a\n", 1, 1).as_bytes()).0, 1);
    refused(run("    a\n    b\n", 1, 1).as_bytes());
    refused(run("    a\n", 0, 2).as_bytes());
    refused(run("    b\n", 1, 1).as_bytes());
}

/// With `-q`, a test that ended is a dot. Text of the tests in between can hide or add some.
#[test]
fn a_number_that_is_not_known_is_not_told() {
    let crash = |progress: &str| {
        let input =
            format!("\nrunning 200 tests\n{progress}error: test failed, to rerun pass `--lib`\n");
        let (code, answer) = json(input.as_bytes());
        assert_eq!(code, 1);
        answer
    };
    let row = format!("{}i 88/200\n", ".".repeat(87));
    let answer = crash(&format!("{row}.. 90/200\na --- FAILED\n.i"));
    assert_eq!(answer["crashed"][0]["without_result"], 200 - 88 - 2 - 1 - 2);
    assert_eq!(
        ["passed", "failed", "ignored"].map(|key| answer[key].as_u64()),
        [Some(90), Some(1), Some(2)]
    );
    let answer = crash(&format!("{row}printed..\n."));
    assert_eq!(answer["crashed"][0]["without_result"], Value::Null);
    let answer = crash("...\nhello\n");
    assert_eq!(answer["crashed"][0]["without_result"], Value::Null);
    let answer = crash("...hello ");
    assert_eq!(answer["crashed"][0]["without_result"], Value::Null);
}

#[test]
fn lists_of_targets_and_crashes_have_a_limit() {
    let build: String = (0..30)
        .map(|n| {
            format!("error: failed to run custom build command for `p{n:02} v0.1.0 (/work/p)`\n\n")
        })
        .collect();
    let (_, answer) = json(build.as_bytes());
    assert_eq!(answer["not_compiled"].as_array().unwrap().len(), 20);
    assert_eq!(answer["not_compiled_not_listed"], 10);
    assert!(
        text(build.as_bytes())
            .1
            .contains("p19 v0.1.0 (build script) and 10 more\n")
    );
    let crash = "error: test failed, to rerun pass `--lib`\n".repeat(30);
    let (_, answer) = json(crash.as_bytes());
    assert_eq!(answer["crashed"].as_array().unwrap().len(), 20);
    assert_eq!(answer["crashed_not_listed"], 10);
    let (_, said, _) = text(crash.as_bytes());
    assert!(
        said.starts_with("0 passed, 0 failed, 0 ignored, 30 crashed\n"),
        "{said}"
    );
    assert!(
        said.contains("\n10 more crashed and are not listed\n"),
        "{said}"
    );
}

/// Each place in which text of the input is told, alone.
#[test]
fn everything_from_the_input_is_cleaned() {
    fn strings(value: &Value, into: &mut Vec<String>) {
        match value {
            Value::String(text) => into.push(text.clone()),
            Value::Array(values) => values.iter().for_each(|value| strings(value, into)),
            Value::Object(values) => values.values().for_each(|value| strings(value, into)),
            _ => {}
        }
    }
    let evil = "\u{7}\u{9b}\u{202e}";
    let run = "\nrunning 2 tests\n";
    let failed = "error: test failed, to rerun pass `--lib`\n";
    let doc_failed = "error: doctest failed, to rerun pass `--doc`\n";
    let compiled = "error: could not compile `x` (lib) due to 1 previous error\n";
    let long = |what: &str| format!("test {what} has been running for over 60 seconds\n");
    let told = [
        ("a header", format!("     Running unittests a@.rs (target/a-0123456789abcdef)\n{run}{failed}")),
        ("a binary", format!("     Running unittests a.rs (target/a@-0123456789abcdef)\n{run}{failed}")),
        ("a command", format!("    Finished x\n     Running `target/a@-0123456789abcdef`\n{run}{failed}")),
        ("doctests", format!("   Doc-tests a@\n{run}{doc_failed}")),
        ("a reason", format!("{run}{failed}\nCaused by:\n  process didn't exit successfully: `x` (a@)\n")),
        ("the test that ran", format!("\nrunning 1 test\ntest a@ ... {failed}")),
        ("a full stack", format!("{run}thread 'a@' (1) has overflowed its stack\n{failed}")),
        ("last words", format!("{run}a@\n{failed}")),
        ("last words outside", format!("a@\n{failed}")),
        ("a failure before a crash", format!("{run}test a@ ... FAILED\n{failed}")),
        ("a target", "error: could not compile `a@` (lib) due to 1 previous error\n".into()),
        ("a package", "error: failed to run custom build command for `a@ v1 (/x)`\n".into()),
        ("a build script", "error: failed to run custom build command for `x v1`\n\nCaused by:\n  --- stderr\n  a@\n".into()),
        ("a code", format!("error[a@]: x\n\n{compiled}")),
        ("a message", format!("error: a@\n\n{compiled}")),
        ("a place", format!("error: x\n --> a@:1:1\n\n{compiled}")),
        ("a label", format!("error: x\n  |     ^^^ a@\n\n{compiled}")),
        ("a symbol", format!("error: linking with `cc` failed\n  = note: undefined symbol: a@\n\n{compiled}")),
        ("a library", format!("error: linking with `cc` failed\n  = note: ld: library 'a@' not found\n\n{compiled}")),
    ];
    for (what, input) in told {
        let input = input.replace('@', evil);
        let (code, said, errors) = text(input.as_bytes());
        assert_eq!((code, errors.as_str()), (1, ""), "{what}");
        assert!(said.contains("a???"), "{what}: {said:?}");
        let is_plain = |c: char| c == '\n' || !(c.is_control() || c == '\u{202e}');
        assert!(said.chars().all(is_plain), "{what}: {said:?}");
        let mut all = Vec::new();
        strings(&json(input.as_bytes()).1, &mut all);
        assert!(
            all.iter().any(|text| text.contains("a???")),
            "{what}: {all:?}"
        );
        assert!(
            all.iter().all(|text| text.chars().all(is_plain)),
            "{what}: {all:?}"
        );
    }
    let not_told = [
        ("a name that failed", format!("{run}test a@ ... FAILED\n")),
        ("a slow name", format!("{run}{}", long("a@"))),
        (
            "a header",
            "     Running tests/a@.rs (target/a-0123456789abcdef)\n".into(),
        ),
        ("an error of cargo", "error: a@\n".into()),
        (
            "an error after a run",
            format!(
                "     Running tests/a.rs (target/a-0123456789abcdef)\n{}error: a@\n",
                "\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n"
            ),
        ),
    ];
    for (what, input) in not_told {
        let errors = refused(input.replace('@', evil).as_bytes());
        assert!(errors.contains("a???"), "{what}: {errors:?}");
        let is_plain = |c: char| c == '\n' || !(c.is_control() || c == '\u{202e}');
        assert!(errors.chars().all(is_plain), "{what}: {errors:?}");
    }
}

/// Made up after the words of GNU ld and lld. `linker.txt` was recorded on macOS.
#[test]
fn a_linker_error_names_what_is_missing() {
    let label = |note: &str| {
        let input = format!(
            "error: linking with `cc` failed: exit status: 1\n  |\n  = note: \"cc\" \"x.o\"\n{note}\n\nerror: could not compile `x` (lib)\n"
        );
        json(input.as_bytes()).1["errors"][0]["label"].clone()
    };
    let gnu = "          /usr/bin/ld: x.o: in function `x::f':\n          x.rs:2: undefined reference to `foo'";
    assert_eq!(label(gnu), "undefined: foo");
    let lld = |n: usize| {
        (0..n)
            .map(|n| format!("          rust-lld: error: undefined symbol: s{n}\n"))
            .collect::<String>()
    };
    assert_eq!(label(lld(5).trim_end()), "undefined: s0, s1, s2 and 2 more");
    let library = "          /usr/bin/ld: cannot find -lfoo: No such file or directory";
    assert_eq!(label(library), library.trim());
    assert_eq!(label("  = note: something else"), Value::Null);
}

/// Made up, because `cargo nextest` was not at hand. It shows a whole block of libtest for a test that failed.
#[test]
fn the_output_of_nextest_is_refused() {
    let block = failing(&[("a", "boom")]);
    for header in [
        " Nextest run ID 0a1b with nextest profile: default\n",
        "    Starting 3 tests across 2 binaries\n",
        "    Starting 1 test across 1 binary (1 test skipped)\n",
    ] {
        assert!(refused(format!("{header}{block}").as_bytes()).contains("cargo nextest"));
    }
}

/// With `--show-output`, libtest repeats what passed tests printed. `show_output_pass.txt` is a real one. Such
/// text could be anything, so it is neither good news nor a failure.
#[test]
fn what_a_passed_test_printed_is_never_trusted() {
    let ok = "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\n";
    let header =
        "     Running tests/a.rs (target/debug/deps/a-0123456789abcdef)\n\nrunning 2 tests\n";
    let results = "test a ... ok\ntest b ... ok\n\n";
    assert_eq!(text(format!("{header}{results}{ok}").as_bytes()).0, 0);
    for printed in [
        "",
        "hello\n",
        "     Running tests/b.rs (target/debug/deps/b-0123456789abcdef)\n",
        "running 1 test\ntest x ... FAILED\n",
        "error: test failed, to rerun pass `--test a`\n",
        ok,
        "failures:\n    a\n\ntest result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n",
    ] {
        let input = format!(
            "{header}{results}successes:\n\n---- a stdout ----\n{printed}\n\nsuccesses:\n    a\n    b\n\n{ok}"
        );
        refused(input.as_bytes());
    }
    // A test wrote the heading itself and crashed.
    let crash = format!(
        "{header}test a ... ok\nsuccesses:\nerror: test failed, to rerun pass `--test a`\n"
    );
    let (code, answer) = json(crash.as_bytes());
    assert_eq!(
        (code, &answer["crashed"][0]["rerun"]),
        (1, &"--test a".into())
    );
}

#[test]
fn a_list_that_names_a_test_twice_is_refused() {
    let input = failing(&[("a", "boom"), ("a", "boom")]);
    refused(input.as_bytes());
}

/// Cut, they would name another target.
#[test]
fn options_longer_than_a_line_are_not_repeated() {
    for (length, is_told) in [(293, true), (294, false), (1 << 20, false)] {
        let options = format!("--test {}", "a".repeat(length));
        let input = format!(
            "{}error: test failed, to rerun pass `{options}`\n",
            failing(&[("a", "")])
        );
        let (code, answer) = json(input.as_bytes());
        assert_eq!(code, 1);
        let rerun = &answer["failures"][0]["rerun"];
        assert_eq!(rerun.as_str(), is_told.then_some(options.as_str()));
    }
}

/// Each takes a second or less on a fast machine, also without optimization. If the time grew with the square
/// of the size, it would be minutes. The bound is wide, so that a slow machine is no failure.
#[test]
fn the_worst_inputs_take_time_in_proportion_to_their_size() {
    const SIZE: usize = 8 * 1024 * 1024;
    const LONGEST: Duration = Duration::from_secs(60);
    let fill = |start: &str, unit: &str, end: &str| {
        let count = (SIZE - start.len() - end.len()) / unit.len();
        format!("{start}{}{end}", unit.repeat(count))
    };
    let numbered = |n: usize, line: &dyn Fn(usize) -> String| (0..n).map(line).collect::<String>();
    let failed = "error: test failed, to rerun pass `--lib`\n";
    let compiled = "error: could not compile `x`\n";
    let header = "     Running unittests src/lib.rs (target/debug/deps/a-0123456789abcdef)\n";
    let one = format!("{header}\nrunning 1 test\n");
    let bad = "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n";
    let good = "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
    let section = format!("{one}test a ... FAILED\n\nfailures:\n\n---- a stdout ----\n");
    let list = format!("\nfailures:\n    a\n\n{bad}{failed}");
    let repeated = format!(
        "{section}{}\nfailures:\n{}\n{}",
        "boom\n".repeat(900_000),
        "    a\n".repeat(200_000),
        bad.replace("1 failed", "200000 failed")
    )
    .replace("running 1 test\n", "running 200000 tests\n");
    let names = format!(
        "{one}{}{failed}",
        numbered(300_000, &|n| format!("test {n} ... FAILED\n"))
    );
    let errors = numbered(500_000, &|n| format!("error: {n}\n")) + compiled;
    let inputs = [
        ("line breaks in a run", fill(&one, "\n", failed), 1),
        ("one name many times", repeated, 2),
        ("many names", names, 1),
        ("different errors", errors, 1),
        (
            "one long error",
            fill("error: x\n", "  |  ^\n", compiled),
            1,
        ),
        (
            "build scripts",
            fill(
                "",
                "error: failed to run custom build command for `x v1`\n",
                "",
            ),
            1,
        ),
        (
            "words in a name",
            fill(
                &format!("{one}test a"),
                " - x",
                &format!(" ... FAILED\n{failed}"),
            ),
            1,
        ),
        ("targets that failed", fill("", failed, ""), 1),
        (
            "runs below one header",
            fill(
                "   Doc-tests x\n",
                &format!("running 0 tests\n{good}"),
                "error: doctest failed, to rerun pass `--doc`\n",
            ),
            1,
        ),
        (
            "lists of failures",
            fill(
                &format!("{one}test b ... FAILED\nfailures:\n"),
                &format!("failures:\n    a\n\n{bad}"),
                "",
            ),
            2,
        ),
        (
            "headers of tests",
            fill(&section, "---- a stdout ----\n", &list),
            1,
        ),
        (
            "panics",
            fill(&section, "thread 'a' panicked at x:1:1:\n", &list),
            1,
        ),
        (
            "errors of a doctest",
            fill(
                &section,
                "error: x\n --> a\n",
                &format!("Couldn't compile the test.\n{list}"),
            ),
            1,
        ),
        ("escape sequences", fill("", "\u{1b}[1;", ""), 2),
    ];
    for (what, input, expected) in inputs {
        assert!(input.len() <= SIZE, "{what}: {}", input.len());
        let mut child = Command::new(env!("CARGO_BIN_EXE_buddy"))
            .args(["run", "test-failures"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        let code = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status.code();
            }
            if start.elapsed() > LONGEST {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{what}: not done after {LONGEST:?}");
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(code, Some(expected), "{what}");
    }
}
