//! Remembers which other devices sent a log that no longer begins with the events this device had seen.
//!
//! `sync` finds that out when a log arrives and takes it in all the same. The record tells the user what
//! happened. It holds nothing back, changes no total and no exit code, and never leaves the device.

use std::io;

use serde::{Deserialize, Serialize};

use crate::events::{DAY, clean, days_ago};
use crate::store::Store;

/// How long `buddy status` names a finding in its text. With `--json`, it always does.
const SHOWN: u64 = 30 * DAY;
/// Most findings that are kept, of one device and of all together. The oldest go first.
const MOST_OF_ONE: usize = 20;
const MOST: usize = 200;
/// Longest name that is kept, in characters. Buddy allows no longer one, but the name comes from the log.
const LONGEST_NAME: usize = 32;

/// How the events that this device had seen differ in the new log. Only what each says for the first time
/// counts, as for every reader.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rewrite {
    /// Events that are not there any more.
    pub gone: usize,
    /// Events that say something else.
    pub changed: usize,
    /// Events that would have to move to be in their old order again.
    pub moved: usize,
    /// New events that are not after all the old ones, but among them.
    pub inserted: usize,
}

impl Rewrite {
    /// For example `2 events gone, 1 moved`.
    fn text(self) -> String {
        let counts = [
            (self.gone, "gone"),
            (self.changed, "changed"),
            (self.moved, "moved"),
            (self.inserted, "inserted"),
        ];
        let mut text = String::new();
        for (count, what) in counts.into_iter().filter(|(count, _)| *count > 0) {
            text += &match (text.is_empty(), count) {
                (true, 1) => format!("1 event {what}"),
                (true, _) => format!("{count} events {what}"),
                (false, _) => format!(", {count} {what}"),
            };
        }
        text
    }
}

/// One log that was rewritten, once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finding {
    /// The ID of the device that the log belongs to.
    device: String,
    /// What it was called in the new log, as written there. Empty if that gives no name.
    name: String,
    /// By the clock of this device, in milliseconds since the Unix epoch.
    noticed_at: u64,
    #[serde(flatten)]
    rewrite: Rewrite,
}

impl Finding {
    pub fn new(device: &str, name: &str, rewrite: Rewrite, now: u64) -> Self {
        Self {
            device: device.into(),
            name: name.trim().chars().take(LONGEST_NAME).collect(),
            noticed_at: now,
            rewrite,
        }
    }

    /// The name of the device, or else its ID. Both can come from another device.
    fn shown_name(&self) -> String {
        clean(match self.name.as_str() {
            "" => &self.device,
            name => name,
        })
    }
}

/// All findings on record, the oldest first, with names that can be shown. A damaged record counts as none,
/// and the next finding replaces it.
pub fn findings(store: &Store) -> Vec<Finding> {
    let mut findings = load(store);
    for finding in &mut findings {
        finding.name = finding.shown_name();
        finding.device = clean(&finding.device);
    }
    findings
}

