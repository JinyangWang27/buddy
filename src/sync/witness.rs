//! Remembers which other devices sent a log that no longer begins with the events this device had seen.
//!
//! `sync` finds that out when a log arrives and takes it in all the same. The record tells the user what
//! happened. It holds nothing back, changes no total and no exit code, and never leaves the device.

use std::cmp::Reverse;
use std::io;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::base::names::is_canonical_id;
use crate::base::text::{clean, days_ago};
use crate::base::time::DAY;
use crate::store::Store;

/// How long `buddy status` names a finding in its text. With `--json`, it always does.
const SHOWN: u64 = 30 * DAY;
/// Most findings that are kept, of one device and of all together.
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// The ID of the device that the log belongs to.
    device: String,
    /// What it was called in the new log, as written there. Empty if that gives no name.
    #[serde(default)]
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

    /// A clock that was set back makes it look new, never old.
    fn age(&self, now: u64) -> u64 {
        now.saturating_sub(self.noticed_at)
    }

    /// Whether it says which log was rewritten and how. Anybody may have edited the record.
    fn is_valid(&self) -> bool {
        is_canonical_id(&self.device) && self.rewrite != Rewrite::default()
    }

    /// The name of the device, or else its ID. The name comes from another device.
    fn shown_name(&self) -> String {
        clean(match self.name.as_str() {
            "" => &self.device,
            name => name,
        })
    }
}

/// All findings on record, the oldest first, with names that can be shown. None if it cannot be read.
pub fn findings(store: &Store) -> Vec<Finding> {
    let mut findings = load(store).unwrap_or_default();
    for finding in &mut findings {
        finding.name = finding.shown_name();
    }
    findings
}

/// Fails if there is a record that cannot be read. What is damaged in it is left out, and nothing else.
fn load(store: &Store) -> io::Result<Vec<Finding>> {
    let text = store.rewritten_logs()?.unwrap_or_default();
    let entries: Vec<Value> = serde_json::from_slice(&text).unwrap_or_default();
    let findings = entries.into_iter().map(serde_json::from_value::<Finding>);
    Ok(findings.flatten().filter(Finding::is_valid).collect())
}

/// Adds a finding to the record, unless there is one that cannot be read. The caller holds the lock from
/// `lock_sync`.
pub fn note(store: &Store, finding: Finding) -> io::Result<()> {
    let findings = with(load(store)?, finding);
    store.set_rewritten_logs(&serde_json::to_vec(&findings)?)
}

/// Adds a finding and keeps the limits. Of a device that has too many, its oldest goes. Of all together, the
/// oldest of the device that has the most goes. So the noise of some devices never costs another one its last
/// finding, as long as no more than `MOST` devices have any.
fn with(mut findings: Vec<Finding>, finding: Finding) -> Vec<Finding> {
    findings.push(finding);
    loop {
        let count = |device: &str| findings.iter().filter(|f| f.device == device).count();
        // The first is the oldest.
        let most = (0..findings.len())
            .map(|i| (count(&findings[i].device), Reverse(i)))
            .max();
        match most {
            Some((count, Reverse(oldest))) if count > MOST_OF_ONE || findings.len() > MOST => {
                findings.remove(oldest);
            }
            _ => return findings,
        }
    }
}

/// The findings that are still named in a text.
fn recent(findings: &[Finding], now: u64) -> Vec<&Finding> {
    let is_recent = |finding: &&Finding| finding.age(now) < SHOWN;
    findings.iter().filter(is_recent).collect()
}

/// What `buddy sync status` says if `buddy status` names a finding.
pub fn hint(findings: &[Finding], now: u64) -> Option<&'static str> {
    let text = "The log of at least one other device was rewritten, see `buddy status`.";
    (!recent(findings, now).is_empty()).then_some(text)
}

