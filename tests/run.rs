//! Runs the real binary to check `buddy run test-failures`, mostly on output that `cargo test` 1.100.1 wrote for
//! small made-up crates. In `cargo_test/`, each `.txt` is such an output, with `/work/` for the folder of the
//! crates. The `.out` and `.json` beside it are what the skill says about it.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
    // It may give up before it has read everything.
    let _ = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().unwrap();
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

const CASES: [(&str, i32); 20] = [
    ("pass", 0),
    ("slow", 0),
    ("nothing_ran", 0),
    ("failures", 1),
    ("fail_fast", 1),
    ("quiet", 1),
    ("nocapture", 1),
    ("show_output", 1),
    ("color", 1),
    ("backtrace", 1),
    ("stdout_only", 1),
    ("workspace", 1),
    ("doctests", 1),
    ("not_compiled", 1),
    ("not_compiled_color", 1),
    ("syntax_error", 1),
    ("build_script", 1),
    ("crash", 1),
    ("crash_one_thread", 1),
    ("hostile", 1),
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
        assert_eq!(text(end), answer, "{name}");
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
    let cut = slow.find("test tests::waits ... ok").unwrap();
    assert!(
        refused(&slow.as_bytes()[..cut]).contains("Still running after 60 seconds: tests::waits")
    );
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
        b"===== 3 passed in 0.12s =====\n",
        b"\xff\xfe\x00",
    ] {
        assert!(refused(input).contains(unknown));
    }
    // A summary alone, one that does not add up, and a binary with a harness of its own.
    let ok = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
    assert!(refused(ok.as_bytes()).contains("does not add up"));
    refused(format!("running 2 tests\n{ok}").as_bytes());
    refused(format!("running 1 test\ntest a ... FAILED\n\n{ok}").as_bytes());
    let own = "     Running tests/own.rs (target/debug/deps/own-0123456789abcdef)\nall fine\n";
    assert!(refused(own.as_bytes()).contains("tests/own.rs (own) has no result"));
}

#[test]
fn a_skill_that_does_not_exist_is_answered_with_those_that_do() {
    let (code, said, errors) = buddy(&["run", "git-summary"], b"");
    assert_eq!((code, said.as_str()), (2, ""));
    assert!(
        errors.contains("[possible values: test-failures]"),
        "{errors}"
    );
}

#[test]
fn an_input_beyond_the_limit_is_refused() {
    let mut input = expected("pass.txt").into_bytes();
    input.resize(32 * 1024 * 1024 + 1, b' ');
    assert!(refused(&input).contains("larger than 32 MiB"));
    input.pop();
    assert_eq!(text(&input).0, 0);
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
        said.contains("\n200 more failed, by name only:\nFAILED tests::number_020\n"),
        "{said}"
    );
    assert!(
        said.contains("\n10 more failed and are not listed\n"),
        "{said}"
    );
    let (_, said, _) = text(&input(20));
    assert!(!said.contains("more failed"), "{said}");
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
        text.contains("\n  left out: 54 lines and 1 character"),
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
    assert_eq!(own.len(), 2, "{own:?}");
    assert_eq!(own[0], "0 passed, 1 failed, 0 ignored in 1 test binary");
    assert!(own[1].starts_with("FAILED a at /etc/passwd"), "{own:?}");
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
