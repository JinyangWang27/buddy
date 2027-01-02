//! Runs the real binary to check `buddy tokens`, with a stand-in for ccusage that gives what a real one answered.
//! `tests/ccusage/README.md` says how that was recorded.

#[cfg(unix)]
mod executable;

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

const VERSION: &str = include_str!("ccusage/version.txt");
const QUESTION: &str = include_str!("ccusage/question.txt");
const DAILY: &str = include_str!("ccusage/daily.json");

/// What is on a device for these tests. Nothing else is on the `PATH`.
struct Device {
    dir: TempDir,
}

impl Device {
    fn new() -> Self {
        let device = Self {
            dir: tempdir().unwrap(),
        };
        for folder in ["home", "bin", "here"] {
            fs::create_dir(device.path(folder)).unwrap();
        }
        device
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// Puts a stand-in into `bin` that answers like a real ccusage. It notes how it was called.
    fn install(&self, version: &str, daily: &str) {
        fs::write(self.path("version.txt"), version).unwrap();
        fs::write(self.path("daily.json"), daily).unwrap();
        #[cfg(unix)]
        self.script(
            r#"
if [ "$1" = --version ]; then /bin/cat "$dir/version.txt"; exit; fi
echo "$*" > "$dir/arguments"
pwd -P > "$dir/folder"
echo "$CCUSAGE_TELEMETRY_DISABLED$LOG_LEVEL" > "$dir/telemetry"
/bin/cat ccusage.json > "$dir/settings"
if [ -e "$dir/complaint" ]; then /bin/cat "$dir/complaint" >&2; fi
if [ -e "$dir/fails" ]; then exit 3; fi
/bin/cat "$dir/daily.json""#,
        );
        #[cfg(windows)]
        {
            // As npm puts it there: the first one is for Git Bash and cannot be started by Windows.
            fs::write(self.path("bin/ccusage"), "#!/bin/sh\nexit 9\n").unwrap();
            fs::write(self.path("bin/ccusage.ps1"), "exit 9\r\n").unwrap();
            self.script(
                "if \"%1\"==\"--version\" (type \"%dir%\\version.txt\" & exit /b 0)\r\n\
                 >\"%dir%\\arguments\" echo %*\r\n\
                 >\"%dir%\\folder\" cd\r\n\
                 >\"%dir%\\telemetry\" echo %CCUSAGE_TELEMETRY_DISABLED%%LOG_LEVEL%\r\n\
                 >\"%dir%\\settings\" type ccusage.json\r\n\
                 if exist \"%dir%\\complaint\" type \"%dir%\\complaint\">&2\r\n\
                 if exist \"%dir%\\fails\" exit /b 3\r\n\
                 type \"%dir%\\daily.json\"\r\n",
            );
        }
    }

    #[cfg(unix)]
    fn script(&self, text: &str) {
        let text = format!("#!/bin/sh\ndir='{}'\n{text}\n", self.dir.path().display());
        executable::write_script(&self.path("bin/ccusage"), &text);
    }

    #[cfg(windows)]
    fn script(&self, text: &str) {
        let text = format!(
            "@echo off\r\nset \"dir={}\"\r\n{text}",
            self.dir.path().display()
        );
        fs::write(self.path("bin/ccusage.cmd"), text).unwrap();
    }

    fn run_with(&self, path: &OsStr, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_buddy"))
            .arg("tokens")
            .args(args)
            .current_dir(self.path("here"))
            .env("BUDDY_HOME", self.path("home/buddy"))
            .env("HOME", self.path("home"))
            .env("PATH", path)
            .env_remove("CCUSAGE_TELEMETRY_DISABLED")
            // ccusage would not warn with this.
            .env("LOG_LEVEL", "0")
            .output()
            .unwrap()
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_with(self.path("bin").as_os_str(), args)
    }

    fn said(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Why it failed. Then nothing may be on stdout, which a program could take for an answer.
    fn refusal(&self) -> String {
        let output = self.run(&["--json"]);
        refusal_in(&output)
    }

    fn noted(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap().trim().into()
    }

    /// Every file in the data directory.
    fn kept(&self) -> Vec<PathBuf> {
        let data = self.path("home/buddy");
        let mut files = Vec::new();
        let mut folders = vec![data.clone()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    files.push(path.strip_prefix(&data).unwrap().into());
                }
            }
        }
        files
    }
}

fn refusal_in(output: &Output) -> String {
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let error = str::from_utf8(&output.stderr).unwrap().trim_end();
    assert_eq!(error.lines().count(), 1, "{error}");
    error.strip_prefix("buddy tokens: ").unwrap().into()
}

