//! The event logs as files: add to this device's own, take in those of others, and replace one without losing an event
//! that comes meanwhile.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::slice;
use std::thread;
use std::time::Duration;

use crate::base::files::{
    Access, close_to_others, create_private, for_user_only, read_if_any, replace_file,
};
use crate::events::Event;

use super::Store;

/// How much of the log's end to search for a session's last state, so hooks stay fast.
pub(super) const TAIL: u64 = 64 * 1024;

/// How long an event waits for its log. A hook must not hang because another process does.
const HOOK_PATIENCE: Duration = Duration::from_millis(200);
/// For the test that adds up the waits of a hook.
#[cfg(test)]
pub const LONGEST_APPEND: Duration = HOOK_PATIENCE;
/// How often an event that was written without the lock is added again before it counts as lost.
const ADDITIONS: usize = 3;
/// How long the replacement of this device's log waits for events that are being written.
const REPLACE_PATIENCE: Duration = Duration::from_secs(5);

/// An event that `append` has added.
pub struct Written<'a> {
    pub(super) event: &'a Event,
    /// How long the log was right before. The event and all later ones come after that, unless the log was
    /// replaced since.
    pub(super) start: u64,
}

impl Store {
    /// The last state this device recorded for a session, if it is recent enough to matter.
    pub fn last_state(&self, device: &str, host: &str, session: &str) -> Option<Event> {
        self.last_state_in(TAIL, device, host, session)
    }

    /// The last state this device recorded for a session, however much of others came after it.
    pub fn last_state_ever(&self, device: &str, host: &str, session: &str) -> Option<Event> {
        self.last_state(device, host, session)
            .or_else(|| self.last_state_in(u64::MAX, device, host, session))
    }

    /// Looks only at that many bytes at the end of the log.
    fn last_state_in(&self, end: u64, device: &str, host: &str, session: &str) -> Option<Event> {
        let mut file = File::open(self.log(device)).ok()?;
        let start = file.metadata().ok()?.len().saturating_sub(end);
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut log = Vec::new();
        file.read_to_end(&mut log).ok()?;
        // What follows the last line break is unfinished, and readers ignore it too.
        log.truncate(complete(&log));
        states_of(&log, host, session).last()
    }

    /// Whether the session of this event has no later one that says how it is. An error means that nobody
    /// knows, and then the event must not count as the latest.
    pub fn is_latest(&self, written: &Written) -> io::Result<bool> {
        let own = written.event;
        let read_from = |start| {
            let options = OpenOptions::new().read(true).clone();
            let mut log = Vec::new();
            open_present(&options, &self.log(&own.device))
                .and_then(|mut file| {
                    file.seek(SeekFrom::Start(start))?;
                    file.read_to_end(&mut log)
                })
                .map_err(|e| unreadable(&own.device, &e))?;
            // A line that is still being written belongs to a hook that comes to the record of panes later.
            log.truncate(complete(&log));
            Ok::<_, io::Error>(log)
        };
        // Nearly always nothing of the session follows, and what was added since tells that.
        let added = read_from(written.start)?;
        let mut since = states_of(&added, &own.host, &own.session).skip_while(|e| e.id != own.id);
        if since.next().is_some() && since.next().is_none() {
            return Ok(true);
        }
        // What follows may be there for the second time, and then it counts where it came first. Or the log was
        // replaced by a shorter one. Only all of it can tell.
        let log = read_from(0)?;
        let mut since = states_of(&log, &own.host, &own.session).skip_while(|e| e.id != own.id);
        match since.next() {
            Some(_) => Ok(since.next().is_none()),
            None => Err(io::Error::other("the log lost the event again")),
        }
    }

