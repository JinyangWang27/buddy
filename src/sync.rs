//! Exchanges event logs with the user's other devices.
//!
//! A transport only moves copies. What leaves this device and what is taken in is decided here, once
//! for every transport. So is when it happens by itself: hooks, opened bottles, a hatch and
//! what changes about the Buddy send, views receive.

mod settle;
mod setup;

use std::borrow::{Borrow, Cow};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};

use crate::background::{self, cancelled_by_signals, leave_terminal};
use crate::events::{Event, ago};
use crate::git::{self, Git};
use crate::names::is_canonical_id;
use crate::stdio::say;
use crate::store::{self, Store};
use crate::transport::{LARGEST_LOG, Refusal, Transport};
use crate::witness::{self, Finding, Rewrite};

pub use settle::{Consent, keep, restore};
pub use setup::set_up;

/// Most other devices whose logs are taken in.
const MOST_DEVICES: usize = 64;

#[derive(Debug, PartialEq)]
enum Outgoing {
    Sent,
    Unchanged,
    /// This device has not recorded anything.
    Empty,
    /// The log here does not begin with what the other side holds of it. That stays there.
    HeldBack(HeldBack),
}

/// What came of the logs of the other devices.
#[derive(Debug, Default, PartialEq)]
struct Incoming {
    /// Devices whose logs arrived, and how many of these logs were new or different.
    received: usize,
    changed: usize,
    /// Devices whose logs were refused, and why.
    refused: Vec<(String, Refusal)>,
    /// The devices whose turn is not over. `None` until it is known whose logs the other side holds.
    pending: Option<Vec<String>>,
}

/// Why this device's log is not sent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldBack {
    /// How the log here differs from the copy. All zero if that is not known, or if only lines that are there
    /// twice make the difference.
    pub difference: Rewrite,
    /// Whether the copy is still the one that this device had its log compared with or sent last. `None` if
    /// nothing tells, for example because the last sync was that of an earlier version.
    pub is_copy_own: Option<bool>,
    pub kind: Kind,
}

/// What is known about a log that does not begin with the copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Events are missing here, and nothing says that anything else differs.
    Lacks,
    /// The two disagree about an event that both should know. A log that only lost some never does.
    Differs,
    /// The log here has every event of the copy as it is there, and the two only differ in lines that repeat an
    /// event. No reader counts those, so nothing is lost on either side.
    Repeats,
    /// Only a sync can tell, and until then there is no count and no cause to name.
    #[default]
    Unknown,
}

impl Kind {
    /// What `rewritten` found out about a log that does not extend the copy.
    fn of(difference: Option<Rewrite>) -> Self {
        let Some(difference) = difference else {
            return Self::Repeats;
        };
        let only_gone = Rewrite {
            gone: difference.gone,
            ..Rewrite::default()
        };
        match difference == only_gone {
            true => Self::Lacks,
            false => Self::Differs,
        }
    }
}

impl HeldBack {
    fn unknown(is_copy_own: Option<bool>) -> Self {
        Self {
            difference: Rewrite::default(),
            is_copy_own,
            kind: Kind::Unknown,
        }
    }

    /// Whether events are missing here and nothing speaks for another reason than a loss on this device.
    pub fn is_loss(self) -> bool {
        self.is_copy_own != Some(false) && self.kind == Kind::Lacks
    }

    /// Whether the other side may hold an event that is not here. Lines that only repeat one hide none.
    pub fn may_hide_events(self) -> bool {
        self.kind != Kind::Repeats
    }

    /// Whether the user should know although nothing seems to be missing. Somebody may have written the copy who
    /// has no business there, and what differs does not mend itself.
    pub fn is_notable(self) -> bool {
        self.is_copy_own == Some(false) || matches!(self.kind, Kind::Differs | Kind::Repeats)
    }

    /// What is wrong and what to do, in one line. `own` is the ID of this device, if it still has one. Whoever
    /// may have changed the copy must not be helped by it.
    pub fn text(self, own: Option<&str>) -> String {
        const PAGES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs");
        // A restore would look for the log of a new device.
        let Some(own) = own else {
            return format!(
                "the ID of this device is gone, because the file device-id is missing or cannot be read. So \
                 nothing tells which log in the sync repository is its own. What helps: \
                 {PAGES}/recovery.md#the-id-of-this-device-is-gone"
            );
        };
        if self.is_loss() {
            let (events, them) = match self.difference.gone {
                0 => ("events".into(), "them"),
                1 => ("1 event".into(), "it"),
                count => (format!("{count} events"), "them"),
            };
            return format!(
                "the repository holds {events} of this device that its log here lacks. Take {them} back with \
                 `buddy sync restore`"
            );
        }
        if self.kind == Kind::Unknown && self.is_copy_own != Some(false) {
            return "the log here may lack events that the sync repository holds, or differ from them. `buddy sync` \
                    compares the two and says what helps"
                .into();
        }
        if self.kind == Kind::Repeats && self.is_copy_own != Some(false) {
            return "the log here has every event of the repository's copy, but some are not there equally often. \
                    Each counts once, so nothing is lost. `buddy sync restore` takes over the lines of the copy, \
                    `buddy sync keep` replaces them, and then this log can be sent again"
                .into();
        }
        let counts = self.counts();
        if self.is_copy_own == Some(true) {
            return format!(
                "the log here was changed since this device sent it{counts}. `buddy sync restore` puts back what \
                 the repository holds, `buddy sync keep` sends the log as it is here. Both show the difference \
                 and ask first"
            );
        }
        // Without a mark, an edit here may be all there is to it.
        let (what, or_edited) = match self.is_copy_own {
            Some(_) => ("is not the one that was sent from here last", ""),
            None => ("differs from the log here", ", the log here was edited"),
        };
        format!(
            "the repository's copy of this device's log {what}{counts}. Possible causes: this data directory came \
             from a backup, a second computer uses the same device ID{or_edited}, or somebody changed the branch \
             device/{own}. `buddy sync restore` takes over the repository's version, `buddy sync keep` replaces it \
             with the log here. Both show the difference and ask first. Which one is right: \
             {PAGES}/sync.md#a-copy-that-is-not-what-this-device-sent"
        )
    }

    /// For example `: 1 event with other content, 2 only there`.
    fn counts(self) -> String {
        if self.kind == Kind::Repeats {
            return ": the same events, but some not equally often".into();
        }
        let Rewrite {
            gone,
            changed,
            moved,
            inserted,
        } = self.difference;
        let counts = [
            (changed, "with other content"),
            (moved, "in another place"),
            (gone, "only there"),
            (inserted, "only here among the others"),
        ];
        let counts = counts.into_iter().filter(|(count, _)| *count > 0);
        let mut text = String::new();
        for (i, (count, what)) in counts.enumerate() {
            text += &match (i, count) {
                (0, 1) => format!(": 1 event {what}"),
                (0, _) => format!(": {count} events {what}"),
                _ => format!(", {count} {what}"),
            };
        }
        text
    }
}

/// How a sync ends that worked, but not for all logs.
const FAULT_HERE: &str = "a fault on this device kept out at least one log";

/// Takes in the logs of the other devices, then sends a copy of this device's log if that only adds to the
/// one the other side holds. What was taken in and what was not is in `incoming`, also if the rest fails.
/// What the other side is known to hold of this device's log is in `status`.
fn exchange(
    store: &Store,
    transport: &mut dyn Transport,
    cancelled: &AtomicBool,
    incoming: &mut Incoming,
    status: &mut Status,
) -> io::Result<Outgoing> {
    let own = store.device()?;
    // It may have got its ID only now.
    status.belong_to(&own);
    // This device's log is never taken from a transport here, only by `restore`.
    let (others, has_copy) = devices(transport, &own)?;
    let pending = incoming.pending.insert(others.clone());
    // One at a time, so that only one log is in memory.
    for device in others {
        let taken = receive(transport, &device).and_then(|log| {
            let log = incoming_copy(&log, &device);
            // Nothing usable must not replace what arrived earlier.
            if log.is_empty() {
                return Err(Refusal::there("it holds no events of that device"));
            }
            let mut rewrite = None;
            let is_new = store
                .replace_log(&device, &log, |old| rewrite = rewritten(&log, old, &device))
                .map_err(|e| Refusal::here(e.to_string()))?;
            // Only now, or a log that cannot be replaced would be found again with every sync. If there is no
            // place for the record, the log counts more than the finding.
            if let Some(rewrite) = rewrite {
                let name = last_name(&log, &device);
                let _ = witness::note(store, Finding::new(&device, &name, rewrite, store::now()));
            }
            Ok(is_new)
        });
        // Whatever is wrong with the log of one device stops neither the others nor this one's own.
        match taken {
            Ok(is_new) => {
                incoming.received += 1;
                incoming.changed += usize::from(is_new);
            }
            // The signal may be all that was wrong with it.
            Err(_) if cancelled.load(Ordering::Relaxed) => return Err(stopped()),
            Err(refusal) => incoming.refused.push((device, refusal)),
        }
        pending.remove(0);
    }
    let log = outgoing_copy(&store.read_log(&own)?, &own, &store.device_name(&own))?;
    let (copy, mark) = match has_copy {
        true => {
            let copy = receive(transport, &own).map_err(|refusal| unreadable(&refusal))?;
            (Some(whole_lines(&copy).into_owned()), transport.mark(&own)?)
        }
        false => (None, None),
    };
    if let Some(why) = compare(status, &log, copy.as_deref(), mark, &own) {
        return Ok(Outgoing::HeldBack(why));
    }
    if log.is_empty() {
        return Ok(Outgoing::Empty);
    }
    if log.len() as u64 > LARGEST_LOG {
        let text = "this device's log is too large to send, other devices would refuse it";
        return Err(io::Error::new(ErrorKind::InvalidData, text));
    }
    Ok(match send(store, transport, status, &own, &log)? {
        true => Outgoing::Sent,
        false => Outgoing::Unchanged,
    })
}

/// How this device's log differs from the copy that the other side holds of it now. `None` if it begins with all
/// of that, or if there is no copy. What this finds is in `status` then.
fn compare(
    status: &mut Status,
    log: &[u8],
    copy: Option<&[u8]>,
    mark: Option<String>,
    own: &str,
) -> Option<HeldBack> {
    if let Some(copy) = copy {
        let is_copy_own = status.whose(mark.as_ref());
        status.look_at(copy, mark.as_ref(), own);
        if !extends(log, copy, own) {
            // Whatever else somebody put there is no event, and no reason to doubt the comparison.
            let copy = incoming_copy(copy, own);
            let difference = rewritten(log, &copy, own);
            let why = HeldBack {
                difference: difference.unwrap_or_default(),
                is_copy_own,
                kind: Kind::of(difference),
            };
            status.hold(why, log, own);
            return Some(why);
        }
        // Whoever wrote it, this log has all of it.
        status.mark = mark;
    } else {
        status.saw(Seen::of_copy(&[], own), None);
    }
    (status.is_held_back, status.held) = (false, None);
    // Either that was the one on its way, or it never arrived.
    status.sending = None;
    None
}

