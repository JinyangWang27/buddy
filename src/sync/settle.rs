//! The two ways out when this device's log and the repository's copy of it do not fit together: `restore` takes
//! over the copy, and `keep` replaces it. Whatever cannot be told apart from somebody else's work is shown and
//! asked about first.

use std::borrow::Cow;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::base::background::{cancelled_by_signals, end_by_signals_while};
use crate::base::stdio::say;
use crate::store::Store;

use super::lines::{is_sent_understood, is_understood, lines_of, outgoing_copy, whole_lines};
use super::merge::{Merge, restored};
use super::reason::{HeldBack, Kind};
use super::record::Status;
use super::transport::{LARGEST_LOG, LARGEST_SAVED, Refusal, Transport};
use super::witness::Rewrite;
use super::{Setup, compare, devices, receive, run_locked, send, unreadable};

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
    plan: fn(&Look) -> String,
    question: &'static str,
    /// What was done if a signal came before anything else.
    stopped: &'static str,
    /// How the two differ for this command, if that is not how a sync sees it.
    judge: fn(&Look) -> io::Result<Option<HeldBack>>,
    /// Whether to ask before going on.
    asks: fn(&Look) -> bool,
    /// Why the command cannot do anything with what it found.
    check: fn(&Look) -> io::Result<()>,
}

const RESTORE: Way = Way {
    plan: |_| {
        "A restore takes over the repository's version of all events there, and puts what only this device has \
         after them. If somebody else wrote that copy, its events count as this device's own from then on. The \
         log here is kept as log-before-restore.jsonl."
            .into()
    },
    question: "Take over the repository's version?",
    stopped: "stopped by a signal, so this device's log is as it was",
    judge: |look| {
        let difference = restored(&look.here, &look.lines(), &look.own)?;
        let is_nothing = difference == Rewrite::default();
        if look.why.is_none() && is_nothing {
            return Ok(None);
        }
        Ok(Some(HeldBack {
            difference,
            is_copy_own: look.why.and_then(|why| why.is_copy_own),
            kind: Kind::of((!is_nothing).then_some(difference)),
        }))
    },
    // An event that is only missing here is what a restore is for, unless the copy is known to be another one.
    asks: |look| {
        let is_doubtful =
            |why: HeldBack| why.is_copy_own == Some(false) || why.kind == Kind::Differs;
        look.why.is_some_and(is_doubtful)
    },
    check: |look| match &look.copy {
        Copy::Readable(_) => Ok(()),
        Copy::Unreadable { refusal, .. } => Err(unreadable(refusal)),
        Copy::Missing => Err(io::Error::other(
            "the repository holds no copy of this device's log",
        )),
    },
};

const KEEP: Way = Way {
    plan: |look| {
        let Copy::Unreadable { raw, .. } = &look.copy else {
            return "Keeping the log here replaces that copy with it. What only the copy holds is then gone from \
                    the repository and from your other devices. The copy is saved on this device first."
                .into();
        };
        let saved = match raw {
            Some(_) => "Its file is saved on this device first, as it is.".into(),
            None => format!(
                "Nothing of it can be saved here, because there is no such file or it is larger than {} MiB.",
                LARGEST_SAVED >> 20
            ),
        };
        format!(
            "Keeping the log here replaces all that is on this device's branch with it. That is then gone from the \
             repository. {saved}"
        )
    },
    question: "Replace the repository's copy?",
    stopped: "stopped by a signal, so nothing was replaced",
    judge: |look| Ok(look.why),
    asks: |look| look.why.is_some() || matches!(look.copy, Copy::Unreadable { .. }),
    check: |look| {
        let text = match look.log.len() as u64 {
            0 => "holds no events, so there is nothing to keep",
            1..=LARGEST_LOG => return Ok(()),
            _ => "is too large to send",
        };
        Err(io::Error::other(format!(
            "this device's log {text}. Nothing was changed"
        )))
    },
};

/// What the other side holds of this device's log.
#[derive(Debug, PartialEq)]
pub(super) enum Copy {
    Missing,
    /// To the letter.
    Readable(Vec<u8>),
    /// There is something else in its place, and all of its file that can be saved.
    Unreadable {
        refusal: Refusal,
        raw: Option<Vec<u8>>,
    },
}

