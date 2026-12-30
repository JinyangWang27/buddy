//! How two logs of one device differ, as readers see them.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::witness::Rewrite;

use super::lines::{Content, Fields, content, is_understood, key, lines_of};

/// Whether a log begins with everything that a copy holds of this device, line by line. The name of the
/// device does not count, because every copy carries the current one.
pub(super) fn extends(log: &[u8], copy: &[u8], own: &str) -> bool {
    if log.starts_with(copy) {
        return true;
    }
    let mut lines = lines_of(log, own).map(|(_, fields)| content(&fields));
    lines_of(copy, own).all(|(_, fields)| lines.next() == Some(content(&fields)))
}

/// What happened to the events of an `old` log in a `new` one: another device's when it arrives, or this
/// device's own beside the copy that the other side holds. `None` if the new one begins with all of them, or if
/// it only repeats IDs in lines that no reader counts. Whoever can write to the other side chooses both logs. So
/// each line is parsed only a few times, whatever the others hold, and beyond that nothing takes longer than
/// sorting them.
pub(super) fn rewritten(new: &[u8], old: &[u8], device: &str) -> Option<Rewrite> {
    let mut lines = lines_of(new, device);
    if new.starts_with(old)
        || lines_of(old, device).all(|line| lines.next().is_some_and(|now| is_same(line, now)))
    {
        return None;
    }
    let ((new, _), (old, is_whole)) = (counted(new, device), counted(old, device));
    let mut in_order: Vec<_> = old.iter().collect();
    in_order.sort_unstable_by_key(|(_, counted)| counted.place);
    let parsed = |line| lines_of(line, device).next();
    let (mut rewrite, mut known) = (Rewrite::default(), 0);
    // The places of the old events in the new log. `run[n]` is the first place at which n + 1 of them can end
    // that are in their old order. So its length is how many can stay where they are.
    let mut run: Vec<usize> = Vec::new();
    // Where the last of the old events is now, also if it moved there.
    let mut end = 0;
    for (key, before) in in_order {
        let Some(now) = new.get(key) else {
            rewrite.gone += 1;
            continue;
        };
        known += 1;
        let both = parsed(before.line).zip(parsed(now.line));
        rewrite.changed += usize::from(!both.is_some_and(|(before, now)| is_same(before, now)));
        let place = now.place;
        end = end.max(place);
        let at = run.partition_point(|&last| last < place);
        match run.get_mut(at) {
            Some(last) => *last = place,
            None => run.push(place),
        }
    }
    rewrite.moved = known - run.len();
    // Only events of that device ever arrive. If the old log holds anything else, it was damaged here, and what
    // seems to be new may have been in that place.
    if is_whole {
        let is_inserted =
            |(key, now): &(&Content, &Counted)| now.place < end && !old.contains_key(*key);
        rewrite.inserted = new.iter().filter(is_inserted).count();
    }
    (rewrite != Rewrite::default()).then_some(rewrite)
}

/// Whether two lines are the same to every reader, apart from the name of the device. `extends` need not ask
/// whether they are understood: all that this device sends has one name in each line and no field twice.
pub(super) fn is_same((old, before): (&[u8], Fields), (new, now): (&[u8], Fields)) -> bool {
    old == new || content(&before) == content(&now) && is_understood(old) == is_understood(new)
}

/// The line that counts for an event.
pub(super) struct Counted<'a> {
    pub(super) place: usize,
    line: &'a [u8],
    /// Whether it is understood, once that had to be known. A long line must not be parsed again for each one
    /// that has the same ID.
    is_understood: Option<bool>,
}

impl<'a> Counted<'a> {
    pub(super) fn first(place: usize, line: &'a [u8]) -> Self {
        Self {
            place,
            line,
            is_understood: None,
        }
    }

    /// Another line with the same ID. Readers count the first that they understand. If they understand none, it
    /// is the first, because a newer Buddy may.
    pub(super) fn meet(
        &mut self,
        place: usize,
        line: &'a [u8],
        is_understood: impl Fn(&[u8]) -> bool,
    ) {
        let text = self.line;
        let is_settled = *self
            .is_understood
            .get_or_insert_with(|| is_understood(text));
        if !is_settled && is_understood(line) {
            *self = Self {
                place,
                line,
                is_understood: Some(true),
            };
        }
    }
}

