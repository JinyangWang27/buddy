//! The record of the last syncs: how they went, and what the other side was seen to hold of this device.

use std::io;

use serde::{Deserialize, Serialize};

use crate::base::text::ago;
use crate::git;
use crate::store::Store;
use crate::witness::Rewrite;

use super::checksum::{Hash, Hashes, PRINTS, Print, Seen};
use super::reason::{HeldBack, Kind};
use super::{Incoming, Setup};

/// Why this device's log would not be sent, as far as the record of the last syncs tells. Asks nobody else, so
/// what happened there since does not count. Every command that tells or decides something by that asks here, so
/// that no two of them disagree.
pub fn held_back(store: &Store) -> Option<HeldBack> {
    if !store.has_sync_setup() {
        return None;
    }
    held_back_by(&Status::load(store), store)
}

pub(super) fn held_back_by(status: &Status, store: &Store) -> Option<HeldBack> {
    let Some(own) = store.known_device() else {
        // Its log may be whole, but nobody can tell which one it is.
        return status.knows_any().then_some(HeldBack::unknown(None));
    };
    let log = store.read_log(&own);
    match log {
        Ok(log) => status.held_back(&log, &own),
        // That it cannot be read is told elsewhere.
        Err(_) => (status.is_held_back || status.is_replacing)
            .then_some(HeldBack::unknown(status.is_copy_own())),
    }
}

/// How the last syncs went. It stays on the device and never holds the address.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Status {
    /// When the last attempt ended, or when it began if it still runs. In milliseconds since the Unix
    /// epoch, like `success`.
    pub(super) attempt: Option<u64>,
    pub(super) success: Option<u64>,
    /// Attempts that failed since the last one that worked, or since the user last asked for one.
    pub(super) failures: u32,
    /// When the last of them failed.
    pub(super) failed: Option<u64>,
    /// Why it did, in one line.
    pub(super) error: Option<String>,
    /// A hash of the address that all this is about, without a login. With another one in `sync.json`, nothing here counts, so
    /// setting up another repository is one step. Missing in the record of an earlier version, like `device`.
    pub(super) address: Option<u64>,
    /// The ID of the device that everything below down to `sending` is about. Missing in the record of an
    /// earlier version, which is taken for one of the device that reads it, as that version did.
    pub(super) device: Option<String>,
    /// The last comparison found that this device's log does not begin with the copy, so it was not sent.
    pub(super) is_held_back: bool,
    /// What it found. An earlier version keeps only that it held something back.
    pub(super) held: Option<Held>,
    /// How many lines with events of this device the other side was last seen to hold. Only an earlier version
    /// reads that. Its own record has nothing else, and there a line that is gone can also be a repeated one.
    pub(super) sent: u64,
    /// What the other side was last seen to hold of this device. That is known after a send, and after every
    /// comparison. No event ever leaves the log, so one that does not begin with these was changed or has lost
    /// some, also if no sync has noticed yet. Another address starts without a record.
    pub(super) seen: Option<Seen>,
    /// What was about to be sent when nobody could tell yet whether it arrived.
    pub(super) on_its_way: Option<Seen>,
    /// Whether that was to take the place of a copy that is not in this log, or that nobody could read. Until the
    /// next comparison, nobody knows what the other side holds then.
    pub(super) is_replacing: bool,
    /// How `seen`, `on_its_way` and the log in `held` were worked out, as in `PRINTS`.
    pub(super) prints: u32,
    /// The mark of the copy that `seen` is about. One with the same mark need not be read for that again.
    pub(super) seen_in: Option<String>,
    /// The mark of the last copy that this device sent or went on from, if the transport has marks. It stays when
    /// another one was held against this log, because that may be somebody else's.
    pub(super) mark: Option<String>,
    /// The mark of a copy that was about to be sent when nobody could tell yet whether it arrived.
    pub(super) sending: Option<String>,
    /// The devices whose logs were not taken in when they last had their turn, because of a fault on this one,
    /// and what that is. This does not depend on whether the rest of that attempt worked.
    pub(super) kept_out: Vec<(String, String)>,
}

/// What a comparison found, and in which log. Once the one here is another, the numbers say nothing. That goes for
/// one that only grew too, because somebody may have put back what was missing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Held {
    #[serde(flatten)]
    difference: Rewrite,
    is_copy_own: Option<bool>,
    #[serde(default)]
    kind: Kind,
    log: Option<Print>,
}

impl Status {
    /// A damaged record counts as none, and the next attempt replaces it. What it says about the log of another
    /// ID than this device has now is left out, and all that it says about another address. Without any ID it stays, because then that is what to tell.
    pub(super) fn load(store: &Store) -> Self {
        let text = store.sync_status().ok().flatten();
        let mut status: Self = text
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        if status.prints != PRINTS {
            // What is left says as much as the record of an earlier version, and whose copy it was.
            (status.seen, status.seen_in, status.on_its_way) = (None, None, None);
            status.address = None;
            status.held = status.held.map(|held| Held { log: None, ..held });
        }
        if let Ok(Setup::Git { url }) = Setup::load(store) {
            let mut hash = Hash::new();
            hash.add_text(&git::without_login(&url));
            if status.address.is_some_and(|address| address != hash.0) {
                status = Self::default();
            }
            status.address = Some(hash.0);
        }
        if let Some(own) = store.known_device() {
            status.belong_to(&own);
        }
        status
    }