/// Puts this device's log in the place of the copy that was looked at last. Returns whether the other side did not
/// have it already.
fn send(
    store: &Store,
    transport: &mut dyn Transport,
    status: &mut Status,
    own: &str,
    log: &[u8],
) -> io::Result<bool> {
    // A copy can arrive although the send seems to fail, or this process ends before it knows. So it is known
    // before that what would be this device's own.
    let is_new = transport.send(own, log, &mut |mark| {
        status.sending = Some(mark);
        status.on_its_way = Some(Seen::of(log, own));
        status.save(store)
    })?;
    // Without a mark, nothing was announced.
    let seen = status.on_its_way.take();
    if is_new {
        status.mark = status.sending.take();
        let seen = seen.unwrap_or_else(|| Seen::of(log, own));
        status.saw(seen, status.mark.clone());
        (status.is_held_back, status.held) = (false, None);
    }
    Ok(is_new)
}

fn stopped() -> io::Error {
    io::Error::new(ErrorKind::Interrupted, "stopped by a signal")
}

/// The other devices whose logs the other side holds, and whether it holds one of this device. Fails before
/// any log is read if there are too many.
fn devices(transport: &mut dyn Transport, own: &str) -> io::Result<(Vec<String>, bool)> {
    let mut others = transport.devices()?;
    let has_copy = others.iter().any(|device| device == own);
    others.retain(|device| is_canonical_id(device) && device != own);
    if others.len() > MOST_DEVICES {
        let text = format!("the other side holds logs of more than {MOST_DEVICES} devices");
        return Err(io::Error::new(ErrorKind::InvalidData, text));
    }
    Ok((others, has_copy))
}

/// The log of one of them, or why it cannot be taken.
fn receive(transport: &mut dyn Transport, device: &str) -> Result<Vec<u8>, Refusal> {
    let log = transport.receive(device)?;
    if log.len() as u64 > LARGEST_LOG {
        return Err(Refusal::there("it is too large"));
    }
    Ok(log)
}

/// Why the copy of this device's log cannot be compared. A sync never replaces such a copy.
fn unreadable(refusal: &Refusal) -> io::Error {
    let way = match refusal.is_here {
        true => "",
        false => ". `buddy sync keep` replaces it with the log here, and asks first",
    };
    io::Error::other(format!(
        "the copy of this device's log cannot be read: {}{way}",
        refusal.reason
    ))
}

/// A copy should end with a line break. If it does not, its last line still counts.
fn whole_lines(copy: &[u8]) -> Cow<'_, [u8]> {
    match copy.last() {
        Some(&last) if last != b'\n' => [copy, b"\n"].concat().into(),
        _ => copy.into(),
    }
}

/// Whether a log begins with everything that a copy holds of this device, line by line. The name of the
/// device does not count, because every copy carries the current one.
fn extends(log: &[u8], copy: &[u8], own: &str) -> bool {
    if log.starts_with(copy) {
        return true;
    }
    let mut lines = lines_of(log, own).map(|(_, fields)| content(&fields));
    lines_of(copy, own).all(|(_, fields)| lines.next() == Some(content(&fields)))
}

/// The way in which `Print` is worked out. Another one makes all that are on record useless, so it needs another
/// number here.
const PRINTS: u32 = 1;

/// Like 64-bit FNV-1a, but with eight bytes at a time, because a status reads the whole log. The hash of the
/// standard library may change with every build. Nobody can do harm by finding another log with the same number:
/// the next sync compares the logs themselves.
struct Hash(u64);