    /// Adds one line to the log of the device that wrote the event.
    pub fn append<'a>(&self, event: &'a Event) -> io::Result<Written<'a>> {
        let start = self.append_all(&event.device, slice::from_ref(event))?;
        Ok(Written { event, start })
    }

    /// Adds a line for each of these events to the log of the device that wrote them all, in one write. Returns how
    /// long the log was right before. Some of them may count although this fails: the first ones if the disk is full, and
    /// any if the log was replaced again and again.
    pub fn append_all(&self, device: &str, events: &[Event]) -> io::Result<u64> {
        debug_assert!(events.iter().all(|event| event.device == device));
        self.prepare_events()?;
        // Shared with other events. It keeps `rebuild_log` from replacing the log meanwhile.
        let lock = self.lock_with("log.lock", "", HOOK_PATIENCE, File::try_lock_shared);
        let log = self.open_log(device)?;
        let start = log.metadata()?.len();
        let mut log = Some(log);
        self.write_events(device, events, lock.is_ok(), |lines| {
            // Later, another one may be in its place.
            let mut log = log.take().map_or_else(|| self.open_log(device), Ok)?;
            add_lines(&mut log, lines)
        })?;
        Ok(start)
    }

    /// Writes these events with `add`, which adds lines to the log of this device as it is then.
    fn write_events(
        &self,
        device: &str,
        events: &[Event],
        has_lock: bool,
        mut add: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut lines = Vec::with_capacity(events.len());
        for event in events {
            let mut line = serde_json::to_vec(event)?;
            line.push(b'\n');
            lines.push(line);
        }
        add(&lines.concat())?;
        if has_lock {
            return Ok(());
        }
        // The events are worth more than the lock, but may have gone into a log that was just replaced.
        self.ensure(device, events.iter().zip(lines).collect(), add)
    }

    /// Adds the lines of events that were written without the lock again, with `add`, as long as the log does not hold
    /// them. `rebuild_log` looks into the old log once more after it has replaced it. So whichever of the two comes last
    /// finds an event. If both do, it is there twice, and readers count it once.
    ///
    /// Each addition is looked for in turn, so this only succeeds if the log held every event at some time after it was
    /// written, or if nobody can tell. It fails if the log is replaced each time.
    fn ensure(
        &self,
        device: &str,
        mut missing: Vec<(&Event, Vec<u8>)>,
        mut add: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        for additions_left in (0..=ADDITIONS).rev() {
            // They were written, and nothing says that they are lost.
            let Ok(log) = self.read_log(device) else {
                return Ok(());
            };
            for written in log.rsplit(|&b| b == b'\n').filter_map(Event::parse) {
                missing.retain(|(event, _)| event.id != written.id);
                if missing.is_empty() {
                    return Ok(());
                }
            }
            if additions_left > 0 {
                let lines: Vec<_> = missing.iter().map(|(_, line)| line.as_slice()).collect();
                add(&lines.concat())?;
            }
        }
        let text =
            "this device's log was replaced again and again, so what was just recorded may be lost";
        Err(io::Error::other(text))
    }

    /// Closes the last line of this device's log if a write was interrupted right before its line break. The
    /// event counts from then on. The next event would do the same, but whoever decides by the logs what to
    /// write has to know it before. Returns whether there was anything to close.
    pub fn close_last_line(&self) -> io::Result<bool> {
        let Some(device) = self.known_device() else {
            return Ok(false);
        };
        let log = self.read_log(&device)?;
        if log.is_empty() || log.ends_with(b"\n") {
            return Ok(false);
        }
        let busy = "`buddy sync restore` is replacing this device's log";
        let _lock = self.lock_with("log.lock", busy, HOOK_PATIENCE, File::try_lock_shared)?;
        add_lines(&mut self.open_log(&device)?, b"")?;
        Ok(true)
    }

    /// Opens a log to add to it. Creates it if there is none.
    pub(super) fn open_log(&self, device: &str) -> io::Result<File> {
        let mut options = OpenOptions::new();
        for_user_only(options.read(true).append(true).create(true));
        let log = open_present(&options, &self.log(device))?;
        close_to_others(&log);
        Ok(log)
    }

    /// A device's log as it is, empty if there is none.
    pub fn read_log(&self, device: &str) -> io::Result<Vec<u8>> {
        let log = read_if_any(&self.log(device)).map_err(|e| unreadable(device, &e))?;
        Ok(log.unwrap_or_default())
    }

    /// Replaces the log of another device with a copy that arrived. Returns whether it differed. If so,
    /// `compare` gets the old one before that. One that cannot be read is replaced too, because it is only an
    /// older copy. The caller checks the ID with `is_canonical_id` and holds the lock from `lock_sync`.
    pub fn replace_log(
        &self,
        device: &str,
        log: &[u8],
        compare: impl FnOnce(&[u8]),
    ) -> io::Result<bool> {
        let old = self.read_log(device);
        match &old {
            Ok(old) if old == log => return Ok(false),
            Ok(old) => compare(old),
            Err(_) => {}
        }
        // Readers skip hidden files, and see the old log or the new one, never a part.
        let draft = self.events().join(format!(".{device}.new"));
        let result = self
            .prepare_events()
            .and_then(|()| replace_file(&self.log(device), &draft, log, &Access::Private, false));
        let Err(e) = result else {
            return Ok(true);
        };
        // What is in the way says more than that it stayed there, and `buddy status` says the same.
        old?;
        let text = format!("cannot replace the event log \"{device}.jsonl\": {e}");
        Err(io::Error::new(e.kind(), text))
    }

    /// Keeps a copy of this device's log that is about to disappear from the other side. Returns its path. If one of
    /// those that are there says the same, that one stays the only one. Otherwise the number after the highest one is
    /// next, so none is ever replaced, and later ones have higher numbers whatever was deleted before them. The
    /// caller holds the lock from `lock_sync`.
    pub fn save_copy(&self, copy: &[u8]) -> io::Result<PathBuf> {
        // Outside `events/`, where it would count as a log.
        let path = |number: u64| self.home.join(format!("copy-before-keep-{number}.jsonl"));
        // Without a number, so that the next run finds one that was cut short and is as large as a copy.
        let draft = self.home.join("copy-before-keep.jsonl.new");
        let _ = fs::remove_file(&draft);
        let mut numbers = Vec::new();
        for entry in fs::read_dir(&self.home)? {
            let name = entry?.file_name();
            let number = name
                .to_str()
                .and_then(|name| name.strip_prefix("copy-before-keep-"))
                .and_then(|name| name.strip_suffix(".jsonl"))
                .and_then(|number| number.parse::<u64>().ok());
            numbers.extend(number);
        }
        numbers.sort_unstable();
        for &number in &numbers {
            let path = path(number);
            // They can be large, so only one that may be the same is read. One that cannot be read is another one. So
            // is a link: what it leads to belongs to somebody else, who may change or delete it.
            let is_candidate = fs::symlink_metadata(&path)
                .is_ok_and(|found| found.is_file() && found.len() == copy.len() as u64);
            if is_candidate && fs::read(&path).is_ok_and(|old| old == copy) {
                return Ok(path);
            }
        }
        let result = create_private(&draft)
            .and_then(|mut file| file.write_all(copy).and_then(|()| file.sync_all()))
            .and_then(|()| {
                let mut last = numbers.last().copied().unwrap_or(0);
                loop {
                    last = last.checked_add(1).ok_or_else(|| {
                        let text = "cannot save the repository's copy, because there is no number after that of \
                                    copy-before-keep-18446744073709551615.jsonl. Give that file another name";
                        io::Error::other(text)
                    })?;
                    let path = path(last);
                    // Unlike a rename, a link never takes the place of anything, whatever the scan has missed.
                    match fs::hard_link(&draft, &path) {
                        Ok(()) => return Ok(path),
                        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                        Err(e) => return Err(e),
                    }
                }
            });
        let _ = fs::remove_file(&draft);
        result
    }

    /// Replaces this device's own log with `head` and what `keep` leaves of the log from before. `keep` gets
    /// that in pieces of whole lines, because events may be added all the time and none may get lost. The log
    /// from before is kept too, and its path is returned if there was one. `confirm` is asked right before
    /// anything is replaced, and if it fails, everything stays as it was. So it does if the log does not begin with
    /// `seen` any more, which is what the caller decided by. The caller holds the lock from
    /// `lock_sync`.
    pub fn rebuild_log(
        &self,
        device: &str,
        seen: &[u8],
        head: &[u8],
        mut keep: impl FnMut(&[u8]) -> Vec<u8>,
        confirm: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<Option<PathBuf>> {
        self.prepare_events()?;
        let old = self.read_log(device)?;
        if !old.starts_with(seen) {
            return Err(changed_meanwhile());
        }
        let draft = self.events().join(format!(".{device}.new"));
        // Outside `events/`, where it would count as a log.
        let backup = self.home.join("log-before-restore.jsonl");
        let backup_draft = backup.with_extension("jsonl.new");
        let replace = || {
            confirm()?;
            if !old.is_empty() {
                fs::rename(&backup_draft, &backup)?;
            }
            fs::rename(&draft, self.log(device))
        };
        let result = create_private(&backup_draft)
            .and_then(|mut file| file.write_all(&old))
            .and_then(|()| self.swap_log(device, &draft, head, &old, &mut keep, replace));
        // What is left of them.
        let _ = fs::remove_file(&draft);
        let _ = fs::remove_file(&backup_draft);
        result.map(|()| (!old.is_empty()).then_some(backup))
    }

    fn swap_log(
        &self,
        device: &str,
        draft: &Path,
        head: &[u8],
        old: &[u8],
        keep: &mut dyn FnMut(&[u8]) -> Vec<u8>,
        replace: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        // What takes long comes before the lock.
        let start = complete(old);
        let mut new = create_private(draft)?;
        new.write_all(head)?;
        new.write_all(&keep(&old[..start]))?;
        // A power cut after the rename must not leave a log that is only partly on the disk. What is added under
        // the lock is not flushed, like any event a hook adds: that can take long, and hooks would wait.
        new.sync_all()?;

        let busy = "events are being added to this device's log all the time, so it was left as it is. Try again";
        let _lock = self.lock("log.lock", busy, REPLACE_PATIENCE)?;
        // If there is no log yet, an event without the lock must not create one that nobody looks into.
        let mut file = self.open_log(device)?;
        let mut log = Vec::new();
        file.read_to_end(&mut log)?;
        if !log.starts_with(old) {
            return Err(changed_meanwhile());
        }
        let end = complete(&log);
        new.write_all(&keep(&log[start..end]))?;
        drop(new);
        replace()?;

        // Events that came without the lock since the log was read, and a last line without its line break.
        file.seek(SeekFrom::Start(end as u64))?;
        let mut late = Vec::new();
        file.read_to_end(&mut late)?;
        if !late.is_empty() && !late.ends_with(b"\n") {
            late.push(b'\n');
        }
        let late = keep(&late);
        if late.is_empty() {
            return Ok(());
        }
        self.open_log(device)
            .and_then(|mut log| add_lines(&mut log, &late))
            .map_err(|e| {
                let text = "this device's log was restored, but without the last events recorded meanwhile";
                io::Error::new(e.kind(), format!("{text}: {e}"))
            })
    }
}