    /// Forgets the log and the copy of another device. An ID can be written anew or come from a backup, and
    /// advice about one log must never be followed with another.
    pub(super) fn belong_to(&mut self, own: &str) {
        if self.device.as_deref().is_some_and(|device| device != own) {
            (self.is_held_back, self.held) = (false, None);
            (self.sent, self.seen, self.on_its_way) = (0, None, None);
            (self.mark, self.sending, self.seen_in) = (None, None, None);
            self.is_replacing = false;
        }
        self.device = Some(own.into());
    }

    pub(super) fn save(&self, store: &Store) -> io::Result<()> {
        let status = Self {
            prints: PRINTS,
            ..self.clone()
        };
        store.set_sync_status(&serde_json::to_vec(&status)?)
    }

    /// Forgets how the syncs went, and keeps what they found out about this device's log.
    pub(super) fn without_attempts(self) -> Self {
        Self {
            attempt: None,
            success: None,
            failures: 0,
            failed: None,
            error: None,
            kept_out: Vec::new(),
            ..self
        }
    }

    /// Whether a copy with this mark is this device's own. About the one that was compared last, nothing has become
    /// known since, also if a send in its place failed.
    pub(super) fn whose(&self, mark: Option<&String>) -> Option<bool> {
        match self.held {
            Some(held) if mark.is_some() && self.seen_in.as_ref() == mark => held.is_copy_own,
            _ => self.knows(mark),
        }
    }

    /// Whether a copy with this mark is one that this device compared or sent. `None` if one of them has none.
    fn knows(&self, mark: Option<&String>) -> Option<bool> {
        let (mark, known) = (mark?, [&self.mark, &self.sending]);
        let mut known = known.into_iter().flatten().peekable();
        known.peek()?;
        Some(known.any(|known| known == mark))
    }

    fn is_copy_own(&self) -> Option<bool> {
        self.held.and_then(|held| held.is_copy_own)
    }

    /// Whether the other side may hold anything of this device.
    fn knows_any(&self) -> bool {
        let seen = self.seen.is_some_and(|seen| seen.lines.count > 0);
        self.is_held_back || self.sent > 0 || seen || self.on_its_way.is_some() || self.is_replacing
    }

    /// What the next comparison would find with this log, if the other side is as it was last seen. It says no
    /// more than is certain.
    fn held_back(&self, log: &[u8], own: &str) -> Option<HeldBack> {
        let Hashes { lines, events } = Hashes::of(log, own, false);
        // `keep` may have replaced what was there, and nobody knows whether it did.
        if self.is_replacing {
            return Some(HeldBack::unknown(None));
        }
        let unknown = HeldBack::unknown(self.is_copy_own());
        let Some(seen) = self.seen else {
            // The record of an earlier version. An edit does not show in it, nor whose log it is about, nor
            // whether the lines that are gone only repeated an event.
            let is_shorter = (lines.len() as u64) < self.sent;
            return (self.is_held_back || is_shorter).then_some(unknown);
        };
        // It may have arrived, and then this log would lack or change some of it.
        let is_sent_here = self.on_its_way.is_none_or(|sent| sent.lines.begins(&lines));
        // This is what `extends` asks for, so nothing else counts then. A new line can still change which one
        // stands for an event, if readers do not understand the first.
        if seen.lines.begins(&lines) {
            return (!is_sent_here).then_some(unknown);
        }
        if let Some(held) = self.held
            && held.log == Some(Print::of(&lines))
        {
            return Some(HeldBack {
                difference: held.difference,
                is_copy_own: held.is_copy_own,
                kind: held.kind,
            });
        }
        let kind = match seen.events.begins(&events) {
            true if is_sent_here => Kind::Repeats,
            false if (events.len() as u64) < seen.events.count => Kind::Lacks,
            _ => Kind::Unknown,
        };
        Some(HeldBack { kind, ..unknown })
    }

    /// Remembers why `log` was not sent.
    pub(super) fn hold(&mut self, why: HeldBack, log: &[u8], own: &str) {
        self.is_held_back = true;
        self.held = Some(Held {
            difference: why.difference,
            is_copy_own: why.is_copy_own,
            kind: why.kind,
            log: Some(Seen::of(log, own).lines),
        });
    }

    /// Remembers that a restore made this log go on from the copy.
    pub(super) fn took_over(&mut self, copy: &[u8], mark: Option<String>, own: &str) {
        (self.is_held_back, self.held) = (false, None);
        self.look_at(copy, mark.as_ref(), own);
        self.mark = mark;
        // One that never arrived, or the restore would not have found another.
        self.sending = None;
    }

