//! Runs the real binary to check `buddy tokens`, with a stand-in for ccusage that gives what a real one answered.
//! `tests/ccusage/README.md` says how that was recorded.

#[cfg(unix)]
mod executable;
#[cfg(unix)]
mod terminal;

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

const VERSION: &str = include_str!("ccusage/version.txt");
const QUESTION: &str = include_str!("ccusage/question.txt");
const DAILY: &str = include_str!("ccusage/daily.json");
/// What is added to the question for one day, without that day.
const QUESTION_DAY: &str = include_str!("ccusage/question-day.txt");
/// The answers for each day that is in `DAILY`.
const DAYS: [(&str, &str); 3] = [
    ("2026-12-30", include_str!("ccusage/day-2026-12-30.json")),
    ("2026-12-31", include_str!("ccusage/day-2026-12-31.json")),
    ("2027-01-01", include_str!("ccusage/day-2027-01-01.json")),
];
const NOTHING: &str = r#"{"daily":[],"totals":{"totalTokens":0}}"#;

/// The ID, the tokens, and the minute of the day in which it was last active.
type Session<'a> = (&'a str, u64, u64);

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
echo "$*" >> "$dir/all-arguments"
for last; do :; done
if [ -e "$dir/day-$last.sh" ]; then . "$dir/day-$last.sh"; fi
if [ -e "$dir/day-$last.json" ]; then /bin/cat "$dir/day-$last.json"; exit; fi
pwd -P > "$dir/folder"
echo "$CCUSAGE_TELEMETRY_DISABLED$LOG_LEVEL" > "$dir/telemetry"
/bin/cat ccusage.json > "$dir/settings"
if [ -e "$dir/complaint" ]; then /bin/cat "$dir/complaint" >&2; fi
if [ -e "$dir/fails" ]; then exit 3; fi
if [ -e "$dir/daily.sh" ]; then . "$dir/daily.sh"; fi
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
                 >>\"%dir%\\all-arguments\" echo %*\r\n\
                 for %%a in (%*) do set \"last=%%~a\"\r\n\
                 if exist \"%dir%\\day-%last%.json\" (type \"%dir%\\day-%last%.json\" & exit /b 0)\r\n\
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

    fn command(&self, path: &OsStr, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .arg("tokens")
            .args(args)
            .current_dir(self.path("here"))
            .env("BUDDY_HOME", self.path("home/buddy"))
            .env("HOME", self.path("home"))
            .env("PATH", path)
            .env_remove("CCUSAGE_TELEMETRY_DISABLED")
            // ccusage would not warn with this.
            .env("LOG_LEVEL", "0");
        command
    }

    fn run_with(&self, path: &OsStr, args: &[&str]) -> Output {
        self.command(path, args).output().unwrap()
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

    /// The same with its answers for single days.
    fn install_with_days(&self) {
        self.install(VERSION, DAILY);
        for (day, answer) in DAYS {
            fs::write(self.path(&format!("day-{day}.json")), answer).unwrap();
        }
    }

    /// A stand-in that knows only these days of Claude Code. Each has its sessions.
    fn knows(&self, version: &str, days: &[(&str, &[Session])]) {
        let tokens = |tokens: u64| json!({"inputTokens": tokens, "outputTokens": 0, "cacheCreationTokens": 0, "cacheReadTokens": 0, "totalTokens": tokens});
        let with = |mut value: Value, more: Value| {
            let more = more.as_object().unwrap().clone();
            value.as_object_mut().unwrap().extend(more);
            value
        };
        let total = |sessions: &[Session]| sessions.iter().map(|(_, used, _)| used).sum();
        let row = |(day, sessions): &(&str, &[Session])| {
            let total: u64 = total(sessions);
            let model = with(tokens(total), json!({"modelName": "opus"}));
            let agent = with(
                tokens(total),
                json!({"agent": "claude", "modelBreakdowns": [model]}),
            );
            json!({"period": day, "totalTokens": total, "agents": [agent]})
        };
        let all: u64 = days.iter().map(|(_, sessions)| total(sessions)).sum();
        let rows: Vec<_> = days.iter().map(row).collect();
        let daily = json!({"daily": rows, "totals": {"totalTokens": all}});
        self.install(&format!("ccusage {version}\n"), &daily.to_string());
        for entry in fs::read_dir(self.dir.path()).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.starts_with("day-") || name == "all-arguments" {
                fs::remove_file(path).unwrap();
            }
        }
        for day in days {
            let (date, sessions) = day;
            let sessions = sessions.iter().map(|(id, used, minute)| {
                let last = format!("{date}T{:02}:{:02}:00.000Z", minute / 60, minute % 60);
                let more =
                    json!({"agent": "claude", "period": id, "metadata": {"lastActivity": last}});
                with(tokens(*used), more)
            });
            let sessions: Vec<_> = sessions.collect();
            let answer = json!({"daily": [row(day)], "session": sessions, "totals": {"totalTokens": total(day.1)}});
            fs::write(self.path(&format!("day-{date}.json")), answer.to_string()).unwrap();
        }
    }

    /// From now on, it gives no sessions for this day, as for one with a session of Qwen Code that went on for days.
    fn hides_sessions(&self, day: &str) {
        let path = self.path(&format!("day-{day}.json"));
        let mut answer: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        answer["session"] = json!([]);
        fs::write(path, answer.to_string()).unwrap();
    }

    /// The same lock as that of `buddy tokens`, as if another one held it.
    fn lock(&self) -> fs::File {
        let lock = fs::File::create(self.path("home/buddy/tokens.lock")).unwrap();
        lock.lock().unwrap();
        lock
    }

    fn start(&self, args: &[&str]) -> Child {
        let mut command = self.command(self.path("bin").as_os_str(), args);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command.spawn().unwrap()
    }

    fn is_on(&self) -> bool {
        self.path("home/buddy/tokens.json").exists()
    }

    /// How often ccusage was asked for one day since `knows`.
    fn asked_for_days(&self) -> usize {
        let all = fs::read_to_string(self.path("all-arguments")).unwrap_or_default();
        all.lines().filter(|line| line.contains("--since")).count()
    }

    /// Without the day of today, which is not over, so that no test depends on when it runs.
    fn lifetime(&self) -> Value {
        let answer: Value = serde_json::from_str(&self.said(&["--json"])).unwrap();
        answer["lifetime"].clone()
    }

    /// Every record in the log of this device, without what differs from run to run.
    fn records(&self) -> Vec<Value> {
        let Ok(id) = fs::read_to_string(self.path("home/buddy/device-id")) else {
            return Vec::new();
        };
        let log = self.path(&format!("home/buddy/events/{id}.jsonl"));
        let log = fs::read_to_string(log).unwrap_or_default();
        let lines = log.lines().map(|line| {
            let mut event: Value = serde_json::from_str(line).unwrap();
            let fields = event.as_object_mut().unwrap();
            for name in ["id", "device", "device_label", "at"] {
                assert!(fields.remove(name).is_some(), "{name}: {line}");
            }
            event
        });
        lines.collect()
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

/// Waits until this is so. Only a failing test waits long.
fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        thread::sleep(Duration::from_millis(5));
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
        "Counted by ccusage 20.1.8, offline. Agents delete old sessions, so this can be less than all you ever used. `buddy tokens on` stores each day.",
    ] {
        assert!(text.contains(part), "{text}");
    }

    assert_eq!(
        (&answer["storing"], &answer["lifetime"]),
        (&json!(false), &Value::Null)
    );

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
    device.install(VERSION, NOTHING);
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