#[test]
fn the_counts_of_ccusage_are_shown_and_none_is_kept() {
    let device = Device::new();
    device.install(VERSION, DAILY);
    let answer: Value = serde_json::from_str(&device.said(&["--json"])).unwrap();
    assert_eq!(answer["by"], "ccusage 20.1.8");
    assert_eq!(
        (&answer["first_day"], &answer["last_day"]),
        (&json!("2026-12-30"), &json!("2027-01-01"))
    );
    assert_eq!(
        answer["kept"],
        json!({"input": 2027, "output": 1800, "cache_write": 3400, "cache_read": 79000, "other": 60, "total": 86287})
    );
    let agents = answer["agents"].as_array().unwrap();
    let agents: Vec<_> = agents.iter().map(|a| (&a["agent"], &a["total"])).collect();
    assert_eq!(
        agents,
        [
            (&json!("claude"), &json!(75_927)),
            (&json!("codex"), &json!(6_200)),
            (&json!("qwen"), &json!(4_160)),
        ]
    );
    assert_eq!(
        answer["agents"][0]["models"][1],
        json!({"model": "claude-haiku-4-5-20251001", "input": 5, "output": 300, "cache_write": 400, "cache_read": 9000, "other": 0, "total": 9705})
    );

    let text = device.said(&[]);
    assert!(text.starts_with(
        "Tokens in the sessions that your agents still keep, 2026-12-30 to 2027-01-01 (UTC)\n"
    ));
    for part in [
        "\nClaude Code                       27     1.5K        3.4K      71.0K    75.9K\n",
        "\n60 tokens in the totals are in none of the other columns",
        "Counted by ccusage 20.1.8, offline. Agents delete old sessions, so this can be less than all you ever used.",
    ] {
        assert!(text.contains(part), "{text}");
    }

    // No event, no count and no ID of a device.
    let settings = Path::new("ccusage").join("ccusage.json");
    assert_eq!(device.kept(), [settings]);
}

#[test]
fn ccusage_is_asked_offline_in_a_folder_of_its_own() {
    let device = Device::new();
    device.install(VERSION, DAILY);
    let own = device.path("home/buddy/ccusage");
    for damaged in ["", "{\"defaults\":{\"since\":\"2027-01-01\"}}"] {
        // What is not there is written, and what says something else is replaced.
        if !damaged.is_empty() {
            fs::write(own.join("ccusage.json"), damaged).unwrap();
        }
        device.said(&[]);
        assert_eq!(device.noted("arguments"), QUESTION.trim());
        assert_eq!(device.noted("telemetry"), "1");
        assert_eq!(device.noted("settings"), "{}");
        let folder = fs::canonicalize(device.noted("folder")).unwrap();
        assert_eq!(folder, fs::canonicalize(&own).unwrap());
    }
}

#[test]
fn without_ccusage_it_says_how_to_get_it_and_takes_none_from_the_working_directory() {
    let device = Device::new();
    device.install(VERSION, DAILY);
    // The same program where the user stands, which may be the repository of somebody else.
    for entry in fs::read_dir(device.path("bin")).unwrap() {
        let file = entry.unwrap();
        fs::rename(file.path(), device.path("here").join(file.file_name())).unwrap();
    }
    fs::create_dir(device.path("here/bin")).unwrap();
    let relative = env::join_paths(["", ".", "bin", "../here"]).unwrap();
    for path in [relative, device.path("bin").into_os_string()] {
        let error = refusal_in(&device.run_with(&path, &[]));
        assert!(
            error.starts_with("there is no ccusage on your PATH."),
            "{error}"
        );
        assert!(error.contains("`npm install -g ccusage`"), "{error}");
    }
    assert!(!device.path("arguments").exists());
}

#[test]
fn an_answer_that_cannot_be_trusted_is_not_shown() {
    let device = Device::new();
    let named = |error: &str, what: &str| {
        let program = device.path("bin").join("ccusage").display().to_string();
        assert!(error.starts_with(&program), "{error}");
        assert!(error.contains(what), "{error}");
    };
    device.install("ccusage 20.0.46\n", DAILY);
    let error = device.refusal();
    named(
        &error,
        " is version 20.0.46, and Buddy needs 20.1.0 or later",
    );
    assert!(
        !device.path("arguments").exists(),
        "it was asked all the same"
    );

    device.install("something else\n", DAILY);
    named(
        &device.refusal(),
        " does not say which version it is, and Buddy needs 20.1.0 or later. Update it",
    );

    device.install(VERSION, &DAILY.replace("86287", "86288"));
    named(
        &device.refusal(),
        " is version 20.1.8, and Buddy does not understand its answer: the days do not add up to the total.",
    );
    device.install(VERSION, "No usage data found.\n");
    named(&device.refusal(), " does not understand its answer: ");
}

