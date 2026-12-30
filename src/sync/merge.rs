//! Puts this device's log together from the other side's copy and what only this device has, for a restore.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;

use crate::witness::Rewrite;

use super::difference::rewritten;
use super::lines::{
    Content, content, is_sent_understood, is_understood, key, lines_of, outgoing_copy,
};

/// Who understands what a restored log says about an event so far.
#[derive(Clone, Copy, PartialEq)]
enum Read {
    Nobody,
    /// Only those who get it from here, because a line is mended when it is sent.
    Others,
    Everybody,
}

/// Puts this device's log together after a loss. Everything the copy holds comes first and as it is there, so
/// that the result extends the copy. The events that the copy does not know follow in their order.
pub(super) struct Merge<'a> {
    own: &'a str,
    /// What the copy says about each event, and who understands that.
    copy: HashMap<Content, (Content, Read)>,
    /// The events of the copy that did not turn up in the log. They come back.
    pub(super) missing: HashSet<Content>,
    /// Those of which the log had a line that readers understand.
    understood: HashSet<Content>,
    /// Those that read as in the copy again. As in `counted`, the first line that readers understand tells, or
    /// else the first.
    pub(super) changed: HashSet<Content>,
    /// How many only this device had.
    pub(super) kept: usize,
}

impl<'a> Merge<'a> {
    pub(super) fn new(copy: &[u8], own: &'a str) -> Self {
        let mut events = HashMap::new();
        for (line, fields) in lines_of(copy, own) {
            // It gets into the log as it would be sent.
            let read = match is_sent_understood(line, own) {
                true => Read::Everybody,
                false => Read::Nobody,
            };
            // Of several with the same ID, readers count the first that they understand.
            match events.entry(key(&fields)) {
                Entry::Vacant(entry) => {
                    entry.insert((content(&fields), read));
                }
                Entry::Occupied(mut entry) if entry.get().1 == Read::Nobody => {
                    if read == Read::Everybody {
                        entry.insert((content(&fields), read));
                    }
                }
                Entry::Occupied(_) => {}
            }
        }
        Self {
            own,
            missing: events.keys().cloned().collect(),
            copy: events,
            understood: HashSet::new(),
            changed: HashSet::new(),
            kept: 0,
        }
    }

    /// What the copy lacks of a piece of the log.
    pub(super) fn keep(&mut self, log: &[u8]) -> Vec<u8> {
        let mut kept = Vec::new();
        for (line, fields) in lines_of(log, self.own) {
            let key = key(&fields);
            let Some((event, read)) = self.copy.get_mut(&key) else {
                self.kept += 1;
                kept.extend_from_slice(line);
                continue;
            };
            let is_first = self.missing.remove(&key);
            let now = match is_understood(line) {
                true => Read::Everybody,
                false if is_sent_understood(line, self.own) => Read::Others,
                false => Read::Nobody,
            };
            if *read != Read::Everybody && now != Read::Nobody && now != *read {
                // Some readers skip all that is there of it so far, so this one counts for them.
                self.kept += usize::from(*read == Read::Nobody);
                kept.extend_from_slice(line);
                if *read == Read::Nobody {
                    *event = content(&fields);
                }
                *read = now;
                self.changed.remove(&key);
                self.understood.insert(key);
                continue;
            }
            let is_same = *event == content(&fields) && (*read != Read::Everybody || now == *read);
            let is_first_understood = now == Read::Everybody && self.understood.insert(key.clone());
            if is_first && !is_same {
                self.changed.insert(key);
            } else if is_first_understood && is_same {
                self.changed.remove(&key);
            }
        }
        kept
    }

    /// What was done, once the log is replaced.
    pub(super) fn text(&self, backup: Option<&Path>) -> String {
        let events = |n: usize| format!("{n} event{}", if n == 1 { "" } else { "s" });
        let mut text = format!(
            "This device's log holds everything again that the repository has. {} came back, {} changed \
             back, and {} that only this device had come after them.",
            events(self.missing.len()),
            self.changed.len(),
            self.kept
        );
        if let Some(backup) = backup {
            text += &format!("\nThe log from before is in {}.", backup.display());
        }
        text
    }
}

/// How a log differs from what a restore makes of it, as far as anybody can tell who reads it here or gets it from
/// here. Zero if only lines that repeat an event make the difference. The lines of the copy are mended when they
/// get into the log, and then another one than before can be the one that counts.
pub(super) fn restored(log: &[u8], copy: &[u8], own: &str) -> io::Result<Rewrite> {
    let (sent, mut whole) = (
        outgoing_copy(log, own, "-")?,
        outgoing_copy(copy, own, "-")?,
    );
    let mut difference = rewritten(&sent, &whole, own).unwrap_or_default();
    whole.extend(Merge::new(copy, own).keep(log));
    let counts: Vec<u8> = lines_of(log, own)
        .filter(|(line, _)| is_understood(line))
        .flat_map(|(line, _)| line)
        .copied()
        .collect();
    // What comes back takes its old place, so that is no difference.
    if let Some(here) = rewritten(&whole, &counts, own) {
        difference.changed = difference.changed.max(here.changed + here.gone);
        difference.moved = difference.moved.max(here.moved);
    }
    Ok(difference)
}

