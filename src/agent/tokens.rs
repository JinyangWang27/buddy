//! The command `buddy tokens`: what the agents have used, as ccusage counts it.
//!
//! Agents delete old sessions. So ccusage alone knows no totals of a lifetime, and the answer says so, unless the user lets
//! Buddy store each day.

mod stored;

use std::collections::BTreeMap;
use std::io;
use std::ops::AddAssign;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::Serialize;

use crate::base::stdio::say;
use crate::base::text::{clean, cut};
use crate::base::time;
use crate::events::tokens::last_day;
use crate::store::{self, Store};

use super::Agent;
use super::ccusage::{self, Count, Day, Parts};

pub use stored::{off, on};

/// Days of the second line of sums, with today.
const RECENT: i64 = 30;
/// Longest name that is shown in the table, in characters. With the numbers, a line then fits into 80.
const LONGEST_NAME: usize = 30;

/// Tokens by what they were. The parts are told apart because what is read from a cache is most of any total and says
/// the least.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
struct Tokens {
    input: u64,
    output: u64,
    cache_write: u64,
    cache_read: u64,
    /// What the agent counted as none of these.
    other: u64,
    total: u64,
}

impl Tokens {
    fn new(parts: Parts, total: u64) -> Self {
        let Parts {
            input,
            output,
            cache_write,
            cache_read,
        } = parts;
        Self {
            input,
            output,
            cache_write,
            cache_read,
            other: total.saturating_sub(parts.sum().unwrap_or(total)),
            total,
        }
    }
}

/// `ccusage::read` has checked that each total is there, and no history comes near the end of the numbers.
impl AddAssign for Tokens {
    fn add_assign(&mut self, more: Self) {
        for (own, more) in [
            (&mut self.input, more.input),
            (&mut self.output, more.output),
            (&mut self.cache_write, more.cache_write),
            (&mut self.cache_read, more.cache_read),
            (&mut self.other, more.other),
            (&mut self.total, more.total),
        ] {
            *own = own.saturating_add(more);
        }
    }
}

/// What one agent used.
#[derive(Debug, Default)]
struct Used {
    tokens: Tokens,
    models: BTreeMap<String, Tokens>,
}

/// The sums of all days.
#[derive(Debug, Default)]
struct Sums {
    /// The first and the last day with tokens. `None` if there is none.
    days: Option<(Date, Date)>,
    all: Tokens,
    /// Of today and the days before, `RECENT` in all.
    recent: Tokens,
    today: Tokens,
    agents: BTreeMap<String, Used>,
}

impl Sums {
    /// Does not depend on the order of the days.
    fn of(days: &[Day], today: Date) -> Self {
        let first = today.saturating_sub((RECENT - 1).days());
        let mut sums = Self::default();
        for Day { date, agents } in days {
            let (from, to) = sums.days.unwrap_or((*date, *date));
            sums.days = Some((from.min(*date), to.max(*date)));
            for used in agents {
                let tokens = Tokens::new(used.parts, used.total);
                sums.all += tokens;
                // A day after today comes from a clock that was wrong, and is in the first sum only.
                if (first..=today).contains(date) {
                    sums.recent += tokens;
                }
                if *date == today {
                    sums.today += tokens;
                }
                let agent = sums.agents.entry(used.agent.clone()).or_default();
                agent.tokens += tokens;
                for used in &used.models {
                    let total = used.parts.sum().unwrap_or_default();
                    *agent.models.entry(used.model.clone()).or_default() +=
                        Tokens::new(used.parts, total);
                }
            }
        }
        sums
    }
}

/// The most used first, and by name where two used as much.
fn sorted<T>(used: &BTreeMap<String, T>, total: impl Fn(&T) -> u64) -> Vec<(&str, &T)> {
    let mut used: Vec<_> = used
        .iter()
        .map(|(name, used)| (name.as_str(), used))
        .collect();
    used.sort_by_key(|(_, used)| std::cmp::Reverse(total(used)));
    used
}

/// The answer with `--json`.
#[derive(Serialize)]
struct Answer<'a> {
    /// Every day is one in UTC.
    today: String,
    /// The fields of it are missing if ccusage gave no answer.
    #[serde(flatten)]
    kept: Option<KeptAnswer<'a>>,
    /// Whether this device stores its days.
    storing: bool,
    /// `null` if nothing is stored.
    lifetime: Option<LifetimeAnswer>,
}

/// What the agents still keep on this device.
#[derive(Serialize)]
struct KeptAnswer<'a> {
    /// What counted, with its version.
    by: String,
    /// What ccusage could not read or may have counted wrong.
    warnings: &'a [String],
    kept: Tokens,
    #[serde(flatten)]
    sums: SumsAnswer,
}