/// What one look at both sides found.
pub(super) struct Look {
    /// Where and for whom.
    setup: Option<Setup>,
    own: String,
    /// This device's log as it is, and as it would be sent.
    here: Vec<u8>,
    pub(super) log: Vec<u8>,
    copy: Copy,
    mark: Option<String>,
    /// How they differ, unless the log begins with the copy, or the copy cannot be read.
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
            true => {
                let copy = match receive(transport, own) {
                    Ok(copy) => Copy::Readable(copy),
                    // Nobody knows what is there, so nothing may take its place.
                    Err(refusal) if refusal.is_here => return Err(unreadable(&refusal)),
                    Err(refusal) => Copy::Unreadable {
                        refusal,
                        raw: transport.refused(own)?,
                    },
                };
                (copy, transport.mark(own)?)
            }
            false => (Copy::Missing, None),
        };
        let here = store.read_log(own)?;
        let log = outgoing_copy(&here, own, &store.device_name(own))?;
        let why = match &copy {
            Copy::Missing => compare(status, &log, None, None, own),
            Copy::Readable(copy) => {
                compare(status, &log, Some(&whole_lines(copy)), mark.clone(), own)
            }
            Copy::Unreadable { .. } => None,
        };
        Ok(Self {
            setup: None,
            own: own.into(),
            here,
            log,
            copy,
            mark,
            why,
        })
    }

    /// Whether what a person agreed to is still what is there. The log here may have grown meanwhile, because
    /// agents go on working. What was in it must be the same to the letter: the log as it would be sent does not
    /// tell whether an event can still be read here. And no new line may make another difference.
    fn is_as_in(&self, shown: &Self) -> bool {
        self.setup == shown.setup
            && self.own == shown.own
            && self.copy == shown.copy
            && self.mark == shown.mark
            && self.here.starts_with(&shown.here)
            && self.why == shown.why
    }

    /// The copy with all of its lines, or nothing.
    fn lines(&self) -> Cow<'_, [u8]> {
        match &self.copy {
            Copy::Readable(copy) => whole_lines(copy),
            _ => Cow::default(),
        }
    }

    fn text(&self) -> String {
        if let Copy::Unreadable { refusal, .. } = &self.copy {
            return format!(
                "The repository's copy of this device's log cannot be read: {}. So nothing tells how it differs \
                 from the log here, or who wrote it.",
                refusal.reason
            );
        }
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
            look.why = (way.judge)(&look)?;
            // If a send in its place gets lost, this tells that it had to replace something.
            status.save(store)?;
            Ok((transport, look))
        };
        let result = look();
        // Then whatever went wrong did so for this reason.
        unless_stopped(cancelled, way.stopped)?;
        let (transport, look) = result?;
        (way.check)(&look)?;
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
    if !(way.asks)(&there.look) {
        return Ok(Some(there));
    }
    say(&format!(
        "{}\n{}",
        there.look.text(),
        (way.plan)(&there.look)
    ))?;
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
    let copy = look.lines();
    let Look { own, mark, why, .. } = &look;
    // The log is as a sync would want it from here on, also if the one that follows fails.
    let record = || {
        let mut status = Status::load(store);
        status.took_over(&copy, mark.clone(), own);
        status.save(store)
    };
    let ending = if why.is_none() && !is_damaged(&look.here, &copy, own) {
        record()?;
        say("This device's log lacks nothing that the repository holds.")?;
        RESTORE.stopped
    } else {
        let mut merge = Merge::new(&copy, own);
        // As it would leave again, so that this device reads the same as all others.
        let head = outgoing_copy(&copy, own, &store.device_name(own))?;
        let backup = store.rebuild_log(
            own,
            &look.here,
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
    let saved = match &look.copy {
        Copy::Readable(copy) if look.why.is_some() => Some(copy),
        Copy::Unreadable { raw, .. } => raw.as_ref(),
        _ => {
            say(&format!("{} There is nothing to replace.", look.text()))?;
            drop(transport);
            return run_locked(store, lock, &cancelled, true);
        }
    };
    let saved = match saved {
        Some(copy) => format!(
            "The copy from before is in {}.",
            store.save_copy(copy)?.display()
        ),
        None => "Nothing of the copy from before was saved.".into(),
    };
    unless_stopped(&cancelled, KEEP.stopped)?;
    if let Err(e) = replace(store, transport.as_mut(), &look, &cancelled) {
        // Whoever reads the error must know that there is one.
        say(&saved)?;
        return Err(e);
    }
    say(&format!(
        "The repository holds this device's log as it is here now.\n{saved}"
    ))?;
    if let Copy::Readable(_) = look.copy {
        return Ok(());
    }
    // The syncs before could not even compare, and are on record as failed.
    drop(transport);
    run_locked(store, lock, &cancelled, true)
}

/// Sends the log in the place of the copy that was looked at, and of no other.
pub(super) fn replace(
    store: &Store,
    transport: &mut dyn Transport,
    look: &Look,
    cancelled: &AtomicBool,
) -> io::Result<()> {
    let mut status = Status::load(store);
    let before = status.clone();
    // On record together with what is on its way, so that also a run that is killed leaves it.
    status.is_replacing = true;
    let result = send(store, transport, &mut status, &look.own, &look.log);
    // What arrived or was there already is known.
    status.is_replacing = result.is_err();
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
    if let Copy::Unreadable { .. } = now.copy {
        // This log can be read, so it is not there. No comparison has said so.
        (status.on_its_way, status.sending) = (before.on_its_way, before.sending);
        status.is_replacing = before.is_replacing;
    }
    status.save(store)?;
    if matches!(&now.copy, Copy::Readable(copy) if *copy == look.log) {
        return Ok(());
    }
    if now.copy == look.copy && now.mark == look.mark {
        return Err(e);
    }
    Err(changed(&now))
}