    /// Remembers what a copy holds that the other side has now. One with a known mark is the one from before.
    pub(super) fn look_at(&mut self, copy: &[u8], mark: Option<&String>, own: &str) {
        match self.seen {
            Some(seen) if mark.is_some() && self.seen_in.as_ref() == mark => {
                self.saw(seen, mark.cloned());
            }
            _ => self.saw(Seen::of_copy(copy, own), mark.cloned()),
        }
    }

    /// Remembers what the other side holds. Then nothing is on its way any more.
    pub(super) fn saw(&mut self, seen: Seen, mark: Option<String>) {
        self.sent = seen.lines.count;
        (self.seen, self.seen_in, self.on_its_way) = (Some(seen), mark, None);
        self.is_replacing = false;
    }

    /// Remembers what a fault on this device kept out. What was known of a device stays only until its next
    /// turn is over, or until the other side no longer holds its log.
    pub(super) fn keep_out(&mut self, incoming: &Incoming) {
        let is_pending = |device: &String| match &incoming.pending {
            Some(pending) => pending.contains(device),
            None => true,
        };
        self.kept_out.retain(|(device, _)| is_pending(device));
        let faults = incoming.refused.iter().filter(|(_, r)| r.is_here);
        self.kept_out
            .extend(faults.map(|(device, r)| (device.clone(), r.reason.clone())));
    }
}

impl Status {
    /// `why` is what holds the log back as it is now.
    pub(super) fn text(
        &self,
        address: &str,
        own: Option<&str>,
        why: Option<HeldBack>,
        now: u64,
    ) -> String {
        let since = |at: u64| ago(now.saturating_sub(at));
        let mut text = format!("Sync is set up with {address}.\n");
        text += &match self.success {
            Some(at) => format!("It last worked {}.", since(at)),
            None => "It has not worked yet.".into(),
        };
        if let (Some(at), Some(error)) = (self.failed, &self.error) {
            text += &format!("\nThe latest attempt failed {}: {error}", since(at));
        }
        text += &match why {
            Some(why) if !self.is_held_back => {
                format!("\nThis device's log needs attention: {}.", why.text(own))
            }
            None if !self.is_held_back => String::new(),
            Some(why) => format!("\nThis device's log was not sent: {}.", why.text(own)),
            None => "\nThis device's log was not sent, but it changed since, and nothing speaks against the next \
                     sync."
                .into(),
        };
        for (device, reason) in &self.kept_out {
            text += &format!("\nThe log of {device} was skipped: {reason}");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::super::difference::{extends, rewritten};
    use super::super::lines::outgoing_copy;
    use super::super::tests::{OTHER, event, line};
    use super::*;

    /// Every short log against every short copy, right after a comparison with it and after one of another log.
    #[test]
    fn a_checksum_never_says_more_than_a_comparison_would() {
        let readable = event("1");
        let nameless = readable.replace("\"device_label\":\"desk\",", "");
        let lines = [
            line(OTHER, "1"),
            readable.clone(),
            readable.replace("working", "finished"),
            nameless,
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
        assert_eq!(logs.len(), 1 + 5 + 25 + 125);
        let sent = |log: &String| outgoing_copy(log.as_bytes(), OTHER, "desk").unwrap();
        let logs: Vec<_> = logs.iter().map(|log| (log.as_bytes(), sent(log))).collect();
        for (there, _) in &logs {
            let compare = |log: &[u8]| {
                let is_held = !extends(log, there, OTHER);
                is_held.then(|| {
                    let difference = rewritten(log, there, OTHER);
                    HeldBack {
                        difference: difference.unwrap_or_default(),
                        is_copy_own: None,
                        kind: Kind::of(difference),
                    }
                })
            };
            let mut before = Status::default();
            before.look_at(there, None, OTHER);
            for (log, sent) in &logs {
                let truth = compare(sent);
                let place = || {
                    let [log, there] = [log, there].map(|log| String::from_utf8_lossy(log));
                    format!("{log}\nagainst\n{there}")
                };
                let mut after = before.clone();
                if let Some(why) = truth {
                    after.hold(why, sent, OTHER);
                }
                assert_eq!(after.held_back(log, OTHER), truth, "{}", place());
                // Then `before` is what was found out about another log.
                let said = before.held_back(log, OTHER);
                assert_eq!(said.is_some(), truth.is_some(), "{}", place());
                if let (Some(said), Some(truth)) = (said, truth) {
                    let is_true = match said.kind {
                        Kind::Lacks => truth.difference.gone > 0,
                        Kind::Unknown => true,
                        kind => kind == truth.kind,
                    };
                    assert!(is_true, "{said:?}, but {truth:?}: {}", place());
                    assert_eq!(said.difference, Rewrite::default());
                }
                before = after;
                if truth.is_none() {
                    (before.is_held_back, before.held) = (false, None);
                }
            }
        }
    }
}