/// The days that all devices have stored. If this one stores its days, its sessions of today too.
#[derive(Serialize)]
struct LifetimeAnswer {
    /// The last day that is stored.
    stored_until: Option<String>,
    all: Tokens,
    #[serde(flatten)]
    sums: SumsAnswer,
}

#[derive(Serialize)]
struct SumsAnswer {
    /// `null` if nothing was found.
    first_day: Option<String>,
    last_day: Option<String>,
    last_30_days: Tokens,
    used_today: Tokens,
    agents: Vec<AgentAnswer>,
}

#[derive(Serialize)]
struct AgentAnswer {
    /// This and the names of the models can come from another device.
    agent: String,
    #[serde(flatten)]
    tokens: Tokens,
    models: Vec<ModelAnswer>,
}

#[derive(Serialize)]
struct ModelAnswer {
    model: String,
    #[serde(flatten)]
    tokens: Tokens,
}

fn sums_answer(sums: &Sums) -> SumsAnswer {
    let agents = sorted(&sums.agents, |used| used.tokens.total);
    let agents = agents.into_iter().map(|(agent, used)| AgentAnswer {
        agent: clean(agent),
        tokens: used.tokens,
        models: sorted(&used.models, |tokens| tokens.total)
            .into_iter()
            .map(|(model, tokens)| ModelAnswer {
                model: clean(model),
                tokens: *tokens,
            })
            .collect(),
    });
    SumsAnswer {
        first_day: sums.days.map(|(first, _)| first.to_string()),
        last_day: sums.days.map(|(_, last)| last.to_string()),
        last_30_days: sums.recent,
        used_today: sums.today,
        agents: agents.collect(),
    }
}

/// What the agents still keep on this device.
struct Kept {
    sums: Sums,
    by: String,
    warnings: Vec<String>,
}

/// What is stored, of all devices.
struct Lifetime {
    sums: Sums,
    /// `None` if nothing is stored yet.
    until: Option<Date>,
}

/// All that `buddy tokens` has to say.
struct Said {
    today: Date,
    /// `None` if ccusage gave no answer.
    kept: Option<Kept>,
    is_storing: bool,
    /// `None` if nothing is stored, unless this device has looked and found no day that is over.
    lifetime: Option<Lifetime>,
}

/// Asks ccusage, stores the days that are due if the user wants that, and prints what came of it. Otherwise it writes
/// nothing but the answer and the empty settings for ccusage.
///
/// If ccusage gives no answer, what is stored is still worth showing. It fails all the same, so that nobody takes an old
/// total for the one of now.
pub fn run(json: bool) -> io::Result<()> {
    let store = Store::open()?;
    let is_storing = stored::is_on(&store)?;
    let count = ccusage::find(&store).and_then(|ccusage| Ok((ccusage.count()?, ccusage)));
    // After the count, which may take a moment around midnight.
    let today = today(time::now());
    let (count, failure) = match count {
        Ok((count, ccusage)) if is_storing => {
            let result = stored::store_days(&store, &ccusage, &count, today, |_| Ok(()));
            (Some(count), result.err())
        }
        Ok((count, _)) => (Some(count), None),
        Err(e) => (None, Some(e)),
    };
    // The user may have turned it off meanwhile.
    let is_storing = is_storing && stored::is_on(&store)?;
    let mut reader = store.reader();
    reader.poll();
    let until = last_day(reader.logs());
    let has_looked = is_storing && failure.is_none();
    let lifetime = (has_looked || until.is_some()).then(|| {
        let mut days = stored::days(reader.logs());
        // The days that are over come from the logs alone. Here, nobody could tell which sessions other devices have too.
        if let Some(count) = count.as_ref().filter(|_| is_storing) {
            days.extend(count.days.iter().filter(|day| day.date >= today).cloned());
        }
        let sums = Sums::of(&days, today);
        Lifetime { sums, until }
    });
    if lifetime.is_some() {
        store::tell_gaps("tokens", reader.gaps());
    }
    let kept = count.map(|count| {
        let Count {
            version,
            days,
            warnings,
            ..
        } = count;
        Kept {
            sums: Sums::of(&days, today),
            by: format!("ccusage {version}"),
            warnings,
        }
    });
    if kept.is_some() || lifetime.is_some() {
        let said = Said {
            today,
            kept,
            is_storing,
            lifetime,
        };
        say(&if json { said.json()? } else { said.text() })?;
    }
    failure.map_or(Ok(()), Err)
}

impl Said {
    fn json(&self) -> io::Result<String> {
        let kept = self.kept.as_ref().map(|kept| KeptAnswer {
            by: kept.by.clone(),
            warnings: &kept.warnings,
            kept: kept.sums.all,
            sums: sums_answer(&kept.sums),
        });
        let lifetime = self.lifetime.as_ref().map(|lifetime| LifetimeAnswer {
            stored_until: lifetime.until.map(|day| day.to_string()),
            all: lifetime.sums.all,
            sums: sums_answer(&lifetime.sums),
        });
        Ok(serde_json::to_string(&Answer {
            today: self.today.to_string(),
            kept,
            storing: self.is_storing,
            lifetime,
        })?)
    }

