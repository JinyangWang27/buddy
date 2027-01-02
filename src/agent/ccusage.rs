//! [ccusage](https://github.com/ccusage/ccusage), a program that the user installs: find it, ask it for the tokens of
//! each day, and check its answer. It reads the transcripts of the agents. Buddy gets only the counts.

use std::collections::BTreeSet;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use jiff::civil::Date;
use serde::Deserialize;

use crate::base::background::cancelled_by_signals;
use crate::base::child::{self, Answer, End, Limits};
use crate::base::program::on_path;
use crate::base::text::{clean, cut};
use crate::store::Store;

const NAME: &str = "ccusage";
/// The first version whose counts are used. The last ones before it gave the same fields, but counted Qwen Code almost
/// twice and missed the current session files of Copilot CLI.
const OLDEST: Version = Version(20, 1, 0);
/// How long all of its runs may take together. 2.5 GB of transcripts took it half a second, and 1.4 at worst.
const PATIENCE: Duration = Duration::from_secs(60);
/// Bytes of the answer. Half a year with five agents takes less than one MiB.
const LONGEST: u64 = 64 * 1024 * 1024;
/// Longest line of what it says on stderr that is shown, in characters.
const SHOWN: usize = 300;
/// Most warnings that are shown. It has one for each agent and kind of fault.
const WARNINGS: usize = 20;
/// Begins each of them.
const WARNING: &str = "WARN ";

const UPDATE: &str =
    "Update it, for example with `npm install -g ccusage@latest` or `brew upgrade ccusage`";

/// Its settings, which are none. ccusage would else take those in the folder where the user stands, and a repository could
/// bring some that leave out days. It wants a file, and refuses an empty one.
const SETTINGS: (&str, &[u8]) = ("ccusage.json", b"{}\n");
/// What Buddy asks for. The path of the settings is relative to the folder it runs in, so that no character of a path has
/// to get through the script that npm makes for Windows.
const QUESTION: &[&str] = &[
    "daily",
    "--by-agent",
    "--json",
    // No request for prices. It also turns the telemetry off.
    "--offline",
    "--no-cost",
    // So that a day is the same on every device.
    "--timezone",
    "UTC",
    "--config",
    SETTINGS.0,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// From `ccusage 20.1.8`. Version 18 only says `18.0.10`. What follows a `-` or a `+` makes no difference.
    fn parse(said: &[u8]) -> Option<Self> {
        let said = str::from_utf8(said).ok()?.trim();
        let number = said.strip_prefix("ccusage ").unwrap_or(said);
        let mut parts = number.split(['-', '+']).next()?.split('.');
        let mut part = || parts.next()?.parse().ok();
        let version = Self(part()?, part()?, part()?);
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// Tokens by what they were.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parts {
    #[serde(rename = "inputTokens")]
    pub input: u64,
    #[serde(rename = "outputTokens")]
    pub output: u64,
    #[serde(rename = "cacheCreationTokens")]
    pub cache_write: u64,
    #[serde(rename = "cacheReadTokens")]
    pub cache_read: u64,
}

impl Parts {
    pub fn sum(&self) -> Option<u64> {
        sum([self.input, self.output, self.cache_write, self.cache_read])
    }
}

/// What a model used in one day.
#[derive(Debug, Deserialize)]
pub struct ModelUse {
    #[serde(rename = "modelName")]
    pub model: String,
    #[serde(flatten)]
    pub parts: Parts,
}

/// What an agent used in one day.
#[derive(Debug, Deserialize)]
pub struct AgentUse {
    /// As ccusage calls it. Those that Buddy knows too have the same name in both.
    pub agent: String,
    #[serde(flatten)]
    pub parts: Parts,
    /// Can be more than its parts: some agents count tokens, such as those of reasoning, that are none of the four. Never
    /// less, once `read` is done with it.
    #[serde(rename = "totalTokens")]
    pub total: u64,
    #[serde(rename = "modelBreakdowns")]
    pub models: Vec<ModelUse>,
}

#[derive(Debug)]
pub struct Day {
    /// In UTC.
    pub date: Date,
    pub agents: Vec<AgentUse>,
}

/// What the agents still keep, as ccusage counts it.
pub struct Count {
    pub version: Version,
    /// No day is there twice.
    pub days: Vec<Day>,
    /// What it could not read or may have counted wrong, a line for each. Safe to print. The numbers add up all the same,
    /// so nobody would see that something is missing.
    pub warnings: Vec<String>,
}

/// Runs ccusage and waits for it. Nothing of this is kept.
pub fn count(store: &Store) -> io::Result<Count> {
    let program = on_path(NAME).ok_or_else(|| {
        io::Error::other(
            "there is no ccusage on your PATH. Buddy does not count tokens itself, it asks that program. Install it \
             with `npm install -g ccusage` or `brew install ccusage`. Running it with npx or bunx does not install it",
        )
    })?;
    let folder = store.ccusage_folder(SETTINGS.0, SETTINGS.1)?;
    let cancelled = cancelled_by_signals()?;
    let run = Run {
        program: &program,
        folder: &folder,
        deadline: Instant::now() + PATIENCE,
        cancelled: &cancelled,
    };
    run.count()
}

/// Some runs of one ccusage.
struct Run<'a> {
    /// An absolute path, so that nothing with that name in a working directory can take its place.
    program: &'a Path,
    /// It runs here and not where the user stands. On the way to ccusage, others start too, such as `node`, and Windows
    /// looks for those in the working directory first. A version manager looks there for a file that says which one.
    folder: &'a Path,
    deadline: Instant,
    cancelled: &'a AtomicBool,
}