#[cfg(test)]
mod tests {
    use serde_json::value::to_raw_value;

    use super::super::checksum::Seen;
    use super::super::difference::extends;
    use super::super::lines::value;
    use super::super::settle;
    use super::super::tests::{OTHER, event, line, merged};
    use super::*;

    #[test]
    fn a_restore_loses_no_event_that_readers_understand() {
        let (good, two) = (event("1"), event("2"));
        // A newer Buddy may have written it, and this one cannot say.
        let newer = good.replace("\"v\":1", "\"v\":9");
        assert!(!is_sent_understood(newer.as_bytes(), OTHER));
        let copy = format!("{newer}{two}");
        for log in [good.clone(), format!("{good}{good}{two}")] {
            assert_eq!(merged(&copy, &log), format!("{copy}{good}"));
        }
        // The copy has one itself, after the other.
        let copy = format!("{newer}{good}");
        assert_eq!(merged(&copy, &good), copy);
        let edited = good.replace("working", "finished");
        let mut merge = Merge::new(copy.as_bytes(), OTHER);
        assert!(merge.keep(edited.as_bytes()).is_empty());
        assert_eq!(
            (merge.missing.len(), merge.changed.len(), merge.kept),
            (0, 1, 0)
        );

        // It says the same here, but readers skip it.
        let nameless = good.replace("\"device_label\":\"desk\",", "");
        let twice = good.replace("\"at\":1", "\"at\":1,\"at\":1");
        for damaged in [nameless, twice] {
            let is_damaged =
                |log: &str, copy: &str| settle::is_damaged(log.as_bytes(), copy.as_bytes(), OTHER);
            assert!(extends(damaged.as_bytes(), good.as_bytes(), OTHER));
            assert!(is_damaged(&damaged, &good) && !is_damaged(&good, &damaged));
            assert_eq!(
                merged(&good, &format!("{damaged}{two}")),
                format!("{good}{two}")
            );
            let mut merge = Merge::new(good.as_bytes(), OTHER);
            merge.keep(damaged.as_bytes());
            assert_eq!((merge.missing.len(), merge.changed.len()), (0, 1));
        }
        // Readers count the first line that they understand, also if it is in a later piece of the log.
        let nameless = good.replace("\"device_label\":\"desk\",", "");
        for (pieces, changed) in [
            ([&nameless, &good], 0),
            ([&nameless, &edited], 1),
            ([&edited, &good], 1),
            ([&good, &edited], 0),
            ([&good, &nameless], 0),
        ] {
            let mut merge = Merge::new(good.as_bytes(), OTHER);
            for piece in pieces {
                assert!(merge.keep(piece.as_bytes()).is_empty());
            }
            assert_eq!(merge.changed.len(), changed, "{pieces:?}");
            let mut merge = Merge::new(good.as_bytes(), OTHER);
            merge.keep(pieces.map(String::as_str).concat().as_bytes());
            assert_eq!(merge.changed.len(), changed, "{pieces:?}");
        }
        // One that is kept is not changed back too.
        let mut merge = Merge::new(newer.as_bytes(), OTHER);
        merge.keep(format!("{}{good}", newer.replace("working", "finished")).as_bytes());
        assert_eq!((merge.changed.len(), merge.kept), (0, 1));
        // Neither side can say what this one is, so there is nothing to mend.
        assert!(!settle::is_damaged(
            newer.as_bytes(),
            newer.as_bytes(),
            OTHER
        ));
    }

    #[test]
    fn a_text_counts_for_what_it_says_and_not_for_its_spelling() {
        let copy = line(OTHER, "abc");
        let spelled = copy.replace("abc", "\\u0061bc").replace(":", ": ");
        assert_ne!(spelled, copy);
        // Readers see the same event.
        assert_eq!(value(&to_raw_value("abc").unwrap()), Ok("abc".into()));
        assert!(extends(spelled.as_bytes(), copy.as_bytes(), OTHER));
        assert!(extends(copy.as_bytes(), spelled.as_bytes(), OTHER));
        let more = line(OTHER, "more");
        // It is one event, and the copy wins.
        let log = format!("{more}{spelled}");
        assert_eq!(merged(&copy, &log), format!("{copy}{more}"));
        let mut merge = Merge::new(copy.as_bytes(), OTHER);
        merge.keep(log.as_bytes());
        assert_eq!(
            (merge.missing.len(), merge.changed.len(), merge.kept),
            (0, 0, 1)
        );
        let seen = |log: &str| Seen::of(log.as_bytes(), OTHER);
        assert_eq!(seen(&spelled), seen(&copy));
        // A text is never a number.
        let number = copy.replace("\"abc\"", "7");
        let text = copy.replace("abc", "7");
        assert!(!extends(number.as_bytes(), text.as_bytes(), OTHER));
        assert_ne!(seen(&number), seen(&text));
    }