    /// One table: that of the lifetime if this device stores its days or if there is no other.
    fn text(&self) -> String {
        let lifetime = self.lifetime.as_ref();
        let mut text = match (&self.kept, lifetime) {
            (kept, Some(lifetime)) if self.is_storing || kept.is_none() => {
                lifetime.text(kept.as_ref().map(|kept| kept.by.as_str()))
            }
            (Some(kept), _) => kept.text(lifetime, self.is_storing),
            (None, _) => String::new(),
        };
        let warnings = self.kept.as_ref().map(|kept| &kept.warnings);
        if let Some(warnings) = warnings.filter(|warnings| !warnings.is_empty()) {
            text += "\n\nSome of it may be missing or wrong. ccusage warns:";
            for warning in warnings {
                text += &format!("\n- {warning}");
            }
        }
        text
    }
}

impl Kept {
    /// `lifetime` is what is stored although this device does not add to it.
    fn text(&self, lifetime: Option<&Lifetime>, is_storing: bool) -> String {
        let by = &self.by;
        let mut text = match self.sums.days {
            Some((first, last)) => format!(
                "Tokens in the sessions that your agents still keep, {first} to {last} (UTC)\n\n{}\nCounted by {by}, \
                 offline. Agents delete old sessions, so this can be less than all you ever used.",
                table(&self.sums)
            ),
            None => {
                format!(
                    "{by} found no tokens in the sessions that your agents keep on this device."
                )
            }
        };
        text += &match lifetime
            .and_then(|lifetime| Some((lifetime.sums.all.total, lifetime.sums.days?)))
        {
            Some((total, (first, last))) => format!(
                "\n\nStored: {} tokens, {first} to {last}. This device stores none, until `buddy tokens on`.",
                short(total)
            ),
            None if is_storing => String::new(),
            None => " `buddy tokens on` stores each day.".into(),
        };
        text
    }
}

impl Lifetime {
    /// `by` is what counted today, if it did.
    fn text(&self, by: Option<&str>) -> String {
        let Some((first, last)) = self.sums.days else {
            return "No tokens are stored yet, and none were found today. A day is stored once it is over, in UTC."
                .into();
        };
        let mut text = format!(
            "Tokens on all your devices, {first} to {last} (UTC)\n\n{}\n",
            table(&self.sums)
        );
        text += &match self.until {
            Some(until) => format!("Stored until {until}."),
            None => "Nothing is stored yet. A day is stored once it is over, in UTC.".into(),
        };
        if let Some(by) = by {
            text += &format!(" Today is that of this device alone. Counted by {by}, offline.");
        }
        text
    }
}

/// The day of this time in UTC, in which ccusage was asked for the days.
fn today(now: u64) -> Date {
    // Only a clock that is thousands of years off is beyond what can be told.
    let now = i64::try_from(now).ok();
    let now = now.and_then(|now| Timestamp::from_millisecond(now).ok());
    now.unwrap_or_default()
        .to_zoned_datetime(TimeZone::UTC)
        .date()
}

/// By agent and model, and the sums of all. Each line ends with a line break.
fn table(sums: &Sums) -> String {
    let mut rows = Vec::new();
    for (agent, used) in sorted(&sums.agents, |used| used.tokens.total) {
        // ccusage knows more agents than Buddy, and a name can come from the settings of the user.
        let name = Agent::from_name(agent).map_or(agent, |known| known.adapter().title);
        rows.push((name.to_owned(), used.tokens));
        for (model, tokens) in sorted(&used.models, |tokens| tokens.total) {
            rows.push((format!("  {model}"), *tokens));
        }
    }
    rows.push((String::new(), Tokens::default()));
    rows.push(("All".into(), sums.all));
    rows.push((format!("Last {RECENT} days"), sums.recent));
    rows.push(("Today".into(), sums.today));

    let names: Vec<_> = rows
        .iter()
        .map(|(name, _)| cut(&clean(name), LONGEST_NAME))
        .collect();
    let width = names.iter().map(|name| name.chars().count()).max();
    let width = width.unwrap_or_default();
    let mut text = format!(
        "{:width$}{:>9}{:>9}{:>12}{:>11}{:>9}\n",
        "", "input", "output", "cache write", "cache read", "total",
    );
    for (name, (_, tokens)) in names.iter().zip(&rows) {
        if name.is_empty() {
            text.push('\n');
            continue;
        }
        let [input, output, write, read, total] = [
            tokens.input,
            tokens.output,
            tokens.cache_write,
            tokens.cache_read,
            tokens.total,
        ]
        .map(short);
        text += &format!("{name:width$}{input:>9}{output:>9}{write:>12}{read:>11}{total:>9}\n");
    }
    if sums.all.other > 0 {
        text += &format!(
            "\n{} tokens in the totals are in none of the other columns, for example those of reasoning.\n",
            short(sums.all.other)
        );
    }
    text
}

