//! The command `buddy usage`: how much of its limits Claude Code has used, as Claude Code itself tells it.
//!
//! Claude Code gives these numbers to the command of its status line, and only there. `buddy usage --tee` stands in
//! front of that command, notes them and passes everything on. Nothing here asks Anthropic, or reads a token or a file
//! of Claude Code. The note stays on this device.

use std::io::{self, ErrorKind, Read, Write};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::base::stdio::say;
use crate::base::text::ago;
use crate::base::time;
use crate::store::Store;

/// Sessions whose last report is kept, to tell a new one from one that is only repeated.
const SESSIONS: usize = 20;
/// Most characters of a session's ID, far more than Claude Code uses.
const LONGEST_SESSION: usize = 200;

/// How far one limit is used up.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
struct Window {
    used_percentage: f64,
    /// Seconds since the Unix epoch.
    resets_at: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
struct Limits {
    #[serde(skip_serializing_if = "Option::is_none")]
    five_hour: Option<Window>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seven_day: Option<Window>,
}

impl Limits {
    /// Whether this says something that `last` did not. Claude Code leaves a window out once it has reset, which is no
    /// news.
    fn is_news_after(&self, last: &Self) -> bool {
        let is_news = |new: Option<Window>, old| new.is_some() && new != old;
        is_news(self.five_hour, last.five_hour) || is_news(self.seven_day, last.seven_day)
    }

    /// Whether this must be older than `other`: less is used of the same window, or the window is an earlier one.
    fn is_behind(&self, other: &Self) -> bool {
        let is_behind = |own: Option<Window>, other: Option<Window>| {
            own.zip(other).is_some_and(|(own, other)| {
                own.resets_at < other.resets_at
                    || own.resets_at == other.resets_at
                        && own.used_percentage < other.used_percentage
            })
        };
        is_behind(self.five_hour, other.five_hour) || is_behind(self.seven_day, other.seven_day)
    }
}

/// What one session said last.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct Report {
    session: String,
    /// When it said so first, in milliseconds since the Unix epoch.
    at: u64,
    #[serde(flatten)]
    limits: Limits,
}

/// Reads what Claude Code gives its status line. `None` without any limit, as before the first answer of a session or
/// without a subscription.
fn parse(input: &[u8]) -> Option<(String, Limits)> {
    let input: Value = serde_json::from_slice(input).ok()?;
    let session = input["session_id"].as_str()?;
    let window = |name: &str| {
        let window: Window = serde_json::from_value(input["rate_limits"][name].clone()).ok()?;
        (0.0..=1000.0)
            .contains(&window.used_percentage)
            .then_some(window)
    };
    let limits = Limits {
        five_hour: window("five_hour"),
        seven_day: window("seven_day"),
    };
    let is_told = limits != Limits::default() && session.len() <= LONGEST_SESSION;
    is_told.then(|| (session.into(), limits))
}

/// Adds a report, the latest first. `None` if the session only repeats itself: its status line is drawn again and again,
/// also while it is idle, and another session may have said something newer since.
///
/// The first report of a session may be such a repetition too, as when `buddy usage` has just been set up. If its
/// numbers show that, it goes behind the latest.
fn add(mut reports: Vec<Report>, session: String, limits: Limits, now: u64) -> Option<Vec<Report>> {
    let last = reports.iter().position(|r| r.session == session);
    let last = last.map(|at| reports.remove(at));
    let is_old = match last {
        Some(last) if !limits.is_news_after(&last.limits) => return None,
        Some(_) => false,
        None => reports
            .first()
            .is_some_and(|latest| limits.is_behind(&latest.limits)),
    };
    let report = Report {
        session,
        at: now,
        limits,
    };
    reports.insert(usize::from(is_old), report);
    reports.truncate(SESSIONS);
    Some(reports)
}

/// One line, or `None` if nothing is known. A window that has reset since says nothing any more.
fn line(reports: &[Report], now: u64) -> Option<String> {
    let Report { at, limits, .. } = reports.first()?;
    let part = |name: &str, window: Option<Window>| {
        let window = window.filter(|window| window.resets_at.saturating_mul(1000) > now)?;
        Some(format!("{name} {:.0}%", window.used_percentage))
    };
    let parts = [
        part("5 hours", limits.five_hour),
        part("week", limits.seven_day),
    ];
    let parts: Vec<_> = parts.into_iter().flatten().collect();
    let ago = ago(now.saturating_sub(*at));
    (!parts.is_empty()).then(|| format!("Claude usage: {} · {ago}", parts.join(" · ")))
}

/// A damaged file counts as empty, and the next report fills it again.
fn reports(store: &Store) -> io::Result<Vec<Report>> {
    let file = store.usage()?.unwrap_or_default();
    Ok(serde_json::from_slice(&file).unwrap_or_default())
}

/// The line for a view.
pub fn known(store: &Store, now: u64) -> Option<String> {
    line(&reports(store).ok()?, now)
}

/// Prints the line.
pub fn show() -> io::Result<()> {
    let store = Store::open()?;
    let line = line(&reports(&store)?, time::now());
    say(&line.unwrap_or_else(|| {
        "Claude Code has told nothing about its limits. `buddy usage --tee` has to stand in its status line.".into()
    }))
}