/// Opens a file that should be there or be created. While another file takes its place, macOS may say that
/// there is none.
pub(super) fn open_present(options: &OpenOptions, path: &Path) -> io::Result<File> {
    for _ in 0..20 {
        match options.open(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => thread::yield_now(),
            result => return result,
        }
    }
    options.open(path)
}

/// How much of a log is whole lines.
pub(super) fn complete(log: &[u8]) -> usize {
    log.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1)
}

/// The events that say how a session is, in the order of the log. One that is there twice stands where it came
/// first, as in `in_order`.
fn states_of(log: &[u8], host: &str, session: &str) -> impl Iterator<Item = Event> {
    let mut seen = HashSet::new();
    log.split(|&b| b == b'\n')
        .filter_map(Event::parse)
        .filter(move |e| e.host == host && e.session == session && e.kind.is_of_session())
        .filter(move |e| seen.insert(e.id.clone()))
}

fn changed_meanwhile() -> io::Error {
    io::Error::other("this device's log was changed meanwhile, so it was left as it is. Try again")
}

fn unreadable(device: &str, e: &io::Error) -> io::Error {
    let text = format!("cannot read the event log \"{device}.jsonl\": {e}");
    io::Error::new(e.kind(), text)
}

/// Adds whole lines to the end of a log.
pub(super) fn add_lines(log: &mut File, lines: &[u8]) -> io::Result<()> {
    let mut text = Vec::new();
    // Close a line that an earlier write left unfinished, or the next one is lost with it.
    let mut last = *b"\n";
    if log.metadata()?.len() > 0 {
        log.seek(SeekFrom::End(-1))?;
        log.read_exact(&mut last)?;
    }
    if last != *b"\n" {
        text.push(b'\n');
    }
    text.extend_from_slice(lines);
    if text.is_empty() {
        return Ok(());
    }
    // One write in append mode keeps lines from concurrent hooks whole.
    if log.write(&text)? != text.len() {
        return Err(io::Error::new(ErrorKind::WriteZero, "event was cut short"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use crate::events::Kind;

    use super::super::tests::{event, line, store};
    use super::*;

    /// What `append_all` does after it has written this event without the lock.
    fn ensure(store: &Store, event: &Event) -> io::Result<()> {
        let device = &event.device;
        store.ensure(device, vec![(event, line(event).into())], |lines| {
            add_lines(&mut store.open_log(device)?, lines)
        })
    }

    /// The IDs in a log, in its order, each as often as it is there.
    fn ids(store: &Store, device: &str) -> Vec<String> {
        let log = store.read_log(device).unwrap();
        let events = log.split(|&b| b == b'\n').filter_map(Event::parse);
        events.map(|event| event.id).collect()
    }

    #[test]
    fn no_event_is_lost_whenever_it_comes_while_the_log_is_replaced() {
        for has_log in [true, false] {
            let (_dir, store) = store();
            let device = store.device().unwrap();
            let add = |id: &str| {
                store.append(&event(&device, id, Kind::Working)).unwrap();
            };
            if has_log {
                add("old");
            }
            let old = store.read_log(&device).unwrap();
            let head = line(&event(&device, "head", Kind::Working));
            let mut slow = None;
            let mut step = 0;
            let backup = store.rebuild_log(
                &device,
                b"",
                head.as_bytes(),
                |log| {
                    step += 1;
                    match step {
                        // Before the lock, so this one does not have to wait for it.
                        1 => {
                            // A program that another test starts holds a copy of every open file until it runs, also of
                            // the lock of "old". `rebuild_log` itself would hold it all this time.
                            let patience = Duration::from_secs(30);
                            let lock = store.lock("log.lock", "", patience);
                            drop(lock.expect("the log is worked out without the lock"));
                            add("before");
                        }
                        // The log was read for the last time, and an event that gets no lock still goes into it.
                        2 => {
                            assert!(store.lock("log.lock", "", Duration::ZERO).is_err());
                            add("under");
                            slow = Some(store.open_log(&device).unwrap());
                        }
                        // The new log is there, and nobody looks into the old one again.
                        _ => {
                            let late = event(&device, "late", Kind::Working);
                            let text = line(&late);
                            add_lines(slow.as_mut().unwrap(), text.as_bytes()).unwrap();
                            ensure(&store, &late).unwrap();
                            // Once is enough.
                            ensure(&store, &late).unwrap();
                        }
                    }
                    log.to_vec()
                },
                || Ok(()),
            );
            assert_eq!(step, 3);
            let mut expected = vec!["head", "old", "before", "late", "under"];
            expected.retain(|id| has_log || *id != "old");
            assert_eq!(ids(&store, &device), expected);
            let backup = backup.unwrap().map(|path| fs::read(path).unwrap());
            assert_eq!(backup, has_log.then_some(old));
        }
    }

    #[test]
    fn many_events_at_once_survive_a_log_that_is_replaced_again_and_again() {
        let (_dir, store) = store();
        let device = store.device().unwrap();
        // How many events each writer is done with.
        let done = [const { AtomicUsize::new(0) }; 4];
        thread::scope(|scope| {
            let write = |writer: usize| {
                let (store, device, done) = (&store, &device, &done[writer]);
                scope.spawn(move || {
                    for n in 0..50 {
                        let event = event(device, &format!("{writer}-{n}"), Kind::Working);
                        if writer.is_multiple_of(2) {
                            store.append(&event).unwrap();
                        } else {
                            // As if it never got the lock. The folder comes first, as in `append`.
                            store.prepare_events().unwrap();
                            let text = line(&event);
                            let mut log = store.open_log(device).unwrap();
                            add_lines(&mut log, text.as_bytes()).unwrap();
                            ensure(store, &event).unwrap();
                        }
                        done.fetch_add(1, Ordering::Relaxed);
                    }
                })
            };
            let writers = [0, 1, 2, 3].map(write);
            for _ in 0..7 {
                // `ensure` brings an event back three times, and each time takes another new log to lose it again.
                for _ in 0..3 {
                    store
                        .rebuild_log(&device, b"", b"", <[u8]>::to_vec, || Ok(()))
                        .unwrap();
                }
                // So an event that is being written now may not meet a fourth one.
                let before = done.each_ref().map(|done| done.load(Ordering::Relaxed));
                for ((writer, done), before) in writers.iter().zip(&done).zip(before) {
                    while !writer.is_finished() && done.load(Ordering::Relaxed) == before {
                        thread::sleep(Duration::from_millis(1));
                    }
                }
            }
        });
        let ids: HashSet<String> = ids(&store, &device).into_iter().collect();
        assert_eq!(ids.len(), 200);
    }

    #[test]
    fn an_event_without_the_lock_is_looked_for_after_each_time_it_was_written_and_a_loss_is_told() {
        let events = ["1", "2", "3"].map(|id| event("a", id, Kind::Working));
        let all = ["1", "2", "3"];
        // How often the log is replaced right after something was added, and what the new one holds of the events.
        for (replaced, kept, has_lock) in [
            (0, 0, false),
            (3, 0, false),
            (4, 0, false),
            (4, 1, false),
            // With it, nothing can replace the log, so nobody looks.
            (1, 0, true),
        ] {
            let (_dir, store) = store();
            store.prepare_events().unwrap();
            let mut added = Vec::new();
            let result = store.write_events("a", &events, has_lock, |lines| {
                add_lines(&mut store.open_log("a")?, lines)?;
                added.push(ids(&store, "a"));
                if added.len() <= replaced {
                    let new: String = events[..kept].iter().map(line).collect();
                    fs::write(store.log("a"), new)?;
                }
                Ok(())
            });
            let is_lost = replaced > ADDITIONS;
            assert_eq!(result.is_err(), is_lost, "{replaced}");
            // One that is there is not added again, and the others do not wait for it.
            let times = if has_lock {
                1
            } else {
                (replaced + 1).min(1 + ADDITIONS)
            };
            assert_eq!(added, vec![all; times]);
            if is_lost {
                assert_eq!(ids(&store, "a"), all[..kept]);
            }
        }
    }

    #[test]
    fn an_event_needs_no_lock_but_a_new_log_does() {
        let (_dir, store) = store();
        let device = store.device().unwrap();
        // Something that can never be locked.
        fs::create_dir(store.home.join("log.lock")).unwrap();
        for id in ["1", "2"] {
            store.append(&event(&device, id, Kind::Working)).unwrap();
        }
        let old = store.read_log(&device).unwrap();
        assert!(
            store
                .rebuild_log(&device, b"", b"", |_| Vec::new(), || Ok(()))
                .is_err()
        );
        assert_eq!(store.read_log(&device).unwrap(), old);
        assert_eq!(ids(&store, &device), ["1", "2"]);
        assert_eq!(fs::read_dir(store.events()).unwrap().count(), 1);
    }

    #[test]
    fn a_log_that_is_not_replaced_after_all_leaves_everything_as_it_was() {
        let (_dir, store) = store();
        let device = store.device().unwrap();
        store.append(&event(&device, "1", Kind::Working)).unwrap();
        let backup = store.home.join("log-before-restore.jsonl");
        fs::write(&backup, "from an earlier time").unwrap();
        let old = store.read_log(&device).unwrap();
        let stop = || Err(ErrorKind::Interrupted.into());
        // Nor if somebody edited it since the caller looked.
        let seen = [&old[..], b"more"].concat();
        let result = store.rebuild_log(&device, &seen, b"", |_| panic!(), || panic!());
        assert_eq!(
            result.unwrap_err().to_string(),
            changed_meanwhile().to_string()
        );
        let result = store.rebuild_log(&device, &old, b"", |_| Vec::new(), stop);
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
        assert_eq!(store.read_log(&device).unwrap(), old);
        assert_eq!(fs::read(&backup).unwrap(), b"from an earlier time");
        assert_eq!(fs::read_dir(store.events()).unwrap().count(), 1);
        // The ID, the logs, their lock and that file.
        assert_eq!(fs::read_dir(&store.home).unwrap().count(), 4);
    }

    #[test]
    fn an_event_is_found_in_the_log_however_its_id_is_spelled() {
        let (_dir, store) = store();
        let event = event("a", "abc", Kind::Working);
        let text = line(&event);
        fs::create_dir_all(store.events()).unwrap();
        let spelled = text.replace("abc", "\\u0061bc");
        fs::write(store.log("a"), &spelled).unwrap();
        ensure(&store, &event).unwrap();
        assert_eq!(store.read_log("a").unwrap(), spelled.as_bytes());
    }

    #[test]
    fn a_log_that_somebody_edits_meanwhile_is_not_replaced() {
        let (_dir, store) = store();
        let device = store.device().unwrap();
        store.append(&event(&device, "1", Kind::Working)).unwrap();
        let error = store.rebuild_log(
            &device,
            b"",
            b"",
            |log| {
                fs::write(store.log(&device), "edited\n").unwrap();
                log.to_vec()
            },
            || Ok(()),
        );
        assert!(error.unwrap_err().to_string().contains("changed meanwhile"));
        assert_eq!(store.read_log(&device).unwrap(), b"edited\n");
        assert_eq!(fs::read_dir(store.events()).unwrap().count(), 1);
    }

    #[test]
    fn an_event_that_is_there_twice_is_the_last_state_only_where_it_came_first() {
        let (_dir, store) = store();
        let work = event("a", "1", Kind::Working);
        for event in [&work, &event("a", "2", Kind::Ended), &work] {
            store.append(event).unwrap();
        }
        let last = store.last_state("a", &work.host, &work.session).unwrap();
        assert_eq!(last.id, "2");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_no_saved_copy_and_nothing_is_written_through_it() {
        use std::os::unix::fs::symlink;

        let (dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let name = |number: u32| store.home.join(format!("copy-before-keep-{number}.jsonl"));
        let (target, nowhere) = (dir.path().join("target"), dir.path().join("nowhere"));
        fs::write(&target, "aa").unwrap();
        symlink(&target, name(1)).unwrap();
        symlink(&nowhere, name(2)).unwrap();
        assert_eq!(store.save_copy(b"aa").unwrap(), name(3));
        assert_eq!(store.save_copy(b"aa").unwrap(), name(3));
        // Nor through one in the place of the draft.
        symlink(&target, store.home.join("copy-before-keep.jsonl.new")).unwrap();
        assert_eq!(store.save_copy(b"bb").unwrap(), name(4));
        fs::write(&target, "changed").unwrap();
        assert_eq!(fs::read(name(3)).unwrap(), b"aa");
        assert!(fs::symlink_metadata(name(3)).unwrap().is_file());
        assert!(!nowhere.exists());
        // Another name of the same file is as good as the file.
        fs::hard_link(name(4), name(5)).unwrap();
        fs::remove_file(name(4)).unwrap();
        assert_eq!(store.save_copy(b"bb").unwrap(), name(5));
    }

    #[test]
    fn a_copy_is_saved_once_and_under_a_number_that_was_not_there() {
        let (dir, store) = store();
        let home = &store.home;
        fs::create_dir_all(home).unwrap();
        let name = |number: &str| home.join(format!("copy-before-keep-{number}.jsonl"));
        let save = |copy: &str| store.save_copy(copy.as_bytes()).unwrap();
        for (number, copy) in [("1", "aa"), ("2", "bb"), ("3", "cc")] {
            assert_eq!(save(copy), name(number));
        }
        fs::remove_file(name("1")).unwrap();
        assert_eq!(save("cc"), name("3"));
        assert_eq!(save("bb"), name("2"));
        assert!(!name("1").exists());
        assert_eq!(save("aa"), name("4"));
        // Whatever else has such a name stays, and nothing waits for it.
        fs::create_dir(name("6")).unwrap();
        for other in ["x", "", "-9", "99999999999999999999", "8.jsonl"] {
            fs::write(name(other), "dd").unwrap();
        }
        // A run was ended while it wrote.
        let draft = home.join("copy-before-keep.jsonl.new");
        fs::write(&draft, "half").unwrap();
        assert_eq!(save("dd"), name("7"));
        assert!(!draft.exists());
        fs::write(&draft, "half").unwrap();
        assert_eq!(save("dd"), name("7"));
        assert!(!draft.exists());
        assert_eq!(fs::read(name("3")).unwrap(), b"cc");

        // Numbers have no end that a copy could fall behind.
        let high = u64::from(u32::MAX);
        fs::write(name(&high.to_string()), "ee").unwrap();
        for (n, copy) in ["ff", "gg", "ee", "ff"].into_iter().enumerate() {
            let number = [1, 2, 0, 1][n];
            assert_eq!(save(copy), name(&(high + number).to_string()));
        }
        // But there is a last one.
        fs::write(name(&(u64::MAX - 1).to_string()), "hh").unwrap();
        assert_eq!(save("ii"), name(&u64::MAX.to_string()));
        assert_eq!(save("ii"), name(&u64::MAX.to_string()));
        let error = store.save_copy(b"jj").unwrap_err().to_string();
        assert!(error.contains(&u64::MAX.to_string()), "{error}");
        assert!(!draft.exists());
        assert_eq!(fs::read(name(&u64::MAX.to_string())).unwrap(), b"ii");
        fs::remove_file(name(&u64::MAX.to_string())).unwrap();
        fs::remove_file(name(&(u64::MAX - 1).to_string())).unwrap();
        // What the scan takes for no number can still be in the way, if the disk makes no difference between
        // small and capital letters.
        let next = name(&(high + 3).to_string());
        let shouted = home.join(format!("COPY-before-keep-{}.jsonl", high + 3));
        fs::write(&shouted, "kk").unwrap();
        let is_in_the_way = next.exists();
        let number = high + 3 + u64::from(is_in_the_way);
        assert_eq!(save("ll"), name(&number.to_string()));
        assert_eq!(fs::read(&shouted).unwrap(), b"kk");
        drop(dir);
    }
}