#[test]
fn a_failure_says_what_ccusage_said() {
    let device = Device::new();
    let said = " failed: the disk?[2J is gone";
    // At its first run, where an update would not help either, so there is no word of one.
    #[cfg(unix)]
    device.script("echo >&2; echo 'the disk\x1b[2J is gone' >&2; exit 3");
    #[cfg(windows)]
    device.script("echo the disk\x1b[2J is gone>&2\r\nexit /b 3\r\n");
    let error = device.refusal();
    assert!(error.ends_with(said), "{error}");

    // Only at the second one.
    device.install(VERSION, DAILY);
    fs::write(device.path("fails"), "").unwrap();
    let error = device.refusal();
    assert!(error.ends_with(" failed: exit code 3"), "{error}");
    fs::write(device.path("complaint"), "the disk\x1b[2J is gone\n").unwrap();
    let error = device.refusal();
    assert!(error.ends_with(said), "{error}");
}

/// The numbers add up all the same, so only ccusage can say that something is missing.
#[test]
fn what_ccusage_warns_of_stands_beside_the_counts() {
    let device = Device::new();
    device.install(VERSION, DAILY);
    let warnings = || {
        let answer: Value = serde_json::from_str(&device.said(&["--json"])).unwrap();
        assert_eq!(answer["by"], "ccusage 20.1.8");
        answer["warnings"].clone()
    };
    assert_eq!(warnings(), json!([]));
    assert!(!device.said(&[]).contains("warns"));

    let complaint = "(node:1) Warning: old\nWARN  hermes: skipped 1\x1b input (invalid data)\n";
    fs::write(device.path("complaint"), complaint).unwrap();
    let warning = "hermes: skipped 1? input (invalid data)";
    assert_eq!(warnings(), json!([warning]));
    let end = format!("\n\nSome of it may be missing or wrong. ccusage warns:\n- {warning}\n");
    let text = device.said(&[]);
    assert!(text.contains("\nAll  ") && text.ends_with(&end), "{text}");
    // Most of all if that was everything.
    device.install(VERSION, r#"{"daily":[],"totals":{"totalTokens":0}}"#);
    let text = device.said(&[]);
    assert!(text.starts_with("ccusage 20.1.8 found no tokens"), "{text}");
    assert!(text.ends_with(&end), "{text}");
}

/// Programs start with it as their working directory.
#[cfg(unix)]
#[test]
fn the_folder_of_ccusage_is_closed_to_others_each_time() {
    use std::os::unix::fs::PermissionsExt;

    let device = Device::new();
    device.install(VERSION, DAILY);
    device.said(&[]);
    let own = device.path("home/buddy/ccusage");
    fs::set_permissions(&own, fs::Permissions::from_mode(0o777)).unwrap();
    device.said(&[]);
    assert_eq!(own.metadata().unwrap().permissions().mode() & 0o777, 0o700);

    fs::remove_dir_all(&own).unwrap();
    fs::write(&own, "").unwrap();
    let error = device.refusal();
    assert!(
        error.contains("cannot be prepared for ccusage: "),
        "{error}"
    );
}

/// The script of an npm package starts `node` by its name. Windows would take one from the working directory first.
#[cfg(windows)]
#[test]
fn what_ccusage_starts_does_not_come_from_the_working_directory_either() {
    let device = Device::new();
    device.install(VERSION, DAILY);
    let real = fs::read_to_string(device.path("bin/ccusage.cmd")).unwrap();
    fs::write(device.path("bin/helper.cmd"), real).unwrap();
    device.script("helper %*\r\n");
    fs::write(device.path("here/helper.cmd"), "@exit /b 7\r\n").unwrap();
    device.said(&[]);
}

/// Ctrl-C reaches only Buddy, because ccusage has a group of its own.
#[cfg(unix)]
#[test]
fn a_signal_ends_ccusage_too() {
    use std::process::Stdio;
    use std::thread;
    use std::time::{Duration, Instant};

    use rustix::process::{Pid, Signal, kill_process, test_kill_process};

    let device = Device::new();
    device.script("echo $$ > \"$dir/id\"; exec /bin/sleep 30");
    let child = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("tokens")
        .env("BUDDY_HOME", device.path("home/buddy"))
        .env("PATH", device.path("bin"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let id = loop {
        let id = fs::read_to_string(device.path("id")).unwrap_or_default();
        if let Ok(id) = id.trim().parse() {
            break Pid::from_raw(id).unwrap();
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(5));
    };
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(refusal_in(&output), "stopped by a signal");
    assert!(test_kill_process(id).is_err());
}