/// The likely causes, and what not to do. The device itself may suggest the restore.
const ADVICE: &str = "\
Likely causes: you ran `buddy sync keep` on that device, or deleted its branch, the repository went back or you set up an older one, or \
somebody wrote the branch by hand.
If you did not want this, do not run `buddy sync restore` on that device, even if Buddy suggests it there: its \
own log would take over the changes. If its own log is right, run `buddy sync keep` there.";

/// What `buddy status` says about the findings of the last 30 days: a line for each device with the latest of
/// them, and what to do. Empty if there are none.
pub fn text(findings: &[Finding], now: u64) -> String {
    let recent = recent(findings, now);
    let mut lines = String::new();
    for (i, finding) in recent.iter().enumerate() {
        let is_same = |other: &&&Finding| other.device == finding.device;
        if recent[i + 1..].iter().any(|other| is_same(&other)) {
            continue;
        }
        let (times, others) = match recent[..=i].iter().filter(is_same).count() {
            1 => (String::new(), ""),
            count => (
                format!("{count} times, last "),
                " (all are in `buddy status --json`)",
            ),
        };
        lines += &format!(
            "\nThe log of {} no longer begins with the events this device had seen, noticed {times}{}: {}{others}",
            finding.shown_name(),
            days_ago(finding.age(now)),
            finding.rewrite.text()
        );
    }
    if !lines.is_empty() {
        lines += "\n";
        lines += ADVICE;
    }
    lines
}

#[cfg(test)]
mod tests {
    use serde_json::json;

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
                    ago: 1 event gone\nLikely causes: ";
        assert!(text(3 * DAY).starts_with(said), "{}", text(3 * DAY));
        assert!(text(30 * DAY - 1).contains("noticed 29 days ago"));
        assert_eq!(text(30 * DAY), "");
        for (age, is_hinted) in [(30 * DAY - 1, true), (30 * DAY, false)] {
            let hint = hint(&[finding("a", "laptop", NOW - age)], NOW);
            assert_eq!(hint.is_some(), is_hinted);
        }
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
        assert_eq!(lines.len(), 4 + ADVICE.lines().count(), "{text}");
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
        // Fifty made-up devices, each again and again.
        for n in 0..4 * MOST {
            findings = with(findings, finding(&format!("made-up {}", n % 50), "", 200));
        }
        assert_eq!(findings.len(), MOST);
        assert_eq!(findings[0].device, "quiet");
        // Without any that has more than one, the oldest goes.
        for n in 0..2 * MOST {
            findings = with(findings, finding(&n.to_string(), "", 300));
        }
        assert_eq!(findings.len(), MOST);
        assert_eq!(findings[0].device, MOST.to_string());
        // A name is no way around that either.
        assert_eq!(finding("a", &"x".repeat(1000), 0).name.len(), LONGEST_NAME);
    }

    #[test]
    fn only_what_is_damaged_in_the_record_is_left_out() {
        const DEVICE: &str = "00000000-0000-4000-8000-00000000000b";
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().into());
        let good =
            |at: i64| json!({"device": DEVICE, "name": "laptop", "noticed_at": at, "gone": 1});
        let with = |field: &str, value: Value| {
            let mut entry = good(9);
            entry[field] = value;
            entry
        };
        let record = json!([
            good(1),
            good(-1),
            7,
            {"noticed_at": 9},
            {"noticed_at": 9, "gone": 1},
            {"device": DEVICE, "gone": 1},
            with("gone", json!(0)),
            with("changed", json!("many")),
            // An ID is shown as it is, so it has to be one.
            with("device", json!("")),
            with("device", json!("lap\u{1b}[2Jtop")),
            with("later", json!("unknown")),
            good(2),
        ]);
        store
            .set_rewritten_logs(record.to_string().as_bytes())
            .unwrap();
        let times = || -> Vec<_> { findings(&store).iter().map(|f| f.noticed_at).collect() };
        assert_eq!(times(), [1, 9, 2]);
        note(&store, finding(DEVICE, "", 3)).unwrap();
        assert_eq!(times(), [1, 9, 2, 3]);
        assert_eq!(findings(&store)[3].name, DEVICE);
    }
}
