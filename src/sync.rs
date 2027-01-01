//! Exchanges event logs with the user's other devices.
//!
//! A transport only moves copies. What leaves this device and what is taken in is decided here, once
//! for every transport. So is when it happens by itself: hooks, opened bottles, a hatch and
//! what changes about the Buddy send, views receive.

mod checksum;
mod difference;
mod git;
mod github;
mod lines;
mod merge;
mod reason;
mod record;
mod schedule;
mod settle;
mod setup;
mod transport;
pub mod witness;

use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::base::background::cancelled_by_signals;
use crate::base::names::is_canonical_id;
use crate::base::stdio::say;
use crate::base::time;
use crate::store::Store;

use checksum::Seen;
use difference::{extends, rewritten};
use git::Git;
use lines::{incoming_copy, last_name, outgoing_copy, whole_lines};
use record::{Status, held_back_by};
use schedule::start;
use transport::{LARGEST_LOG, Refusal, Transport};
use witness::Finding;

pub use reason::{HeldBack, Kind};
pub use record::held_back;
pub use schedule::{BACKGROUND, Receiving, background, request};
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
                let _ = witness::note(store, Finding::new(&device, &name, rewrite, time::now()));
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
    status.attempt = Some(time::now());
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
    let now = time::now();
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

/// Prints how sync is doing. Returns whether it is set up and the last attempt, if any, worked without a
/// fault on this device.
pub fn status(store: &Store) -> io::Result<bool> {
    if store.sync_setup()?.is_none() {
        say(&format!("Sync is not set up, {HINT}."))?;
        return Ok(false);
    }
    let Setup::Git { url } = Setup::load(store)?;
    let now = time::now();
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

#[cfg(test)]
mod tests;