impl Hash {
    const fn new() -> Self {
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
    fn add_text(&mut self, text: &str) {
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
struct Print {
    count: u64,
    digest: u64,
}

impl Print {
    fn of(hashes: &[u64]) -> Self {
        let mut all = Hash::new();
        for hash in hashes {
            all.add(&hash.to_le_bytes());
        }
        Self {
            count: hashes.len() as u64,
            digest: all.0,
        }
    }

    fn begins(self, hashes: &[u64]) -> bool {
        let count = usize::try_from(self.count).unwrap_or(usize::MAX);
        hashes.get(..count).is_some_and(|h| Self::of(h) == self)
    }
}

/// A hash for each thing that a log or a copy holds of a device, as it is compared: line by line by `extends`, and
/// by `rewritten` with the one line that counts for each event. Damaged lines and those of others are none.
struct Hashes {
    lines: Vec<u64>,
    events: Vec<u64>,
}

impl Hashes {
    /// Every sync and every status may need them, so each line is parsed once and not kept. `is_copy` is whether
    /// `log` comes from the other side, where anybody may have written it.
    fn of(log: &[u8], own: &str, is_copy: bool) -> Self {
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
struct Seen {
    lines: Print,
    events: Print,
}

impl Seen {
    fn of(log: &[u8], own: &str) -> Self {
        Self::from(&Hashes::of(log, own, false))
    }

    fn of_copy(copy: &[u8], own: &str) -> Self {
        Self::from(&Hashes::of(copy, own, true))
    }

    fn from(Hashes { lines, events }: &Hashes) -> Self {
        Self {
            lines: Print::of(lines),
            events: Print::of(events),
        }
    }
}

/// A value in JSON. A text is what it says, however it is spelled, because readers take it that way too.
/// Anything else is as it was written.
type Value = Result<String, String>;

/// What an event says, or its ID, as one text. Whoever writes a line can give it very many fields, and a tree of
/// them would take many times the memory. Two are the same only if all names and values are.
type Content = Vec<u8>;

fn value(raw: &RawValue) -> Value {
    serde_json::from_str(raw.get()).map_err(|_| raw.get().into())
}

/// What an event says, without the name its device had.
fn content(fields: &Fields) -> Content {
    let mut content = Vec::new();
    for (Name(name), raw) in fields.iter().filter(|(name, _)| name.0 != "device_label") {
        add_field(&mut content, name, raw);
    }
    content.shrink_to_fit();
    content
}

fn add_field(content: &mut Content, name: &str, raw: &RawValue) {
    let (kind, text) = match value(raw) {
        Ok(text) => (b't', text),
        Err(written) => (b'r', written),
    };
    // With the lengths, no field can pass for the end of another one.
    let _ = write!(content, "{} {} ", name.len(), text.len());
    content.push(kind);
    content.extend_from_slice(name.as_bytes());
    content.extend_from_slice(text.as_bytes());
}

/// What tells an event from all others: its ID, or everything it says if it has none.
fn key(fields: &Fields) -> Content {
    match fields.get("id") {
        Some(id) => {
            let mut key = Vec::new();
            add_field(&mut key, "id", id);
            key
        }
        None => content(fields),
    }
}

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
struct Merge<'a> {
    own: &'a str,
    /// What the copy says about each event, and who understands that.
    copy: HashMap<Content, (Content, Read)>,
    /// The events of the copy that did not turn up in the log. They come back.
    missing: HashSet<Content>,
    /// Those of which the log had a line that readers understand.
    understood: HashSet<Content>,
    /// Those that read as in the copy again. As in `counted`, the first line that readers understand tells, or
    /// else the first.
    changed: HashSet<Content>,
    /// How many only this device had.
    kept: usize,
}

impl<'a> Merge<'a> {
    fn new(copy: &[u8], own: &'a str) -> Self {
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
    fn keep(&mut self, log: &[u8]) -> Vec<u8> {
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
    fn text(&self, backup: Option<&Path>) -> String {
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
fn restored(log: &[u8], copy: &[u8], own: &str) -> io::Result<Rewrite> {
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

/// What happened to the events of an `old` log in a `new` one: another device's when it arrives, or this
/// device's own beside the copy that the other side holds. `None` if the new one begins with all of them, or if
/// it only repeats IDs in lines that no reader counts. Whoever can write to the other side chooses both logs. So
/// each line is parsed only a few times, whatever the others hold, and beyond that nothing takes longer than
/// sorting them.
fn rewritten(new: &[u8], old: &[u8], device: &str) -> Option<Rewrite> {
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
fn is_same((old, before): (&[u8], Fields), (new, now): (&[u8], Fields)) -> bool {
    old == new || content(&before) == content(&now) && is_understood(old) == is_understood(new)
}

/// Whether readers of this version count a line. Without a name of the device or with a field that is there
/// twice, they do not, although `content` is the same.
fn is_understood(line: &[u8]) -> bool {
    Event::parse(line).is_some()
}

/// The same once the line was sent. That mends it if only the name of the device is missing, or if a field is there
/// twice.
fn is_sent_understood(line: &[u8], own: &str) -> bool {
    outgoing_copy(line, own, "-").is_ok_and(|line| is_understood(&line))
}

/// The line that counts for an event.
struct Counted<'a> {
    place: usize,
    line: &'a [u8],
    /// Whether it is understood, once that had to be known. A long line must not be parsed again for each one
    /// that has the same ID.
    is_understood: Option<bool>,
}

impl<'a> Counted<'a> {
    fn first(place: usize, line: &'a [u8]) -> Self {
        Self {
            place,
            line,
            is_understood: None,
        }
    }

    /// Another line with the same ID. Readers count the first that they understand. If they understand none, it
    /// is the first, because a newer Buddy may.
    fn meet(&mut self, place: usize, line: &'a [u8], is_understood: impl Fn(&[u8]) -> bool) {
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

/// What the device calls itself in the last event of its log. Empty if that does not tell.
fn last_name(log: &[u8], device: &str) -> String {
    let line = log.split_inclusive(|&b| b == b'\n').next_back();
    let fields = line.and_then(|line| lines_of(line, device).next());
    let label = fields.and_then(|(_, mut fields)| fields.remove("device_label"));
    label
        .and_then(|label| value(label).ok())
        .unwrap_or_default()
}

/// The fields of a line in a fixed order, each value as it was written. Of a repeated field, the last
/// one counts.
type Fields<'a> = BTreeMap<Name<'a>, &'a RawValue>;

/// The name of a field. It is only copied if it is spelled in another way than it reads.
#[derive(PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
struct Name<'a>(#[serde(borrow)] Cow<'a, str>);

impl Borrow<str> for Name<'_> {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// The complete lines of a log that are JSON objects written by `device`, as they are and parsed.
fn lines_of<'a>(log: &'a [u8], device: &'a str) -> impl Iterator<Item = (&'a [u8], Fields<'a>)> {
    let is_own = move |fields: &Fields| {
        let written = fields.get("device").map(|value| value.get());
        written
            .and_then(|text| serde_json::from_str::<String>(text).ok())
            .as_deref()
            == Some(device)
    };
    log.split_inclusive(|&b| b == b'\n')
        .filter(|line| line.ends_with(b"\n"))
        .filter_map(|line| Some((line, serde_json::from_slice::<Fields>(line).ok()?)))
        .filter(move |(_, fields)| is_own(fields))
}

/// What may leave this device: its own events, all under its current name. Older lines may hold the
/// host name. All other fields keep their values to the letter, also those this version does not know.
fn outgoing_copy(log: &[u8], device: &str, name: &str) -> io::Result<Vec<u8>> {
    let name = to_raw_value(name)?;
    let mut copy = Vec::new();
    for (_, mut fields) in lines_of(log, device) {
        fields.insert(Name("device_label".into()), &name);
        serde_json::to_writer(&mut copy, &fields)?;
        copy.push(b'\n');
    }
    Ok(copy)
}

/// What is taken in: only events of the device the log belongs to.
fn incoming_copy(log: &[u8], device: &str) -> Vec<u8> {
    lines_of(log, device)
        .flat_map(|(line, _)| line)
        .copied()
        .collect()
}

/// The transport to use, as remembered in `sync.json`. It may hold a token, so never print it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
enum Setup {
    Git { url: String },
}

const HINT: &str =
    "run `buddy sync setup`, or `buddy sync git <URL>` with a repository of your own";

impl Setup {
    fn load(store: &Store) -> io::Result<Self> {
        let Some(text) = store.sync_setup()? else {
            return Err(io::Error::other(format!("sync is not set up, {HINT}")));
        };
        let damaged = || io::Error::other(format!("sync.json is damaged, {HINT}"));
        let Self::Git { url } = serde_json::from_slice(&text).map_err(|_| damaged())?;
        let url = git::parse_url(&url).map_err(|_| damaged())?;
        Ok(Self::Git { url })
    }

    fn open(self, store: &Store, cancelled: Arc<AtomicBool>) -> io::Result<Box<dyn Transport>> {
        let folder = store.sync_folder();
        match self {
            Self::Git { url } => Ok(Box::new(Git::open(folder.join("git"), url, cancelled)?)),
        }
    }
}

/// Remembers a git repository as the transport and exchanges logs with it.
pub fn use_git(store: &Store, url: &str) -> io::Result<()> {
    let url = git::parse_url(url).map_err(io::Error::other)?;
    let lock = store.lock_sync()?;
    // The same address again only builds the local repository anew. What the other side holds is still known
    // then, and whose copy that is. The sync that follows may fail, and forgetting it could turn a warning into
    // the advice to restore, or let another Buddy hatch after a loss.
    let known = match Setup::load(store) {
        Ok(Setup::Git { url: before }) if before == url => {
            Some(Status::load(store).without_attempts())
        }
        _ => None,
    };
    let setup = serde_json::to_vec(&Setup::Git { url })?;
    // First what was fetched, so that it can never be taken for the new repository's.
    store.clear_sync_folder()?;
    // Whoever looks meanwhile finds the old record or the new one, also if this is interrupted.
    if let Some(known) = &known {
        known.save(store)?;
    }
    store.set_sync_setup(&setup)?;
    if known.is_none() {
        // It does not count any more, but it may come from a version that did not note the address.
        store.forget_sync_status()?;
    }
    run_locked(store, lock, &cancelled_by_signals()?, true)
}

/// Why this device's log would not be sent, as far as the record of the last syncs tells. Asks nobody else, so
/// what happened there since does not count. Every command that tells or decides something by that asks here, so
/// that no two of them disagree.
pub fn held_back(store: &Store) -> Option<HeldBack> {
    if !store.has_sync_setup() {
        return None;
    }
    held_back_by(&Status::load(store), store)
}

fn held_back_by(status: &Status, store: &Store) -> Option<HeldBack> {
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

/// Exchanges logs once over the remembered transport, whatever happened before.
pub fn run(store: &Store) -> io::Result<()> {
    // Without a setup, nothing is written.
    Setup::load(store)?;
    let lock = store.lock_sync()?;
    run_locked(store, lock, &cancelled_by_signals()?, true)
}

/// Lets go of the lock from `lock_sync` when the exchange is over. `resumes` is whether the background may
/// go on with what hooks asked for if a signal stopped it.
fn run_locked(
    store: &Store,
    lock: File,
    cancelled: &Arc<AtomicBool>,
    resumes: bool,
) -> io::Result<()> {
    let mut incoming = Incoming::default();
    let result = attempt(store, Asker::User, cancelled, &mut incoming).flatten();
    drop(lock);
    // The background process that waited with a request may have ended when this run took it. If it
    // was put back, somebody has to see to it again.
    let may_start = resumes || !cancelled.load(Ordering::Relaxed);
    if result.is_err() && may_start && store.is_sync_requested() {
        start(store);
    }
    for (device, Refusal { reason, .. }) in &incoming.refused {
        let _ = writeln!(
            io::stderr(),
            "buddy sync: skipped the log of {device}: {reason}"
        );
    }
    let outgoing = result?;
    say(&incoming.text(&outgoing))?;
    if let Outgoing::HeldBack(why) = outgoing {
        return Err(io::Error::other(why.text(store.known_device().as_deref())));
    }
    // What the other side holds is not for this device to mend, so that is no failure.
    if incoming.refused.iter().any(|(_, refusal)| refusal.is_here) {
        return Err(io::Error::other(FAULT_HERE));
    }
    Ok(())
}

/// Who wants an attempt.
#[derive(Clone, Copy, PartialEq)]
enum Asker {
    User,
    Background,
}

/// Exchanges logs once and keeps a record of it. The caller holds the lock from `lock_sync`. The outer
/// error means that there may be no record, the inner one is why the exchange failed. `incoming` holds what
/// came before either.
fn attempt(
    store: &Store,
    asker: Asker,
    cancelled: &Arc<AtomicBool>,
    incoming: &mut Incoming,
) -> io::Result<io::Result<Outgoing>> {
    // Recorded before anything starts. If that is impossible, runs could follow each other endlessly.
    // How the last one ended stays until this one has ended too.
    let mut status = Status::load(store);
    status.attempt = Some(store::now());
    status.save(store)?;
    let was_requested = store.take_sync_request()?;
    let result = Setup::load(store)
        .and_then(|setup| setup.open(store, Arc::clone(cancelled)))
        .and_then(|mut transport| {
            exchange(store, transport.as_mut(), cancelled, incoming, &mut status)
        });
    // Then whatever went wrong did so for this reason.
    let is_cancelled = cancelled.load(Ordering::Relaxed);
    let result = if is_cancelled { Err(stopped()) } else { result };
    if result.is_err() && was_requested {
        store.request_sync()?;
    }
    let now = store::now();
    status.attempt = Some(now);
    status.keep_out(incoming);
    match &result {
        // A log that was held back or kept out is no reason to receive less often, so this is no failure.
        Ok(_) => {
            status = Status {
                attempt: Some(now),
                success: Some(now),
                failures: 0,
                failed: None,
                error: None,
                ..status
            };
        }
        // That says nothing about the transport.
        Err(_) if is_cancelled => {}
        Err(e) => {
            status.failures = match asker {
                // The pauses start over.
                Asker::User => 1,
                Asker::Background => status.failures.saturating_add(1),
            };
            status.failed = Some(now);
            status.error = Some(e.to_string());
        }
    }
    status.save(store)?;
    Ok(result)
}

/// How old the last sync may get while a view runs.
const INTERVAL: Duration = Duration::from_secs(30);
/// The pause between a sync and the next one that something recorded here asks for.
const GAP: Duration = Duration::from_secs(3);
/// The pause after a failure. It doubles with each further one.
const FIRST_PAUSE: Duration = Duration::from_secs(30);
/// The longest pause after failures. No process stays for this one.
const LONGEST_PAUSE: Duration = Duration::from_secs(600);
/// How often a view looks at the record, and a background process that waits looks around.
const LOOK: Duration = Duration::from_millis(500);

/// How the last syncs went. It stays on the device and never holds the address.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Status {
    /// When the last attempt ended, or when it began if it still runs. In milliseconds since the Unix
    /// epoch, like `success`.
    attempt: Option<u64>,
    success: Option<u64>,
    /// Attempts that failed since the last one that worked, or since the user last asked for one.
    failures: u32,
    /// When the last of them failed.
    failed: Option<u64>,
    /// Why it did, in one line.
    error: Option<String>,
    /// A hash of the address that all this is about, without a login. With another one in `sync.json`, nothing here counts, so
    /// setting up another repository is one step. Missing in the record of an earlier version, like `device`.
    address: Option<u64>,
    /// The ID of the device that everything below down to `sending` is about. Missing in the record of an
    /// earlier version, which is taken for one of the device that reads it, as that version did.
    device: Option<String>,
    /// The last comparison found that this device's log does not begin with the copy, so it was not sent.
    is_held_back: bool,
    /// What it found. An earlier version keeps only that it held something back.
    held: Option<Held>,
    /// How many lines with events of this device the other side was last seen to hold. Only an earlier version
    /// reads that. Its own record has nothing else, and there a line that is gone can also be a repeated one.
    sent: u64,
    /// What the other side was last seen to hold of this device. That is known after a send, and after every
    /// comparison. No event ever leaves the log, so one that does not begin with these was changed or has lost
    /// some, also if no sync has noticed yet. Another address starts without a record.
    seen: Option<Seen>,
    /// What was about to be sent when nobody could tell yet whether it arrived.
    on_its_way: Option<Seen>,
    /// Whether that was to take the place of a copy that is not in this log, or that nobody could read. Until the
    /// next comparison, nobody knows what the other side holds then.
    is_replacing: bool,
    /// How `seen`, `on_its_way` and the log in `held` were worked out, as in `PRINTS`.
    prints: u32,
    /// The mark of the copy that `seen` is about. One with the same mark need not be read for that again.
    seen_in: Option<String>,
    /// The mark of the last copy that this device sent or went on from, if the transport has marks. It stays when
    /// another one was held against this log, because that may be somebody else's.
    mark: Option<String>,
    /// The mark of a copy that was about to be sent when nobody could tell yet whether it arrived.
    sending: Option<String>,
    /// The devices whose logs were not taken in when they last had their turn, because of a fault on this one,
    /// and what that is. This does not depend on whether the rest of that attempt worked.
    kept_out: Vec<(String, String)>,
}

/// What a comparison found, and in which log. Once the one here is another, the numbers say nothing. That goes for
/// one that only grew too, because somebody may have put back what was missing.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Held {
    #[serde(flatten)]
    difference: Rewrite,
    is_copy_own: Option<bool>,
    #[serde(default)]
    kind: Kind,
    log: Option<Print>,
}

/// What to do about syncing without being told by the user.
#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    Wait(Duration),
    Run,
}

impl Status {
    /// A damaged record counts as none, and the next attempt replaces it. What it says about the log of another
    /// ID than this device has now is left out, and all that it says about another address. Without any ID it stays, because then that is what to tell.
    fn load(store: &Store) -> Self {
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
    fn belong_to(&mut self, own: &str) {
        if self.device.as_deref().is_some_and(|device| device != own) {
            (self.is_held_back, self.held) = (false, None);
            (self.sent, self.seen, self.on_its_way) = (0, None, None);
            (self.mark, self.sending, self.seen_in) = (None, None, None);
            self.is_replacing = false;
        }
        self.device = Some(own.into());
    }

    fn save(&self, store: &Store) -> io::Result<()> {
        let status = Self {
            prints: PRINTS,
            ..self.clone()
        };
        store.set_sync_status(&serde_json::to_vec(&status)?)
    }

    /// Forgets how the syncs went, and keeps what they found out about this device's log.
    fn without_attempts(self) -> Self {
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
    fn whose(&self, mark: Option<&String>) -> Option<bool> {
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
    fn hold(&mut self, why: HeldBack, log: &[u8], own: &str) {
        self.is_held_back = true;
        self.held = Some(Held {
            difference: why.difference,
            is_copy_own: why.is_copy_own,
            kind: why.kind,
            log: Some(Seen::of(log, own).lines),
        });
    }

    /// Remembers that a restore made this log go on from the copy.
    fn took_over(&mut self, copy: &[u8], mark: Option<String>, own: &str) {
        (self.is_held_back, self.held) = (false, None);
        self.look_at(copy, mark.as_ref(), own);
        self.mark = mark;
        // One that never arrived, or the restore would not have found another.
        self.sending = None;
    }

    /// Remembers what a copy holds that the other side has now. One with a known mark is the one from before.
    fn look_at(&mut self, copy: &[u8], mark: Option<&String>, own: &str) {
        match self.seen {
            Some(seen) if mark.is_some() && self.seen_in.as_ref() == mark => {
                self.saw(seen, mark.cloned());
            }
            _ => self.saw(Seen::of_copy(copy, own), mark.cloned()),
        }
    }

    /// Remembers what the other side holds. Then nothing is on its way any more.
    fn saw(&mut self, seen: Seen, mark: Option<String>) {
        self.sent = seen.lines.count;
        (self.seen, self.seen_in, self.on_its_way) = (Some(seen), mark, None);
        self.is_replacing = false;
    }

    /// Remembers what a fault on this device kept out. What was known of a device stays only until its next
    /// turn is over, or until the other side no longer holds its log.
    fn keep_out(&mut self, incoming: &Incoming) {
        let is_pending = |device: &String| match &incoming.pending {
            Some(pending) => pending.contains(device),
            None => true,
        };
        self.kept_out.retain(|(device, _)| is_pending(device));
        let faults = incoming.refused.iter().filter(|(_, r)| r.is_here);
        self.kept_out
            .extend(faults.map(|(device, r)| (device.clone(), r.reason.clone())));
    }

    /// `is_requested` tells whether something recorded here waits to be sent.
    fn step(&self, is_requested: bool, now: u64) -> Step {
        let pause = match self.failures {
            0 if is_requested => GAP,
            0 => INTERVAL,
            failures => FIRST_PAUSE
                .saturating_mul(2_u32.saturating_pow(failures - 1))
                .min(LONGEST_PAUSE),
        };
        let left = self
            .attempt
            // The clock may have been set back.
            .and_then(|attempt| now.checked_sub(attempt))
            .and_then(|age| pause.checked_sub(Duration::from_millis(age)))
            .filter(|left| !left.is_zero());
        match left {
            None => Step::Run,
            Some(left) if is_requested && pause < LONGEST_PAUSE => Step::Wait(left),
            Some(_) => Step::Nothing,
        }
    }
}

fn next_step(store: &Store) -> Step {
    if !store.has_sync_setup() {
        return Step::Nothing;
    }
    Status::load(store).step(store.is_sync_requested(), store::now())
}

/// Asks for a sync because this device recorded an event. Does nothing if sync is not set up. Never
/// waits and never fails, because hooks call this.
pub fn request(store: &Store) {
    if store.has_sync_setup() && store.request_sync().is_ok() {
        start(store);
    }
}

/// Keeps the logs of other devices fresh while a view runs.
#[derive(Default)]
pub struct Receiving {
    looked: Option<Instant>,
    asked: Option<Instant>,
}

impl Receiving {
    /// Starts a sync if the last one is too old. All views share its record, so they do not add up.
    /// Call this as often as you like. It never waits and never fails.
    pub fn keep_up(&mut self, store: &Store) {
        if self.looked.is_some_and(|looked| looked.elapsed() < LOOK) {
            return;
        }
        self.looked = Some(Instant::now());
        // One that takes long is not asked for again and again.
        if self.asked.is_none_or(|asked| asked.elapsed() >= INTERVAL)
            && next_step(store) == Step::Run
        {
            self.asked = self.looked;
            start(store);
        }
    }
}

/// The hidden command that `start` runs. It calls `background`.
pub const BACKGROUND: &str = "background";

fn start(store: &Store) {
    background::start(store, &["sync", BACKGROUND], &[]);
}

/// Syncs for as long as there is a reason to. At most one such process does so, and it prints nothing.
pub fn background(store: &Store) {
    if !leave_terminal() {
        return;
    }
    let Ok(cancelled) = cancelled_by_signals() else {
        return;
    };
    // A request that comes while this process lets go of the lock finds it taken, and its own process
    // ends. So look once more after that.
    while next_step(store) != Step::Nothing {
        let Ok(Some(_lock)) = store.lock_background_sync() else {
            return;
        };
        if work(store, &cancelled).is_err() {
            return;
        }
    }
}

/// Returns once there is nothing left to do. The errors are those that would only come again.
fn work(store: &Store, cancelled: &Arc<AtomicBool>) -> io::Result<()> {
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err(ErrorKind::Interrupted.into());
        }
        match next_step(store) {
            Step::Nothing => return Ok(()),
            Step::Wait(left) => thread::sleep(left.min(LOOK)),
            Step::Run => {
                let _lock = match store.lock_sync() {
                    Err(e) if e.kind() == ErrorKind::TimedOut => continue,
                    lock => lock?,
                };
                // The user may just have done it, or turned sync off.
                if next_step(store) == Step::Run {
                    // The record holds why it failed.
                    let _ = attempt(
                        store,
                        Asker::Background,
                        cancelled,
                        &mut Incoming::default(),
                    )?;
                }
            }
        }
    }
}

/// Prints how sync is doing. Returns whether it is set up and the last attempt, if any, worked without a
/// fault on this device.
pub fn status(store: &Store) -> io::Result<bool> {
    if store.sync_setup()?.is_none() {
        say(&format!("Sync is not set up, {HINT}."))?;
        return Ok(false);
    }
    let Setup::Git { url } = Setup::load(store)?;
    let now = store::now();
    let (mut text, is_well) = report(store, &git::without_login(&url), now);
    // This is no fault of the sync, so it does not count for the answer.
    if let Some(hint) = witness::hint(&witness::findings(store), now) {
        text += &format!("\n{hint}");
    }
    say(&text)?;
    Ok(is_well)
}

/// What the record says about the transport at this address, and whether all is well.
fn report(store: &Store, address: &str, now: u64) -> (String, bool) {
    let status = Status::load(store);
    let why = held_back_by(&status, store);
    let text = status.text(address, store.known_device().as_deref(), why, now);
    // A log that was held back and has all of the copy again waits for nothing but the next sync.
    let is_well = status.failures == 0 && why.is_none() && status.kept_out.is_empty();
    (text, is_well)
}

/// Forgets the transport. Received logs and the other side stay as they are.
pub fn off(store: &Store) -> io::Result<()> {
    if store.sync_setup()?.is_none() && !store.sync_folder().exists() {
        return say("Sync is already off.");
    }
    let _lock = store.lock_sync()?;
    store.forget_sync_setup()?;
    store.take_sync_request()?;
    store.forget_sync_status()?;
    store.clear_sync_folder()?;
    say("Sync is off. Logs that arrived stay here, and the remote is unchanged.")
}

impl Incoming {
    fn text(&self, outgoing: &Outgoing) -> String {
        let devices = match self.received {
            1 => "the log of 1 other device".into(),
            count => format!("the logs of {count} other devices"),
        };
        let own = match outgoing {
            Outgoing::Sent => "This device's log was sent.",
            Outgoing::Unchanged => "This device's log was unchanged.",
            Outgoing::Empty => "This device has no events to send yet.",
            Outgoing::HeldBack(_) => "This device's log was not sent.",
        };
        format!("Received {devices}, {} changed. {own}", self.changed)
    }
}

impl Status {
    /// `why` is what holds the log back as it is now.
    fn text(&self, address: &str, own: Option<&str>, why: Option<HeldBack>, now: u64) -> String {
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
    use std::fs;

    use serde_json::{Value, json};
    use tempfile::{TempDir, tempdir};

    use super::*;

    use super::settle::Look;

    const OTHER: &str = "00000000-0000-4000-8000-00000000000b";

    /// A copy that no transport can read.
    const TORN: &str = "torn";

    /// Holds copies in memory, as any transport would elsewhere.
    #[derive(Default)]
    struct Fake {
        copies: BTreeMap<String, Vec<u8>>,
        /// The devices whose logs were read.
        read: Vec<String>,
        sent: usize,
        /// Whether it can tell copies apart. Its marks are the copies themselves.
        has_marks: bool,
        /// Whether a send fails in the middle.
        is_cut_off: bool,
        /// Whether nothing can even be asked.
        is_out_of_reach: bool,
        /// Whether that begins with a send that fails.
        is_lost_then: bool,
        /// Whether a send that fails has arrived.
        arrives: bool,
    }

    impl Transport for Fake {
        fn refused(&mut self, device: &str) -> io::Result<Option<Vec<u8>>> {
            Ok(self.copies.get(device).cloned())
        }

        fn devices(&mut self) -> io::Result<Vec<String>> {
            if self.is_out_of_reach {
                return Err(io::Error::other("out of reach"));
            }
            Ok(self.copies.keys().cloned().collect())
        }

        fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal> {
            self.read.push(device.into());
            if self.copies[device] == TORN.as_bytes() {
                return Err(Refusal::there(TORN));
            }
            Ok(self.copies[device].clone())
        }

        fn mark(&mut self, device: &str) -> io::Result<Option<String>> {
            let copy = self.copies.get(device).filter(|_| self.has_marks);
            Ok(copy.map(|copy| String::from_utf8_lossy(copy).into()))
        }

        fn send(
            &mut self,
            device: &str,
            log: &[u8],
            announce: &mut dyn FnMut(String) -> io::Result<()>,
        ) -> io::Result<bool> {
            if self.has_marks && self.copies.get(device).is_none_or(|copy| copy != log) {
                announce(String::from_utf8_lossy(log).into())?;
            }
            if self.is_cut_off {
                self.is_out_of_reach |= self.is_lost_then;
                if self.arrives {
                    self.copies.insert(device.into(), log.into());
                }
                return Err(io::Error::other("cut off"));
            }
            let old = self.copies.insert(device.into(), log.into());
            let is_new = old.as_deref() != Some(log);
            self.sent += usize::from(is_new);
            Ok(is_new)
        }
    }

    /// An exchange that nothing stops.
    fn exchange(store: &Store, transport: &mut dyn Transport) -> io::Result<(Incoming, Outgoing)> {
        let mut incoming = Incoming::default();
        let go_on = AtomicBool::new(false);
        let mut status = Status::default();
        let outgoing = super::exchange(store, transport, &go_on, &mut incoming, &mut status)?;
        Ok((incoming, outgoing))
    }

    fn held(gone: usize, changed: usize, inserted: usize, is_copy_own: Option<bool>) -> Outgoing {
        let difference = Rewrite {
            gone,
            changed,
            inserted,
            ..Rewrite::default()
        };
        Outgoing::HeldBack(HeldBack {
            difference,
            is_copy_own,
            kind: Kind::of(Some(difference)),
        })
    }

    fn store() -> (TempDir, Store) {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        (dir, store)
    }

    fn line(device: &str, id: &str) -> String {
        json!({"v": 1, "id": id, "device": device, "device_label": "old-host.local"}).to_string()
            + "\n"
    }

    fn log(dir: &TempDir, device: &str) -> Option<String> {
        fs::read_to_string(dir.path().join(format!("home/events/{device}.jsonl"))).ok()
    }

    #[test]
    fn the_outgoing_copy_holds_own_complete_lines_under_the_current_name() {
        let newer = json!({"v": 9, "device": OTHER, "later": {"b": [1], "a": null}}).to_string();
        let text = format!(
            "{}garbage\n[\"{OTHER}\"]\n\n{}{newer}\n{}",
            line(OTHER, "1"),
            line("someone-else", "2"),
            line(OTHER, "3").trim_end()
        );
        let copy = outgoing_copy(text.as_bytes(), OTHER, "Büro \"1\"").unwrap();
        let copy = String::from_utf8(copy).unwrap();
        assert!(copy.ends_with('\n') && !copy.contains("old-host"), "{copy}");
        let lines: Vec<Value> = copy
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let expected = [
            json!({"v": 1, "id": "1", "device": OTHER, "device_label": "Büro \"1\""}),
            json!({"v": 9, "device": OTHER, "device_label": "Büro \"1\"", "later": {"b": [1], "a": null}}),
        ];
        assert_eq!(lines, expected);
    }

    #[test]
    fn values_this_version_does_not_know_leave_to_the_letter() {
        let text = [
            r#"{"z":18446744073709551617,"device_label":"host.a","y":0.10000000000000000000000001,"#,
            r#""device":"DEVICE","x":{"b": [1.0, 1E400],"a":"\u00e9\/"},"w":1,"w":2,"#,
            r#""device_label":"host.b"}"#,
            "\n",
        ];
        let expected = [
            r#"{"device":"DEVICE","device_label":"desk","w":2,"x":{"b": [1.0, 1E400],"a":"\u00e9\/"},"#,
            r#""y":0.10000000000000000000000001,"z":18446744073709551617}"#,
            "\n",
        ];
        let [text, expected] =
            [text.concat(), expected.concat()].map(|text| text.replace("DEVICE", OTHER));
        let copy = outgoing_copy(text.as_bytes(), OTHER, "desk").unwrap();
        assert_eq!(String::from_utf8(copy).unwrap(), expected);
        assert_eq!(incoming_copy(text.as_bytes(), OTHER), text.as_bytes());
    }

    #[test]
    fn an_exchange_takes_in_only_what_belongs_to_each_other_device() {
        let (dir, store) = store();
        let own = store.device().unwrap();
        store
            .replace_log(&own, line(&own, "1").as_bytes(), |_| {})
            .unwrap();
        let good = line(OTHER, "2");
        // On many disks, a name in capitals would lead to this device's own log.
        let capitals = own.to_uppercase();
        let mut fake = Fake::default();
        for (device, log) in [
            (own.as_str(), line(&own, "forged")),
            (&capitals, line(&capitals, "forged")),
            ("../../escape", line("../../escape", "3")),
            ("copy", line("copy", "4")),
            (
                OTHER,
                format!("{}{good}nonsense\n{{\"device\"", line(&own, "5")),
            ),
        ] {
            fake.copies.insert(device.into(), log.into());
        }
        let incoming = |changed| Incoming {
            received: 1,
            changed,
            refused: Vec::new(),
            pending: Some(Vec::new()),
        };
        let expected = (incoming(1), held(1, 0, 0, None));
        assert_eq!(exchange(&store, &mut fake).unwrap(), expected);
        // No other log was even read. The own one was only compared, and is still there.
        assert_eq!(fake.read, [OTHER, &own]);
        assert_eq!(fake.copies[&own], line(&own, "forged").as_bytes());
        assert_eq!(log(&dir, &own), Some(line(&own, "1")));
        assert_eq!(log(&dir, OTHER), Some(good.clone()));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
        let events = dir.path().join("home/events");
        assert_eq!(fs::read_dir(events).unwrap().count(), 2);

        fake.copies.remove(&own);
        let expected = (incoming(0), Outgoing::Sent);
        assert_eq!(exchange(&store, &mut fake).unwrap(), expected);
        let expected = (incoming(0), Outgoing::Unchanged);
        assert_eq!(exchange(&store, &mut fake).unwrap(), expected);
        assert_eq!(fake.sent, 1);

        // Neither a log that is gone nor one without events costs what arrived.
        fake.copies.insert(OTHER.into(), b"nonsense\n".into());
        let (incoming, _) = exchange(&store, &mut fake).unwrap();
        assert_eq!((incoming.received, incoming.refused.len()), (0, 1));
        fake.copies.remove(OTHER);
        exchange(&store, &mut fake).unwrap();
        assert_eq!(log(&dir, OTHER), Some(good));
    }

    /// The whole log after a loss.
    fn merged(copy: &str, log: &str) -> String {
        let mut text = incoming_copy(copy.as_bytes(), OTHER);
        text.extend(Merge::new(copy.as_bytes(), OTHER).keep(log.as_bytes()));
        String::from_utf8(text).unwrap()
    }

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
    fn a_log_that_arrived_was_kept_whatever_the_send_said() {
        let (dir, store) = store();
        let events = dir.path().join("home/events");
        fs::create_dir_all(&events).unwrap();
        fs::write(events.join(format!("{OTHER}.jsonl")), event("1")).unwrap();
        let mut fake = Fake {
            has_marks: true,
            is_cut_off: true,
            ..Fake::default()
        };
        fake.copies.insert(OTHER.into(), event("2").into());
        let mut status = Status::load(&store);
        let look = Look::take(&store, &mut fake, &mut status, OTHER).unwrap();
        let go_on = AtomicBool::new(false);
        let replace = |fake: &mut Fake| settle::replace(&store, fake, &look, &go_on);
        assert_eq!(replace(&mut fake).unwrap_err().to_string(), "cut off");
        fake.arrives = true;
        replace(&mut fake).unwrap();
        assert_eq!(fake.copies[OTHER], look.log);
        let status = Status::load(&store);
        assert!(status.held.is_none() && status.on_its_way.is_none());
    }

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

    /// An event that readers count.
    fn event(id: &str) -> String {
        let event = json!({
            "v": 1, "id": id, "device": OTHER, "device_label": "desk", "at": 1, "host": "claude",
            "session": "s", "project": "web", "kind": "working",
        });
        format!("{event}\n")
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

    /// The reason why `extends` may leave out the name.
    #[test]
    fn what_is_sent_can_be_understood_and_replaces_a_copy_that_cannot() {
        let (dir, store) = store();
        fs::create_dir_all(dir.path().join("home")).unwrap();
        fs::write(dir.path().join("home/device-id"), OTHER).unwrap();
        let whole = event("1");
        let hidden = [
            whole.replace(r#""device_label":"desk","#, ""),
            whole.replace(r#""at":1"#, r#""at":1,"at":1"#),
        ];
        for hidden in &hidden {
            for (log, copy) in [(&whole, hidden), (hidden, &whole), (hidden, hidden)] {
                store.replace_log(OTHER, log.as_bytes(), |_| {}).unwrap();
                let mut fake = Fake::default();
                fake.copies.insert(OTHER.into(), copy.as_bytes().into());
                let (_, outgoing) = exchange(&store, &mut fake).unwrap();
                assert_eq!(outgoing, Outgoing::Sent);
                assert!(is_understood(&fake.copies[OTHER]), "{log}{copy}");
            }
        }
    }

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

    #[test]
    fn what_is_compared_tells_all_fields_apart_and_stays_small() {
        // As pairs, which is what the text has to be as good as.
        let pairs = |fields: &Fields| -> Vec<(String, super::Value)> {
            let fields = fields.iter().filter(|(name, _)| name.0 != "device_label");
            fields
                .map(|(Name(name), raw)| (name.to_string(), value(raw)))
                .collect()
        };
        let mut lines = vec![String::new()];
        for name in ["a", "a1", "", r"\u0061", "1 1 ta", "device_label"] {
            for value in [
                "1",
                "11",
                "\"1\"",
                "\"\"",
                r#""\u0031""#,
                r#""\ud800""#,
                "\"1 1 ta\"",
                "[1]",
                "null",
            ] {
                lines.push(format!("\"{name}\":{value}"));
            }
        }
        lines.extend([
            r#""a":"1","b":"2""#.into(),
            r#""b":"2","a":"1""#.into(),
            r#""a":"11 1 tb2""#.into(),
            r#""a":"1","a":"2""#.into(),
            r#""a":"2""#.into(),
        ]);
        let lines = lines.iter().map(|line| format!("{{{line}}}"));
        let lines: Vec<String> = lines.collect();
        let parsed: Vec<Fields> = lines
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let mut same = 0;
        for (one, first) in parsed.iter().zip(&lines) {
            for (other, second) in parsed.iter().zip(&lines) {
                let is_same = pairs(one) == pairs(other);
                same += usize::from(is_same);
                assert_eq!(content(one) == content(other), is_same, "{first} {second}");
            }
        }
        // Some are the same as another one, and most are not.
        assert!(
            same > lines.len() && same < lines.len() * lines.len() / 2,
            "{same}"
        );
        let fields: String = (0..10_000).map(|n| format!(",\"{n}\":0")).collect();
        let line = event("1").replace("}\n", &(fields + "}"));
        let fields: Fields = serde_json::from_str(&line).unwrap();
        let content = content(&fields);
        assert!(
            content.capacity() < 2 * line.len(),
            "{}",
            content.capacity()
        );
        assert!(
            fields
                .keys()
                .all(|Name(name)| matches!(name, Cow::Borrowed(_)))
        );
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

    #[test]
    fn the_name_of_a_device_is_the_one_in_its_last_event() {
        let [one, two] = ["1", "2"].map(|id| line(OTHER, id));
        let log = one + &two.replace("old-host.local", "desk");
        assert_eq!(last_name(log.as_bytes(), OTHER), "desk");
        assert_eq!(last_name(b"nonsense\n", OTHER), "");
    }

    #[test]
    fn a_log_that_cannot_be_replaced_is_not_reported() {
        let (dir, store) = store();
        let mut fake = Fake::default();
        fake.copies.insert(OTHER.into(), line(OTHER, "1").into());
        exchange(&store, &mut fake).unwrap();
        fake.copies.insert(OTHER.into(), line(OTHER, "2").into());
        // The draft has no place.
        let draft = dir.path().join(format!("home/events/.{OTHER}.new"));
        fs::create_dir(&draft).unwrap();
        let (incoming, _) = exchange(&store, &mut fake).unwrap();
        assert_eq!(incoming.refused.len(), 1);
        assert_eq!(witness::findings(&store), []);
        fs::remove_dir(&draft).unwrap();
        exchange(&store, &mut fake).unwrap();
        assert_eq!(witness::findings(&store).len(), 1);
    }

    #[test]
    fn a_copy_that_cannot_be_read_is_not_replaced() {
        struct Broken;
        impl Transport for Broken {
            fn refused(&mut self, _: &str) -> io::Result<Option<Vec<u8>>> {
                unreachable!()
            }

            fn devices(&mut self) -> io::Result<Vec<String>> {
                Ok(vec![OTHER.into()])
            }
            fn receive(&mut self, _: &str) -> Result<Vec<u8>, Refusal> {
                Err(Refusal::there("it is torn"))
            }
            fn mark(&mut self, _: &str) -> io::Result<Option<String>> {
                Ok(None)
            }
            fn send(
                &mut self,
                _: &str,
                _: &[u8],
                _: &mut dyn FnMut(String) -> io::Result<()>,
            ) -> io::Result<bool> {
                panic!("sent")
            }
        }
        let (dir, store) = store();
        fs::create_dir_all(dir.path().join("home")).unwrap();
        fs::write(dir.path().join("home/device-id"), OTHER).unwrap();
        store
            .replace_log(OTHER, line(OTHER, "1").as_bytes(), |_| {})
            .unwrap();
        let error = exchange(&store, &mut Broken).unwrap_err().to_string();
        assert!(
            error.contains("cannot be read: it is torn. `buddy sync keep`"),
            "{error}"
        );
    }

    #[test]
    fn a_fault_is_remembered_until_the_next_turn_of_its_device_is_over() {
        const GONE: &str = "00000000-0000-4000-8000-000000000001";
        const GOOD: &str = "00000000-0000-4000-8000-000000000002";
        const BAD: &str = "00000000-0000-4000-8000-000000000003";
        const LATE: &str = "00000000-0000-4000-8000-000000000004";
        const LAST: &str = "00000000-0000-4000-8000-000000000005";
        /// A signal comes while the log of `LATE` is read.
        struct Stopped<'a>(&'a AtomicBool);
        impl Transport for Stopped<'_> {
            fn refused(&mut self, _: &str) -> io::Result<Option<Vec<u8>>> {
                unreachable!()
            }

            fn devices(&mut self) -> io::Result<Vec<String>> {
                Ok([GOOD, BAD, LATE, LAST].map(Into::into).into())
            }
            fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal> {
                self.0.store(device == LATE, Ordering::Relaxed);
                match device {
                    GOOD => Ok(line(GOOD, "1").into()),
                    _ => Err(Refusal::here("new")),
                }
            }
            fn mark(&mut self, _: &str) -> io::Result<Option<String>> {
                Ok(None)
            }
            fn send(
                &mut self,
                _: &str,
                _: &[u8],
                _: &mut dyn FnMut(String) -> io::Result<()>,
            ) -> io::Result<bool> {
                panic!("sent")
            }
        }
        let kept_out = |faults: &[(&str, &str)]| Status {
            kept_out: faults
                .iter()
                .map(|(device, reason)| ((*device).into(), (*reason).into()))
                .collect(),
            ..Status::default()
        };
        let old = [GONE, GOOD, BAD, LATE, LAST].map(|device| (device, "old"));
        let mut status = kept_out(&old);
        // The other side was never reached.
        status.keep_out(&Incoming::default());
        assert_eq!(status, kept_out(&old));

        let (_dir, store) = store();
        let (cancelled, mut incoming) = (AtomicBool::new(false), Incoming::default());
        let mut transport = Stopped(&cancelled);
        let result = super::exchange(
            &store,
            &mut transport,
            &cancelled,
            &mut incoming,
            &mut Status::default(),
        );
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
        assert_eq!((incoming.received, incoming.refused.len()), (1, 1));
        status.keep_out(&incoming);
        let expected = [(LATE, "old"), (LAST, "old"), (BAD, "new")];
        assert_eq!(status, kept_out(&expected));
    }

    #[test]
    fn an_exchange_tells_how_many_events_the_other_side_holds() {
        /// Meanwhile, a hook adds these to the log.
        struct Slow<'a>(&'a Store, Fake, Vec<String>);
        impl Transport for Slow<'_> {
            fn refused(&mut self, _: &str) -> io::Result<Option<Vec<u8>>> {
                unreachable!()
            }

            fn devices(&mut self) -> io::Result<Vec<String>> {
                let own = self.0.device()?;
                let mut log = self.0.read_log(&own)?;
                log.extend(self.2.drain(..).flat_map(String::into_bytes));
                self.0.replace_log(&own, &log, |_| {})?;
                self.1.devices()
            }
            fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal> {
                self.1.receive(device)
            }
            fn mark(&mut self, device: &str) -> io::Result<Option<String>> {
                self.1.mark(device)
            }
            fn send(
                &mut self,
                device: &str,
                log: &[u8],
                announce: &mut dyn FnMut(String) -> io::Result<()>,
            ) -> io::Result<bool> {
                self.1.send(device, log, announce)
            }
        }
        let (dir, store) = store();
        let own = store.device().unwrap();
        let [one, two] = ["1", "2"].map(|id| line(&own, id));
        let mut slow = Slow(&store, Fake::default(), Vec::new());
        let mut status = Status::default();
        let mut exchange = |late: &[&str]| {
            slow.2 = late.iter().map(|text| (*text).into()).collect();
            let go_on = AtomicBool::new(false);
            let mut incoming = Incoming::default();
            let outgoing =
                super::exchange(&store, &mut slow, &go_on, &mut incoming, &mut status).unwrap();
            (outgoing, status.sent)
        };
        assert_eq!(exchange(&[]), (Outgoing::Empty, 0));
        // Neither a damaged line nor one that is still arriving is sent.
        let sent = exchange(&[&one, "damaged\n", &two, "damaged\n{\"device"]);
        assert_eq!(sent, (Outgoing::Sent, 2));
        assert_eq!(exchange(&[]), (Outgoing::Unchanged, 2));
        fs::remove_file(dir.path().join(format!("home/events/{own}.jsonl"))).unwrap();
        assert_eq!(exchange(&[&one]), (held(1, 0, 0, None), 2));
    }

    #[test]
    fn who_wrote_the_copy_is_known_from_its_mark_and_never_guessed() {
        let (dir, store) = store();
        fs::create_dir_all(dir.path().join("home")).unwrap();
        fs::write(dir.path().join("home/device-id"), OTHER).unwrap();
        let [one, two, three] = ["1", "2", "3"].map(|id| {
            let label = store.device_name(OTHER);
            line(OTHER, id).replace("old-host.local", &label)
        });
        let put = |log: &str| store.replace_log(OTHER, log.as_bytes(), |_| {}).unwrap();
        let sync = |fake: &mut Fake, status: &mut Status| {
            let go_on = AtomicBool::new(false);
            super::exchange(&store, fake, &go_on, &mut Incoming::default(), status)
        };
        let (mut fake, mut status) = (Fake::default(), Status::default());
        fake.has_marks = true;
        let copy = |text: &str| -> Vec<u8> { outgoing_copy(text.as_bytes(), OTHER, "x").unwrap() };
        put(&format!("{one}{two}"));
        assert_eq!(sync(&mut fake, &mut status).unwrap(), Outgoing::Sent);
        assert_eq!((status.sent, status.sending.is_none()), (2, true));
        // A loss, and an edit here.
        put(&two);
        assert_eq!(
            sync(&mut fake, &mut status).unwrap(),
            held(1, 0, 0, Some(true))
        );
        put(&format!("{one}{three}{two}"));
        assert_eq!(
            sync(&mut fake, &mut status).unwrap(),
            held(0, 0, 1, Some(true))
        );
        // Somebody added an event, took one out or changed one.
        put(&format!("{one}{two}"));
        for (forged, expected) in [
            (format!("{one}{two}{three}"), held(1, 0, 0, Some(false))),
            (two.clone(), held(0, 0, 1, Some(false))),
            (two.replace("}", ",\"at\":7}"), held(0, 1, 1, Some(false))),
        ] {
            fake.copies.insert(OTHER.into(), copy(&forged));
            assert_eq!(sync(&mut fake, &mut status).unwrap(), expected, "{forged}");
        }
        // What is no event there says nothing about the rest.
        let damaged = format!("garbage\n{two}");
        fake.copies.insert(OTHER.into(), damaged.into());
        let found = sync(&mut fake, &mut status).unwrap();
        assert_eq!(found, held(0, 0, 1, Some(false)));

        // The send seems to fail, but the copy arrives.
        fake.copies.insert(OTHER.into(), copy(&one));
        fake.is_cut_off = true;
        assert!(sync(&mut fake, &mut status).is_err());
        assert_eq!(Status::load(&store).sending, status.sending);
        fake.is_cut_off = false;
        let arrived = status.sending.clone().unwrap();
        fake.copies.insert(OTHER.into(), arrived.into());
        put(&one);
        assert_eq!(
            sync(&mut fake, &mut status).unwrap(),
            held(1, 0, 0, Some(true))
        );

        // An event only here is among the others also if one of them moved.
        put(&format!("{two}{three}{one}"));
        fake.copies
            .insert(OTHER.into(), copy(&format!("{one}{two}")));
        let found = sync(&mut fake, &mut status).unwrap();
        let Outgoing::HeldBack(why) = found else {
            panic!("{found:?}");
        };
        assert_eq!((why.difference.moved, why.difference.inserted), (1, 1));
        put(&one);
        fake.copies
            .insert(OTHER.into(), copy(&format!("{one}{two}")));

        // Nothing is known after an update or another setup, nor from a transport without marks.
        let mut fresh = Status::default();
        assert_eq!(sync(&mut fake, &mut fresh).unwrap(), held(1, 0, 0, None));
        fake.has_marks = false;
        assert_eq!(sync(&mut fake, &mut status).unwrap(), held(1, 0, 0, None));
        put(&format!("{one}{two}{three}"));
        assert_eq!(sync(&mut fake, &mut status).unwrap(), Outgoing::Sent);
        assert_eq!((status.sent, status.mark), (3, None));
    }

    /// Every state that a sync can leave, and every change of the log until the next one. Then that sync says
    /// what was true.
    #[test]
    fn between_two_syncs_nothing_untrue_is_said_about_the_log() {
        const CHANGES: [&str; 15] = [
            "nothing",
            "event added",
            "last of the copy put at the end",
            "unreadable event added readably",
            "last line gone",
            "first line gone",
            "gone and added",
            "line repeated",
            "repeats gone",
            "edited",
            "swapped",
            "as the copy",
            "emptied",
            "ID gone",
            "new ID",
        ];
        // Nothing (.), lacks (L), differs (D), repeats (R) or unknown (?), then the number of events that differ
        // if it is named, and ! if the copy is not from here.
        const TABLE: [(&str, &str); 34] = [
            ("sent", ". . . . L L ? R . ? ? . L ? ."),
            ("sent with a repeat", ". . . . L R ? R R ? R . L ? ."),
            ("lacks", "L1 ? . L L L L L L1 L L . L ? ."),
            ("lacks two", "L2 L L L L L L L L2 L2 L2 . L ? ."),
            ("lacks all", "L3 L L L L3 L3 L L3 L3 L3 L3 . L3 ? ."),
            ("set up again, failed", "L2 L L L L L L L L2 L2 L2 . L ? ."),
            ("other prints", ". . . . ? ? . . . . . . ? ? ."),
            ("differs", "D1 ? ? ? L L ? ? D1 ? ? . L ? ."),
            ("repeats here", "R R R ? L . ? R . ? . . L ? ."),
            (
                "repeats there, with a repeat",
                "R R R ? L L ? . R ? ? . L ? .",
            ),
            (
                "foreign, more",
                "L1! ?! . L! L! L! L! L! L1! L! L! . L! ? .",
            ),
            (
                "foreign, other",
                "D1! ?! ?! ?! L! L! ?! ?! D1! ?! ?! . L! ? .",
            ),
            (
                "foreign, no name",
                "D1! ?! ?! ?! L! L! ?! ?! D1! ?! ?! . L! ? .",
            ),
            (
                "foreign, repeats",
                "R! R! R! ?! L! L! ?! . R! ?! ?! . L! ? .",
            ),
            ("failed before", ". . . . L L ? R . ? ? . L ? ."),
            ("failed before, lacks", "L1 ? . L L L L L L1 L L . L ? ."),
            ("failed after, not arrived", ". . . . ? ? ? ? . ? ? ? L ? ."),
            ("failed after, arrived", ". . . . ? ? ? ? . ? ? . L ? ."),
            ("failed after a repair", ". . . . ? ? ? ? . ? ? ? L ? ."),
            (
                "branch deleted, failed after",
                ". . . . ? ? ? ? . ? ? ? ? ? .",
            ),
            ("restored", ". . . . L L ? R . ? ? . L ? ."),
            ("no record", ". . . . . . . . . . . . . . ."),
            ("old", ". . . . ? ? . . . . . . ? ? ?"),
            ("old, with a repeat", ". . . . ? ? . . ? . . . ? ? ?"),
            ("old, lacks", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ?"),
            ("kept", ". . . . L L ? R . ? ? . L ? ."),
            (
                "kept, failed",
                "L2! L! L! L! L! L! L! L! L2! L! L! . L! ? .",
            ),
            ("kept, not known", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ."),
            ("kept, arrived", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ."),
            ("kept from torn", ". . . . L L ? R . ? ? . L ? ."),
            ("kept from torn, failed", ". . . . L L ? R . ? ? L L ? ."),
            ("kept from torn, not known", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ."),
            ("kept from torn, arrived", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ."),
            (
                "kept from torn at first, not known",
                "? ? ? ? ? ? ? ? ? ? ? ? ? ? .",
            ),
        ];
        let [one, two, three, late, forged] =
            ["1", "2", "3", "late", "forged"].map(|id| line(OTHER, id));
        let whole = format!("{one}{two}{three}");
        let edit = |log: &str| log.replacen("}", ",\"at\":7}", 1);
        let mut table = Vec::new();
        for (state, _) in TABLE {
            let mut row = Vec::new();
            for change in CHANGES {
                let (dir, store) = store();
                let home = dir.path().join("home");
                fs::create_dir_all(&home).unwrap();
                fs::write(home.join("device-id"), OTHER).unwrap();
                store.set_sync_setup(b"{}").unwrap();
                let put = |log: &str| {
                    store.replace_log(OTHER, log.as_bytes(), |_| {}).unwrap();
                };
                let mut fake = Fake {
                    has_marks: true,
                    ..Fake::default()
                };
                let sync = |fake: &mut Fake| {
                    let (go_on, mut status) = (AtomicBool::new(false), Status::load(&store));
                    let result = super::exchange(
                        &store,
                        fake,
                        &go_on,
                        &mut Incoming::default(),
                        &mut status,
                    );
                    status.save(&store).unwrap();
                    result
                };
                let copy = |log: &str| outgoing_copy(log.as_bytes(), OTHER, "x").unwrap();
                let forge = |fake: &mut Fake, log: &str| {
                    fake.copies.insert(OTHER.into(), copy(log));
                };
                let old_record = |is_held_back: bool| {
                    let record = json!({"sent": 3, "is_held_back": is_held_back});
                    store
                        .set_sync_status(record.to_string().as_bytes())
                        .unwrap();
                };
                let twice = format!("{one}{whole}");
                put(if state.contains("with a repeat") {
                    &twice
                } else {
                    &whole
                });
                if state != "no record" && !state.contains("at first") {
                    assert_eq!(sync(&mut fake).unwrap(), Outgoing::Sent);
                }
                match state {
                    "sent" | "sent with a repeat" | "no record" => {}
                    "lacks" | "failed before, lacks" | "restored" | "old, lacks" => {
                        put(&format!("{one}{two}"));
                        sync(&mut fake).unwrap();
                    }
                    "lacks two" | "set up again, failed" => {
                        put(&one);
                        sync(&mut fake).unwrap();
                    }
                    "lacks all" => {
                        fs::write(home.join(format!("events/{OTHER}.jsonl")), "").unwrap();
                        sync(&mut fake).unwrap();
                    }
                    // Another build worked them out in another way.
                    "other prints" => {
                        let record = store.sync_status().unwrap().unwrap();
                        let mut record: Value = serde_json::from_slice(&record).unwrap();
                        record["prints"] = json!(PRINTS + 1);
                        record["seen"]["events"]["digest"] = json!(7);
                        store
                            .set_sync_status(record.to_string().as_bytes())
                            .unwrap();
                    }
                    "differs" => {
                        put(&edit(&whole));
                        sync(&mut fake).unwrap();
                    }
                    "repeats here" => {
                        put(&twice);
                        sync(&mut fake).unwrap();
                    }
                    "repeats there, with a repeat" => {
                        put(&whole);
                        sync(&mut fake).unwrap();
                    }
                    "foreign, more" => {
                        forge(&mut fake, &format!("{whole}{forged}"));
                        sync(&mut fake).unwrap();
                    }
                    "foreign, other" => {
                        forge(&mut fake, &edit(&whole));
                        sync(&mut fake).unwrap();
                    }
                    // It says the same as the one here, but readers skip it.
                    "foreign, no name" => {
                        let start = event("0");
                        put(&format!("{start}{whole}"));
                        let nameless = start.replace("\"device_label\":\"desk\",", "");
                        assert_ne!(nameless, start);
                        let there = [nameless.into_bytes(), copy(&twice)].concat();
                        fake.copies.insert(OTHER.into(), there);
                        sync(&mut fake).unwrap();
                    }
                    "foreign, repeats" => {
                        forge(&mut fake, &twice);
                        sync(&mut fake).unwrap();
                    }
                    "failed after, not arrived" | "failed after, arrived" => {
                        put(&format!("{whole}{late}"));
                        fake.is_cut_off = true;
                        assert!(sync(&mut fake).is_err());
                        fake.is_cut_off = false;
                        if state.ends_with(", arrived") {
                            forge(&mut fake, &format!("{whole}{late}"));
                        }
                    }
                    "failed after a repair" => {
                        put(&one);
                        sync(&mut fake).unwrap();
                        put(&format!("{whole}{late}"));
                        fake.is_cut_off = true;
                        assert!(sync(&mut fake).is_err());
                        fake.is_cut_off = false;
                    }
                    "branch deleted, failed after" => {
                        put(&format!("{one}{two}"));
                        sync(&mut fake).unwrap();
                        fake.copies.clear();
                        fake.is_cut_off = true;
                        assert!(sync(&mut fake).is_err());
                        fake.is_cut_off = false;
                    }
                    // Somebody else wrote the copy, or the log here was edited, and the user keeps the log here.
                    state if state.starts_with("kept") => {
                        if state == "kept" {
                            put(&edit(&whole));
                        } else if state.contains("torn") {
                            fake.copies.insert(OTHER.into(), TORN.into());
                        } else {
                            forge(&mut fake, &format!("{one}{forged}{two}{three}{late}"));
                        }
                        let (is_done, is_lost) = (
                            !state.contains(", "),
                            state.ends_with("not known") || state.ends_with("arrived"),
                        );
                        let mut status = Status::load(&store);
                        let look = Look::take(&store, &mut fake, &mut status, OTHER).unwrap();
                        assert_eq!(look.why.is_none(), state.contains("torn"));
                        status.save(&store).unwrap();
                        let before = held_back(&store);
                        fake.is_cut_off = !is_done;
                        fake.is_lost_then = is_lost;
                        let go_on = AtomicBool::new(false);
                        let result = settle::replace(&store, &mut fake, &look, &go_on);
                        assert_eq!(result.is_ok(), is_done);
                        if let Err(e) = result {
                            let said = e.to_string().contains("The next `buddy sync` tells");
                            assert_eq!(said, is_lost, "{e}");
                        }
                        // One that surely failed leaves nothing behind.
                        if !is_done && !is_lost {
                            assert_eq!(held_back(&store), before);
                        }
                        fake.is_cut_off = false;
                        fake.is_out_of_reach = false;
                        if state.ends_with("arrived") {
                            fake.copies.insert(OTHER.into(), look.log);
                        }
                    }
                    "failed before" => {}
                    "old" => old_record(false),
                    "old, with a repeat" => {
                        let record = json!({"sent": 4});
                        store
                            .set_sync_status(record.to_string().as_bytes())
                            .unwrap();
                    }
                    _ => panic!("{state}"),
                }
                match state {
                    // As `restore` leaves it.
                    "restored" => {
                        // The copy gained an event since.
                        let more = format!("{whole}{forged}");
                        forge(&mut fake, &more);
                        put(&more);
                        let mut status = Status::load(&store);
                        let mark = String::from_utf8(copy(&more)).unwrap();
                        status.took_over(&copy(&more), Some(mark), OTHER);
                        status.save(&store).unwrap();
                    }
                    "old, lacks" => old_record(true),
                    "failed before" | "failed before, lacks" | "set up again, failed" => {
                        if state.starts_with("set up") {
                            let status = Status::load(&store).without_attempts();
                            status.save(&store).unwrap();
                        }
                        fake.is_out_of_reach = true;
                        assert!(sync(&mut fake).is_err());
                        fake.is_out_of_reach = false;
                    }
                    _ => {}
                }

                let log = String::from_utf8(store.read_log(OTHER).unwrap()).unwrap();
                let lines: Vec<&str> = log.split_inclusive('\n').collect();
                let first = lines.first().copied().unwrap_or_default();
                let rest = lines.get(1..).unwrap_or_default().concat();
                let start = lines[..lines.len().saturating_sub(1)].concat();
                let there = fake.copies.get(OTHER).cloned().unwrap_or_default();
                match change {
                    "nothing" => {}
                    "event added" => put(&format!("{log}{}", line(OTHER, "new"))),
                    // `line` writes none that readers understand.
                    "unreadable event added readably" => put(&format!("{log}{}", event("1"))),
                    "last of the copy put at the end" => {
                        let there = std::str::from_utf8(&there).unwrap();
                        let last = there.split_inclusive('\n').next_back().unwrap_or_default();
                        put(&format!("{log}{last}"));
                    }
                    "last line gone" => put(&start),
                    "first line gone" => put(&rest),
                    "gone and added" => {
                        put(&format!("{}{}", start, line(OTHER, "new")));
                    }
                    "line repeated" => put(&format!("{}{log}", first)),
                    "repeats gone" => put(&log.replace(&format!("{one}{one}"), &one)),
                    "edited" => put(&log.replace("\"2\"", "\"2\",\"more\":1")),
                    "swapped" => put(&format!("{}{}", rest, first)),
                    "as the copy" => put(std::str::from_utf8(&there).unwrap()),
                    "emptied" => fs::write(home.join(format!("events/{OTHER}.jsonl")), "").unwrap(),
                    "ID gone" => fs::remove_file(home.join("device-id")).unwrap(),
                    "new ID" => {
                        fs::write(home.join("device-id"), OTHER.replace("0b", "0c")).unwrap();
                    }
                    _ => panic!("{change}"),
                }
                let said = held_back(&store);
                // The commands of sync say the same as `buddy status`, `hatch`, `rename` and `species`, which ask that
                // function.
                let agrees = |said: Option<HeldBack>, place: &str| {
                    let (text, is_well) = report(&store, "x", 0);
                    let has_failed = Status::load(&store).failures > 0;
                    assert_eq!(is_well, said.is_none() && !has_failed, "{place}: {text}");
                    let why = said.map(|why| why.text(store.known_device().as_deref()));
                    let line = why.map(|why| format!(": {why}."));
                    assert!(
                        line.is_none_or(|line| text.contains(&line)),
                        "{place}: {text}"
                    );
                };
                agrees(said, &format!("{state}, {change}"));
                row.push(said.map_or(".".into(), |why| {
                    let Rewrite {
                        gone,
                        changed,
                        moved,
                        inserted,
                    } = why.difference;
                    let kind = match why.kind {
                        Kind::Lacks => "L",
                        Kind::Differs => "D",
                        Kind::Repeats => "R",
                        Kind::Unknown => "?",
                    };
                    let count = Some(gone + changed + moved + inserted).filter(|&count| count > 0);
                    let count = count.map(|count| count.to_string()).unwrap_or_default();
                    let foreign = if why.is_copy_own == Some(false) {
                        "!"
                    } else {
                        ""
                    };
                    format!("{kind}{count}{foreign}")
                }));
                if change == "ID gone" {
                    continue;
                }

                // No sync can compare such a copy, so it changes nothing about what is known.
                if fake
                    .copies
                    .get(OTHER)
                    .is_some_and(|copy| copy == TORN.as_bytes())
                    && change != "new ID"
                {
                    assert!(sync(&mut fake).is_err());
                    assert_eq!(held_back(&store), said, "{state}, {change}");
                    if state.ends_with("not known") {
                        assert_eq!(said, Some(HeldBack::unknown(None)));
                    }
                    // Somebody mends the branch.
                    forge(&mut fake, &whole);
                }
                let truth = match sync(&mut fake).unwrap() {
                    Outgoing::HeldBack(why) => Some(why),
                    _ => None,
                };
                let place = format!("{state}, {change}: {said:?}, but {truth:?}");
                // After it, all of them know as much as the sync that has just told it.
                assert_eq!(held_back(&store), truth, "{place}");
                agrees(truth, &place);
                // Only a record that cannot tell may doubt a log that will be sent.
                let is_unsure = state.starts_with("old")
                    || state.contains("failed after")
                    || state.starts_with("kept")
                        && (state.ends_with("not known") || state.ends_with("arrived"));
                assert!(truth.is_some() || said.is_none() || is_unsure, "{place}");
                let Some(said) = said else {
                    // Without any record, or only an old one, silence says nothing.
                    let is_known =
                        !matches!(state, "no record" | "other prints") && !state.starts_with("old");
                    assert!(truth.is_none() || !is_known, "{place}");
                    continue;
                };
                if said.kind == Kind::Unknown {
                    assert_eq!(said.difference, Rewrite::default(), "{place}");
                    continue;
                }
                let truth = truth.expect(&place);
                match said.kind {
                    // Something else may differ too, but that much is certain.
                    Kind::Lacks if said.difference == Rewrite::default() => {
                        assert!(truth.difference.gone > 0, "{place}");
                    }
                    _ => assert_eq!(
                        (said.kind, said.difference),
                        (truth.kind, truth.difference),
                        "{place}"
                    ),
                }
                assert!(
                    said.is_copy_own
                        .is_none_or(|own| truth.is_copy_own == Some(own)),
                    "{place}"
                );
            }
            table.push((state, row.join(" ")));
        }
        let expected =
            TABLE.map(|(state, row)| (state, row.split_whitespace().collect::<Vec<_>>().join(" ")));
        assert_eq!(table, expected, "{table:#?}");
    }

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

    #[test]
    fn each_reason_has_its_text_and_only_a_loss_is_sent_to_the_restore_at_once() {
        let text = |outgoing: Outgoing| match outgoing {
            Outgoing::HeldBack(why) => why.text(Some(OTHER)),
            _ => panic!("{outgoing:?}"),
        };
        for is_copy_own in [Some(true), None] {
            let said = text(held(2, 0, 0, is_copy_own));
            assert_eq!(
                said,
                "the repository holds 2 events of this device that its log here lacks. Take them back with \
                 `buddy sync restore`"
            );
        }
        assert!(
            text(held(1, 0, 0, None))
                .contains("holds 1 event of this device that its log here lacks. Take it")
        );
        let edited = text(held(0, 1, 0, Some(true)));
        assert!(edited.starts_with(
            "the log here was changed since this device sent it: 1 event with other content. "
        ));
        for (why, start) in [
            (
                held(2, 0, 0, Some(false)),
                "the repository's copy of this device's log is not the one that was sent from here last: 2 events \
                 only there. Possible causes: ",
            ),
            (
                held(1, 2, 3, None),
                "the repository's copy of this device's log differs from the log here: 2 events with other content, \
                 1 only there, 3 only here among the others. Possible causes: ",
            ),
            (
                held(0, 0, 0, Some(false)),
                "the repository's copy of this device's log is not the one that was sent from here last. ",
            ),
        ] {
            let said = text(why);
            assert!(said.starts_with(start), "{said}");
            assert!(
                said.contains("`buddy sync keep`")
                    && said.contains(&format!("changed the branch device/{OTHER}. "))
            );
            assert_eq!(said.lines().count(), 1);
        }
    }

    #[test]
    fn logs_that_are_too_large_or_too_many_are_refused() {
        let (dir, store) = store();
        let mut fake = Fake::default();
        let mut large = line(OTHER, "1").into_bytes();
        large.resize(LARGEST_LOG as usize + 1, b'\n');
        fake.copies.insert(OTHER.into(), large);
        let (incoming, outgoing) = exchange(&store, &mut fake).unwrap();
        assert_eq!(incoming.refused.len(), 1);
        assert_eq!(outgoing, Outgoing::Empty);
        assert_eq!(log(&dir, OTHER), None);

        fake.copies.clear();
        fake.read.clear();
        for n in 0..=MOST_DEVICES {
            let device = format!("00000000-0000-4000-8000-{n:012}");
            fake.copies
                .insert(device.clone(), line(&device, "1").into());
        }
        assert!(exchange(&store, &mut fake).is_err());
        assert!(fake.read.is_empty());
        assert!(!dir.path().join("home/events").exists());
        fake.copies.pop_last();
        let (incoming, _) = exchange(&store, &mut fake).unwrap();
        assert_eq!(incoming.received, MOST_DEVICES);
    }

    #[test]
    fn a_log_too_large_to_send_still_lets_others_in() {
        let (dir, store) = store();
        let own = store.device().unwrap();
        let padding = "x".repeat(LARGEST_LOG as usize);
        let large = json!({"device": own, "padding": padding}).to_string() + "\n";
        store.replace_log(&own, large.as_bytes(), |_| {}).unwrap();
        let mut fake = Fake::default();
        fake.copies.insert(OTHER.into(), line(OTHER, "1").into());
        assert!(exchange(&store, &mut fake).is_err());
        assert_eq!(fake.sent, 0);
        assert!(log(&dir, OTHER).is_some());
    }

    const NOW: u64 = 1_800_000_000_000;

    fn after(failures: u32, seconds: u64) -> Status {
        Status {
            attempt: Some(NOW - seconds * 1000),
            failures,
            ..Status::default()
        }
    }

    #[test]
    fn something_to_send_waits_briefly_and_a_view_for_the_interval() {
        let wait = |seconds| Step::Wait(Duration::from_secs(seconds));
        for (status, requested, expected) in [
            (Status::default(), true, Step::Run),
            (Status::default(), false, Step::Run),
            (after(0, 1), true, wait(2)),
            (after(0, 3), true, Step::Run),
            (after(0, 29), false, Step::Nothing),
            (after(0, 30), false, Step::Run),
        ] {
            assert_eq!(status.step(requested, NOW), expected, "{status:?}");
        }
        // The clock was set back since.
        assert_eq!(after(0, 0).step(false, NOW - 1), Step::Run);
    }

    #[test]
    fn pauses_after_failures_double_up_to_a_limit_at_which_nobody_waits() {
        for (failures, pause) in [(1, 30), (2, 60), (3, 120), (4, 240), (5, 480), (6, 600)] {
            for requested in [true, false] {
                let expected = if requested && pause < 600 {
                    Step::Wait(Duration::from_secs(1))
                } else {
                    Step::Nothing
                };
                assert_eq!(after(failures, pause - 1).step(requested, NOW), expected);
                assert_eq!(after(failures, pause).step(requested, NOW), Step::Run);
            }
        }
        assert_eq!(after(u32::MAX, 599).step(true, NOW), Step::Nothing);
        assert_eq!(after(u32::MAX, 600).step(true, NOW), Step::Run);
    }
}