fn load(store: &Store) -> Vec<Finding> {
    let text = store.rewritten_logs().ok().flatten();
    text.and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

/// Adds a finding to the record. The caller holds the lock from `lock_sync`.
pub fn note(store: &Store, finding: Finding) -> io::Result<()> {
    let findings = with(load(store), finding);
    store.set_rewritten_logs(&serde_json::to_vec(&findings)?)
}

/// A log that is rewritten again and again must not push out what was found about the others.
fn with(mut findings: Vec<Finding>, finding: Finding) -> Vec<Finding> {
    let is_same = |other: &Finding| other.device == finding.device;
    if findings.iter().filter(|other| is_same(other)).count() >= MOST_OF_ONE
        && let Some(oldest) = findings.iter().position(is_same)
    {
        findings.remove(oldest);
    }
    findings.push(finding);
    let excess = findings.len().saturating_sub(MOST);
    findings.drain(..excess);
    findings
}

/// What `buddy status` says about the findings of the last 30 days: a line for each device with the latest of
/// them, and what to do. Empty if there are none.
pub fn text(findings: &[Finding], now: u64) -> String {
    // A clock that was set back makes a finding look new, never old.
    let age = |finding: &Finding| now.saturating_sub(finding.noticed_at);
    let recent: Vec<_> = findings.iter().filter(|f| age(f) < SHOWN).collect();
    let mut lines = String::new();
    for (i, finding) in recent.iter().enumerate() {
        let is_same = |other: &&&Finding| other.device == finding.device;
        if recent[i + 1..].iter().any(|other| is_same(&other)) {
            continue;
        }
        let times = match recent[..=i].iter().filter(is_same).count() {
            1 => String::new(),
            count => format!("{count} times, last "),
        };
        lines += &format!(
            "\nThe log of {} no longer begins with the events this device had seen, noticed {times}{}: {}",
            finding.shown_name(),
            days_ago(age(finding)),
            finding.rewrite.text()
        );
    }
    if !lines.is_empty() {
        lines += "\nIf you did not do that yourself, update Buddy on that device and check who can write to the \
                  sync repository.";
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn finding(device: &str, name: &str, at: u64) -> Finding {
        let rewrite = Rewrite {
            gone: 1,
            ..Rewrite::default()
        };
        Finding::new(device, name, rewrite, at)
    }

    #[test]
    fn a_finding_leaves_the_text_after_30_days() {
        let text = |age| text(&[finding("a", "laptop", NOW - age)], NOW);
        let said = "\nThe log of laptop no longer begins with the events this device had seen, noticed 3 days \
                    ago: 1 event gone\nIf you did not do that yourself, ";
        assert!(text(3 * DAY).starts_with(said), "{}", text(3 * DAY));
        assert!(text(30 * DAY - 1).contains("noticed 29 days ago"));
        assert_eq!(text(30 * DAY), "");
        // The clock was set back since.
        let early = super::text(&[finding("a", "laptop", NOW + DAY)], NOW);
        assert!(early.contains("noticed just now"), "{early}");
        assert_eq!(super::text(&[], NOW), "");
    }

    #[test]
    fn each_device_has_one_line_with_the_latest_finding() {
        let findings = [
            finding("a", "old", NOW - 40 * DAY),
            finding("a", "laptop", NOW - 9 * DAY),
            // Devices may share a name.
            finding("b", "laptop", NOW - 2 * DAY),
            finding("a", "desk", NOW - DAY),
            finding("c", " \u{202e}\n", NOW),
            finding("d", "", NOW),
        ];
        let text = text(&findings, NOW);
        let lines: Vec<_> = text.lines().skip(1).collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert!(
            lines[0].starts_with("The log of laptop ")
                && lines[0].contains(", noticed 2 days ago:")
        );
        assert!(
            lines[1].starts_with("The log of desk ")
                && lines[1].contains(" 2 times, last 1 day ago:")
        );
        assert!(lines[2].starts_with("The log of ? "), "{text}");
        assert!(lines[3].starts_with("The log of d "), "{text}");
    }

    #[test]
    fn the_counts_that_are_zero_are_left_out() {
        let text = |gone, changed, moved, inserted| {
            let rewrite = Rewrite {
                gone,
                changed,
                moved,
                inserted,
            };
            rewrite.text()
        };
        assert_eq!(text(1, 0, 2, 0), "1 event gone, 2 moved");
        assert_eq!(text(0, 2, 0, 1), "2 events changed, 1 inserted");
    }

    #[test]
    fn the_record_stays_small_and_no_device_pushes_out_the_others() {
        let mut findings = with(Vec::new(), finding("quiet", "", 0));
        for at in 1..=100 {
            findings = with(findings, finding("loud", "", at));
        }
        assert_eq!(findings.len(), 1 + MOST_OF_ONE);
        assert_eq!(findings[0].device, "quiet");
        assert_eq!(findings[1].noticed_at, 81);
        for n in 0..2 * MOST {
            findings = with(findings, finding(&n.to_string(), "", 200));
        }
        assert_eq!(findings.len(), MOST);
        // A name is no way around that either.
        assert_eq!(finding("a", &"x".repeat(1000), 0).name.len(), LONGEST_NAME);
    }
}
