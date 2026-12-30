//! Tells between two syncs whether a log still begins with what the other side was last seen to hold, without keeping a
//! copy of that.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::difference::Counted;
use super::lines::{Fields, Name, is_sent_understood, is_understood, lines_of, value};

/// The way in which `Print` is worked out. Another one makes all that are on record useless, so it needs another
/// number here.
pub(super) const PRINTS: u32 = 1;

/// Like 64-bit FNV-1a, but with eight bytes at a time, because a status reads the whole log. The hash of the
/// standard library may change with every build. Nobody can do harm by finding another log with the same number:
/// the next sync compares the logs themselves.
pub(super) struct Hash(pub(super) u64);

impl Hash {
    pub(super) const fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            let mixed = (self.0 ^ u64::from_le_bytes(word)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            // A product alone never carries its high bits down.
            self.0 = mixed ^ (mixed >> 32);
        }
    }

    /// Where a text ends must count too.
    pub(super) fn add_text(&mut self, text: &str) {
        self.add(&(text.len() as u64).to_le_bytes());
        self.add(text.as_bytes());
    }

    /// The same for all that `value` takes for the same.
    fn add_value(&mut self, raw: &RawValue) {
        let written = raw.get();
        let inner = written.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
        // Most texts need no memory of their own.
        if let Some(text) = inner.filter(|text| !text.contains('\\')) {
            self.add(b"t");
            return self.add_text(text);
        }
        match value(raw) {
            Ok(text) => {
                self.add(b"t");
                self.add_text(&text);
            }
            Err(written) => {
                self.add(b"r");
                self.add_text(&written);
            }
        }
    }

    /// Of what `content` returns.
    fn of_content(fields: &Fields) -> u64 {
        let mut hash = Self::new();
        for (Name(name), raw) in fields.iter().filter(|(name, _)| name.0 != "device_label") {
            hash.add_text(name);
            hash.add_value(raw);
        }
        hash.0
    }
}

/// How many things of a log there are and what they say, in their order. It tells whether another log begins with
/// the same ones, without keeping them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Print {
    pub(super) count: u64,
    digest: u64,
}

impl Print {
    pub(super) fn of(hashes: &[u64]) -> Self {
        let mut all = Hash::new();
        for hash in hashes {
            all.add(&hash.to_le_bytes());
        }
        Self {
            count: hashes.len() as u64,
            digest: all.0,
        }
    }

    pub(super) fn begins(self, hashes: &[u64]) -> bool {
        let count = usize::try_from(self.count).unwrap_or(usize::MAX);
        hashes.get(..count).is_some_and(|h| Self::of(h) == self)
    }
}

/// A hash for each thing that a log or a copy holds of a device, as it is compared: line by line by `extends`, and
/// by `rewritten` with the one line that counts for each event. Damaged lines and those of others are none.
pub(super) struct Hashes {
    pub(super) lines: Vec<u64>,
    pub(super) events: Vec<u64>,
}

impl Hashes {
    /// Every sync and every status may need them, so each line is parsed once and not kept. `is_copy` is whether
    /// `log` comes from the other side, where anybody may have written it.
    pub(super) fn of(log: &[u8], own: &str, is_copy: bool) -> Self {
        // Of the log here, what counts is what would be sent of a line.
        let is_understood =
            |line: &[u8]| is_understood(line) || !is_copy && is_sent_understood(line, own);
        let (mut lines, mut events) = (Vec::new(), HashMap::new());
        for (place, (line, fields)) in lines_of(log, own).enumerate() {
            let hash = Hash::of_content(&fields);
            lines.push(hash);
            let key = fields.get("id").map(|id| {
                let mut hash = Hash::new();
                hash.add_value(id);
                hash.0
            });
            match events.entry(key.ok_or(hash)) {
                Entry::Vacant(entry) => {
                    entry.insert(Counted::first(place, line));
                }
                Entry::Occupied(mut entry) => entry.get_mut().meet(place, line, is_understood),
            }
        }
        let mut places: Vec<_> = events.into_values().map(|event| event.place).collect();
        places.sort_unstable();
        let mut events: Vec<_> = places.iter().map(|&place| lines[place]).collect();
        if is_copy {
            let mut lines = lines_of(log, own).map(|(line, _)| line).enumerate();
            for (event, &place) in events.iter_mut().zip(&places) {
                let line = lines.find(|&(other, _)| other == place);
                let is_as_sent = |(_, line)| is_understood(line) == is_sent_understood(line, own);
                // `rewritten` finds that this one has changed, although it says the same.
                if !line.is_some_and(is_as_sent) {
                    *event = !*event;
                }
            }
        }
        Self { lines, events }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Seen {
    pub(super) lines: Print,
    pub(super) events: Print,
}

impl Seen {
    pub(super) fn of(log: &[u8], own: &str) -> Self {
        Self::from(&Hashes::of(log, own, false))
    }

    pub(super) fn of_copy(copy: &[u8], own: &str) -> Self {
        Self::from(&Hashes::of(copy, own, true))
    }

    fn from(Hashes { lines, events }: &Hashes) -> Self {
        Self {
            lines: Print::of(lines),
            events: Print::of(events),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{OTHER, event};
    use super::*;

    /// `sync-status.json` holds such numbers from earlier runs. If this test needs others, `PRINTS` must be raised, or
    /// the ones on record are taken for those of another log.
    #[test]
    fn the_checksums_on_record_stay_the_same() {
        assert_eq!(PRINTS, 1);
        // Texts with and without an escape, another value, more than eight bytes, and a name that does not count.
        let line = event("1").replace("\"v\":1", r#""v":1,"x":[1, 2.50],"y":"\u0061bcdefghijk""#);
        let seen = Seen::of((line + &event("2")).as_bytes(), OTHER);
        let print = Print {
            count: 2,
            digest: 439_122_113_832_755_666,
        };
        assert_eq!((seen.lines, seen.events), (print, print));
    }
}
