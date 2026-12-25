//! Exchanges event logs with the user's other devices.
//!
//! A transport only moves copies. What leaves this device and what is taken in is decided here, once
//! for every transport. So is when it happens by itself: hooks, opened bottles, a hatch and a rename send,
//! views receive.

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
use crate::events::ago;
use crate::git::{self, Git};
use crate::names::is_canonical_id;
use crate::stdio::say;
use crate::store::{self, Store};
use crate::transport::{LARGEST_LOG, Refusal, Transport};

/// Most other devices whose logs are taken in.
const MOST_DEVICES: usize = 64;

#[derive(Debug, PartialEq)]
enum Outgoing {
    Sent,
    Unchanged,
    /// This device has not recorded anything.
    Empty,
    /// The other side holds something of this device's log that the log here lacks. It stays there.
    HeldBack,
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

/// Why this device's log was not sent, and the way out.
const HELD_BACK: &str = "the repository holds events of this device that its log here lacks. Take them back \
                         with `buddy sync restore`";
/// How a sync ends that worked, but not for all logs.
const FAULT_HERE: &str = "a fault on this device kept out at least one log";

/// Takes in the logs of the other devices, then sends a copy of this device's log if that only adds to the
/// one the other side holds. What was taken in and what was not is in `incoming`, also if the rest fails.
/// Returns how much of this device's log the other side holds now too, or `None` if it holds something else.
fn exchange(
    store: &Store,
    transport: &mut dyn Transport,
    cancelled: &AtomicBool,
    incoming: &mut Incoming,
) -> io::Result<(Outgoing, Option<u64>)> {
    let own = store.device()?;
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
            let replaced = store.replace_log(&device, &log);
            replaced.map_err(|e| Refusal::here(e.to_string()))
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
    let here = store.read_log(&own)?;
    let log = outgoing_copy(&here, &own, &store.device_name(&own))?;
    let copy = if has_copy {
        own_copy(transport, &own)?
    } else {
        Vec::new()
    };
    if !extends(&log, &copy, &own) {
        return Ok((Outgoing::HeldBack, None));
    }
    let outgoing = if log.is_empty() {
        return Ok((Outgoing::Empty, Some(0)));
    } else if log.len() as u64 > LARGEST_LOG {
        let text = "this device's log is too large to send, other devices would refuse it";
        return Err(io::Error::new(ErrorKind::InvalidData, text));
    } else if transport.send(&own, &log)? {
        Outgoing::Sent
    } else {
        Outgoing::Unchanged
    };
    // A last line without its line break was not sent.
    let sent = here.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    Ok((outgoing, Some(sent as u64)))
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

/// The copy of this device's log on the other side. One that cannot be read must not be replaced.
fn own_copy(transport: &mut dyn Transport, own: &str) -> io::Result<Vec<u8>> {
    let mut copy = receive(transport, own).map_err(|refusal| {
        io::Error::other(format!(
            "the copy of this device's log cannot be read: {}",
            refusal.reason
        ))
    })?;
    // It should end with a line break. If it does not, its last line still counts.
    if copy.last().is_some_and(|&last| last != b'\n') {
        copy.push(b'\n');
    }
    Ok(copy)
}

/// Whether a log begins with everything that a copy holds of this device, line by line. The name of the
/// device does not count, because every copy carries the current one.
fn extends(log: &[u8], copy: &[u8], own: &str) -> bool {
    log.starts_with(copy) || covered(log, copy, own).is_some()
}

/// How much of the log, from its start, that takes. `None` if the log does not begin with it.
fn covered(log: &[u8], copy: &[u8], own: &str) -> Option<usize> {
    let mut lines = lines_of(log, own);
    let mut end = 0;
    for (_, fields) in lines_of(copy, own) {
        let (line, here) = lines.next()?;
        if content(here) != content(fields) {
            return None;
        }
        // Both are parts of the same log.
        end = line.as_ptr_range().end.addr() - log.as_ptr().addr();
    }
    Some(end)
}

/// A value in JSON. A text is what it says, however it is spelled, because readers take it that way too.
/// Anything else is as it was written.
type Value = Result<String, String>;
type Content = Vec<(String, Value)>;

fn value(raw: &RawValue) -> Value {
    serde_json::from_str(raw.get()).map_err(|_| raw.get().into())
}

/// What an event says, without the name its device had.
fn content(mut fields: Fields) -> Content {
    fields.remove("device_label");
    let values = fields.into_iter().map(|(name, raw)| (name, value(&raw)));
    values.collect()
}

/// What tells an event from all others: its ID, or everything it says if it has none.
fn key(fields: &Fields) -> Content {
    match fields.get("id") {
        Some(id) => vec![("id".into(), value(id))],
        None => content(fields.clone()),
    }
}

/// Puts this device's log together after a loss. Everything the copy holds comes first and as it is there, so
/// that the result extends the copy. The events that the copy does not know follow in their order.
struct Merge<'a> {
    own: &'a str,
    /// What the copy says about each event.
    copy: HashMap<Content, Content>,
    /// The events of the copy that did not turn up in the log. They come back.
    missing: HashSet<Content>,
    /// How many read as in the copy again.
    changed: usize,
    /// How many only this device had.
    kept: usize,
}

impl<'a> Merge<'a> {
    fn new(copy: &[u8], own: &'a str) -> Self {
        let mut events = HashMap::new();
        for (_, fields) in lines_of(copy, own) {
            // Readers count the first of several with the same ID.
            events
                .entry(key(&fields))
                .or_insert_with(|| content(fields));
        }
        Self {
            own,
            missing: events.keys().cloned().collect(),
            copy: events,
            changed: 0,
            kept: 0,
        }
    }

