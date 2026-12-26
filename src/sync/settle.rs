//! The two ways out when this device's log and the repository's copy of it do not fit together: `restore` takes
//! over the copy, and `keep` replaces it. Whatever cannot be told apart from somebody else's work is shown and
//! asked about first.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::background::{cancelled_by_signals, end_by_signals_while};
use crate::stdio::say;
use crate::store::Store;
use crate::transport::{LARGEST_LOG, Transport};

use super::{
    HeldBack, Kind, Merge, Setup, Status, compare, devices, extends, is_sent_understood,
    is_understood, lines_of, outgoing_copy, own_copy, run_locked, send,
};

/// How a user agrees to a change.
pub struct Consent<'a> {
    /// They did in advance.
    pub is_given: bool,
    /// Shows a question to a person and returns whether they agree. Fails if nobody can answer.
    pub ask: &'a dyn Fn(&str) -> io::Result<bool>,
}

/// What the commands say about themselves.
struct Way {
    /// What happens after a yes.
    plan: &'static str,
    question: &'static str,
    /// What was done if a signal came before anything else.
    stopped: &'static str,
    /// Whether to ask about this difference.
    asks: fn(HeldBack) -> bool,
    /// Why the command cannot do anything with what it found.
    check: fn(&Look) -> Result<(), &'static str>,
}

const RESTORE: Way = Way {
    plan: "A restore takes over the repository's version of all events there, and puts what only this device has \
           after them. If somebody else wrote that copy, its events count as this device's own from then on. The \
           log here is kept as log-before-restore.jsonl.",
    question: "Take over the repository's version?",
    stopped: "stopped by a signal, so this device's log is as it was",
    // An event that is only missing here is what a restore is for, unless the copy is known to be another one.
    asks: |why| why.is_copy_own == Some(false) || why.kind == Kind::Differs,
    check: |look| match look.copy {
        Some(_) => Ok(()),
        None => Err("the repository holds no copy of this device's log"),
    },
};

const KEEP: Way = Way {
    plan: "Keeping the log here replaces that copy with it. What only the copy holds is then gone from the \
           repository and from your other devices. The copy is saved on this device first.",
    question: "Replace the repository's copy?",
    stopped: "stopped by a signal, so nothing was replaced",
    asks: |_| true,
    check: |look| match look.log.len() as u64 {
        0 => Err(
            "this device's log holds no events, so there is nothing to keep. Nothing was changed",
        ),
        1..=LARGEST_LOG => Ok(()),
        _ => Err("this device's log is too large to send. Nothing was changed"),
    },
};

/// What one look at both sides found.
pub(super) struct Look {
    /// Where and for whom.
    setup: Option<Setup>,
    own: String,
    /// This device's log as it would be sent.
    pub(super) log: Vec<u8>,
    copy: Option<Vec<u8>>,
    mark: Option<String>,
    /// How they differ, unless the log begins with the copy.
    pub(super) why: Option<HeldBack>,
}

impl Look {
    /// Compares the two as a sync does, and remembers what that finds.
    pub(super) fn take(
        store: &Store,
        transport: &mut dyn Transport,
        status: &mut Status,
        own: &str,
    ) -> io::Result<Self> {
        let (_, has_copy) = devices(transport, own)?;
        let (copy, mark) = match has_copy {
            true => (Some(own_copy(transport, own)?), transport.mark(own)?),
            false => (None, None),
        };
        let log = outgoing_copy(&store.read_log(own)?, own, &store.device_name(own))?;
        let why = compare(status, &log, copy.as_deref(), mark.clone(), own);
        Ok(Self {
            setup: None,
            own: own.into(),
            log,
            copy,
            mark,
            why,
        })
    }

    /// Whether what a person agreed to is still what is there. The log here may have grown meanwhile, because
    /// agents go on working.
    fn is_as_in(&self, shown: &Self) -> bool {
        self.setup == shown.setup
            && self.own == shown.own
            && self.copy == shown.copy
            && self.mark == shown.mark
            && extends(&self.log, &shown.log, &self.own)
    }