impl Run<'_> {
    fn count(&self) -> io::Result<Count> {
        let version = self.version()?;
        let answer = self.ask(QUESTION)?;
        let days = read(&answer.output).map_err(|why| {
            self.error(&format!(
                "is version {version}, and Buddy does not understand its answer: {why}. Nothing is shown, because it \
                 could be wrong"
            ))
        })?;
        // All of it is written by now, and only has to arrive.
        answer.complaint.wait();
        Ok(Count {
            version,
            days,
            warnings: warnings(&answer.complaint.said().0),
        })
    }

    fn version(&self) -> io::Result<Version> {
        let answer = self.ask(&["--version"])?;
        let Some(version) = Version::parse(&answer.output) else {
            return Err(self.error(&format!(
                "does not say which version it is, and Buddy needs {OLDEST} or later. {UPDATE}"
            )));
        };
        if version < OLDEST {
            return Err(self.error(&format!(
                "is version {version}, and Buddy needs {OLDEST} or later, because earlier ones count some agents \
                 wrong. {UPDATE}"
            )));
        }
        Ok(version)
    }

    /// Returns an answer only if it ended well.
    fn ask(&self, arguments: &[&str]) -> io::Result<Answer> {
        let mut command = Command::new(self.program);
        command
            .args(arguments)
            .current_dir(self.folder)
            .env("CCUSAGE_TELEMETRY_DISABLED", "1")
            // It can silence the warnings, and ask for more than these.
            .env_remove("LOG_LEVEL");
        let limits = Limits {
            patience: self.deadline.saturating_duration_since(Instant::now()),
            longest: LONGEST,
        };
        let answer = child::run(command, b"", &limits, true, self.cancelled);
        let answer = answer.map_err(|e| match e.kind() {
            ErrorKind::Interrupted => io::Error::new(e.kind(), "stopped by a signal"),
            ErrorKind::TimedOut => {
                let seconds = PATIENCE.as_secs();
                self.error(&format!("was given up after {seconds} seconds"))
            }
            _ => self.error(&format!("could not be started: {e}")),
        })?;
        let status = match answer.end {
            End::Code(0) => return Ok(answer),
            End::Code(code) => format!("exit code {code}"),
            End::Signal(signal) => format!("it was ended by signal {signal}"),
        };
        let why = reason(&answer.complaint.said().0).unwrap_or(status);
        Err(self.error(&format!("failed: {why}")))
    }

    /// Names the program, because there may be more than one.
    fn error(&self, what: &str) -> io::Error {
        let program = clean(&self.program.display().to_string());
        io::Error::other(format!("{program} {what}"))
    }
}