/// A number in at most six characters, such as `41.1M`.
fn short(number: u64) -> String {
    const UNITS: [(u64, &str); 4] = [
        (1_000, "K"),
        (1_000_000, "M"),
        (1_000_000_000, "B"),
        (1_000_000_000_000, "T"),
    ];
    if number < 1_000 {
        return number.to_string();
    }
    // In tenths of the unit. The next unit takes over where rounding would make 1000 of one.
    let tenths = |unit: u64| number.saturating_add(unit / 20) / (unit / 10);
    let unit = UNITS.iter().find(|(unit, _)| tenths(*unit) < 10_000);
    let (unit, letter) = unit.unwrap_or(&UNITS[3]);
    let tenths = tenths(*unit);
    format!("{}.{}{letter}", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::super::ccusage::{AgentUse, ModelUse};
    use super::*;

    fn day(date: &str, agent: &str, model: &str, input: u64, other: u64) -> Day {
        let parts = Parts {
            input,
            cache_read: 10 * input,
            ..Parts::default()
        };
        let model = ModelUse {
            model: model.into(),
            parts,
        };
        let used = AgentUse {
            agent: agent.into(),
            parts,
            total: 11 * input + other,
            models: vec![model],
            sessions: BTreeMap::new(),
        };
        Day {
            date: date.parse().unwrap(),
            agents: vec![used],
        }
    }

    fn days() -> Vec<Day> {
        vec![
            day("2026-12-03", "claude", "opus", 1, 0),
            day("2026-12-04", "claude", "opus", 20, 0),
            day("2027-01-02", "claude", "haiku", 300, 0),
            day("2027-01-02", "qwen", "qwen3", 4_000, 60),
            // A clock that was wrong.
            day("2027-01-03", "pi\u{1b}[2J", "a\u{202e}b", 50_000, 0),
        ]
    }

    const TODAY: &str = "2027-01-02";

    #[test]
    fn thirty_days_end_with_today_and_the_order_of_days_makes_no_difference() {
        let today = TODAY.parse().unwrap();
        let sums = Sums::of(&days(), today);
        let inputs = [sums.all, sums.recent, sums.today].map(|tokens| tokens.input);
        assert_eq!(inputs, [54_321, 4_320, 4_300]);
        assert_eq!((sums.all.other, sums.today.other), (60, 60));
        assert_eq!(sums.all.total, 11 * 54_321 + 60);
        let text = |sums: &Sums| table(sums);
        let mut turned = days();
        turned.reverse();
        assert_eq!(text(&Sums::of(&turned, today)), text(&sums));
    }

    #[test]
    fn the_table_fits_into_a_terminal_and_nothing_in_it_controls_that() {
        let mut days = days();
        days.push(day("2027-01-02", "claude", &"long".repeat(20), 999, 0));
        let text = table(&Sums::of(&days, TODAY.parse().unwrap()));
        let table = text.split_once("\n\n60 tokens").unwrap().0;
        assert!(
            table.lines().all(|line| line.chars().count() <= 80),
            "{text}"
        );
        assert!(!text.contains(['\u{1b}', '\u{202e}']), "{text}");
        let names: Vec<_> = table
            .lines()
            .skip(1)
            .map(|line| line.chars().take(LONGEST_NAME).collect::<String>())
            .collect();
        let names: Vec<_> = names.iter().map(|name| name.trim_end()).collect();
        assert_eq!(
            names,
            [
                "pi?[2J",
                "  a?b",
                "Qwen Code",
                "  qwen3",
                "Claude Code",
                "  longlonglonglonglonglonglon…",
                "  haiku",
                "  opus",
                "",
                "All",
                "Last 30 days",
                "Today",
            ]
        );
    }

    #[test]
    fn a_short_number_never_says_a_thousand_of_a_unit() {
        for (number, expected) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1.0K"),
            (1_049, "1.0K"),
            (1_050, "1.1K"),
            (999_949, "999.9K"),
            (999_950, "1.0M"),
            (41_079_709, "41.1M"),
            (999_950_000, "1.0B"),
            (12_345_678_901_234, "12.3T"),
        ] {
            assert_eq!(short(number), expected, "{number}");
        }
        assert!(!short(u64::MAX).is_empty());
    }

    #[test]
    fn a_day_is_one_in_utc() {
        let midnight = 1_798_848_000_000;
        assert_eq!(today(midnight).to_string(), "2027-01-02");
        assert_eq!(today(midnight - 1).to_string(), "2027-01-01");
    }
}