/// Passes stdin on to stdout and notes the limits in it. The status line must not suffer, so it gets everything first,
/// whatever it is, and whatever becomes of the note.
pub fn tee() -> io::Result<()> {
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input)?;
    let mut stdout = io::stdout();
    match stdout.write_all(&input).and_then(|()| stdout.flush()) {
        // `buddy line` reads nothing.
        Err(e) if e.kind() != ErrorKind::BrokenPipe => return Err(e),
        _ => {}
    }
    let Some((session, limits)) = parse(&input) else {
        return Ok(());
    };
    let store = Store::open()?;
    match add(reports(&store)?, session, limits, time::now()) {
        // Of two sessions at once, one may be lost. It is noted the next time its status line is drawn.
        Some(reports) => store.set_usage(&serde_json::to_vec(&reports)?),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;
    const HOUR: u64 = 3_600_000;

    fn limits(five: f64, week: f64) -> Limits {
        let window = |used_percentage, hours| {
            let resets_at = (NOW + hours * HOUR) / 1000;
            Some(Window {
                used_percentage,
                resets_at,
            })
        };
        Limits {
            five_hour: window(five, 2),
            seven_day: window(week, 50),
        }
    }

    #[test]
    fn only_the_limits_and_the_session_are_taken_from_the_input() {
        let input = r#"{"session_id":"s","cwd":"/secret","rate_limits":{"five_hour":{"used_percentage":23.5,"resets_at":7},"seven_day":{"used_percentage":41,"resets_at":9},"spend_limit":{"used_percentage":3,"resets_at":9}}}"#;
        let (session, limits) = parse(input.as_bytes()).unwrap();
        let kept = add(Vec::new(), session, limits, 5).unwrap();
        assert_eq!(
            serde_json::to_string(&kept).unwrap(),
            r#"[{"session":"s","at":5,"five_hour":{"used_percentage":23.5,"resets_at":7},"seven_day":{"used_percentage":41.0,"resets_at":9}}]"#
        );
        // Each window may be missing.
        let week = r#"{"session_id":"s","rate_limits":{"seven_day":{"used_percentage":41,"resets_at":9}}}"#;
        assert_eq!(parse(week.as_bytes()).unwrap().1.five_hour, None);
        for nothing in [
            "",
            "no json",
            "[]",
            r#"{"session_id":"s"}"#,
            r#"{"session_id":"s","rate_limits":null}"#,
            r#"{"session_id":"s","rate_limits":{"five_hour":{"used_percentage":"9","resets_at":7}}}"#,
            r#"{"session_id":"s","rate_limits":{"five_hour":{"used_percentage":-9,"resets_at":7}}}"#,
            r#"{"rate_limits":{"five_hour":{"used_percentage":9,"resets_at":7}}}"#,
        ] {
            assert_eq!(parse(nothing.as_bytes()), None, "{nothing}");
        }
    }

    #[test]
    fn an_idle_session_that_repeats_itself_does_not_hide_what_another_said_since() {
        let old = add(Vec::new(), "idle".into(), limits(20.0, 40.0), NOW).unwrap();
        let both = add(old, "busy".into(), limits(30.0, 41.0), NOW + 1).unwrap();
        assert_eq!(
            add(both.clone(), "idle".into(), limits(20.0, 40.0), NOW + 2),
            None
        );
        // Its window is over, so it is left out. Still nothing new.
        let mut week = limits(20.0, 40.0);
        week.five_hour = None;
        assert_eq!(add(both.clone(), "idle".into(), week, NOW + 2), None);
        // Once it goes on, it counts, also if the numbers are lower, as after a limit was reset early.
        let next = add(both, "idle".into(), limits(1.0, 2.0), NOW + 3).unwrap();
        assert_eq!(next[0].limits, limits(1.0, 2.0));
        assert_eq!(next.len(), 2);

        let mut many = next;
        for session in 0..30 {
            many = add(many, session.to_string(), limits(3.0, 4.0), NOW).unwrap();
        }
        assert_eq!((many.len(), many[0].session.as_str()), (SESSIONS, "29"));
    }

    #[test]
    fn the_first_report_of_a_session_does_not_hide_a_newer_one() {
        let latest = |limits, session: &str| {
            let old = add(Vec::new(), "busy".into(), self::limits(30.0, 41.0), NOW).unwrap();
            add(old, session.into(), limits, NOW + 1).unwrap()
        };
        let sessions = |reports: Vec<Report>| reports.into_iter().map(|r| r.session);
        // Less of the same window, or an earlier window.
        let mut earlier = limits(90.0, 41.0);
        earlier.five_hour.as_mut().unwrap().resets_at -= 1;
        for idle in [limits(20.0, 41.0), limits(30.0, 40.0), earlier] {
            assert!(sessions(latest(idle, "idle")).eq(["busy", "idle"]));
        }
        // From then on, what it says anew counts.
        let both = latest(limits(20.0, 41.0), "idle");
        let next = add(both, "idle".into(), limits(31.0, 41.0), NOW + 2).unwrap();
        assert!(sessions(next).eq(["idle", "busy"]));

        // A new window starts low, and one that is missing says nothing.
        let mut new = limits(1.0, 41.0);
        new.five_hour.as_mut().unwrap().resets_at += 1;
        let mut week = limits(20.0, 42.0);
        week.five_hour = None;
        for newer in [new, week, limits(30.0, 41.0)] {
            assert!(sessions(latest(newer, "next")).eq(["next", "busy"]));
        }
    }

    #[test]
    fn the_line_says_how_old_it_is_and_leaves_out_what_has_reset() {
        let reports = add(Vec::new(), "s".into(), limits(23.5, 41.2), NOW).unwrap();
        let line = |now| line(&reports, now);
        assert_eq!(
            line(NOW).unwrap(),
            "Claude usage: 5 hours 24% · week 41% · just now"
        );
        assert_eq!(
            line(NOW + HOUR).unwrap(),
            "Claude usage: 5 hours 24% · week 41% · 1h ago"
        );
        assert_eq!(
            line(NOW + 3 * HOUR).unwrap(),
            "Claude usage: week 41% · 3h ago"
        );
        assert_eq!(line(NOW + 50 * HOUR), None);
        assert_eq!(super::line(&[], NOW), None);
    }
}