    fn text(&self) -> String {
        let Some(why) = self.why else {
            return "This device's log begins with everything that the repository holds of it."
                .into();
        };
        let what = match why.is_copy_own {
            Some(false) => "is not the one that was sent from here last",
            _ => "differs from the log here",
        };
        format!(
            "The repository's copy of this device's log {what}{}.",
            why.counts()
        )
    }
}

/// Both sides, while nobody else on this device can change what is known about them.
struct There {
    lock: File,
    transport: Box<dyn Transport>,
    look: Look,
}

impl There {
    fn open(store: &Store, cancelled: &Arc<AtomicBool>, way: &Way) -> io::Result<Self> {
        let lock = store.lock_sync()?;
        // Whoever had the lock may have changed it.
        let setup = Setup::load(store)?;
        // Never a new one: the log of a new device is not what the user means.
        let Some(own) = store.known_device() else {
            return Err(io::Error::other(HeldBack::unknown(None).text(None)));
        };
        let look = || -> io::Result<_> {
            let mut transport = setup.clone().open(store, Arc::clone(cancelled))?;
            let mut status = Status::load(store);
            let mut look = Look::take(store, transport.as_mut(), &mut status, &own)?;
            look.setup = Some(setup.clone());
            status.save(store)?;
            Ok((transport, look))
        };
        let result = look();
        // Then whatever went wrong did so for this reason.
        unless_stopped(cancelled, way.stopped)?;
        let (transport, look) = result?;
        (way.check)(&look).map_err(io::Error::other)?;
        Ok(Self {
            lock,
            transport,
            look,
        })
    }
}

fn unless_stopped(cancelled: &AtomicBool, text: &str) -> io::Result<()> {
    match cancelled.load(Ordering::Relaxed) {
        true => Err(io::Error::new(ErrorKind::Interrupted, text)),
        false => Ok(()),
    }
}

/// Looks at both sides and gets the user's consent if that is needed. `None` if they do not agree.
fn agree(
    store: &Store,
    cancelled: &Arc<AtomicBool>,
    way: &Way,
    consent: Consent,
) -> io::Result<Option<There>> {
    // Without a setup, nothing is written.
    Setup::load(store)?;
    let there = There::open(store, cancelled, way)?;
    if !there.look.why.is_some_and(way.asks) {
        return Ok(Some(there));
    }
    say(&format!("{}\n{}", there.look.text(), way.plan))?;
    if consent.is_given {
        return Ok(Some(there));
    }
    // A person may take long, and hooks go on asking for syncs. So nobody has to wait for the answer, and all is
    // looked at again after it.
    let There {
        lock,
        transport,
        look: shown,
    } = there;
    drop((transport, lock));
    // Nothing has begun, so a signal may end this as it ends any program that reads.
    let is_asking = Arc::new(AtomicBool::new(true));
    end_by_signals_while(&is_asking)?;
    unless_stopped(cancelled, way.stopped)?;
    let is_agreed = (consent.ask)(way.question);
    is_asking.store(false, Ordering::SeqCst);
    if !is_agreed? {
        say("Nothing was changed.")?;
        return Ok(None);
    }
    let there = There::open(store, cancelled, way)?;
    if !there.look.is_as_in(&shown) {
        return Err(changed(&there.look));
    }
    Ok(Some(there))
}

/// Shows what is there instead of what the user agreed to.
fn changed(now: &Look) -> io::Error {
    let shown = say(&format!("\nNow: {}", now.text()));
    let text = "the repository's copy or the log here changed after you were shown the difference, so nothing was \
                replaced. Run the command again if you still want that";
    shown.err().unwrap_or_else(|| io::Error::other(text))
}

