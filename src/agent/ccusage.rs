//! [ccusage](https://github.com/ccusage/ccusage), a program that the user installs: find it, ask it for the tokens of
//! each day, and check its answer. It reads the transcripts of the agents. Buddy gets only the counts.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Deserialize;

use crate::base::background::cancelled_by_signals;
use crate::base::child::{self, Answer, End, Limits};
use crate::base::program::on_path;
use crate::base::text::{clean, cut};
use crate::events::tokens::{SessionUse, Version, key};
use crate::store::Store;

const NAME: &str = "ccusage";
/// The first version whose counts are used. The last ones before it gave the same fields, but counted Qwen Code almost
/// twice and missed the current session files of Copilot CLI.
const OLDEST: Version = Version(20, 1, 0);
/// How long it may take for its version and all days together, and then for each day by itself. 2.5 GB of transcripts took
/// it half a second, and 1.4 at worst.
pub const PATIENCE: Duration = Duration::from_secs(60);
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
/// What is added for the sessions of one day. `--since` and `--until` with that day follow.
const SESSIONS: [&str; 2] = ["--sections", "daily,session"];
/// What it says if the parent of a Codex fork is gone. The tokens that both share then move to the day of the fork, where
/// they are there for the second time. The name of the agent stands before it.
const REPEATED: &str = "may be counted twice";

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

    /// No history comes near the end of the numbers.
    pub fn plus(self, more: Self) -> Self {
        Self {
            input: self.input.saturating_add(more.input),
            output: self.output.saturating_add(more.output),
            cache_write: self.cache_write.saturating_add(more.cache_write),
            cache_read: self.cache_read.saturating_add(more.cache_read),
        }
    }
}

/// What a model used in one day.
#[derive(Clone, Debug, Deserialize)]
pub struct ModelUse {
    #[serde(rename = "modelName")]
    pub model: String,
    #[serde(flatten)]
    pub parts: Parts,
}

/// What an agent used in one day.
#[derive(Clone, Debug, Deserialize)]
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
    /// By the key of each. Empty if it was not asked for them, or if they do not add up to the day.
    #[serde(skip)]
    pub sessions: BTreeMap<String, SessionUse>,
}

#[derive(Clone, Debug)]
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
    /// The agents whose usage it may have counted twice, as it warns itself.
    pub repeated: BTreeSet<String>,
}

/// What it says about one day.
pub struct DayCount {
    /// Empty if nothing of the day is left.
    pub agents: Vec<AgentUse>,
    /// As in `Count`. A session may have gone since that one, so this answer can have a warning that the other had not.
    pub repeated: BTreeSet<String>,
}

/// The ccusage of this user, ready to be asked.
pub struct Ccusage {
    program: PathBuf,
    folder: PathBuf,
    cancelled: Arc<AtomicBool>,
}

/// Finds it on the `PATH`. Does not start it yet.
pub fn find(store: &Store) -> io::Result<Ccusage> {
    let program = on_path(NAME).ok_or_else(|| {
        io::Error::other(
            "there is no ccusage on your PATH. Buddy does not count tokens itself, it asks that program. Install it \
             with `npm install -g ccusage` or `brew install ccusage`. Running it with npx or bunx does not install it",
        )
    })?;
    Ok(Ccusage {
        program,
        folder: store.ccusage_folder(SETTINGS.0, SETTINGS.1)?,
        cancelled: cancelled_by_signals()?,
    })
}

impl Ccusage {
    /// All days that the agents still keep.
    pub fn count(&self) -> io::Result<Count> {
        self.run().count()
    }

    /// One day, with the sessions of each agent.
    pub fn day(&self, version: Version, date: Date) -> io::Result<DayCount> {
        self.run().day(version, date)
    }