#[test]
fn storing_starts_only_after_a_yes_that_says_what_is_read_stored_and_synced() {
    let device = Device::new();
    device.install_with_days();
    // There is no terminal to ask in.
    let output = device.run(&["on"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let said = String::from_utf8(output.stdout).unwrap();
    for part in [
        "- Read: ",
        "- Stored: ",
        "- Synced: ",
        "Nothing runs by itself.",
    ] {
        assert!(said.contains(part), "{said}");
    }
    assert!(!device.path("home/buddy").exists());
    assert!(
        !device.path("arguments").exists(),
        "ccusage ran before the yes"
    );

    // Without an answer of ccusage, it stays off.
    let output = device.run_with(device.path("here").as_os_str(), &["on", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!device.path("home/buddy/tokens.json").exists());
    device.install("ccusage 20.0.46\n", DAILY);
    assert_eq!(device.run(&["on", "--yes"]).status.code(), Some(1));
    assert!(device.records().is_empty());
    assert!(!device.path("home/buddy/tokens.json").exists());

    device.install_with_days();
    let said = device.said(&["on", "--yes"]);
    assert!(said.contains("Asking ccusage about 3 days."), "{said}");
    assert!(
        said.ends_with("3 days stored. `buddy tokens` shows the total.\n"),
        "{said}"
    );
    let question = format!(
        "{} --since 2027-01-01 --until 2027-01-01",
        QUESTION_DAY.trim()
    );
    assert_eq!(device.noted("arguments").replace('"', ""), question);
    assert!(device.said(&["on"]).ends_with("Nothing was changed.\n"));
}

#[test]
fn stored_days_outlive_the_sessions_and_hold_nothing_but_counts() {
    let device = Device::new();
    device.install_with_days();
    device.said(&["on", "--yes"]);
    let records = device.records();
    // The IDs in the made-up sessions are all that could tell one from another.
    let written = json!(records).to_string();
    for private in ["1111", "2222", "3333", "rollout", "web", "/"] {
        assert!(!written.contains(private), "{private}: {written}");
    }
    assert_eq!(
        records[0],
        json!({"v": 1, "host": "claude", "session": "", "project": "", "kind": "used", "day": "2026-12-30", "by": "ccusage 20.1.8",
            "models": {"claude-opus-4-5-20251101": [10, 500, 2000, 30000]}, "sessions": {"0dfcf121ed9d6923": [32510, 86341]}})
    );
    let days: Vec<_> = records.iter().map(|r| (&r["day"], &r["host"])).collect();
    let [first, second, third] = ["2026-12-30", "2026-12-31", "2027-01-01"].map(|day| json!(day));
    let [claude, codex, qwen] = ["claude", "codex", "qwen"].map(|host| json!(host));
    assert_eq!(
        days,
        [
            (&first, &claude),
            (&second, &claude),
            (&second, &codex),
            (&third, &qwen)
        ]
    );

    let lifetime = device.lifetime();
    assert_eq!(
        lifetime["all"],
        json!({"input": 2027, "output": 1800, "cache_write": 3400, "cache_read": 79000, "other": 60, "total": 86287})
    );
    assert_eq!(lifetime["stored_until"], "2027-01-01");
    assert_eq!(lifetime["agents"][0]["models"][1]["total"], 9_705);
    assert_eq!(device.records(), records, "the same days were stored again");

    // The agents delete everything.
    device.install(VERSION, NOTHING);
    for (day, _) in DAYS {
        fs::write(device.path(&format!("day-{day}.json")), NOTHING).unwrap();
    }
    assert_eq!(device.lifetime(), lifetime);
    let text = device.said(&[]);
    assert!(
        text.starts_with("Tokens on all your devices, 2026-12-30 to 2027-01-01 (UTC)\n"),
        "{text}"
    );
    let end = "\nStored until 2027-01-01. Today is that of this device alone. Counted by ccusage 20.1.8, offline.\n";
    assert!(text.ends_with(end), "{text}");
    assert_eq!(device.records(), records);

    // Without ccusage too. Then it fails all the same, because nobody knows what is missing.
    let output = device.run_with(device.path("here").as_os_str(), &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["lifetime"], lifetime);
    assert!(
        answer.get("kept").is_none() && answer.get("by").is_none(),
        "{answer}"
    );
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.starts_with("buddy tokens: there is no ccusage"),
        "{error}"
    );

    // What is stored stays when it is turned off, and nothing is added.
    assert!(device.said(&["off"]).ends_with("What is stored stays.\n"));
    assert!(device.said(&["off"]).ends_with("Nothing was changed.\n"));
    device.knows("20.1.8", &[("2026-12-29", &[("x", 7, 1)])]);
    let text = device.said(&[]);
    assert!(
        text.starts_with("Tokens in the sessions that your agents still keep"),
        "{text}"
    );
    assert!(
        text.contains("Stored: 86.3K tokens, 2026-12-30 to 2027-01-01."),
        "{text}"
    );
    assert_eq!((device.records(), device.asked_for_days()), (records, 0));
}

/// The same for the command as `a_warning_and_the_highest_total_never_ask_for_opposite_things` for the rules.
#[test]
fn a_newer_ccusage_lowers_a_whole_day_and_a_warning_keeps_one_from_rising() {
    const DAY: &str = "2026-12-30";
    let device = Device::new();
    let total = || device.lifetime()["all"]["total"].as_u64().unwrap();
    device.knows(
        "20.1.0",
        &[
            (DAY, &[("x", 500, 60), ("y", 700, 90)]),
            ("2026-12-31", &[("z", 80, 60)]),
        ],
    );
    device.said(&["on", "--yes"]);
    assert_eq!(total(), 1_280);

    // The same version counts more, as when the parent of a fork is gone, and says so.
    let warning = "WARN  claude: could not find a parent. Replayed usage may be counted twice.\n";
    fs::write(device.path("complaint"), warning).unwrap();
    device.knows("20.1.0", &[(DAY, &[("x", 900, 60), ("y", 700, 90)])]);
    assert_eq!((total(), device.asked_for_days()), (1_280, 0));
    // A newer one counts less of a whole day, which the warning does not stop.
    device.knows("20.1.8", &[(DAY, &[("x", 300, 60), ("y", 700, 90)])]);
    assert_eq!((total(), device.asked_for_days()), (1_080, 1));
    // Without the warning, more counts again.
    fs::remove_file(device.path("complaint")).unwrap();
    device.knows("20.1.8", &[(DAY, &[("x", 350, 60), ("y", 700, 90)])]);
    assert_eq!(total(), 1_130);
    assert_eq!(device.records().len(), 4);

    // A still newer one finds less because a transcript is gone. It is asked for that day once and not each time.
    device.knows("20.2.0", &[(DAY, &[("y", 700, 90)])]);
    assert_eq!((total(), device.asked_for_days()), (1_130, 1));
    assert_eq!((total(), device.asked_for_days()), (1_130, 1));
    // An older one changes nothing.
    device.knows("20.1.0", &[(DAY, &[("x", 5_000, 60), ("y", 700, 90)])]);
    assert_eq!((total(), device.asked_for_days()), (1_130, 0));
    assert_eq!(device.records().len(), 4);
}

/// A day is asked for with all its agents, so the warning has to hold also if it was asked for because of another one.
#[test]
fn a_warning_about_one_agent_holds_when_another_one_rises_on_the_same_day() {
    let device = Device::new();
    device.install_with_days();
    device.said(&["on", "--yes"]);
    let before = device.records();
    // Each agent of that day has a thousand more.
    let raised = |answer: &str, days: usize| {
        let mut answer: Value = serde_json::from_str(answer).unwrap();
        let add = |number: &mut Value, more: u64| *number = json!(number.as_u64().unwrap() + more);
        let rows = answer["daily"].as_array_mut().unwrap();
        for row in rows.iter_mut().filter(|row| row["period"] == "2026-12-31") {
            add(&mut row["totalTokens"], 2_000);
            for used in row["agents"].as_array_mut().unwrap() {
                add(&mut used["totalTokens"], 1_000);
            }
        }
        if days == 1 {
            for session in answer["session"].as_array_mut().unwrap() {
                if session["agent"] == "codex" || session["totalTokens"] == 9_705 {
                    add(&mut session["totalTokens"], 1_000);
                }
            }
        }
        add(&mut answer["totals"]["totalTokens"], 2_000);
        answer.to_string()
    };
    fs::write(device.path("daily.json"), raised(DAILY, 3)).unwrap();
    fs::write(device.path("day-2026-12-31.json"), raised(DAYS[1].1, 1)).unwrap();
    let warning = "WARN  codex: could not find a parent. Replayed usage may be counted twice.\n";
    fs::write(device.path("complaint"), warning).unwrap();
    device.said(&["--json"]);
    let records = device.records();
    let added: Vec<_> = records[before.len()..].iter().map(|r| &r["host"]).collect();
    assert_eq!(added, ["claude"]);
    fs::remove_file(device.path("complaint")).unwrap();
    device.said(&["--json"]);
    assert_eq!(device.records().last().unwrap()["host"], "codex");
}

/// The day is far ahead, so that it does not depend on when the test runs.
#[test]
fn a_day_that_is_not_over_counts_and_is_not_stored() {
    let device = Device::new();
    device.knows("20.1.8", &[("2999-01-01", &[("x", 500, 60)])]);
    device.said(&["on", "--yes"]);
    let lifetime = device.lifetime();
    assert_eq!(
        (&lifetime["all"]["total"], &lifetime["stored_until"]),
        (&json!(500), &Value::Null)
    );
    assert_eq!((device.records().len(), device.asked_for_days()), (0, 0));
    let text = device.said(&[]);
    assert!(
        text.contains("\nNothing is stored yet. A day is stored once it is over, in UTC."),
        "{text}"
    );

    device.install(VERSION, NOTHING);
    let text = device.said(&[]);
    assert!(
        text.starts_with("No tokens are stored yet, and none were found today."),
        "{text}"
    );
    assert_eq!(device.lifetime()["first_day"], Value::Null);
}

/// Their sessions may be gone before the faulty one can be counted.
#[cfg(unix)]
#[test]
fn a_day_that_ccusage_cannot_answer_keeps_no_other_from_being_stored() {
    let device = Device::new();
    device.install_with_days();
    fs::write(
        device.path("day-2026-12-30.sh"),
        "echo 'it is odd' >&2; exit 3",
    )
    .unwrap();
    let output = device.run(&["on", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.trim_end().ends_with(" failed: it is odd"), "{error}");
    let days: Vec<_> = device.records().iter().map(|r| r["day"].clone()).collect();
    assert_eq!(days, ["2026-12-31", "2026-12-31", "2027-01-01"]);
    // It is asked for again until it answers, and what is stored shows meanwhile.
    let output = device.run(&["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(answer["lifetime"]["all"]["total"], 53_777);
    fs::remove_file(device.path("day-2026-12-30.sh")).unwrap();
    assert_eq!(device.lifetime()["all"]["total"], 86_287);
}

#[cfg(unix)]
#[test]
fn turning_it_off_stops_a_run_that_stores_days() {
    let device = Device::new();
    device.install_with_days();
    fs::write(
        device.path("day-2026-12-31.sh"),
        "/bin/rm \"$dir/home/buddy/tokens.json\"",
    )
    .unwrap();
    device.said(&["on", "--yes"]);
    let days: Vec<_> = device.records().iter().map(|r| r["day"].clone()).collect();
    assert_eq!(days, ["2026-12-30"]);
    assert!(!device.path("home/buddy/tokens.json").exists());
}

/// Names can come from another device, and may control neither a terminal nor whoever shows the JSON.
#[test]
fn names_of_other_devices_are_shown_without_what_controls_a_terminal() {
    let device = Device::new();
    device.install(VERSION, NOTHING);
    let events = device.path("home/buddy/events");
    fs::create_dir_all(&events).unwrap();
    let id = "00000000-0000-4000-8000-00000000000b";
    let line = json!({
        "v": 1, "id": "1", "device": id, "device_label": "desk", "at": 1, "host": "ev\u{202e}il\u{1b}[2J",
        "session": "", "project": "", "kind": "used", "day": "2026-12-31", "by": "ccusage 20.1.8",
        "models": {"m\u{1b}[2J": [5, 0, 0, 0]}, "sessions": {"x": [5, 9]},
    });
    fs::write(events.join(format!("{id}.jsonl")), format!("{line}\n")).unwrap();
    let lifetime = device.lifetime();
    assert_eq!(lifetime["agents"][0]["agent"], "ev?il?[2J");
    assert_eq!(lifetime["agents"][0]["models"][0]["model"], "m?[2J");
    // This device stores nothing itself.
    let text = device.said(&[]);
    assert!(
        text.contains("Stored: 5 tokens, 2026-12-31 to 2026-12-31. This device stores none, "),
        "{text}"
    );
}

/// The same for the command as `equal_totals_alone_never_make_two_days_one` and
/// `a_more_complete_copy_counts_before_one_of_a_newer_version` for the rules.
#[test]
fn two_devices_add_up_and_only_a_session_that_both_have_counts_once() {
    const DAY: &str = "2026-12-30";
    let [one, other] = [Device::new(), Device::new()];
    let exchange = || {
        for (from, to) in [(&one, &other), (&other, &one)] {
            let id = fs::read_to_string(from.path("home/buddy/device-id")).unwrap();
            let log = format!("home/buddy/events/{id}.jsonl");
            fs::copy(from.path(&log), to.path(&log)).unwrap();
        }
        let [one, other] = [one.lifetime(), other.lifetime()];
        assert_eq!(one, other);
        one["all"]["total"].as_u64().unwrap()
    };
    // The same total of other sessions.
    one.knows("20.1.0", &[(DAY, &[("x", 500, 60)])]);
    other.knows("20.1.8", &[(DAY, &[("y", 500, 60)])]);
    for device in [&one, &other] {
        device.said(&["on", "--yes"]);
    }
    assert_eq!(exchange(), 1_000);
    // A session was copied and went on where the older version is.
    one.knows("20.1.0", &[("2026-12-31", &[("s", 900, 1_200)])]);
    other.knows("20.1.8", &[("2026-12-31", &[("s", 300, 600)])]);
    for device in [&one, &other] {
        device.said(&[]);
    }
    assert_eq!(exchange(), 1_900);
}

#[test]
fn storing_gives_no_xp_and_changes_nothing_else_that_the_logs_say() {
    let device = Device::new();
    device.install_with_days();
    let buddy = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
            .args(args)
            .env("BUDDY_HOME", device.path("home/buddy"))
            .env("HOME", device.path("home"))
            .env("PATH", "")
            .output()
            .unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    // Makes the folder of the logs.
    buddy(&["hatch", "Momo"]);
    let log = fs::read_dir(device.path("home/buddy/events"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let hatched: Value = serde_json::from_str(&fs::read_to_string(&log).unwrap()).unwrap();
    let mut old = hatched.clone();
    old["at"] = json!(1_000_000_000_000_u64);
    fs::write(&log, format!("{old}\n")).unwrap();
    let before = [&["level", "--json"][..], &["status", "--json"]].map(buddy);
    device.said(&["on", "--yes"]);
    assert_eq!(
        [&["level", "--json"][..], &["status", "--json"]].map(buddy),
        before
    );
}

#[test]
fn nothing_is_stored_while_the_log_may_lack_days_that_were_sent() {
    let device = Device::new();
    device.install_with_days();
    device.said(&["on", "--yes"]);
    let id = fs::read_to_string(device.path("home/buddy/device-id")).unwrap();
    let data = device.path("home/buddy");
    fs::remove_file(data.join(format!("events/{id}.jsonl"))).unwrap();
    fs::write(
        data.join("sync.json"),
        r#"{"transport":"git","url":"/nowhere"}"#,
    )
    .unwrap();
    fs::write(
        data.join("sync-status.json"),
        json!({"attempt": 1, "is_held_back": true}).to_string(),
    )
    .unwrap();
    let output = device.run(&[]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.starts_with("buddy tokens: no day was stored: "),
        "{error}"
    );
    assert!(device.records().is_empty());
    // It is no lifetime of nothing, and what ccusage found is still there.
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.starts_with("Tokens in the sessions that your agents still keep"),
        "{said}"
    );
    assert!(!said.contains("`buddy tokens on`"), "{said}");
    // Without ccusage either, there is no answer at all.
    let output = device.run_with(device.path("here").as_os_str(), &[]);
    assert!(output.stdout.is_empty(), "{output:?}");
    // A log of another device is only a copy, and does not stop this one.
    fs::remove_file(data.join("sync.json")).unwrap();
    fs::create_dir(data.join("events/00000000-0000-4000-8000-00000000000b.jsonl")).unwrap();
    let output = device.run(&[]);
    assert!(output.status.success(), "{output:?}");
    assert_eq!(device.records().len(), 4);
}

/// Nothing can be told from a log that cannot be read, and what is there stays as it is.
#[test]
fn a_log_or_a_switch_that_is_something_else_is_named() {
    let device = Device::new();
    device.install_with_days();
    device.said(&["on", "--yes"]);
    let data = device.path("home/buddy");
    let id = fs::read_to_string(data.join("device-id")).unwrap();
    let log = data.join(format!("events/{id}.jsonl"));
    let kept = data.join("kept");
    fs::rename(&log, &kept).unwrap();
    fs::create_dir(&log).unwrap();
    let output = device.run(&[]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.contains("no day was stored: cannot read the event log"),
        "{error}"
    );
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.starts_with("Tokens in the sessions that your agents still keep"),
        "{said}"
    );
    fs::remove_dir(&log).unwrap();
    fs::rename(&kept, &log).unwrap();
    assert_eq!(device.lifetime()["all"]["total"], 86_287);

    let switch = data.join("tokens.json");
    fs::remove_file(&switch).unwrap();
    fs::create_dir(&switch).unwrap();
    for args in [&["off"][..], &[]] {
        let output = device.run(args);
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(
            error.contains("cannot replace tokens.json in the data directory"),
            "{error}"
        );
    }
}

/// The log can become unreadable while ccusage is asked. A day that is there already could then be stored again.
#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_read_any_more_gets_no_day() {
    let device = Device::new();
    let days: [(&str, &[Session]); 2] = [
        ("2026-12-30", &[("x", 500, 60)]),
        ("2026-12-31", &[("x", 700, 60)]),
    ];
    device.knows("20.1.8", &days);
    fs::create_dir_all(device.path("home/buddy")).unwrap();
    fs::write(device.path("home/buddy/tokens.json"), "{}").unwrap();
    // While it asks for the second day.
    let hide =
        r#"log=$(echo "$dir"/home/buddy/events/*); /bin/mv "$log" "$dir/kept"; /bin/mkdir "$log""#;
    let hook = device.path("day-2026-12-31.sh");
    fs::write(&hook, hide).unwrap();
    let output = device.run(&["--json"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(
        error.contains("no day was stored: cannot read the event log"),
        "{error}"
    );
    let kept = fs::read_to_string(device.path("kept")).unwrap();
    assert_eq!(kept.lines().count(), 1);
}

/// An answer about another day would be stored under the wrong one.
#[test]
fn an_answer_about_another_day_is_not_stored() {
    let device = Device::new();
    device.install_with_days();
    fs::write(device.path("day-2026-12-30.json"), DAYS[1].1).unwrap();
    let output = device.run(&["on", "--yes"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("it is about another day"), "{error}");
    let days: Vec<_> = device.records().iter().map(|r| r["day"].clone()).collect();
    assert_eq!(days, ["2026-12-31", "2026-12-31", "2027-01-01"]);
}

/// What is done stays, and the next call goes on.
#[cfg(unix)]
#[test]
fn a_signal_stops_the_storing_after_whole_days() {
    let device = Device::new();
    device.install_with_days();
    // Ctrl-C reaches Buddy alone, which is the parent of ccusage.
    let interrupt = device.path("day-2026-12-31.sh");
    fs::write(&interrupt, "kill -INT $PPID; /bin/sleep 30").unwrap();
    let output = device.run(&["on", "--yes"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert!(error.contains("stopped by a signal"), "{error}");
    assert_eq!(device.records().len(), 1);
    fs::remove_file(&interrupt).unwrap();
    assert_eq!(device.lifetime()["all"]["total"], 86_287);
    assert_eq!(device.records().len(), 4);
}

#[cfg(unix)]
#[test]
fn only_a_clear_yes_in_the_terminal_turns_it_on() {
    use rustix::io::write;
    use terminal::{spawn_asking, wait, wait_for_question};

    let device = Device::new();
    device.install_with_days();
    for (keys, is_yes) in [("\n", false), ("n\n", false), ("y\n", true)] {
        let command = device.command(device.path("bin").as_os_str(), &["on"]);
        let (mut child, tty, master, output) = spawn_asking(command, (80, 24));
        assert!(wait_for_question(&output, &tty), "no question");
        assert!(
            !device.path("arguments").exists(),
            "ccusage ran before the yes"
        );
        write(&master, keys.as_bytes()).unwrap();
        assert!(wait(&mut child).success());
        drop(tty);
        assert_eq!(
            device.path("home/buddy/tokens.json").exists(),
            is_yes,
            "{keys:?}"
        );
        assert_eq!(device.records().len(), if is_yes { 4 } else { 0 });
    }
    // Once more after it was off, when every day is there already.
    device.said(&["off"]);
    assert!(device.said(&["on", "--yes"]).ends_with("No day was new.\n"));
    assert_eq!(device.records().len(), 4);
}

/// Whoever holds the lock may turn it off. What waits for the lock then finds that, and neither stores the day that it has
/// asked for nor turns it on again.
#[test]
fn a_run_that_goes_on_after_it_was_turned_off_stores_nothing_and_leaves_it_off() {
    let device = Device::new();
    device.install_with_days();
    fs::create_dir_all(device.path("home/buddy")).unwrap();
    // One with days to store, and one that only has to note the version.
    for is_stored in [false, true] {
        fs::write(device.path("home/buddy/tokens.json"), "{}").unwrap();
        let before = device.records();
        assert_eq!(before.len(), if is_stored { 4 } else { 0 });
        let lock = device.lock();
        let run = device.start(&["--json"]);
        wait_until("it asks", || device.path("arguments").exists());
        // Time to go on as far as it can.
        thread::sleep(Duration::from_millis(500));
        assert_eq!(device.records(), before, "it did not wait");
        fs::remove_file(device.path("home/buddy/tokens.json")).unwrap();
        drop(lock);
        let output = run.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(device.records(), before);
        assert!(!device.is_on(), "it was turned on again");
        let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(answer["storing"], false);
        fs::remove_file(device.path("arguments")).unwrap();
        // Now with nothing in between.
        fs::write(device.path("home/buddy/tokens.json"), "{}").unwrap();
        device.said(&[]);
        assert!(device.is_on());
        fs::remove_file(device.path("arguments")).unwrap();
    }
}

/// Otherwise it would return while a day is being written.
#[test]
fn turning_it_off_waits_for_what_is_being_written() {
    let device = Device::new();
    device.install_with_days();
    device.said(&["on", "--yes"]);
    let lock = device.lock();
    let mut off = device.start(&["off"]);
    thread::sleep(Duration::from_millis(500));
    assert!(off.try_wait().unwrap().is_none(), "it did not wait");
    assert!(device.is_on());
    drop(lock);
    assert!(off.wait().unwrap().success());
    assert!(!device.is_on());
}

/// As long as another one holds the lock of the log, each write waits for 0.2 seconds. `off` comes while one does.
#[test]
fn no_day_is_still_being_written_when_it_is_off() {
    let device = Device::new();
    device.install_with_days();
    let data = device.path("home/buddy");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("tokens.json"), "{}").unwrap();
    let log = fs::File::create(data.join("log.lock")).unwrap();
    log.lock().unwrap();
    let run = device.start(&["--json"]);
    wait_until("it asks for a day", || device.asked_for_days() > 0);
    thread::sleep(Duration::from_millis(50));
    device.said(&["off"]);
    let stored = device.records();
    assert!(run.wait_with_output().unwrap().status.success());
    assert_eq!(device.records(), stored);
    assert!(!device.is_on());
}

/// The one that comes later counts, also while the other one still waits for ccusage.
#[cfg(unix)]
#[test]
fn turning_it_off_while_it_is_being_turned_on_ends_with_off() {
    let device = Device::new();
    device.install_with_days();
    let wait = r#"> "$dir/asked"; while [ ! -e "$dir/go" ]; do /bin/sleep 0.01; done"#;
    fs::write(device.path("daily.sh"), wait).unwrap();
    let on = device.start(&["on", "--yes"]);
    wait_until("it asks", || device.path("asked").exists());
    let off = device.start(&["off"]);
    // Another one does not wait, or it could come after `off` and turn it on for good.
    let second = device.run(&["on", "--yes"]);
    assert_eq!(second.status.code(), Some(1), "{second:?}");
    let refused = String::from_utf8(second.stderr).unwrap();
    assert!(
        refused.contains("another `buddy tokens` is at work"),
        "{refused}"
    );
    // ccusage may take longer than anything else that `off` waits for.
    thread::sleep(Duration::from_millis(5_500));
    fs::write(device.path("go"), "").unwrap();
    let off = off.wait_with_output().unwrap();
    let said = String::from_utf8(off.stdout).unwrap();
    assert!(said.starts_with("Buddy stores no more tokens."), "{said}");
    let stored = device.records().len();
    assert!(on.wait_with_output().unwrap().status.success());
    assert_eq!(device.records().len(), stored);
    assert!(!device.is_on());
}

/// Nothing decides here which one is faster, so each round can end in another way. Whatever the order is, nothing may come
/// after `off` has returned, and no day may be there twice.
#[test]
fn several_runs_at_once_store_each_day_once_and_nothing_after_it_was_turned_off() {
    let device = Device::new();
    let dates: Vec<_> = (1..=28).map(|day| format!("2026-11-{day:02}")).collect();
    let days: Vec<(&str, &[Session])> = dates
        .iter()
        .map(|date| (date.as_str(), &[("x", 500, 60)][..]))
        .collect();
    device.knows("20.1.8", &days);
    for pause in [0, 40, 80, 120, 160] {
        let data = device.path("home/buddy");
        if data.exists() {
            fs::remove_dir_all(&data).unwrap();
        }
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("tokens.json"), "{}").unwrap();
        let runs: Vec<_> = (0..3).map(|_| device.start(&["--json"])).collect();
        thread::sleep(Duration::from_millis(pause));
        device.said(&["off"]);
        let stored = device.records().len();
        for run in runs {
            let output = run.wait_with_output().unwrap();
            assert!(output.status.success(), "{output:?}");
        }
        assert_eq!(device.records().len(), stored, "after {pause} ms");
        assert!(!device.is_on(), "after {pause} ms");
    }
    fs::write(device.path("home/buddy/tokens.json"), "{}").unwrap();
    let runs: Vec<_> = (0..3).map(|_| device.start(&["--json"])).collect();
    for run in runs {
        assert!(run.wait_with_output().unwrap().status.success());
    }
    let mut stored: Vec<_> = device
        .records()
        .iter()
        .map(|r| r["day"].to_string())
        .collect();
    assert_eq!(stored.len(), dates.len());
    stored.sort();
    stored.dedup();
    assert_eq!(stored.len(), dates.len());
}

/// A session can go between the two answers. The first one then has no warning yet, and the count of the day is the one
/// that must not be stored.
#[cfg(unix)]
#[test]
fn a_warning_that_only_comes_with_the_answer_for_a_day_keeps_that_day_from_rising() {
    const DAY: &str = "2026-12-30";
    let device = Device::new();
    let total = || device.lifetime()["all"]["total"].as_u64().unwrap();
    device.knows("20.1.8", &[(DAY, &[("x", 500, 60)])]);
    device.said(&["on", "--yes"]);
    device.knows(
        "20.1.8",
        &[(DAY, &[("x", 900, 60)]), ("2026-12-31", &[("y", 70, 60)])],
    );
    let warning =
        "echo 'WARN  claude: could not find a parent. Replayed usage may be counted twice.' >&2";
    for day in [DAY, "2026-12-31"] {
        fs::write(device.path(&format!("day-{day}.sh")), warning).unwrap();
    }
    // The new day is stored all the same.
    assert_eq!(total(), 570);
    assert_eq!(device.records().len(), 2);
    // A warning about another agent is none about this one.
    let other = warning.replace("claude", "codex");
    fs::write(device.path(&format!("day-{DAY}.sh")), other).unwrap();
    assert_eq!(total(), 970);
}

/// The same for the command as `a_day_without_its_sessions_gets_them_later_and_is_never_frozen_by_that` for the rules.
#[test]
fn a_day_that_was_stored_without_its_sessions_gets_them_from_a_newer_ccusage() {
    const DAY: &str = "2026-12-30";
    let device = Device::new();
    let total = || device.lifetime()["all"]["total"].as_u64().unwrap();
    let sessions = || {
        device.records().last().unwrap()["sessions"]
            .as_object()
            .unwrap()
            .len()
    };
    device.knows("20.1.8", &[(DAY, &[("x", 500, 60), ("y", 700, 90)])]);
    device.hides_sessions(DAY);
    device.said(&["on", "--yes"]);
    assert_eq!((total(), sessions(), device.records().len()), (1_200, 1, 1));
    // A newer one that cannot tell them apart either changes nothing, and is asked once.
    device.knows("20.1.9", &[(DAY, &[("x", 500, 60), ("y", 700, 90)])]);
    device.hides_sessions(DAY);
    assert_eq!(
        (total(), total(), device.asked_for_days()),
        (1_200, 1_200, 1)
    );
    assert_eq!(device.records().len(), 1);
    // The next one can, with the same total.
    device.knows("20.2.0", &[(DAY, &[("x", 500, 60), ("y", 700, 90)])]);
    assert_eq!((total(), sessions(), device.records().len()), (1_200, 2, 2));
    // And then it is corrected like any other day.
    device.knows("20.3.0", &[(DAY, &[("x", 500, 60), ("y", 600, 90)])]);
    assert_eq!((total(), sessions(), device.records().len()), (1_100, 2, 3));
}