    #[test]
    fn an_event_that_is_there_twice_confuses_neither_the_comparison_nor_the_way_back() {
        let [one, two, three] = ["1", "2", "3"].map(|id| line(OTHER, id));
        let twice = format!("{one}{two}{one}");
        let extends = |log: &str, copy: &str| extends(log.as_bytes(), copy.as_bytes(), OTHER);
        // As the log grows, each copy that was sent stays its beginning.
        assert!(extends(&twice, &format!("{one}{two}")));
        assert!(extends(&twice, &twice));
        assert!(extends(&format!("{twice}{three}"), &twice));
        // A log that has it once lacks a line. The way back brings it, and nothing a second time.
        let once = format!("{one}{two}{three}");
        assert!(!extends(&once, &twice));
        assert_eq!(merged(&twice, &once), format!("{twice}{three}"));
        assert_eq!(merged(&once, &twice), once);
        assert_eq!(
            merged(&one, &format!("{one}{two}{two}")),
            format!("{one}{two}{two}")
        );
    }

    /// What a reader shows of a log: of each event, the first line that can be read.
    fn shown(log: &[u8]) -> Vec<(Content, Content)> {
        let mut shown: Vec<(Content, Content)> = Vec::new();
        for (line, fields) in lines_of(log, OTHER) {
            let id = key(&fields);
            if is_understood(line) && !shown.iter().any(|(other, _)| *other == id) {
                shown.push((id, content(&fields)));
            }
        }
        shown
    }

    /// Whether everything that `old` shows is in `new` as it was, and in the same order.
    fn stays(old: &[u8], new: &[u8]) -> bool {
        let old = shown(old);
        let mut new = shown(new);
        new.retain(|(id, _)| old.iter().any(|(other, _)| other == id));
        old == new
    }

    #[test]
    fn whatever_readers_lose_by_a_restore_or_a_keep_is_counted_before() {
        let good = event("1");
        let nameless = good.replace("\"device_label\":\"desk\",", "");
        let lines = [
            line(OTHER, "1"),
            good.replace("\"v\":1", "\"v\":9"),
            good.clone(),
            good.replace("working", "finished"),
            nameless.clone(),
            nameless.replace("working", "finished"),
            event("2"),
        ];
        let mut logs = vec![String::new()];
        for start in 0.. {
            let Some(log) = logs.get(start).filter(|log| log.lines().count() < 3) else {
                break;
            };
            let longer = lines.each_ref().map(|line| format!("{log}{line}"));
            logs.extend(longer);
        }
        assert_eq!(logs.len(), 1 + 7 + 49 + 343);
        let is_harmless = |found: Rewrite| (found.changed, found.moved) == (0, 0);
        for here in &logs {
            let sent = outgoing_copy(here.as_bytes(), OTHER, "desk").unwrap();
            // More than four lines find nothing more, and take minutes.
            let room = 4 - here.lines().count();
            for there in logs.iter().filter(|log| log.lines().count() <= room) {
                let place = || format!("{here}\nagainst\n{there}");
                let mut whole = outgoing_copy(there.as_bytes(), OTHER, "desk").unwrap();
                whole.extend(Merge::new(there.as_bytes(), OTHER).keep(here.as_bytes()));
                let found = restored(here.as_bytes(), there.as_bytes(), OTHER).unwrap();
                let is_same = stays(here.as_bytes(), &whole);
                assert!(is_same || !is_harmless(found), "{found:?}: {}", place());
                // What can be read here is never lost, only changed.
                let all = shown(&whole);
                for (id, _) in shown(here.as_bytes()) {
                    assert!(all.iter().any(|(other, _)| *other == id), "{}", place());
                }
                // The other devices have the copy as it is, and get the log as it is sent.
                let found = rewritten(&sent, there.as_bytes(), OTHER).unwrap_or_default();
                let is_same = stays(there.as_bytes(), &sent);
                assert!(
                    is_same || found.gone > 0 || !is_harmless(found),
                    "{found:?}: {}",
                    place()
                );
            }
        }
        // What only cannot be read here any more comes back without a question.
        let found = restored(nameless.as_bytes(), good.as_bytes(), OTHER).unwrap();
        assert_eq!(found, Rewrite::default());
        // The first line of the copy counts once it is mended.
        let edited = good.replace("working", "finished");
        let copy = format!("{nameless}{edited}");
        assert_eq!(rewritten(edited.as_bytes(), copy.as_bytes(), OTHER), None);
        let found = restored(edited.as_bytes(), copy.as_bytes(), OTHER).unwrap();
        assert_eq!(found.changed, 1);
    }
}