/// The line that says most about a failure, safe to print. That of ccusage itself is the first one. Its launcher runs in
/// Node, which puts others around the line with the error.
fn reason(complaint: &str) -> Option<String> {
    let lines = || {
        complaint
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
    };
    let line = lines()
        .find(|line| names_an_error(line))
        .or_else(|| lines().find(|line| !is_beside_the_point(line)))
        .or_else(|| lines().next())?;
    Some(cut(&clean(line), SHOWN))
}

/// Whether it begins as JavaScript writes an error: `Error: why`, `TypeError: why` or `Error [ERR_CODE]: why`.
fn names_an_error(line: &str) -> bool {
    let Some((name, _)) = line.split_once(": ") else {
        return false;
    };
    let name = name.split_once(" [").map_or(name, |(name, _)| name);
    name.ends_with("Error") && name.chars().all(char::is_alphanumeric)
}

/// Whether it says nothing about why: it only names a place in some code, such as `node:internal/errors:540` or the first
/// line of a panic, is about Node, or is a warning or a note of ccusage.
fn is_beside_the_point(line: &str) -> bool {
    let place = line.strip_suffix(':').unwrap_or(line).rsplit_once(':');
    let is_place = place.is_some_and(|(_, number)| {
        !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
    });
    let others = ["node:", "(node:", "(Use `node", WARNING, "INFO "];
    is_place || others.iter().any(|start| line.starts_with(start))
}

/// The warnings of ccusage, each safe to print. Something else, such as one of Node, is about no count.
fn warnings(complaint: &str) -> Vec<String> {
    let lines = complaint
        .lines()
        .filter_map(|line| line.trim().strip_prefix(WARNING));
    lines
        .take(WARNINGS)
        .map(|line| cut(&clean(line.trim()), SHOWN))
        .collect()
}

/// `None` if that is more than a number can hold, which no count is.
fn sum(numbers: impl IntoIterator<Item = u64>) -> Option<u64> {
    let mut numbers = numbers.into_iter();
    numbers.try_fold(0, |sum: u64, number| sum.checked_add(number))
}