/// The line that counts for each event of a log, and whether the log holds nothing else than lines of that
/// device.
fn counted<'a>(log: &'a [u8], device: &'a str) -> (HashMap<Content, Counted<'a>>, bool) {
    let (mut events, mut read) = (HashMap::new(), 0);
    for (place, (line, fields)) in lines_of(log, device).enumerate() {
        read += line.len();
        match events.entry(key(&fields)) {
            Entry::Vacant(entry) => {
                entry.insert(Counted::first(place, line));
            }
            Entry::Occupied(mut entry) => entry.get_mut().meet(place, line, is_understood),
        }
    }
    (events, read == log.len())
}

#[cfg(test)]
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use serde_json::json;

    use crate::events::Event;

    use super::super::checksum::Seen;
    use super::super::merge::Merge;
    use super::super::tests::{OTHER, event, line, merged};
    use super::*;

    #[test]
    fn a_log_extends_a_copy_only_if_it_begins_with_all_of_its_events() {
        let [one, two, three] = ["1", "2", "3"].map(|id| line(OTHER, id));
        let renamed = |text: &str| text.replace("old-host.local", "desk");
        let edited = two.replace("}", ",\"at\":7}");
        for (copy, log, expected) in [
            ("".into(), "".into(), true),
            ("".into(), one.clone(), true),
            (one.clone(), one.clone(), true),
            (renamed(&one), format!("{one}{two}"), true),
            // Nothing of these is an event of this device.
            (format!("nonsense\n{}", line("x", "9")), one.clone(), true),
            (one.clone(), "".into(), false),
            (format!("{one}{two}"), one.clone(), false),
            (format!("{one}{two}"), format!("{one}{three}"), false),
            (
                format!("{one}{two}"),
                format!("{one}{edited}{three}"),
                false,
            ),
            (format!("{one}{two}"), format!("{two}{one}"), false),
            // It may still be on its way to the disk.
            (
                format!("{one}{two}"),
                format!("{one}{}", two.trim_end()),
                false,
            ),
        ] {
            let extended = extends(log.as_bytes(), copy.as_bytes(), OTHER);
            assert_eq!(extended, expected, "{copy} {log}");
            // Afterwards it always does, and once is enough.
            let whole = merged(&copy, &log);
            assert!(extends(whole.as_bytes(), copy.as_bytes(), OTHER));
            assert_eq!(merged(&copy, &whole), whole);
        }
        let (copy, log) = (format!("{one}{two}"), format!("{edited}garbage\n{three}"));
        assert_eq!(merged(&copy, &log), format!("{one}{two}{three}"));
        let mut merge = Merge::new(copy.as_bytes(), OTHER);
        merge.keep(log.as_bytes());
        assert_eq!(
            (merge.missing.len(), merge.changed.len(), merge.kept),
            (1, 1, 1)
        );
    }

    #[test]
    fn only_a_log_that_changed_its_past_counts_as_rewritten() {
        let lines = ["a", "b", "c", "d", "new"].map(|id| line(OTHER, id));
        let [a, b, c, d, new] = lines.each_ref().map(String::as_str);
        let edited = b.replace("}", ",\"at\":7}");
        let no_id =
            |text: &str| line(OTHER, "x").replace("\"id\":\"x\"", &format!("\"at\":{text}"));
        let (one, two) = (no_id("1"), no_id("2"));
        let found = |old: &[&str], new: &[&str]| {
            let [old, new] = [old, new].map(<[_]>::concat);
            rewritten(new.as_bytes(), old.as_bytes(), OTHER)
                .map(|r| (r.gone, r.changed, r.moved, r.inserted))
        };
        let (edited, one, two) = (edited.as_str(), one.as_str(), two.as_str());
        let renamed = |text: &str| text.replace("old-host.local", "desk");
        for (old, new) in [
            (&[][..], &[a][..]),
            (&[a, b], &[a, b]),
            (&[a, b], &[a, b, new]),
            (&[a, b], &[&renamed(a), &renamed(b), new]),
            // Lines that are there twice, once more or once less.
            (&[a, b, a], &[a, b, a, new]),
            (&[a, a, b], &[a, b, new]),
            (&[a, b], &[a, a, b]),
            // The old copy was damaged or cut off here.
            (&[a, "garbage\n", c], &[a, b, c, new]),
            (&[a, &b[..9], "\n", c], &[a, b, c]),
            (&[a, &b[..9]], &[a, b, c]),
            (&["garbage"], &[a]),
        ] {
            assert_eq!(found(old, new), None, "{old:?} {new:?}");
        }
        for (old, new, expected) in [
            (&[a, b, c][..], &[a, c][..], (1, 0, 0, 0)),
            (&[a, b], &[a], (1, 0, 0, 0)),
            // What comes after the rest is no part of the past.
            (&[a, b], &[a, new], (1, 0, 0, 0)),
            (&[a, b], &[new], (2, 0, 0, 0)),
            (&[a, b], &[a, edited, new], (0, 1, 0, 0)),
            (&[a, b, c, d], &[d, a, b, c, new], (0, 0, 1, 0)),
            (&[a, b, c, d], &[b, c, d, new, a], (0, 0, 1, 1)),
            (&[a, b], &[b, new, a], (0, 0, 1, 1)),
            (&[a, b], &[b, a, new], (0, 0, 1, 0)),
            (&[a, b, c], &[c, b, a], (0, 0, 2, 0)),
            (&[a, b], &[a, new, b], (0, 0, 0, 1)),
            (&[a, b], &[new, a, b], (0, 0, 0, 1)),
            (&[a, b, c, d], &[edited, a, new, d], (1, 1, 1, 1)),
            // A new name in every line is no change, also if something else is.
            (&[a, b, c], &[&renamed(a), &renamed(c)], (1, 0, 0, 0)),
            // Readers count the first of two with the same ID.
            (&[a, b], &[a, edited, b], (0, 1, 0, 0)),
            // Without an ID, an event is what it says.
            (&[one, two], &[one, a], (1, 0, 0, 0)),
            // Damage here hides only what may have been in its place.
            (&[a, "garbage\n", c], &[edited, c], (1, 0, 0, 0)),
        ] {
            assert_eq!(found(old, new), Some(expected), "{old:?} {new:?}");
        }
    }

    #[test]
    fn of_events_with_the_same_id_the_first_that_readers_understand_is_compared() {
        let event = |id: &str, v: u32, project: &str| {
            json!({
                "v": v, "id": id, "device": OTHER, "device_label": "desk", "at": 1, "host": "claude",
                "session": "s", "project": project, "kind": "working",
            })
            .to_string()
                + "\n"
        };
        let (valid, edited) = (event("1", 1, "web"), event("1", 1, "api"));
        let (newer, newer_edited) = (event("1", 9, "web"), event("1", 9, "api"));
        let next = event("2", 1, "web");
        for line in [&valid, &edited, &next] {
            assert!(Event::parse(line.as_bytes()).is_some());
        }
        assert!(Event::parse(newer.as_bytes()).is_none());
        let found = |old: &[&str], new: &[&str]| {
            let [old, new] = [old, new].map(<[_]>::concat);
            // The comparison before a send minds every line, so no such log gets past it.
            assert!(!extends(new.as_bytes(), old.as_bytes(), OTHER));
            rewritten(new.as_bytes(), old.as_bytes(), OTHER)
                .map(|r| (r.gone, r.changed, r.moved, r.inserted))
        };
        let [valid, edited, newer, newer_edited, next] =
            [&valid, &edited, &newer, &newer_edited, &next].map(String::as_str);
        for (old, new, expected) in [
            // Without the valid one, or with another, readers see something else.
            (
                &[newer, valid, next][..],
                &[newer, next][..],
                Some((0, 1, 0, 0)),
            ),
            (
                &[newer, valid, next],
                &[newer, edited, next],
                Some((0, 1, 0, 0)),
            ),
            (
                &[newer, valid, next],
                &[newer, next, valid],
                Some((0, 0, 1, 0)),
            ),
            (&[valid, newer, next], &[newer, next], Some((0, 1, 0, 0))),
            (
                &[valid, newer, next],
                &[edited, newer, next],
                Some((0, 1, 0, 0)),
            ),
            // They never saw the other one.
            (&[newer, valid, next], &[valid, next], None),
            (&[valid, newer, next], &[valid, next], None),
            (&[valid, newer, next], &[valid, newer_edited, next], None),
            // A newer Buddy may understand what stands alone.
            (&[newer, next], &[newer_edited, next], Some((0, 1, 0, 0))),
            (&[newer, next], &[next], Some((1, 0, 0, 0))),
        ] {
            assert_eq!(found(old, new), expected, "{old:?} {new:?}");
        }
    }

    #[test]
    fn a_line_that_readers_stop_or_begin_to_understand_has_changed() {
        let (whole, next) = (event("1"), event("2"));
        let label = r#""device_label":"desk""#;
        let kind = r#""kind":"working""#;
        let renamed = whole.replace("desk", "laptop");
        let found = rewritten(renamed.as_bytes(), whole.as_bytes(), OTHER);
        assert_eq!(found, None);
        for hidden in [
            whole.replace(&format!("{label},"), ""),
            whole.replace(label, r#""device_label":7"#),
            whole.replace(label, &format!("{label},{label}")),
            whole.replace(r#""at":1"#, r#""at":1,"at":1"#),
            whole.replace(kind, &format!(r#""kind":"ended",{kind}"#)),
        ] {
            assert!(is_understood(whole.as_bytes()) && !is_understood(hidden.as_bytes()));
            let [whole, hidden] = [&whole, &hidden].map(|line| format!("{line}{next}"));
            let changed = Rewrite {
                changed: 1,
                ..Rewrite::default()
            };
            for (old, new) in [(&whole, &hidden), (&hidden, &whole)] {
                let found = rewritten(new.as_bytes(), old.as_bytes(), OTHER);
                assert_eq!(found, Some(changed), "{old}{new}");
            }
        }
    }

    #[test]
    fn no_log_makes_the_comparison_take_long() {
        const SIZE: usize = 1024 * 1024;
        let fill = |line: &dyn Fn(usize) -> String| {
            let mut log = String::new();
            for n in 0.. {
                if log.len() >= SIZE {
                    break;
                }
                log += &line(n);
            }
            log
        };
        let with = |id: &str, more: &str| format!("{{\"device\":\"{OTHER}\",\"id\":{id}{more}}}\n");
        let without = |more: &str| format!("{{\"device\":\"{OTHER}\"{more}}}\n");
        let numbers = "1,".repeat(SIZE / 2);
        // Only at its end does it turn out that no reader understands the large one.
        let small = fill(&|_| with("\"1\"", ""));
        let newer = event("1").replace("\"v\":1", &format!("\"v\":9,\"x\":[{numbers}1]"));
        assert!(newer.len() > SIZE && !is_understood(newer.as_bytes()));
        let fields = fill(&|n| format!(",\"{n}\":1"));
        let (open, close) = ("[".repeat(SIZE / 2), "]".repeat(SIZE / 2));
        let logs = [
            format!("{newer}{small}"),
            format!("{small}{newer}"),
            format!("{newer}{}", fill(&|_| event("1"))),
            fill(&|n| event(&n.to_string())),
            fill(&|n| event(&(usize::MAX - n).to_string())),
            // Without an ID, each is known by all it says.
            fill(&|n| without(&format!(",\"x\":{n}"))),
            with("1", &fields),
            without(&fields),
            with("1", &format!(",\"x\":[{numbers}1]")),
            with("1", &format!(",\"x\":{open}{close}")),
            with(&format!("\"{}\"", "\\n".repeat(SIZE / 2)), ""),
            "\n".repeat(SIZE),
        ];
        let first = event("first");
        for (n, log) in logs.into_iter().enumerate() {
            let (done, is_done) = std::sync::mpsc::channel();
            let first = first.clone();
            // One that takes hours must fail and not hang.
            thread::spawn(move || {
                for (old, new) in [
                    (format!("{first}{log}"), &log),
                    (format!("{log}{first}"), &log),
                ] {
                    let start = Instant::now();
                    let found = rewritten(new.as_bytes(), old.as_bytes(), OTHER);
                    let _ = Seen::of(old.as_bytes(), OTHER);
                    let _ = done.send((found, start.elapsed()));
                }
            });
            for _ in 0..2 {
                let (found, time) = is_done
                    .recv_timeout(Duration::from_secs(60))
                    .unwrap_or_else(|_| panic!("log {n} takes too long"));
                assert_eq!(found.map(|rewrite| rewrite.gone), Some(1), "log {n}");
                println!("TIMING {n} {time:?}");
            }
        }
    }
}