/// Takes back what the other side holds of this device's log and the log here lacks, then syncs. A signal
/// stops it before the log is replaced or after that, and then nothing more is exchanged.
pub fn restore(store: &Store, consent: Consent) -> io::Result<()> {
    const RESTORED: &str =
        "stopped by a signal. This device's log was restored, and the next sync sends it";
    // One for all that follows, or a signal between two parts would be forgotten.
    let cancelled = cancelled_by_signals()?;
    let Some(there) = agree(store, &cancelled, &RESTORE, consent)? else {
        return Ok(());
    };
    let There { lock, look, .. } = there;
    let Look {
        own,
        copy,
        mark,
        why,
        ..
    } = look;
    let copy = copy.unwrap_or_default();
    // The log is as a sync would want it from here on, also if the one that follows fails.
    let record = || {
        let mut status = Status::load(store);
        status.took_over(&copy, mark.clone(), &own);
        status.save(store)
    };
    let ending = if why.is_none() && !is_damaged(&store.read_log(&own)?, &copy, &own) {
        record()?;
        say("This device's log lacks nothing that the repository holds.")?;
        RESTORE.stopped
    } else {
        let mut merge = Merge::new(&copy, &own);
        // As it would leave again, so that this device reads the same as all others.
        let head = outgoing_copy(&copy, &own, &store.device_name(&own))?;
        let backup = store.rebuild_log(
            &own,
            &head,
            |log| merge.keep(log),
            || unless_stopped(&cancelled, RESTORE.stopped),
        )?;
        record()?;
        say(&merge.text(backup.as_deref()))?;
        RESTORED
    };
    unless_stopped(&cancelled, ending)?;
    let result = run_locked(store, lock, &cancelled, false);
    if result.is_err() {
        unless_stopped(&cancelled, ending)?;
    }
    result
}

/// Whether readers do not understand a line here, although it says the same as one of the copy that they do. A
/// comparison finds nothing then, because the line would leave as it should be.
pub(super) fn is_damaged(log: &[u8], copy: &[u8], own: &str) -> bool {
    let is_lost = |((here, _), (there, _))| !is_understood(here) && is_sent_understood(there, own);
    lines_of(log, own).zip(lines_of(copy, own)).any(is_lost)
}

/// Makes the other side hold this device's log as it is here, whatever it holds now. That is kept in a file of
/// its own. This is the only way in which an event ever leaves the other side.
pub fn keep(store: &Store, consent: Consent) -> io::Result<()> {
    let cancelled = cancelled_by_signals()?;
    let Some(there) = agree(store, &cancelled, &KEEP, consent)? else {
        return Ok(());
    };
    let There {
        lock,
        mut transport,
        look,
    } = there;
    let (Some(_), Some(copy)) = (look.why, &look.copy) else {
        say(&format!("{} There is nothing to replace.", look.text()))?;
        drop(transport);
        return run_locked(store, lock, &cancelled, true);
    };
    let saved = store.save_copy(copy)?;
    let saved = format!("The copy from before is in {}.", saved.display());
    unless_stopped(&cancelled, KEEP.stopped)?;
    if let Err(e) = replace(store, transport.as_mut(), &look, &cancelled) {
        // Whoever reads the error must know that there is one.
        say(&saved)?;
        return Err(e);
    }
    say(&format!(
        "The repository holds this device's log as it is here now.\n{saved}"
    ))
}

/// Sends the log in the place of the copy that was looked at, and of no other.
pub(super) fn replace(
    store: &Store,
    transport: &mut dyn Transport,
    look: &Look,
    cancelled: &AtomicBool,
) -> io::Result<()> {
    let mut status = Status::load(store);
    let result = send(store, transport, &mut status, &look.own, &look.log);
    status.save(store)?;
    let Err(e) = result else {
        return Ok(());
    };
    unless_stopped(
        cancelled,
        "stopped by a signal. The next `buddy sync` tells whether the repository took this log",
    )?;
    // It may have arrived all the same, or the copy was another one by then.
    let Ok(now) = Look::take(store, transport, &mut status, &look.own) else {
        let text = "The next `buddy sync` tells whether the repository took this log";
        return Err(io::Error::new(e.kind(), format!("{e}. {text}")));
    };
    status.save(store)?;
    if now.copy.as_ref() == Some(&look.log) {
        return Ok(());
    }
    if now.copy == look.copy && now.mark == look.mark {
        return Err(e);
    }
    Err(changed(&now))
}