/// Reads the answer and checks that its numbers fit together. The error says in a few words what does not.
fn read(answer: &[u8]) -> Result<Vec<Day>, String> {
    #[derive(Deserialize)]
    struct Report {
        daily: Vec<Row>,
        totals: Totals,
    }
    #[derive(Deserialize)]
    struct Row {
        period: String,
        agents: Vec<AgentUse>,
        #[serde(rename = "totalTokens")]
        total: u64,
    }
    #[derive(Deserialize)]
    struct Totals {
        #[serde(rename = "totalTokens")]
        total: u64,
    }
    let report: Report = serde_json::from_slice(answer).map_err(|e| clean(&e.to_string()))?;
    let mut seen = BTreeSet::new();
    let mut days = Vec::new();
    if sum(report.daily.iter().map(|row| row.total)) != Some(report.totals.total) {
        return Err("the days do not add up to the total".into());
    }
    for Row {
        period,
        mut agents,
        total,
    } in report.daily
    {
        let date: Option<Date> = period.parse().ok();
        // Nothing but the date, in the one form that ccusage has for it.
        let date = date.filter(|date| date.to_string() == period && seen.insert(*date));
        let date = date.ok_or("a day has no date of its own")?;
        if sum(agents.iter().map(|used| used.total)) != Some(total) {
            return Err(format!("the agents do not add up to the total of {date}"));
        }
        for used in &mut agents {
            let parts = used.parts.sum();
            // For Codex, the total is what a session says, and that can be less.
            used.total = used.total.max(parts.ok_or("a number is too large")?);
            let models: Option<Vec<_>> = used.models.iter().map(|used| used.parts.sum()).collect();
            if models
                .and_then(sum)
                .is_none_or(|models| models > used.total)
            {
                return Err(format!("the models of {date} have more than their agent"));
            }
        }
        days.push(Day { date, agents });
    }
    Ok(days)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const ANSWER: &str = include_str!("../../tests/ccusage/daily.json");

    #[test]
    fn a_version_is_read_from_every_form_that_ccusage_had() {
        for (said, version) in [
            ("ccusage 20.1.8\n", Some(Version(20, 1, 8))),
            ("18.0.10\r\n", Some(Version(18, 0, 10))),
            ("ccusage 21.0.0-beta.1", Some(Version(21, 0, 0))),
            ("", None),
            ("ccusage", None),
            ("ccusage 20.1", None),
            ("ccusage 20.1.8.1", None),
            ("ccusage 20.1.8 is out\nccusage 20.1.7", None),
        ] {
            assert_eq!(Version::parse(said.as_bytes()), version, "{said:?}");
        }
        assert!(Version(20, 0, 46) < OLDEST && OLDEST < Version(21, 0, 0));
    }

    #[test]
    fn a_recorded_answer_is_read_as_it_is() {
        let days = read(ANSWER.as_bytes()).unwrap();
        let used: Vec<_> = days
            .iter()
            .flat_map(|day| {
                let of = |used: &AgentUse| (day.date.to_string(), used.agent.clone(), used.total);
                day.agents.iter().map(of)
            })
            .collect();
        let used: Vec<_> = used.iter().map(|(d, a, t)| (&**d, &**a, *t)).collect();
        assert_eq!(
            used,
            [
                ("2026-12-30", "claude", 32_510),
                ("2026-12-31", "claude", 43_417),
                ("2026-12-31", "codex", 6_200),
                // 60 of reasoning are in none of the parts.
                ("2027-01-01", "qwen", 4_160),
            ]
        );
        assert_eq!(days[2].agents[0].parts.sum(), Some(4_100));
        let models: Vec<_> = days[1].agents[0].models.iter().map(|m| &m.model).collect();
        assert_eq!(models.len(), 2, "{models:?}");
        // Without a session, there is no day.
        let none = br#"{"daily":[],"totals":{"totalTokens":0}}"#;
        assert!(read(none).unwrap().is_empty());
    }

    #[test]
    fn an_answer_whose_numbers_do_not_fit_together_is_refused() {
        let refused = |change: fn(&mut Value)| {
            let mut answer = serde_json::from_str(ANSWER).unwrap();
            change(&mut answer);
            read(answer.to_string().as_bytes()).unwrap_err()
        };
        let add = |number: &mut Value, more: u64| *number = json!(number.as_u64().unwrap() + more);
        for (change, why) in [
            (
                (|a| a["totals"]["totalTokens"] = json!(1)) as fn(&mut Value),
                "the days do not add up",
            ),
            (|a| a["daily"][0]["period"] = json!("2026-12-31"), "no date"),
            (|a| a["daily"][0]["period"] = json!("2026-W53"), "no date"),
            (
                |a| a["daily"][0]["period"] = json!("2026-12-30T00:00"),
                "no date",
            ),
            (
                |a| a["daily"][0]["agents"] = json!([]),
                "the agents do not add up to the total of 2026-12-30",
            ),
            (
                |a| a["daily"][0]["agents"][0]["inputTokens"] = json!(u64::MAX),
                "a number is too large",
            ),
            (
                |a| {
                    let used = &mut a["daily"][0]["agents"][0];
                    used["modelBreakdowns"][0]["inputTokens"] = json!(11);
                },
                "the models of 2026-12-30 have more than their agent",
            ),
            (|a| a["daily"][0]["agents"] = json!(null), "expected a seq"),
            (
                |a| a["daily"][0]["agents"][0]["totalTokens"] = json!(-1),
                "expected u64",
            ),
            (
                |a| {
                    let used = a["daily"][0]["agents"][0].as_object_mut().unwrap();
                    used.remove("cacheReadTokens");
                },
                "missing field `cacheReadTokens`",
            ),
        ] {
            let error = refused(change);
            assert!(error.contains(why), "{error}");
        }
        for other in ["", "No data\n", "[]", "{}", &ANSWER[..ANSWER.len() / 2]] {
            assert!(read(other.as_bytes()).is_err(), "{other}");
        }
        // What a later version adds makes no difference.
        let mut answer: Value = serde_json::from_str(ANSWER).unwrap();
        answer["notes"] = json!(["new"]);
        add(&mut answer["daily"][2]["agents"][0]["totalTokens"], 5);
        add(&mut answer["daily"][2]["totalTokens"], 5);
        add(&mut answer["totals"]["totalTokens"], 5);
        assert!(read(answer.to_string().as_bytes()).is_ok());
    }

    /// ccusage takes the total of a Codex session from the session, whatever that says.
    #[test]
    fn a_total_below_its_parts_is_raised_to_them_and_costs_no_answer() {
        let mut answer: Value = serde_json::from_str(ANSWER).unwrap();
        answer["daily"][1]["agents"][1]["totalTokens"] = json!(6_000);
        answer["daily"][1]["totalTokens"] = json!(49_417);
        answer["totals"]["totalTokens"] = json!(86_087);
        let days = read(answer.to_string().as_bytes()).unwrap();
        assert_eq!(days[1].agents[1].total, 6_200);
    }

    #[test]
    fn the_reason_of_a_failure_is_found_among_what_node_writes_around_it() {
        for (said, expected) in [
            (
                "\nthe disk\u{1b}[2J is gone\nmore\n",
                "the disk?[2J is gone",
            ),
            (
                "file:///usr/lib/cli.js:12\n\tthrow new Error(\n\t^\n\nError: No data: none\n    at main (cli.js:12:3)\n\nNode.js v22.24.0",
                "Error: No data: none",
            ),
            (
                "node:internal/errors:540\n      throw error;\nTypeError [ERR_X]: bad\n",
                "TypeError [ERR_X]: bad",
            ),
            (
                "/a b/type.js:1\nlet = ;\nSyntaxError: Unexpected token\n",
                "SyntaxError: Unexpected token",
            ),
            (
                "(node:12) Warning: old\n(Use `node --trace-warnings` to see where)\nCannot resolve it\n",
                "Cannot resolve it",
            ),
            ("node:internal/x:1\n", "node:internal/x:1"),
            (
                "WARN  hermes: skipped\n\nthread 'main' panicked at src/main.rs:1:5:\nit broke at noon\nnote: run with\n",
                "it broke at noon",
            ),
            (
                "Invalid ccusage config: x: gone",
                "Invalid ccusage config: x: gone",
            ),
        ] {
            assert_eq!(reason(said).as_deref(), Some(expected));
        }
        assert_eq!(reason(" \n\n"), None);
    }

    /// The command itself is given more time than a test can wait.
    #[cfg(unix)]
    #[test]
    fn a_run_that_hangs_ends_at_the_limit_with_all_it_started() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("ccusage");
        // As the launcher of npm: it starts the program itself and waits.
        let script = "#!/bin/sh\n/bin/sleep 30 &\necho $! > id\nwait\n";
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let start = Instant::now();
        // Another test may start something while the script is still open for writing, which then cannot be started.
        let error = loop {
            let run = Run {
                program: &program,
                folder: dir.path(),
                deadline: Instant::now() + Duration::from_millis(500),
                cancelled: &AtomicBool::new(false),
            };
            let error = run.count().err().unwrap().to_string();
            if !error.contains("could not be started") {
                break error;
            }
        };
        assert!(error.ends_with("was given up after 60 seconds"), "{error}");
        assert!(start.elapsed() < Duration::from_secs(10));
        let id = fs::read_to_string(dir.path().join("id")).unwrap();
        let id = rustix::process::Pid::from_raw(id.trim().parse().unwrap()).unwrap();
        assert!(rustix::process::test_kill_process(id).is_err());
    }
}