    /// What the copy lacks of a piece of the log.
    fn keep(&mut self, log: &[u8]) -> Vec<u8> {
        let mut kept = Vec::new();
        for (line, fields) in lines_of(log, self.own) {
            let key = key(&fields);
            if let Some(event) = self.copy.get(&key) {
                let is_first = self.missing.remove(&key);
                self.changed += usize::from(is_first && *event != content(fields));
            } else {
                self.kept += 1;
                kept.extend_from_slice(line);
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
            self.changed,
            self.kept
        );
        if let Some(backup) = backup {
            text += &format!("\nThe log from before is in {}.", backup.display());
        }
        text
    }
}

/// The fields of a line in a fixed order, each value as it was written. Of a repeated field, the last
/// one counts.
type Fields = BTreeMap<String, Box<RawValue>>;

/// The complete lines of a log that are JSON objects written by `device`, as they are and parsed.
fn lines_of<'a>(log: &'a [u8], device: &'a str) -> impl Iterator<Item = (&'a [u8], Fields)> {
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
        fields.insert("device_label".into(), name.clone());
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
#[derive(Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "snake_case")]
enum Setup {
    Git { url: String },
}

const HINT: &str = "run `buddy sync git <URL>`";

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
    let setup = serde_json::to_vec(&Setup::Git { url })?;
    // First what was fetched, so that it can never be taken for the new repository's.
    store.clear_sync_folder()?;
    store.forget_sync_status()?;
    store.set_sync_setup(&setup)?;
    run_locked(store, lock, &cancelled_by_signals()?, true)
}

/// How a restore ends that a signal stopped, depending on when it came.
const LEFT_ALONE: &str = "stopped by a signal, so this device's log is as it was";
const RESTORED: &str =
    "stopped by a signal. This device's log was restored, and the next sync sends it";

/// Takes back what the other side holds of this device's log and the log here lacks, then syncs. A signal
/// stops it before the log is replaced or after that, and then nothing more is exchanged.
pub fn restore(store: &Store) -> io::Result<()> {
    // Without a setup, nothing is written.
    Setup::load(store)?;
    let lock = store.lock_sync()?;
    // Whoever had the lock may have changed it.
    let setup = Setup::load(store)?;
    // One for all that follows, or a signal between two parts would be forgotten.
    let cancelled = cancelled_by_signals()?;
    let unless_stopped = |text| match cancelled.load(Ordering::Relaxed) {
        true => Err(io::Error::new(ErrorKind::Interrupted, text)),
        false => Ok(()),
    };
    let own = store.device()?;
    let copy = setup
        .open(store, Arc::clone(&cancelled))
        .and_then(|mut transport| {
            let (_, has_copy) = devices(transport.as_mut(), &own)?;
            if !has_copy {
                let text = "the repository holds no copy of this device's log";
                return Err(io::Error::other(text));
            }
            own_copy(transport.as_mut(), &own)
        });
    // Then whatever went wrong did so for this reason.
    unless_stopped(LEFT_ALONE)?;
    let copy = copy?;
    // The log is as a sync would want it from here on, also if the one that follows fails.
    let record = |sent: usize| {
        let mut status = Status::load(store);
        (status.is_held_back, status.sent) = (false, sent as u64);
        status.save(store)
    };
    let ending = if let Some(held) = covered(&store.read_log(&own)?, &copy, &own) {
        record(held)?;
        say("This device's log lacks nothing that the repository holds.")?;
        LEFT_ALONE
    } else {
        let mut merge = Merge::new(&copy, &own);
        let head = incoming_copy(&copy, &own);
        let backup = store.rebuild_log(
            &own,
            &head,
            |log| merge.keep(log),
            || unless_stopped(LEFT_ALONE),
        )?;
        // The new log begins with all of the copy.
        record(head.len())?;
        say(&merge.text(backup.as_deref()))?;
        RESTORED
    };
    unless_stopped(ending)?;
    let result = run_locked(store, lock, &cancelled, false);
    if result.is_err() {
        unless_stopped(ending)?;
    }
    result
}

/// Whether this device's log lacks events that the other side holds, as far as the record of the last syncs
/// tells. Asks nobody else, so what happened there since does not count.
pub fn has_lost_events(store: &Store) -> bool {
    if !store.has_sync_setup() {
        return false;
    }
    let status = Status::load(store);
    status.is_held_back || store.own_log_size().is_some_and(|size| size < status.sent)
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
    if outgoing == Outgoing::HeldBack {
        return Err(io::Error::other(HELD_BACK));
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
        .and_then(|mut transport| exchange(store, transport.as_mut(), cancelled, incoming));
    // What the other side has shown to hold, it holds also if a signal came right after that.
    if let Ok((_, Some(sent))) = result {
        status.sent = sent;
    }
    let result = result.map(|(outgoing, _)| outgoing);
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
        Ok(outgoing) => {
            status = Status {
                attempt: Some(now),
                success: Some(now),
                is_held_back: *outgoing == Outgoing::HeldBack,
                sent: status.sent,
                kept_out: status.kept_out,
                ..Status::default()
            }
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
    /// The last one that worked did not send this device's log, because it lacks something.
    is_held_back: bool,
    /// How many bytes of this device's log, from its start, the other side was last seen to hold. That is after
    /// a send, after finding the same there, or after comparing for a restore. A failure tells nothing new, for
    /// example a push that was refused because the copy had changed. The log only grows, so a shorter one has
    /// lost something, also if no sync has noticed yet. Another setup starts without a record.
    sent: u64,
    /// The devices whose logs were not taken in when they last had their turn, because of a fault on this one,
    /// and what that is. This does not depend on whether the rest of that attempt worked.
    kept_out: Vec<(String, String)>,
}

/// What to do about syncing without being told by the user.
#[derive(Debug, PartialEq)]
enum Step {
    Nothing,
    Wait(Duration),
    Run,
}

impl Status {
    /// A damaged record counts as none, and the next attempt replaces it.
    fn load(store: &Store) -> Self {
        let text = store.sync_status().ok().flatten();
        text.and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    fn save(&self, store: &Store) -> io::Result<()> {
        store.set_sync_status(&serde_json::to_vec(self)?)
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
    if !store.has_sync_setup() {
        say(&format!("Sync is not set up, {HINT}."))?;
        return Ok(false);
    }
    let Setup::Git { url } = Setup::load(store)?;
    let status = Status::load(store);
    say(&status.text(&git::without_login(&url), store::now()))?;
    Ok(status.failures == 0 && !status.is_held_back && status.kept_out.is_empty())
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
            Outgoing::HeldBack => "This device's log was not sent.",
        };
        format!("Received {devices}, {} changed. {own}", self.changed)
    }
}

impl Status {
    fn text(&self, address: &str, now: u64) -> String {
        let since = |at: u64| ago(now.saturating_sub(at));
        let mut text = format!("Sync is set up with {address}.\n");
        text += &match self.success {
            Some(at) => format!("It last worked {}.", since(at)),
            None => "It has not worked yet.".into(),
        };
        if let (Some(at), Some(error)) = (self.failed, &self.error) {
            text += &format!("\nThe latest attempt failed {}: {error}", since(at));
        }
        if self.is_held_back {
            text += &format!("\nThis device's log was not sent: {HELD_BACK}.");
        }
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

    const OTHER: &str = "00000000-0000-4000-8000-00000000000b";

    /// Holds copies in memory, as any transport would elsewhere.
    #[derive(Default)]
    struct Fake {
        copies: BTreeMap<String, Vec<u8>>,
        /// The devices whose logs were read.
        read: Vec<String>,
        sent: usize,
    }

    impl Transport for Fake {
        fn devices(&mut self) -> io::Result<Vec<String>> {
            Ok(self.copies.keys().cloned().collect())
        }

        fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal> {
            self.read.push(device.into());
            Ok(self.copies[device].clone())
        }

        fn send(&mut self, device: &str, log: &[u8]) -> io::Result<bool> {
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
        let (outgoing, _) = super::exchange(store, transport, &go_on, &mut incoming)?;
        Ok((incoming, outgoing))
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
        store.replace_log(&own, line(&own, "1").as_bytes()).unwrap();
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
        let expected = (incoming(1), Outgoing::HeldBack);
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
        assert_eq!((merge.missing.len(), merge.changed, merge.kept), (1, 1, 1));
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
        assert_eq!((merge.missing.len(), merge.changed, merge.kept), (0, 0, 1));
        // A text is never a number.
        let number = copy.replace("\"abc\"", "7");
        let text = copy.replace("abc", "7");
        assert!(!extends(number.as_bytes(), text.as_bytes(), OTHER));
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
    fn a_copy_that_cannot_be_read_is_not_replaced() {
        struct Broken;
        impl Transport for Broken {
            fn devices(&mut self) -> io::Result<Vec<String>> {
                Ok(vec![OTHER.into()])
            }
            fn receive(&mut self, _: &str) -> Result<Vec<u8>, Refusal> {
                Err(Refusal::there("it is torn"))
            }
            fn send(&mut self, _: &str, _: &[u8]) -> io::Result<bool> {
                panic!("sent")
            }
        }
        let (dir, store) = store();
        fs::create_dir_all(dir.path().join("home")).unwrap();
        fs::write(dir.path().join("home/device-id"), OTHER).unwrap();
        store
            .replace_log(OTHER, line(OTHER, "1").as_bytes())
            .unwrap();
        let error = exchange(&store, &mut Broken).unwrap_err().to_string();
        assert!(error.ends_with("cannot be read: it is torn"), "{error}");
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
            fn send(&mut self, _: &str, _: &[u8]) -> io::Result<bool> {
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
        let result = super::exchange(&store, &mut transport, &cancelled, &mut incoming);
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
        assert_eq!((incoming.received, incoming.refused.len()), (1, 1));
        status.keep_out(&incoming);
        let expected = [(LATE, "old"), (LAST, "old"), (BAD, "new")];
        assert_eq!(status, kept_out(&expected));
    }

    #[test]
    fn an_exchange_tells_how_much_of_the_log_the_other_side_holds() {
        /// Meanwhile, a hook adds these to the log.
        struct Slow<'a>(&'a Store, Fake, Vec<String>);
        impl Transport for Slow<'_> {
            fn devices(&mut self) -> io::Result<Vec<String>> {
                let own = self.0.device()?;
                let mut log = self.0.read_log(&own)?;
                log.extend(self.2.drain(..).flat_map(String::into_bytes));
                self.0.replace_log(&own, &log)?;
                self.1.devices()
            }
            fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal> {
                self.1.receive(device)
            }
            fn send(&mut self, device: &str, log: &[u8]) -> io::Result<bool> {
                self.1.send(device, log)
            }
        }
        let (dir, store) = store();
        let own = store.device().unwrap();
        let [one, two] = ["1", "2"].map(|id| line(&own, id));
        let mut slow = Slow(&store, Fake::default(), Vec::new());
        let mut exchange = |late: &[&str]| {
            slow.2 = late.iter().map(|text| (*text).into()).collect();
            let go_on = AtomicBool::new(false);
            super::exchange(&store, &mut slow, &go_on, &mut Incoming::default()).unwrap()
        };
        assert_eq!(exchange(&[]), (Outgoing::Empty, Some(0)));
        // A last line that is still arriving is not sent.
        let whole = (one.len() + two.len()) as u64;
        let sent = exchange(&[&one, &two, "{\"device"]);
        assert_eq!(sent, (Outgoing::Sent, Some(whole)));
        assert_eq!(exchange(&[]), (Outgoing::Unchanged, Some(whole)));
        fs::remove_file(dir.path().join(format!("home/events/{own}.jsonl"))).unwrap();
        assert_eq!(exchange(&[&one]), (Outgoing::HeldBack, None));
    }

    #[test]
    fn a_log_covers_a_copy_up_to_the_last_event_of_it() {
        let [one, two, three] = ["1", "2", "3"].map(|id| line(OTHER, id));
        let log = format!("garbage\n{one}more\n{two}{three}");
        let renamed = |text: &str| text.replace("old-host.local", "a longer name");
        let end = log.len() - three.len();
        for (copy, expected) in [
            (String::new(), Some(0)),
            (renamed(&format!("{one}{two}")), Some(end)),
            (format!("{one}{two}{three}"), Some(log.len())),
            (format!("{one}{three}"), None),
        ] {
            assert_eq!(covered(log.as_bytes(), copy.as_bytes(), OTHER), expected);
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
        store.replace_log(&own, large.as_bytes()).unwrap();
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