    fn run(&self) -> Run<'_> {
        Run {
            program: &self.program,
            folder: &self.folder,
            deadline: Instant::now() + PATIENCE,
            cancelled: &self.cancelled,
        }
    }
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
        let days = read(&answer.output).map_err(|why| self.not_understood(version, &why))?;
        // All of it is written by now, and only has to arrive.
        answer.complaint.wait();
        let complaint = answer.complaint.said().0;
        Ok(Count {
            version,
            days,
            warnings: warnings(&complaint),
            repeated: repeated(&complaint),
        })
    }

    fn day(&self, version: Version, date: Date) -> io::Result<DayCount> {
        let day = date.to_string();
        let limits = ["--since", &day, "--until", &day];
        let answer = self.ask(&[QUESTION, &SESSIONS, &limits].concat())?;
        let days = read(&answer.output).map_err(|why| self.not_understood(version, &why))?;
        let day = days.into_iter().next();
        if day.as_ref().is_some_and(|day| day.date != date) {
            return Err(self.not_understood(version, "it is about another day"));
        }
        answer.complaint.wait();
        Ok(DayCount {
            agents: day.map(|day| day.agents).unwrap_or_default(),
            repeated: repeated(&answer.complaint.said().0),
        })
    }

    fn not_understood(&self, version: Version, why: &str) -> io::Error {
        self.error(&format!(
            "is version {version}, and Buddy does not understand its answer: {why}. Nothing of it is used, because it \
             could be wrong"
        ))
    }

    fn version(&self) -> io::Result<Version> {
        let answer = self.ask(&["--version"])?;
        let Some(version) = str::from_utf8(&answer.output).ok().and_then(Version::parse) else {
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
                let error = self.error(&format!("was given up after {seconds} seconds"));
                io::Error::new(ErrorKind::TimedOut, error.to_string())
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

/// The agents of which it says that it may have counted something twice.
fn repeated(complaint: &str) -> BTreeSet<String> {
    let lines = complaint
        .lines()
        .filter_map(|line| line.trim().strip_prefix(WARNING));
    let agents = lines
        .filter(|line| line.contains(REPEATED))
        .filter_map(|line| line.split_once(':'));
    agents.map(|(agent, _)| agent.trim().to_owned()).collect()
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
        /// Only if they were asked for.
        #[serde(default)]
        session: Vec<Session>,
    }
    #[derive(Deserialize)]
    struct Row {
        period: String,
        agents: Vec<AgentUse>,
        #[serde(rename = "totalTokens")]
        total: u64,
    }
    #[derive(Deserialize)]
    struct Session {
        agent: String,
        period: String,
        #[serde(flatten)]
        parts: Parts,
        #[serde(rename = "totalTokens")]
        total: u64,
        metadata: Option<Metadata>,
    }
    #[derive(Deserialize)]
    struct Metadata {
        /// Some agents do not note it.
        #[serde(rename = "lastActivity")]
        last_activity: Option<String>,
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
            let parts = used.parts.sum().ok_or("a number is too large")?;
            // For Codex, the total is what a session says, and that can be less.
            let is_by_parts = parts > used.total;
            used.total = used.total.max(parts);
            // The sessions count in the same way, or they would not add up to the day.
            let tokens = |session: &Session| match is_by_parts {
                true => session.parts.sum(),
                false => Some(session.total),
            };
            let sessions = || report.session.iter().filter(|s| s.agent == used.agent);
            let counts: Option<Vec<_>> = sessions().map(tokens).collect();
            // It gives a session of Qwen Code as a whole on its last day, and then they do not.
            let counts = counts.filter(|counts| sum(counts.iter().copied()) == Some(used.total));
            for (session, tokens) in sessions().zip(counts.unwrap_or_default()) {
                let last = session.metadata.as_ref();
                let reach = reach(last.and_then(|m| m.last_activity.as_deref()), date);
                let own = used.sessions.entry(key(&session.period));
                let own = own.or_insert(SessionUse { tokens: 0, reach });
                // Two with one key cannot be told apart, and count as one.
                own.tokens = own.tokens.saturating_add(tokens);
                own.reach = own.reach.max(reach);
            }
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

/// Which second of this day that was, counted from 1. 0 if nobody knows.
fn reach(last: Option<&str>, date: Date) -> u64 {
    let last = last.and_then(|last| last.parse::<Timestamp>().ok());
    let last = last.map(|last| last.to_zoned_datetime(TimeZone::UTC));
    let last = last.filter(|last| last.date() == date);
    last.map_or(0, |last| {
        let [hour, minute, second] =
            [last.hour(), last.minute(), last.second()].map(i8::cast_unsigned);
        u64::from(hour) * 3_600 + u64::from(minute) * 60 + u64::from(second) + 1
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const ANSWER: &str = include_str!("../../tests/ccusage/daily.json");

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

    const DAY: &str = include_str!("../../tests/ccusage/day-2026-12-31.json");

    #[test]
    fn a_day_has_the_sessions_of_each_agent_and_how_far_each_reaches() {
        let agents = |answer: &Value| {
            let day = read(answer.to_string().as_bytes()).unwrap().remove(0);
            day.agents.into_iter().map(|used| used.sessions)
        };
        let answer: Value = serde_json::from_str(DAY).unwrap();
        let [claude, codex] = agents(&answer).collect::<Vec<_>>().try_into().unwrap();
        let used = |tokens, reach| SessionUse { tokens, reach };
        // One began the day before and went on for a minute.
        let first = key("11111111-1111-4111-8111-111111111111");
        let second = key("22222222-2222-4222-8222-222222222222");
        let expected = [(first, used(33_712, 61)), (second, used(9_705, 36_001))];
        assert_eq!(claude, expected.into());
        // For Codex, it gives the path of a file.
        let third = key("rollout-2026-12-31T08-00-00-33333333-3333-4333-8333-333333333333");
        assert_eq!(codex, [(third.clone(), used(6_200, 28_831))].into());

        let codex = |change: fn(&mut Value)| {
            let mut answer = answer.clone();
            let sessions = answer["session"].as_array_mut().unwrap();
            change(sessions.iter_mut().find(|s| s["agent"] == "codex").unwrap());
            agents(&answer).nth(1).unwrap()
        };
        // Hermes does not say when. A time of another day says nothing about this one.
        for change in [
            (|s| s["metadata"] = json!(null)) as fn(&mut Value),
            |s| s["metadata"] = json!({"messageCount": 3}),
            |s| s["metadata"]["lastActivity"] = json!("2027-01-01T00:00:00.000Z"),
            |s| s["metadata"]["lastActivity"] = json!("yesterday"),
        ] {
            assert_eq!(codex(change), [(third.clone(), used(6_200, 0))].into());
        }
        // Two with one name count as one.
        let mut twice = answer.clone();
        let sessions = twice["session"].as_array_mut().unwrap();
        for session in sessions.iter_mut().filter(|s| s["agent"] == "claude") {
            session["period"] = json!("same");
        }
        let claude = agents(&twice).next().unwrap();
        assert_eq!(claude, [(key("same"), used(43_417, 36_001))].into());
        // It gives a session of Qwen Code as a whole on its last day, also with what was used on others.
        assert!(codex(|s| s["totalTokens"] = json!(6_201)).is_empty());
        assert!(codex(|s| s["agent"] = json!("other")).is_empty());
    }

    /// What is stored of a day is the sum of its sessions, and what is shown of it is its total.
    #[test]
    fn the_sessions_always_add_up_to_the_day() {
        for (sessions, expected) in [
            // The total and the sum of the parts of each.
            ([(100, 200), (200, 100)], [100, 200]),
            ([(100, 200), (200, 110)], [200, 110]),
            ([(100, 200), (210, 100)], [100, 210]),
            ([(100, 200), (200, 200)], [200, 200]),
            ([(200, 100), (200, 200)], [200, 200]),
        ] {
            let total: u64 = sessions.iter().map(|(total, _)| total).sum();
            let parts: u64 = sessions.iter().map(|(_, parts)| parts).sum();
            let tokens = |(total, parts): (u64, u64)| json!({"inputTokens": parts, "outputTokens": 0, "cacheCreationTokens": 0, "cacheReadTokens": 0, "totalTokens": total});
            let mut agent = tokens((total, parts));
            agent["agent"] = json!("codex");
            agent["modelBreakdowns"] = json!([]);
            let mut named = sessions.map(tokens);
            for (session, name) in named.iter_mut().zip(["x", "y"]) {
                session["agent"] = json!("codex");
                session["period"] = json!(name);
            }
            let answer = json!({"daily": [{"period": "2026-12-31", "agents": [agent], "totalTokens": total}], "session": named, "totals": {"totalTokens": total}});
            let day = read(answer.to_string().as_bytes()).unwrap().remove(0);
            let used = &day.agents[0];
            assert_eq!(used.total, total.max(parts), "{sessions:?}");
            let of = ["x", "y"].map(|name| used.sessions[&key(name)].tokens);
            assert_eq!(of, expected, "{sessions:?}");
            assert_eq!(of.iter().sum::<u64>(), used.total, "{sessions:?}");
        }
    }

    #[test]
    fn it_notices_of_which_agents_something_may_be_counted_twice() {
        let said = "WARN  codex: could not find the parent rollout for 1 forked session. Replayed usage may be counted twice.\n\
                    WARN  hermes: skipped 1 database\nanother: may be counted twice\n";
        assert_eq!(repeated(said), ["codex".to_owned()].into());
        assert!(repeated("").is_empty());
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
