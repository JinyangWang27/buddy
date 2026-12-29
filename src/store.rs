//! The data directory: this device's identity and the event logs of every device.

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::ffi::OsString;
use std::fmt::{self, Display, Formatter};
use std::fs::{self, File, Metadata, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::ops::Not;
use std::path::{self, Path, PathBuf};
use std::slice;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::clock::TimeOfDay;
use crate::events::{Event, Logs, OwnDevice, SessionName};
use crate::files::{
    Access, close_to_others, create_private, create_private_dir, dead_link, for_user_only,
    private_dir, read_if_any, read_inside, read_plain_if_any, remove_if_any, replace_file,
};
use crate::journal::{Days, PAST};
use crate::names::{parse_name, short_name};
use crate::pane::Pane;

/// How much of the log's end to search for a session's last state, so hooks stay fast.
const TAIL: u64 = 64 * 1024;
/// Sessions whose pane is remembered. The one without an event for the longest goes first.
const PANES: usize = 200;
/// Sessions whose name is remembered. The one without a prompt for the longest goes first.
const NAMES: usize = 200;
/// Longest session ID a pane or a name is remembered for.
const LONGEST_SESSION: usize = 256;
/// Longest file a device name is read from. Room for 32 characters of four bytes and some space.
const LONGEST_NAME_FILE: u64 = 256;
/// Longest file with the look of this device in bytes. The ID of a pet has at most 64.
const LONGEST_LOOK: u64 = 1024;
/// The same for that with the limits of Claude Code.
const LONGEST_USAGE: u64 = 64 * 1024;

/// The same for that with the names of sessions, far more than `NAMES` of them need.
const LONGEST_NAMES: u64 = 1024 * 1024;

/// How long an event waits for its log. A hook must not hang because another process does.
const HOOK_PATIENCE: Duration = Duration::from_millis(200);
/// How long the replacement of this device's log waits for events that are being written.
const REPLACE_PATIENCE: Duration = Duration::from_secs(5);
/// How long a sync waits for another one, which may have started by itself.
const SYNC_PATIENCE: Duration = Duration::from_secs(5);
/// How long `buddy hatch`, `buddy rename` and `buddy species` wait for another one, which only has to read the logs and
/// add a line.
const HATCH_PATIENCE: Duration = Duration::from_secs(5);
/// Bytes of the file with all approvals, far more than any person gives.
const LARGEST_RECIPES: u64 = 16 * 1024 * 1024;
/// The same for `buddy learn` and `buddy forget`.
const RECIPES_PATIENCE: Duration = Duration::from_secs(5);

/// An event that `append` has added.
pub struct Written<'a> {
    event: &'a Event,
    /// How long the log was right before. The event and all later ones come after that, unless the log was
    /// replaced since.
    start: u64,
}

/// Where a session of this device lives. It stays on the device.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Place {
    host: String,
    session: String,
    #[serde(flatten)]
    seat: Seat,
}

impl Place {
    fn is_of(&self, event: &Event) -> bool {
        self.host == event.host && self.session == event.session
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum Seat {
    Known(KnownPane),
    /// No pane is known yet, and the hook that wrote this ID looks for one. Whatever a later hook decides
    /// replaces the ID, and then the search is out of date. Older versions skip such an entry. It stays
    /// only if the hook was stopped.
    Searched {
        search: String,
    },
}

impl Seat {
    fn known(self) -> Option<KnownPane> {
        match self {
            Self::Known(known) => Some(known),
            Self::Searched { .. } => None,
        }
    }
}

/// A pane on record.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KnownPane {
    #[serde(flatten)]
    pub pane: Pane,
    /// Whether it was found by the working directory of the session and could be another one's. Older
    /// versions ignore this field.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub inferred: bool,
}

impl KnownPane {
    /// The pane that the session's own terminal names.
    pub fn certain(pane: Pane) -> Self {
        let inferred = false;
        Self { pane, inferred }
    }

    /// A pane that was found by the session's working directory.
    pub fn inferred(pane: Pane) -> Self {
        let inferred = true;
        Self { pane, inferred }
    }
}

/// Keeps the latest panes, and as many searches. They are counted apart, so that a search never pushes
/// out a pane, and a full record of panes no search.
fn drop_oldest(places: &mut Vec<Place>) {
    for is_known in [true, false] {
        let is_such = |p: &Place| matches!(p.seat, Seat::Known(_)) == is_known;
        let count = places.iter().filter(|p| is_such(p)).count();
        let mut excess = count.saturating_sub(PANES);
        places.retain(|p| {
            let is_excess = excess > 0 && is_such(p);
            excess -= usize::from(is_excess);
            !is_excess
        });
    }
}

/// Whether the file of a switch is there. Only that counts, as for hooks and views, so nothing is read from it.
fn is_there(switch: &Path) -> io::Result<bool> {
    match fs::metadata(switch) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => dead_link(switch).map_or(Ok(false), Err),
        Err(e) => Err(e),
    }
}

/// Removes the file of a switch, if it is there.
fn take_away(switch: &Path) -> io::Result<()> {
    remove_if_any(fs::remove_file(switch))?;
    // Behind a dead link, it may still be there.
    dead_link(switch).map_or(Ok(()), Err)
}

pub struct Store {
    home: PathBuf,
    /// Whether `BUDDY_HOME` named the data directory. It may be a folder that has other uses too.
    is_named: bool,
}

impl Store {
    pub fn from_env() -> Option<Self> {
        let set = |name| env::var_os(name).filter(|value: &OsString| !value.is_empty());
        let named = set("BUDDY_HOME").map(PathBuf::from);
        let is_named = named.is_some();
        let home = if let Some(home) = named {
            home
        } else if cfg!(target_os = "macos") {
            env::home_dir()?.join("Library/Application Support/buddy")
        } else if cfg!(windows) {
            // The same for a program that Git Bash starts and one that PowerShell starts.
            let local = set("LOCALAPPDATA").map(PathBuf::from);
            let local = local.or_else(|| Some(env::home_dir()?.join("AppData/Local")));
            local?.join("buddy")
        } else if let Some(data) = set("XDG_DATA_HOME") {
            PathBuf::from(data).join("buddy")
        } else {
            env::home_dir()?.join(".local/share/buddy")
        };
        // Without a slash at the end: with one, macOS creates what a dead link leads to.
        let home = home.components().collect();
        Some(Self { home, is_named })
    }

    /// For commands that can do nothing without a data directory.
    pub fn open() -> io::Result<Self> {
        Self::from_env().ok_or_else(|| io::Error::other("no home directory"))
    }

    #[cfg(test)]
    pub fn at(home: PathBuf) -> Self {
        let is_named = true;
        Self { home, is_named }
    }

    /// Creates the data directory. Everything in it is for the user only. If an earlier version created it for
    /// others too, it is closed to them, and so is what has been in it since.
    fn prepare_home(&self) -> io::Result<()> {
        if self.is_named {
            create_private_dir(&self.home)
        } else {
            private_dir(&self.home)
        }
    }

    /// The same for the folder of the logs.
    fn prepare_events(&self) -> io::Result<()> {
        self.prepare_home()?;
        private_dir(&self.events())
    }

    /// The only directory that may ever leave the device.
    fn events(&self) -> PathBuf {
        self.home.join("events")
    }

    fn log(&self, device: &str) -> PathBuf {
        self.events().join(format!("{device}.jsonl"))
    }

    /// This device's ID, created on first use. It stays outside `events/`.
    pub fn device(&self) -> io::Result<String> {
        let path = self.home.join("device-id");
        if !path.exists() {
            self.prepare_home()?;
            // Linking a finished file lets exactly one of several first runs win.
            let draft = self.home.join(format!("device-id.{}", Uuid::new_v4()));
            create_private(&draft)?.write_all(Uuid::new_v4().to_string().as_bytes())?;
            let linked = fs::hard_link(&draft, &path);
            let _ = fs::remove_file(&draft);
            match linked {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
                _ => {}
            }
        }
        self.read_device()
    }

    /// This device's ID if it has one. Creates nothing.
    pub fn known_device(&self) -> Option<String> {
        self.read_device().ok()
    }

    /// This device, its name of now and those of its sessions. `None` without an ID, and then no event is its own.
    /// Creates nothing. The names can change at any time, so ask again for every look.
    pub fn own_device(&self) -> Option<OwnDevice> {
        let id = self.known_device()?;
        let name = self.device_name(&id);
        // A missing name costs no more than itself.
        let sessions = self.session_names().unwrap_or_default();
        Some(OwnDevice { id, name, sessions })
    }

    fn session_names_file(&self) -> PathBuf {
        self.home.join("session-names.json")
    }

    /// Latest last. A damaged file counts as empty, and the next prompts fill it again. Views ask again and again, so
    /// nothing here can block.
    fn session_names(&self) -> io::Result<Vec<SessionName>> {
        let file = read_plain_if_any(&self.session_names_file(), LONGEST_NAMES)?;
        // One by one, so that an entry of another version costs only itself.
        let names: Vec<serde_json::Value> =
            serde_json::from_slice(&file.unwrap_or_default()).unwrap_or_default();
        let known = |name| serde_json::from_value(name).ok();
        Ok(names.into_iter().filter_map(known).collect())
    }

    /// Remembers what the user calls the session of this event, or forgets it if `title` is empty. It stays outside
    /// `events/`. Whoever never names a session gets no file.
    pub fn record_session_name(
        &self,
        event: &Event,
        title: &str,
        patience: Duration,
    ) -> io::Result<()> {
        let name = short_name(title)
            .filter(|_| event.session.len() <= LONGEST_SESSION)
            .map(|name| SessionName {
                host: event.host.clone(),
                session: event.session.clone(),
                name,
            });
        let is_current = |names: &[SessionName]| match &name {
            Some(name) => names.last() == Some(name),
            None => !names.iter().any(|known| known.is_of(event)),
        };
        // Only a hook of the same session changes its name, and these seldom run at once.
        if is_current(&self.session_names()?) {
            return Ok(());
        }
        // Held until the file is replaced, so that hooks of several sessions do not undo each other.
        let busy = "session-names.lock is busy";
        let _lock = self.lock("session-names.lock", busy, patience)?;
        let mut names = self.session_names()?;
        names.retain(|known| !known.is_of(event));
        names.extend(name);
        names.drain(..names.len().saturating_sub(NAMES));
        self.replace_private(&self.session_names_file(), &serde_json::to_vec(&names)?)
    }

    fn read_device(&self) -> io::Result<String> {
        let id = fs::read_to_string(self.home.join("device-id"))?;
        Uuid::parse_str(id.trim())
            .map(|id| id.to_string())
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "device-id is not a UUID"))
    }

    fn name_file(&self) -> PathBuf {
        self.home.join("device-name")
    }

    /// The name this device is shown under. Without a usable one from the user, it comes from the
    /// device ID and says nothing about the machine. Never fails, so that it cannot cost an event.
    pub fn device_name(&self, device: &str) -> String {
        let path = self.name_file();
        // Opening anything else than a file could block.
        let text = path.is_file().then(|| {
            let mut text = String::new();
            // A longer file holds no name, and is not worth reading to its end.
            let mut file = File::open(&path).ok()?.take(LONGEST_NAME_FILE + 1);
            file.read_to_string(&mut text).ok()?;
            (text.len() as u64 <= LONGEST_NAME_FILE).then_some(text)
        });
        text.flatten()
            .and_then(|text| parse_name(&text).ok())
            .unwrap_or_else(|| {
                let start: String = device.chars().take(4).collect();
                format!("device-{start}")
            })
    }

    /// Keeps a name that `parse_name` returned. It stays outside `events/`.
    pub fn set_device_name(&self, name: &str) -> io::Result<()> {
        self.prepare_home()?;
        // Hooks see the old name or the new one, never a part.
        let draft = self.home.join(format!("device-name.{}", Uuid::new_v4()));
        let name = name.as_bytes();
        replace_file(&self.name_file(), &draft, name, &Access::Private, false)
    }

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
    /// long the log was right before. If the disk is full, the first of them may count although this fails.
    pub fn append_all(&self, device: &str, events: &[Event]) -> io::Result<u64> {
        debug_assert!(events.iter().all(|event| event.device == device));
        self.prepare_events()?;
        // Shared with other events. It keeps `rebuild_log` from replacing the log meanwhile.
        let lock = self.lock_with("log.lock", "", HOOK_PATIENCE, File::try_lock_shared);
        let mut log = self.open_log(device)?;
        let start = log.metadata()?.len();
        let mut lines = Vec::with_capacity(events.len());
        for event in events {
            let mut line = serde_json::to_vec(event)?;
            line.push(b'\n');
            lines.push(line);
        }
        add_lines(&mut log, &lines.concat())?;
        if lock.is_err() {
            // The events are worth more than the lock, but may have gone into a log that was just replaced.
            for (event, line) in events.iter().zip(&lines) {
                self.ensure(event, line)?;
            }
        }
        Ok(start)
    }

    /// Adds the line of an event that was written without the lock again if the log does not hold it.
    /// `rebuild_log` looks into the old log once more after it has replaced it. So whichever of the two
    /// comes last finds the event. If both do, it is there twice, and readers count it once.
    fn ensure(&self, event: &Event, line: &[u8]) -> io::Result<()> {
        for _ in 0..3 {
            // It was written, and nothing says that it is lost.
            let Ok(log) = self.read_log(&event.device) else {
                return Ok(());
            };
            let mut lines = log.rsplit(|&b| b == b'\n').filter_map(Event::parse);
            if lines.any(|written| written.id == event.id) {
                return Ok(());
            }
            add_lines(&mut self.open_log(&event.device)?, line)?;
        }
        Ok(())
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
    fn open_log(&self, device: &str) -> io::Result<File> {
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

    fn sync_file(&self) -> PathBuf {
        self.home.join("sync.json")
    }

    /// What `set_sync_setup` kept, if anything.
    pub fn sync_setup(&self) -> io::Result<Option<Vec<u8>>> {
        read_if_any(&self.sync_file())
    }

    /// Whether `sync_setup` would find anything. Costs a hook one look at the disk.
    pub fn has_sync_setup(&self) -> bool {
        self.sync_file().exists()
    }

    /// Remembers how to sync. An address can hold a token.
    pub fn set_sync_setup(&self, setup: &[u8]) -> io::Result<()> {
        self.replace_private(&self.sync_file(), setup)
    }

    /// Replaces a file that only the user may read. The caller holds the lock that belongs to it.
    fn replace_private(&self, path: &Path, content: &[u8]) -> io::Result<()> {
        let draft = path.with_extension("json.new");
        replace_file(path, &draft, content, &Access::Private, false)
    }

    pub fn forget_sync_setup(&self) -> io::Result<()> {
        remove_if_any(fs::remove_file(self.sync_file()))
    }

    fn sync_status_file(&self) -> PathBuf {
        self.home.join("sync-status.json")
    }

    /// What `set_sync_status` kept, if anything.
    pub fn sync_status(&self) -> io::Result<Option<Vec<u8>>> {
        read_if_any(&self.sync_status_file())
    }

    /// Remembers how the last syncs went.
    pub fn set_sync_status(&self, status: &[u8]) -> io::Result<()> {
        self.replace_private(&self.sync_status_file(), status)
    }

    pub fn forget_sync_status(&self) -> io::Result<()> {
        remove_if_any(fs::remove_file(self.sync_status_file()))
    }

    fn rewritten_logs_file(&self) -> PathBuf {
        self.home.join("rewritten-logs.json")
    }

    /// What `set_rewritten_logs` kept, if anything.
    pub fn rewritten_logs(&self) -> io::Result<Option<Vec<u8>>> {
        read_if_any(&self.rewritten_logs_file())
    }

    /// Remembers which logs of other devices changed their past. This does not depend on the setup of sync.
    pub fn set_rewritten_logs(&self, findings: &[u8]) -> io::Result<()> {
        self.replace_private(&self.rewritten_logs_file(), findings)
    }

    fn sync_request(&self) -> PathBuf {
        self.home.join("sync.wanted")
    }

    /// Leaves word that this device's log has something to send. Several requests are one.
    pub fn request_sync(&self) -> io::Result<()> {
        create_private(&self.sync_request()).map(drop)
    }

    pub fn is_sync_requested(&self) -> bool {
        self.sync_request().exists()
    }

    /// Takes the request away and returns whether there was one. A run does this before it reads the
    /// log, so that whatever is recorded later asks again.
    pub fn take_sync_request(&self) -> io::Result<bool> {
        match fs::remove_file(self.sync_request()) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Where transports keep what they need between runs. All of it can be fetched again.
    pub fn sync_folder(&self) -> PathBuf {
        self.home.join("sync")
    }

    pub fn clear_sync_folder(&self) -> io::Result<()> {
        remove_if_any(fs::remove_dir_all(self.sync_folder()))
    }

    /// Held for a whole run, so that two never mix.
    pub fn lock_sync(&self) -> io::Result<File> {
        self.prepare_home()?;
        self.lock(
            "sync.lock",
            "another `buddy sync` is running",
            SYNC_PATIENCE,
        )
    }

    /// Held by the one background process for as long as it runs. `None` if there is one already.
    pub fn lock_background_sync(&self) -> io::Result<Option<File>> {
        let file = create_private(&self.home.join("sync-background.lock"))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e),
        }
    }

    /// Held from looking for a Buddy until the new one, or what changes about it, is in the log.
    pub fn lock_hatch(&self) -> io::Result<File> {
        self.prepare_home()?;
        let busy = "another `buddy hatch`, `buddy rename` or `buddy species` is running";
        self.lock("hatch.lock", busy, HATCH_PATIENCE)
    }

    fn recipes_file(&self) -> PathBuf {
        self.home.join("recipes.json")
    }

    /// The same as a path that means the same in every working directory.
    pub fn recipes_path(&self) -> io::Result<PathBuf> {
        path::absolute(self.recipes_file())
    }

    /// What `set_recipes` kept, if anything.
    pub fn recipes(&self) -> io::Result<Option<Vec<u8>>> {
        read_plain_if_any(&self.recipes_file(), LARGEST_RECIPES)
    }

    /// Remembers which recipes the user approved on this device. It stays outside `events/`, because no approval
    /// may ever arrive from elsewhere. The caller holds the lock from `lock_recipes`.
    pub fn set_recipes(&self, approvals: &[u8]) -> io::Result<()> {
        self.replace_private(&self.recipes_file(), approvals)
    }

    /// Held from reading the approvals until the new ones are written.
    pub fn lock_recipes(&self) -> io::Result<File> {
        self.prepare_home()?;
        let busy = "another `buddy learn` or `buddy forget` is running";
        self.lock("recipes.lock", busy, RECIPES_PATIENCE)
    }

    fn strip_switch(&self) -> PathBuf {
        self.home.join("strip-on")
    }

    /// Whether the user wants strips on this device, for a command that tells it. Fails if nobody can know.
    pub fn strip_choice(&self) -> io::Result<bool> {
        is_there(&self.strip_switch())
    }

    /// The same for hooks and views, which take what they cannot read for off. Costs one look at the disk.
    pub fn is_strip_on(&self) -> bool {
        self.strip_switch().exists()
    }

    pub fn turn_strip_on(&self) -> io::Result<()> {
        create_private(&self.strip_switch()).map(drop)
    }

    pub fn turn_strip_off(&self) -> io::Result<()> {
        take_away(&self.strip_switch())
    }

    /// There while the user wants no desktop pet. Whoever opens its app wants one, so that needs no file.
    fn desktop_switch(&self) -> PathBuf {
        self.home.join("desktop-off")
    }

    /// Whether the user wants the desktop pet on this device. Fails if nobody can know.
    pub fn desktop_choice(&self) -> io::Result<bool> {
        is_there(&self.desktop_switch()).map(Not::not)
    }

    /// The same for the stream, `None` if nobody can know. A data directory that is not there may be new, or on a
    /// disk that is away, and then a pet that was turned off must not come back.
    pub fn known_desktop_choice(&self) -> Option<bool> {
        self.desktop_choice().ok().filter(|_| self.home.is_dir())
    }

    /// Creates the data directory too, because a running stream takes no word from one that is not there.
    pub fn turn_desktop_on(&self) -> io::Result<()> {
        self.prepare_home()?;
        take_away(&self.desktop_switch())
    }

    pub fn turn_desktop_off(&self) -> io::Result<()> {
        self.prepare_home()?;
        // If it is a link, whatever that leads to is left alone.
        if self.desktop_choice()? {
            create_private(&self.desktop_switch())?;
        }
        Ok(())
    }

    fn look_file(&self) -> PathBuf {
        self.home.join("look.json")
    }

    /// Whether the data directory is behind a link that leads nowhere. The gap in the logs tells the user.
    pub fn is_away(&self) -> bool {
        dead_link(&self.home).is_some()
    }

    /// What `set_look` kept, if anything. Views ask again and again, so nothing here can block.
    pub fn look(&self) -> io::Result<Option<Vec<u8>>> {
        read_plain_if_any(&self.look_file(), LONGEST_LOOK)
    }

    /// Remembers what Buddy looks like on this device. It stays outside `events/`.
    pub fn set_look(&self, look: &[u8]) -> io::Result<()> {
        self.prepare_home()?;
        // Of two at once, either one is kept, and never a part.
        let draft = self.home.join(format!("look.json.{}", Uuid::new_v4()));
        replace_file(&self.look_file(), &draft, look, &Access::Private, false)
    }

    pub fn forget_look(&self) -> io::Result<()> {
        let file = self.look_file();
        remove_if_any(fs::remove_file(&file))?;
        // Behind a dead link, it may still be there.
        dead_link(&file).map_or(Ok(()), Err)
    }

    fn usage_file(&self) -> PathBuf {
        self.home.join("usage.json")
    }

    /// What `set_usage` kept, if anything.
    pub fn usage(&self) -> io::Result<Option<Vec<u8>>> {
        read_plain_if_any(&self.usage_file(), LONGEST_USAGE)
    }

    /// Remembers what Claude Code said about its limits. It stays outside `events/`.
    pub fn set_usage(&self, usage: &[u8]) -> io::Result<()> {
        self.prepare_home()?;
        let draft = self.home.join(format!("usage.json.{}", Uuid::new_v4()));
        replace_file(&self.usage_file(), &draft, usage, &Access::Private, false)
    }

    fn strips_file(&self) -> PathBuf {
        self.home.join("strips.json")
    }

    /// What `set_strips` kept, if anything.
    pub fn strips(&self) -> io::Result<Option<Vec<u8>>> {
        read_if_any(&self.strips_file())
    }

    /// Remembers the strips of this device. The caller holds the lock from `lock_strips`.
    pub fn set_strips(&self, strips: &[u8]) -> io::Result<()> {
        self.replace_private(&self.strips_file(), strips)
    }

    /// Held from looking for a strip until the new one is remembered, so that two never open at once.
    pub fn lock_strips(&self, patience: Duration) -> io::Result<File> {
        self.prepare_home()?;
        let busy = "another `buddy strip` or a hook that opens a strip is running";
        self.lock("strips.lock", busy, patience)
    }

    /// The data directory as a path that means the same in every working directory.
    pub fn absolute_home(&self) -> io::Result<PathBuf> {
        path::absolute(&self.home)
    }

    fn panes(&self) -> PathBuf {
        self.home.join("panes.json")
    }

    /// Latest last. A damaged file counts as empty, and the next events fill it again.
    fn places(&self) -> io::Result<Vec<Place>> {
        match fs::read(self.panes()) {
            Ok(text) => {
                // One by one, so that a terminal only a newer version knows costs just its own panes.
                let places: Vec<serde_json::Value> =
                    serde_json::from_slice(&text).unwrap_or_default();
                let known = |place| serde_json::from_value(place).ok();
                Ok(places.into_iter().filter_map(known).collect())
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// The pane this device recorded for one of its own sessions.
    ///
    /// The caller checks that the session belongs to this device. The names are only compared,
    /// because they may come from a synced log.
    pub fn pane(&self, host: &str, session: &str) -> Option<KnownPane> {
        let places = self.places().ok()?;
        let place = places
            .into_iter()
            .find(|p| p.host == host && p.session == session)?;
        place.seat.known().filter(|known| known.pane.is_valid())
    }

    /// The panes of those sessions of this device that `is_wanted` picks by host and session ID.
    pub fn panes_of(&self, is_wanted: impl Fn(&str, &str) -> bool) -> io::Result<Vec<Pane>> {
        let mut places = self.places()?;
        places.retain(|p| is_wanted(&p.host, &p.session));
        let known = places.into_iter().filter_map(|p| p.seat.known());
        Ok(known.map(|known| known.pane).collect())
    }

    /// Remembers where the session of this event lives now, or forgets it when that is unknown. Returns whether
    /// the record says so now. It does not if the session has a later event, because the hook of that one
    /// decides. So the order of the events counts, however long each hook waits.
    pub fn record_pane(
        &self,
        written: &Written,
        pane: Option<Pane>,
        patience: Duration,
    ) -> io::Result<bool> {
        let seat = pane.map(|pane| Seat::Known(KnownPane::certain(pane)));
        self.record(written, seat, patience)
    }

    /// Forgets the pane of a session until a hook has found it, under the same rule as `record_pane`. The
    /// search is named by this ID, which has to be new.
    pub fn begin_search(
        &self,
        written: &Written,
        search: &str,
        patience: Duration,
    ) -> io::Result<bool> {
        let search = search.into();
        self.record(written, Some(Seat::Searched { search }), patience)
    }

    fn record(
        &self,
        written: &Written,
        seat: Option<Seat>,
        patience: Duration,
    ) -> io::Result<bool> {
        let _lock = self.lock_panes(patience)?;
        let places = self.places()?;
        if !self.is_latest(written)? {
            return Ok(false);
        }
        self.set_seat(places, written.event, seat)?;
        Ok(true)
    }

    /// Ends the search that this event began, and remembers the pane it found, if any. Returns whether it did.
    /// If the session has a later event, or if nobody can tell, the search only goes off the record. Nothing
    /// changes if a later hook has replaced it there.
    pub fn end_search(
        &self,
        written: &Written,
        search: &str,
        found: Option<KnownPane>,
        patience: Duration,
    ) -> io::Result<bool> {
        let event = written.event;
        let _lock = self.lock_panes(patience)?;
        let places = self.places()?;
        let is_it =
            |p: &Place| matches!(&p.seat, Seat::Searched { search: known } if known == search);
        if !places.iter().any(|p| p.is_of(event) && is_it(p)) {
            return Ok(false);
        }
        let is_latest = self.is_latest(written);
        let found = found.filter(|_| matches!(is_latest, Ok(true)));
        let is_found = found.is_some();
        self.set_seat(places, event, found.map(Seat::Known))?;
        is_latest?;
        Ok(is_found)
    }

    /// Held from reading the panes until they are replaced, so that hooks running at once do not undo each
    /// other. Whether an event is the latest is only certain under it, and it is taken even if there is nothing
    /// to change: an older hook may be about to replace the file, which does not show in it yet.
    fn lock_panes(&self, patience: Duration) -> io::Result<File> {
        // Only hooks wait for it. Whoever reads what they say looks for the cause, and the file is part of it.
        self.lock("panes.lock", "panes.lock is busy", patience)
    }

    /// Replaces what the record says about the session of this event. The caller has held the lock from
    /// `lock_panes` since before it read `places`.
    fn set_seat(
        &self,
        mut places: Vec<Place>,
        event: &Event,
        seat: Option<Seat>,
    ) -> io::Result<()> {
        let place = seat
            .filter(|_| event.session.len() <= LONGEST_SESSION)
            .map(|seat| Place {
                host: event.host.clone(),
                session: event.session.clone(),
                seat,
            });
        let is_current = match &place {
            Some(place) => places.last() == Some(place),
            None => !places.iter().any(|p| p.is_of(event)),
        };
        if is_current {
            return Ok(());
        }
        places.retain(|p| !p.is_of(event));
        places.extend(place);
        drop_oldest(&mut places);
        let (path, draft) = (self.panes(), self.home.join("panes.json.new"));
        let places = serde_json::to_vec(&places)?;
        replace_file(&path, &draft, &places, &Access::Private, false)
    }

    /// `busy` is what to say if another process holds it for longer than that.
    fn lock(&self, name: &str, busy: &str, patience: Duration) -> io::Result<File> {
        self.lock_with(name, busy, patience, File::try_lock)
    }

    fn lock_with(
        &self,
        name: &str,
        busy: &str,
        patience: Duration,
        try_lock: impl Fn(&File) -> Result<(), TryLockError>,
    ) -> io::Result<File> {
        let file = create_private(&self.home.join(name))?;
        let deadline = Instant::now() + patience;
        loop {
            match try_lock(&file) {
                Ok(()) => return Ok(file),
                Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(2));
                }
                Err(TryLockError::WouldBlock) => {
                    return Err(io::Error::new(ErrorKind::TimedOut, busy));
                }
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
    }

    /// The folder of a pet, whether or not it is there. The ID is checked by the caller.
    pub fn pet_folder(&self, id: &str) -> PathBuf {
        self.home.join("pets").join(id)
    }

    /// A file from the folder of a pet, or why there is none. The name may come from the pet itself.
    pub fn pet_file(&self, id: &str, name: &str, longest: u64) -> Result<Vec<u8>, String> {
        read_inside(&self.pet_folder(id), name, longest)
    }

    /// Puts files into the folder of a pet, one after the other. Each replaces one of the same name as a whole.
    /// Whatever else is there stays, and so do the permissions of folders that are there. After a failure, nothing is
    /// left that was not there before, or it would look like a pet.
    pub fn put_pet(&self, id: &str, files: &[(&str, Vec<u8>)]) -> io::Result<()> {
        self.prepare_home()?;
        let folder = self.pet_folder(id);
        create_private_dir(&folder)?;
        let mut added = Vec::new();
        let written = files.iter().try_for_each(|(name, content)| {
            let draft = folder.join(format!("{name}.{}", Uuid::new_v4()));
            let file = folder.join(name);
            let is_new = fs::symlink_metadata(&file).is_err();
            replace_file(&file, &draft, content, &Access::Private, true)?;
            added.extend(is_new.then_some(file));
            Ok(())
        });
        if written.is_err() {
            for file in added {
                let _ = fs::remove_file(file);
            }
            // Only works if it is empty.
            let _ = fs::remove_dir(&folder);
        }
        written
    }

    /// The names of the folders in `pets/`, sorted. They are only names, and may be no IDs.
    pub fn pets(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.home.join("pets")) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter(|entry| entry.path().is_dir())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    pub fn reader(&self) -> Reader {
        Reader {
            dir: self.events(),
            files: BTreeMap::new(),
            logs: Logs::new(),
            gaps: Vec::new(),
        }
    }
}

pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Milliseconds since the Unix epoch.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

/// The time of day on the clock of this device, or `None` where its time zone cannot be found.
pub fn time_of_day(now: u64) -> Option<TimeOfDay> {
    // To look at the beach at another time.
    let wanted = env::var("BUDDY_TIME").ok();
    if let Some(time) = wanted.as_deref().and_then(TimeOfDay::parse) {
        return Some(time);
    }
    // Unlike the C library, this reads the zone without a risk for other threads.
    time_in(TimeZone::try_system().ok()?, now)
}

/// Today and the days before on the calendar of this device, or `None` where its time zone cannot be found.
pub fn days(now: u64) -> Option<Days> {
    days_in(TimeZone::try_system().ok()?, now)
}

fn days_in(zone: TimeZone, now: u64) -> Option<Days> {
    let mut date = local(zone.clone(), now)?.date().tomorrow().ok()?;
    let mut starts = [0; PAST + 2];
    for start in starts.iter_mut().rev() {
        // Not always 0:00, some zones skip that hour when summer time begins.
        let midnight = date.to_zoned_datetime(zone.clone()).ok()?;
        *start = midnight.timestamp().as_millisecond().try_into().ok()?;
        date = date.yesterday().ok()?;
    }
    Some(Days::starting(starts))
}

fn local(zone: TimeZone, now: u64) -> Option<ZonedDateTime> {
    let now = Timestamp::from_millisecond(now.try_into().ok()?).ok()?;
    Some(now.to_zoned_datetime(zone))
}

fn time_in(zone: TimeZone, now: u64) -> Option<TimeOfDay> {
    let now = local(zone, now)?;
    let minutes = i32::from(now.hour()) * 60 + i32::from(now.minute());
    Some(TimeOfDay::from_minutes(minutes.try_into().ok()?))
}

/// Follows every log in `events/`, reading only what was added.
pub struct Reader {
    dir: PathBuf,
    files: BTreeMap<String, Position>,
    logs: Logs,
    gaps: Vec<Gap>,
}

/// A part of the history that is there but could not be read. Everything that shows what the logs hold says
/// so, because it may show too little.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gap {
    /// The name of the file, or `None` for all of them.
    log: Option<String>,
    /// Only if the file could be read, but not all of its lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    damaged_lines: Option<u64>,
    reason: String,
}

impl Gap {
    /// Whether the folder of the logs could not be read, so that nothing is known.
    pub fn is_of_all_logs(&self) -> bool {
        self.log.is_none()
    }
}

impl Display for Gap {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        let all = if self.damaged_lines.is_some() {
            "all of "
        } else {
            ""
        };
        match &self.log {
            // Escaped, because a sync tool may have chosen the name.
            Some(log) => write!(f, "cannot read {all}the event log {log:?}: {}", self.reason),
            None => write!(f, "cannot read the event logs: {}", self.reason),
        }
    }
}

/// Says on stderr that an answer may lack something, for commands that do not tell what.
pub fn tell_gaps(command: &str, gaps: &[Gap]) {
    if !gaps.is_empty() {
        // Nothing helps if stderr is closed.
        let _ = writeln!(
            io::stderr(),
            "buddy {command}: part of the event logs cannot be read, so this may be incomplete. \
             `buddy status` says more"
        );
    }
}

#[derive(Default)]
struct Position {
    file: Option<(u64, u64)>,
    offset: u64,
    /// Complete lines before `offset`.
    lines: u64,
    /// How many of them are damaged, and the number of the first one.
    damaged: Option<(u64, u64)>,
    /// The same with the last line, if that is damaged already.
    shown: Option<(u64, u64)>,
    /// The length and the time of the last change, right before the file was read.
    stamp: Option<(u64, Option<SystemTime>)>,
}

impl Reader {
    pub fn logs(&self) -> &Logs {
        &self.logs
    }

    /// What the last `poll` could not read.
    pub fn gaps(&self) -> &[Gap] {
        &self.gaps
    }

    /// Catches up like `poll`, and fails if anything that is there could not be read. The rest is known
    /// then all the same.
    pub fn read(&mut self) -> io::Result<()> {
        self.poll();
        match &self.gaps[..] {
            [] => Ok(()),
            [gap] => Err(io::Error::other(gap.to_string())),
            [gap, rest @ ..] => {
                let more = rest.len();
                let text = format!("{gap} (and {more} more, see `buddy status`)");
                Err(io::Error::other(text))
            }
        }
    }

    /// Catches up with the directory. Returns whether the events changed. What cannot be read now is tried
    /// again on the next poll, and until then what was known of it stays.
    pub fn poll(&mut self) -> bool {
        self.gaps.clear();
        let list = || fs::read_dir(&self.dir).and_then(Iterator::collect::<io::Result<Vec<_>>>);
        let entries = list().or_else(|e| match e.kind() {
            // Not there yet, unless it is behind a link that leads nowhere. Without one, a disk may just have
            // come back.
            ErrorKind::NotFound => dead_link(&self.dir).map_or_else(list, Err),
            _ => Err(e),
        });
        let paths = match entries {
            Ok(entries) => entries.into_iter().map(|e| e.path()).collect(),
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            // Keep what is known until the directory can be read again.
            Err(e) => {
                self.gaps.push(Gap {
                    log: None,
                    damaged_lines: None,
                    reason: e.to_string(),
                });
                return false;
            }
        };
        let mut found = BTreeMap::new();
        for path in paths {
            if let Some(name) = log_name(&path) {
                found.insert(name, path);
            }
        }
        let before = self.logs.len();
        self.logs.retain(|name, _| found.contains_key(name));
        self.files.retain(|name, _| found.contains_key(name));
        let mut changed = self.logs.len() != before;
        for (name, path) in found {
            let result = self.catch_up(&name, &path);
            let (damaged_lines, reason) = match result {
                Ok(Caught { is_new, damaged }) => {
                    changed |= is_new;
                    let Some((count, first)) = damaged else {
                        continue;
                    };
                    let reason = match count {
                        1 => format!("line {first} is damaged"),
                        _ => format!("{count} lines are damaged, the first is line {first}"),
                    };
                    (Some(count), reason)
                }
                // Removed since the directory was listed.
                Err(e) if e.kind() == ErrorKind::NotFound && is_gone(&path) => {
                    changed |= self.logs.remove(&name).is_some();
                    self.files.remove(&name);
                    continue;
                }
                Err(e) => (None, e.to_string()),
            };
            self.gaps.push(Gap {
                log: Some(format!("{name}.jsonl")),
                damaged_lines,
                reason,
            });
        }
        changed
    }

    fn catch_up(&mut self, name: &str, path: &Path) -> io::Result<Caught> {
        let mut file = open_present(OpenOptions::new().read(true), path)?;
        let meta = file.metadata()?;
        let events = self.logs.entry(name.into()).or_default();
        let position = self.files.entry(name.into()).or_default();
        let file_id = identity(&meta);
        let is_same_file = position.file == file_id && meta.len() >= position.offset;
        let stamp = (meta.len(), meta.modified().ok());
        if is_same_file && position.stamp == Some(stamp) {
            return Ok(Caught {
                is_new: false,
                damaged: position.shown,
            });
        }
        // What was read may have changed in place, so all of it is read again
        // - after any change to a damaged log, which may be its repair
        // - after a change that keeps the length. Buddy only ever makes a log longer or replaces it. If something
        //   else touches the file, that costs one reading and is no news.
        // Two changes are missed, because finding them would take reading everything after every event: one that
        // keeps the modification time too, as may happen within two seconds on a FAT disk, and one before the old
        // end of an undamaged log that also gets longer before the next look.
        let keeps_length = position
            .stamp
            .is_some_and(|(length, _)| length == meta.len());
        let goes_on = is_same_file && position.damaged.is_none() && !keeps_length;
        let mut next = Position {
            file: file_id,
            ..Position::default()
        };
        if goes_on {
            (next.offset, next.lines) = (position.offset, position.lines);
        }
        let mut added = Vec::new();
        if meta.len() != next.offset {
            file.seek(SeekFrom::Start(next.offset))?;
            file.read_to_end(&mut added)?;
        }
        // Nothing fails from here on. Until then, what was known has to stay.
        let mut fresh = Vec::new();
        // The last line may still be on its way, so stop at the last line break.
        let (whole, rest) = added.split_at(complete(&added));
        next.offset += whole.len() as u64;
        for line in whole.split_inclusive(|&b| b == b'\n') {
            next.lines += 1;
            if let Some(event) = Event::parse(line) {
                fresh.push(event);
            } else if Event::is_damaged(line) {
                note_damage(&mut next.damaged, next.lines);
            }
        }
        let mut damaged = next.damaged;
        // Whatever else follows, this will never be an event. The next look reads it again.
        if Event::is_damaged(rest) {
            note_damage(&mut damaged, next.lines + 1);
        }
        (next.shown, next.stamp) = (damaged, Some(stamp));
        *position = next;
        let is_new = if goes_on {
            !fresh.is_empty()
        } else {
            // The same again after a second reading is no news.
            *events != fresh
        };
        if goes_on {
            events.append(&mut fresh);
        } else {
            *events = fresh;
        }
        Ok(Caught { is_new, damaged })
    }
}

/// What a look at one log found.
struct Caught {
    is_new: bool,
    /// As `shown` in `Position`.
    damaged: Option<(u64, u64)>,
}

fn note_damage(damaged: &mut Option<(u64, u64)>, line: u64) {
    let (count, first) = damaged.unwrap_or((0, line));
    *damaged = Some((count + 1, first));
}

/// Opens a file that should be there or be created. While another file takes its place, macOS may say that
/// there is none.
fn open_present(options: &OpenOptions, path: &Path) -> io::Result<File> {
    for _ in 0..20 {
        match options.open(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => thread::yield_now(),
            result => return result,
        }
    }
    options.open(path)
}

/// Whether nothing is there, not even a link that leads nowhere, and no such link is on the way.
fn is_gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound)
        && dead_link(path).is_none()
}

/// How much of a log is whole lines.
fn complete(log: &[u8]) -> usize {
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
fn add_lines(log: &mut File, lines: &[u8]) -> io::Result<()> {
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

/// The name of a log without its extension. Hidden files are unfinished transfers.
fn log_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    let name = name.strip_suffix(".jsonl")?;
    (!name.starts_with('.')).then(|| name.to_string())
}

/// Tells a replaced file from one that grew.
#[cfg(unix)]
fn identity(meta: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn identity(meta: &Metadata) -> Option<(u64, u64)> {
    let created = meta.created().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((created.as_secs(), created.subsec_nanos().into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Kind, SCHEMA, State};
    use tempfile::{TempDir, tempdir};

    const NOW: u64 = 1_800_000_000_000;

    fn store() -> (TempDir, Store) {
        let dir = tempdir().unwrap();
        let home = dir.path().join("home");
        (dir, Store::at(home))
    }

    #[test]
    fn the_time_of_day_follows_the_zone_and_its_summer_time() {
        // 2027-01-15 08:00 and 2027-07-15 08:00 in UTC.
        let (winter, summer) = (1_800_000_000_000, 1_815_638_400_000);
        let berlin = "CET-1CEST,M3.5.0,M10.5.0/3";
        for (zone, now, time) in [
            ("UTC0", winter, "08:00"),
            (berlin, winter, "09:00"),
            (berlin, summer, "10:00"),
            ("IST-5:30", winter, "13:30"),
            ("XXX-16", winter, "00:00"),
            ("XXX8:01", winter, "23:59"),
        ] {
            let zone = TimeZone::posix(zone).unwrap();
            assert_eq!(time_in(zone, now), TimeOfDay::parse(time), "{time}");
        }
        assert_eq!(time_in(TimeZone::UTC, u64::MAX), None);
    }

    #[test]
    fn days_start_at_local_midnight_also_when_summer_time_changes() {
        const HOUR: u64 = 3_600_000;
        // 2027-03-28 and 2027-10-31, both 00:00 in Berlin, when summer time begins and ends there.
        let (spring, autumn) = (1_806_188_400_000, 1_824_933_600_000);
        let berlin = || TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        for (midnight, hours) in [(spring, 23), (autumn, 25)] {
            let next = midnight + hours * HOUR;
            // The seven days before, today and tomorrow.
            let of_day = std::array::from_fn(|i| midnight - (7 - (i as u64).min(7)) * 24 * HOUR);
            let mut on_the_day: [u64; 9] = of_day;
            on_the_day[8] = next;
            for now in [midnight, next - 1] {
                let days = days_in(berlin(), now);
                assert_eq!(days, Some(Days::starting(on_the_day)), "{now}");
            }
            let mut day_after = [0; 9];
            day_after[..8].copy_from_slice(&on_the_day[1..]);
            day_after[8] = next + 24 * HOUR;
            assert_eq!(days_in(berlin(), next), Some(Days::starting(day_after)));
        }
        // Without a rule for summer time, the zone only moves the days.
        assert_eq!(days_in(TimeZone::UTC, NOW), Some(Days::utc(NOW)));
        assert_ne!(days_in(berlin(), NOW), Some(Days::utc(NOW)));
        assert_eq!(days_in(TimeZone::UTC, u64::MAX), None);
    }

    #[test]
    fn a_pane_of_an_unknown_terminal_does_not_cost_the_others() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let panes = r#"[
            {"host":"claude","session":"s1","terminal":"from-the-future","anything":1},
            {"host":"claude","session":"s2","terminal":"tmux","pane":"%3","socket":"SOCKET"},
            "not even an object"
        ]"#;
        fs::write(store.panes(), panes.replace("SOCKET", SOCKET)).unwrap();
        assert!(store.pane("claude", "s1").is_none());
        assert!(store.pane("claude", "s2").is_some());
    }

    /// More than any queue takes, so that only an error ends the wait.
    const PATIENCE: Duration = Duration::from_secs(60);

    fn event(device: &str, id: &str, kind: Kind) -> Event {
        Event {
            schema: SCHEMA,
            id: id.into(),
            device: device.into(),
            device_label: "test".into(),
            at: NOW,
            host: "claude".into(),
            session: device.into(),
            project: "buddy".into(),
            kind,
        }
    }

    /// A new event of a session.
    fn of(host: &str, session: &str) -> Event {
        Event {
            id: new_id(),
            host: host.into(),
            session: session.into(),
            ..event("a", "1", Kind::Working)
        }
    }

    /// A hook that has written its event and may take its time with the pane.
    struct Hook<'a> {
        store: &'a Store,
        event: Event,
        start: u64,
    }

    impl<'a> Hook<'a> {
        fn new(store: &'a Store, host: &str, session: &str) -> Self {
            let event = of(host, session);
            let start = store.append(&event).unwrap().start;
            Self {
                store,
                event,
                start,
            }
        }

        /// With a search under way, named like the event.
        fn searching(store: &'a Store, session: &str) -> Self {
            let hook = Self::new(store, "codex", session);
            let has_begun = store.begin_search(&hook.written(), &hook.event.id, PATIENCE);
            assert!(has_begun.unwrap());
            hook
        }

        fn written(&self) -> Written<'_> {
            Written {
                event: &self.event,
                start: self.start,
            }
        }

        fn record(&self, pane: Option<Pane>) -> bool {
            let is_recorded = self.store.record_pane(&self.written(), pane, PATIENCE);
            is_recorded.unwrap()
        }

        fn end(&self, found: Option<KnownPane>) -> io::Result<bool> {
            let id = &self.event.id;
            self.store.end_search(&self.written(), id, found, PATIENCE)
        }

        fn finds(&self, number: usize) -> bool {
            self.end(Some(KnownPane::inferred(found(number)))).unwrap()
        }
    }

    fn line(event: &Event) -> String {
        serde_json::to_string(event).unwrap() + "\n"
    }

    fn bottles(reader: &Reader) -> Vec<String> {
        let state = State::fold(reader.logs());
        state.bottles(NOW).iter().map(|b| b.id.clone()).collect()
    }

    #[test]
    fn a_log_from_another_device_just_works_in_either_order() {
        let ask = event("a", "1", Kind::NeedsYou);
        let done = event("b", "2", Kind::Finished);
        let bottle = "1".to_string();
        let opened = event("b", "3", Kind::Opened { bottle });
        for order in [[&ask, &done, &opened], [&done, &opened, &ask]] {
            let (_dir, store) = store();
            let mut reader = store.reader();
            assert!(!reader.poll());
            for event in order {
                store.append(event).unwrap();
                assert!(reader.poll());
            }
            assert!(!reader.poll());
            assert_eq!(bottles(&reader), ["2"]);
            assert!(State::fold(reader.logs()).needs_you(NOW));
        }
    }

    #[test]
    fn malformed_lines_are_skipped_and_partial_ones_wait() {
        let (_dir, store) = store();
        fs::create_dir_all(store.events()).unwrap();
        let ask = line(&event("a", "1", Kind::NeedsYou));
        let (start, end) = ask.split_at(40);
        let garbage = format!("not json\n\n{{\"v\":1}}\n{start}");
        fs::write(store.log("a"), garbage).unwrap();
        let mut reader = store.reader();
        reader.poll();
        assert!(bottles(&reader).is_empty());
        let mut file = OpenOptions::new()
            .append(true)
            .open(store.log("a"))
            .unwrap();
        file.write_all(end.as_bytes()).unwrap();
        assert!(reader.poll());
        assert_eq!(bottles(&reader), ["1"]);
    }

    #[cfg(unix)]
    #[test]
    fn what_was_known_of_a_log_stays_when_it_cannot_be_read_again() {
        let ask = line(&event("a", "1", Kind::NeedsYou));
        for damage in ["", "x\n"] {
            let (_dir, store) = store();
            fs::create_dir_all(store.events()).unwrap();
            fs::write(store.log("a"), format!("{ask}{damage}")).unwrap();
            let mut reader = store.reader();
            reader.poll();
            assert_eq!(bottles(&reader), ["1"]);
            // It opens, but reading it fails.
            fs::remove_file(store.log("a")).unwrap();
            fs::create_dir(store.log("a")).unwrap();
            assert!(!reader.poll());
            assert_eq!(
                (bottles(&reader), reader.gaps().len()),
                (vec!["1".into()], 1)
            );
            // News from another log does not cost it either.
            store.append(&event("b", "2", Kind::Finished)).unwrap();
            assert!(reader.poll());
            assert_eq!(bottles(&reader), ["1", "2"]);
            fs::remove_dir(store.log("a")).unwrap();
            fs::write(store.log("a"), &ask).unwrap();
            assert!(!reader.poll());
            assert_eq!((bottles(&reader).len(), reader.gaps().len()), (2, 0));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_reader_keeps_what_it_knows_while_a_disk_is_away() {
        let (dir, store) = store();
        let (disk, away) = (dir.path().join("disk"), dir.path().join("away"));
        fs::create_dir(&disk).unwrap();
        fs::create_dir_all(&store.home).unwrap();
        std::os::unix::fs::symlink(&disk, store.events()).unwrap();
        fs::write(store.log("a"), line(&event("a", "1", Kind::Working))).unwrap();
        let mut reader = store.reader();
        assert!(reader.poll() && reader.gaps().is_empty());
        fs::rename(&disk, &away).unwrap();
        assert!(!reader.poll());
        assert_eq!((reader.logs()["a"].len(), reader.gaps().len()), (1, 1));
        assert!(reader.gaps()[0].is_of_all_logs());
        // As when the disk goes right after the folder was listed.
        assert!(!is_gone(&store.log("a")));
        fs::rename(&away, &disk).unwrap();
        assert!(!reader.poll() && reader.gaps().is_empty());
        // Without the link, there is nothing.
        fs::remove_file(store.events()).unwrap();
        assert!(is_gone(&store.log("a")));
        assert!(reader.poll() && reader.gaps().is_empty());
        assert!(reader.logs().is_empty());
    }

    #[test]
    fn a_damaged_log_is_read_again_only_when_it_has_changed() {
        let good = line(&event("a", "1", Kind::NeedsYou));
        let other = line(&event("a", "2", Kind::Finished));
        // Damaged with a complete line, with an unfinished one after it, and with only a last line.
        for tail in ["\n", "\n{\"v\":1,", "\n[", ""] {
            let (_dir, store) = store();
            fs::create_dir_all(store.events()).unwrap();
            let path = store.log("a");
            let write = |text: &str, seconds| {
                fs::write(&path, text).unwrap();
                let file = OpenOptions::new().append(true).open(&path).unwrap();
                file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
                    .unwrap();
            };
            let ids = |reader: &Reader| -> Vec<String> {
                let events = reader.logs()["a"].iter();
                events.map(|event| event.id.clone()).collect()
            };
            let torn = other.trim_end().replacen('{', "x", 1);
            write(&format!("{good}{torn}{tail}"), 1);
            let mut reader = store.reader();
            assert!(reader.poll());
            let gaps = reader.gaps().to_vec();
            assert_eq!(gaps.len(), 1, "{tail:?}");
            // What is written behind the back of the reader shows whether it reads. It must not.
            let repaired = format!("{good}{}{tail}", other.trim_end());
            write(&repaired, 1);
            for _ in 0..3 {
                assert!(!reader.poll(), "{tail:?}");
                assert_eq!((reader.gaps(), ids(&reader)), (&gaps[..], vec!["1".into()]));
            }
            // The same length, but another time.
            write(&repaired, 2);
            let is_whole = !tail.is_empty();
            assert_eq!(reader.poll(), is_whole, "{tail:?}");
            assert_eq!(ids(&reader).len(), if is_whole { 2 } else { 1 });
            assert_eq!(reader.gaps().len(), usize::from(tail == "\n["));
            // Read again, but nothing new.
            write(&format!("{good}x\n"), 3);
            reader.poll();
            write(&format!("{good}x\n"), 4);
            assert!(!reader.poll());
            assert_eq!((reader.gaps().len(), ids(&reader).len()), (1, 1));
            // An event that follows counts, and the damage stays.
            write(&format!("{good}x\n{other}"), 5);
            assert!(reader.poll());
            assert_eq!((reader.gaps().len(), ids(&reader).len()), (1, 2));
        }
    }

    #[test]
    fn a_healthy_log_is_read_again_when_it_changed_but_kept_its_length() {
        let (_dir, store) = store();
        fs::create_dir_all(store.events()).unwrap();
        let path = store.log("a");
        let write = |text: &str, seconds| {
            fs::write(&path, text).unwrap();
            let file = OpenOptions::new().append(true).open(&path).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
                .unwrap();
        };
        let first = line(&event("a", "1", Kind::NeedsYou));
        let second = line(&event("a", "2", Kind::Finished));
        // Also with a last line that is still on its way.
        for tail in ["", "{\"v\":1,"] {
            let whole = format!("{first}{second}{tail}");
            let torn = format!("{first}{}{tail}", second.replacen('{', "x", 1));
            let known = |reader: &Reader| (reader.logs()["a"].len(), reader.gaps().len());
            write(&whole, 1);
            let mut reader = store.reader();
            assert!(reader.poll());
            assert_eq!(known(&reader), (2, 0));

            // Something touched it, such as a backup. That is no news.
            write(&whole, 2);
            assert!(!reader.poll());
            assert_eq!(known(&reader), (2, 0));

            // What is written behind the back of the reader shows that it reads only once for that.
            write(&torn, 2);
            assert!(!reader.poll());
            assert_eq!(known(&reader), (2, 0));

            // Damaged in place. A reader that starts now sees the same.
            write(&torn, 3);
            assert!(reader.poll());
            assert_eq!(known(&reader), (1, 1));
            let mut fresh = store.reader();
            fresh.poll();
            assert_eq!(reader.gaps(), fresh.gaps());

            write(&whole, 4);
            assert!(reader.poll());
            assert_eq!(known(&reader), (2, 0));
        }
    }

    #[test]
    fn shrunk_replaced_and_removed_files_are_noticed() {
        let (_dir, store) = store();
        let ask = event("a", "1", Kind::NeedsYou);
        let work = event("a", "2", Kind::Working);
        store.append(&ask).unwrap();
        store.append(&work).unwrap();
        let mut reader = store.reader();
        reader.poll();
        assert!(bottles(&reader).is_empty());

        fs::write(store.log("a"), line(&ask)).unwrap();
        assert!(reader.poll());
        assert_eq!(bottles(&reader), ["1"]);

        let transfer = store.events().join(".a.tmp");
        let done = event("a", "3", Kind::Finished);
        fs::write(&transfer, line(&ask) + &line(&work) + &line(&done)).unwrap();
        fs::rename(&transfer, store.log("a")).unwrap();
        assert!(reader.poll());
        assert_eq!(bottles(&reader), ["3"]);

        fs::remove_file(store.log("a")).unwrap();
        assert!(reader.poll());
        assert!(bottles(&reader).is_empty());
    }

    #[test]
    fn an_unfinished_line_does_not_swallow_the_next_event() {
        let (_dir, store) = store();
        fs::create_dir_all(store.events()).unwrap();
        fs::write(store.log("a"), "{\"v\":1,").unwrap();
        store.append(&event("a", "1", Kind::NeedsYou)).unwrap();
        let mut reader = store.reader();
        reader.poll();
        assert_eq!(bottles(&reader), ["1"]);
    }

    /// Of tmux. It has to be absolute, also on Windows.
    const SOCKET: &str = if cfg!(windows) {
        "C:/tmp/tmux/default"
    } else {
        "/tmp/tmux/default"
    };

    fn tmux(number: usize) -> Option<Pane> {
        Some(Pane::Tmux {
            pane: format!("%{number}"),
            socket: SOCKET.into(),
        })
    }

    fn pane_of(store: &Store, host: &str, session: &str) -> Option<Pane> {
        store.pane(host, session).map(|known| known.pane)
    }

    fn found(number: usize) -> Pane {
        tmux(number).unwrap()
    }

    #[test]
    fn a_search_that_a_later_hook_overtook_changes_nothing() {
        let (_dir, store) = store();
        let text = || fs::read_to_string(store.panes()).unwrap();
        let search = || Hook::searching(&store, "s");
        // The later hook ended the session.
        let old = search();
        Hook::new(&store, "codex", "s").record(None);
        assert!(!old.finds(1));
        assert_eq!(text(), "[]");
        // It still searches, or searched and found nothing.
        let (old, new) = (search(), search());
        assert!(!old.finds(1));
        assert_eq!(pane_of(&store, "codex", "s"), None);
        // It found another pane, before the older one is done and after.
        assert!(new.finds(2));
        assert!(!old.finds(1));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(2));
        // It ran in a terminal and needed no search.
        let old = search();
        Hook::new(&store, "codex", "s").record(tmux(3));
        assert!(!old.finds(1));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(3));
        // A search belongs to one session, and ends once.
        let old = search();
        let other = Hook::new(&store, "codex", "other");
        let known = Some(KnownPane::inferred(found(1)));
        let is_found = store.end_search(&other.written(), &old.event.id, known, PATIENCE);
        assert!(!is_found.unwrap());
        assert!(old.finds(1));
        assert!(!old.finds(2));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(1));
    }

    /// The later hook has only written its event. It waits for the record, or has given up on it.
    #[test]
    fn a_search_finds_nothing_after_a_later_event_even_if_it_is_still_on_record() {
        let (_dir, store) = store();
        let old = Hook::searching(&store, "s");
        let _later = Hook::new(&store, "codex", "s");
        assert!(store.places().unwrap().iter().any(|p| p.is_of(&old.event)));
        assert!(!old.finds(1));
        assert_eq!(fs::read_to_string(store.panes()).unwrap(), "[]");
    }

    #[test]
    fn a_search_that_cannot_tell_what_came_later_says_so_and_leaves_nothing() {
        let (_dir, store) = store();
        let log = store.log("a");
        for is_there in [true, false] {
            for known in [Some(KnownPane::inferred(found(1))), None] {
                let search = Hook::searching(&store, "s");
                fs::remove_file(&log).unwrap();
                if is_there {
                    // It lost the event.
                    fs::write(&log, line(&event("a", "other", Kind::Working))).unwrap();
                }
                let error = search.end(known).unwrap_err().to_string();
                assert!(error.contains("log"), "{error}");
                assert_eq!(fs::read_to_string(store.panes()).unwrap(), "[]");
            }
        }
    }

    #[test]
    fn a_search_without_a_result_leaves_nothing_and_erases_no_later_decision() {
        let (_dir, store) = store();
        let search = || Hook::searching(&store, "s");
        let gives_up = |hook: &Hook| assert!(!hook.end(None).unwrap());
        gives_up(&search());
        assert_eq!(fs::read_to_string(store.panes()).unwrap(), "[]");
        // The later hook still searches when the older one gives up, and then finds a pane.
        let (old, new) = (search(), search());
        gives_up(&old);
        assert!(new.finds(2));
        gives_up(&old);
        gives_up(&new);
        assert_eq!(pane_of(&store, "codex", "s"), tmux(2));
    }

    #[test]
    fn searches_push_out_no_panes_and_panes_no_searches() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        // Hooks that were stopped leave these behind.
        let first = Hook::searching(&store, "first");
        for n in 0..PANES {
            Hook::new(&store, "claude", &n.to_string()).record(tmux(n));
        }
        let searches: Vec<_> = (0..PANES)
            .map(|n| Hook::searching(&store, &n.to_string()))
            .collect();
        let count = |is_known| {
            let is_such = |p: &&Place| matches!(p.seat, Seat::Known(_)) == is_known;
            store.places().unwrap().iter().filter(is_such).count()
        };
        assert_eq!((count(true), count(false)), (PANES, PANES));
        assert_eq!(pane_of(&store, "claude", "0"), tmux(0));
        assert!(!first.finds(1));
        // Only a pane takes the place of the oldest pane.
        assert!(searches[0].finds(1));
        assert_eq!(pane_of(&store, "claude", "0"), None);
        assert_eq!(pane_of(&store, "claude", "1"), tmux(1));
        assert_eq!((count(true), count(false)), (PANES, PANES - 1));
    }

    #[test]
    fn a_search_forgets_the_pane_and_leaves_other_records_alone() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        // Written before there were searches.
        let before = r#"[{"host":"claude","session":"c","terminal":"tmux","pane":"%1","socket":"SOCKET"},{"host":"codex","session":"s","terminal":"tmux","pane":"%2","socket":"SOCKET","inferred":true}]"#;
        fs::write(store.panes(), before.replace("SOCKET", SOCKET)).unwrap();
        assert_eq!(pane_of(&store, "codex", "s"), tmux(2));
        let search = Hook::searching(&store, "s");
        assert_eq!(pane_of(&store, "codex", "s"), None);
        assert_eq!(pane_of(&store, "claude", "c"), tmux(1));
        assert_eq!(store.panes_of(|_, _| true).unwrap(), [found(1)]);
        // An older version drops the entry when it writes the file. Then the search is refused.
        fs::write(store.panes(), "[]").unwrap();
        assert!(!search.finds(2));
    }

    #[test]
    fn an_inferred_pane_says_so_until_a_certain_one_replaces_it() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let is_inferred = || store.pane("codex", "s").unwrap().inferred;
        assert!(Hook::searching(&store, "s").finds(1));
        assert!(is_inferred());
        assert_eq!(pane_of(&store, "codex", "s"), tmux(1));
        let text = fs::read_to_string(store.panes()).unwrap();
        assert!(text.contains(r#""inferred":true"#), "{text}");
        Hook::new(&store, "codex", "s").record(tmux(1));
        assert!(!is_inferred());
        let text = fs::read_to_string(store.panes()).unwrap();
        assert!(!text.contains("inferred"), "{text}");
    }

    #[test]
    fn a_pane_follows_its_session_and_is_forgotten_when_unknown() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        Hook::new(&store, "claude", "s").record(None);
        assert!(!store.panes().exists());
        for number in [1, 2] {
            Hook::new(&store, "claude", "s").record(tmux(number));
            assert_eq!(pane_of(&store, "claude", "s"), tmux(number));
        }
        assert_eq!(pane_of(&store, "codex", "s"), None);
        assert_eq!(pane_of(&store, "claude", "../s"), None);
        Hook::new(&store, "claude", "s").record(None);
        assert_eq!(pane_of(&store, "claude", "s"), None);
    }

    #[test]
    fn a_damaged_record_is_replaced() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        fs::write(store.panes(), "[{").unwrap();
        assert_eq!(pane_of(&store, "claude", "s"), None);
        Hook::new(&store, "claude", "s").record(tmux(1));
        assert_eq!(pane_of(&store, "claude", "s"), tmux(1));
    }

    #[test]
    fn only_the_latest_sessions_keep_their_pane() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        let record = |session: &str, n| Hook::new(&store, "claude", session).record(tmux(n));
        for n in 0..PANES {
            record(&n.to_string(), n);
        }
        // An event in the oldest session keeps it.
        record("0", 0);
        record("new", 7);
        assert_eq!(store.places().unwrap().len(), PANES);
        assert_eq!(pane_of(&store, "claude", "0"), tmux(0));
        assert_eq!(pane_of(&store, "claude", "1"), None);
        assert_eq!(pane_of(&store, "claude", "new"), tmux(7));
        let endless = "s".repeat(LONGEST_SESSION + 1);
        record(&endless, 1);
        assert_eq!(pane_of(&store, "claude", &endless), None);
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
                            let lock = store.lock("log.lock", "", Duration::ZERO);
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
                            store.ensure(&late, text.as_bytes()).unwrap();
                            // Once is enough.
                            store.ensure(&late, text.as_bytes()).unwrap();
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
        thread::scope(|scope| {
            for writer in 0..4 {
                let (store, device) = (&store, &device);
                scope.spawn(move || {
                    for n in 0..50 {
                        let event = event(device, &format!("{writer}-{n}"), Kind::Working);
                        if writer % 2 == 0 {
                            store.append(&event).unwrap();
                        } else {
                            // As if it never got the lock.
                            let text = line(&event);
                            let mut log = store.open_log(device).unwrap();
                            add_lines(&mut log, text.as_bytes()).unwrap();
                            store.ensure(&event, text.as_bytes()).unwrap();
                        }
                    }
                });
            }
            for _ in 0..20 {
                store
                    .rebuild_log(&device, b"", b"", <[u8]>::to_vec, || Ok(()))
                    .unwrap();
            }
        });
        let ids: HashSet<String> = ids(&store, &device).into_iter().collect();
        assert_eq!(ids.len(), 200);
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
        store.ensure(&event, text.as_bytes()).unwrap();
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

    #[test]
    fn only_the_latest_sessions_keep_their_name_and_hooks_at_once_lose_none() {
        let (_dir, store) = store();
        store.device().unwrap();
        let name = |session: &str, title: &str| {
            let event = of("claude", session);
            store.record_session_name(&event, title, PATIENCE).unwrap();
        };
        thread::scope(|scope| {
            for n in 0..20 {
                let name = &name;
                scope.spawn(move || name(&format!("s{n}"), "one of many"));
            }
        });
        assert_eq!(store.session_names().unwrap().len(), 20);
        for n in 20..NAMES {
            name(&format!("s{n}"), "later");
        }
        // The one that was longest without a prompt goes, and not the one that was named first.
        name("s0", "one of many");
        name("new", "the last");
        let names = store.session_names().unwrap();
        assert_eq!(names.len(), NAMES);
        let has = |session: &str| names.iter().any(|known| known.session == session);
        assert!(has("s0") && has("new"));
        // An ID that no agent has, and one that has to be forgotten.
        name(&"s".repeat(LONGEST_SESSION + 1), "long");
        name("s0", "");
        let names = store.session_names().unwrap();
        assert_eq!(names.len(), NAMES - 1);
        assert_eq!(names.last().unwrap().name, "the last");
    }

    #[test]
    fn concurrent_hooks_keep_each_others_panes() {
        let (_dir, store) = store();
        fs::create_dir_all(&store.home).unwrap();
        thread::scope(|scope| {
            for n in 0..8 {
                let store = &store;
                scope.spawn(move || {
                    let event = of("claude", &n.to_string());
                    let written = store.append(&event).unwrap();
                    assert!(store.record_pane(&written, tmux(n), PATIENCE).unwrap());
                });
            }
        });
        for n in 0..8 {
            assert_eq!(pane_of(&store, "claude", &n.to_string()), tmux(n));
        }
    }

    #[test]
    fn a_hook_that_waited_changes_nothing_after_a_later_event_of_its_session() {
        let (_dir, store) = store();
        let state = |id: &str, kind| Event {
            host: "codex".into(),
            ..event("a", id, kind)
        };
        let (first, last) = (state("1", Kind::Finished), state("2", Kind::Ended));
        let first = store.append(&first).unwrap();
        assert!(store.record_pane(&first, tmux(1), PATIENCE).unwrap());
        // Events of other sessions, and those that say nothing about where a session is, do not matter.
        store.append(&event("a", "other", Kind::Working)).unwrap();
        let bottle = "1".into();
        store
            .append(&state("opened", Kind::Opened { bottle }))
            .unwrap();
        assert!(store.record_pane(&first, tmux(2), PATIENCE).unwrap());

        // The later event is in the log. Whichever hook comes first, the later one decides, however much
        // follows.
        let last = store.append(&last).unwrap();
        let refuses = || {
            assert!(!store.record_pane(&first, tmux(3), PATIENCE).unwrap());
            assert!(!store.begin_search(&first, "old", PATIENCE).unwrap());
        };
        refuses();
        assert_eq!(pane_of(&store, "codex", "a"), tmux(2));
        assert!(store.record_pane(&last, None, PATIENCE).unwrap());
        let other = line(&event("a", "other", Kind::Working));
        let many = other.repeat(2 * TAIL as usize / other.len());
        add_lines(&mut store.open_log("a").unwrap(), many.as_bytes()).unwrap();
        refuses();
        assert!(store.is_latest(&last).unwrap());

        // A restore replaced the log by a shorter one.
        let log = fs::read_to_string(store.log("a")).unwrap();
        let of_session: Vec<_> = log.lines().filter(|l| l.contains("codex")).collect();
        fs::write(store.log("a"), of_session.join("\n") + "\n").unwrap();
        assert!(last.start > 0);
        refuses();
        assert!(store.is_latest(&last).unwrap());

        // Nobody knows any more.
        fs::write(store.log("a"), &other).unwrap();
        assert!(store.record_pane(&first, tmux(3), PATIENCE).is_err());
        fs::remove_file(store.log("a")).unwrap();
        fs::create_dir(store.log("a")).unwrap();
        assert!(store.record_pane(&first, tmux(3), PATIENCE).is_err());
        assert_eq!(fs::read_to_string(store.panes()).unwrap(), "[]");
    }

    /// Such a line comes from a hook that could not tell whether its event survived a restore.
    #[test]
    fn an_event_that_is_there_twice_is_no_later_one() {
        let (_dir, store) = store();
        let first = Hook::new(&store, "codex", "s");
        // More than the end of the log that other questions look at.
        let other = line(&event("a", "other", Kind::Working));
        let many = other.repeat(2 * TAIL as usize / other.len());
        add_lines(&mut store.open_log("a").unwrap(), many.as_bytes()).unwrap();
        let second = Hook::searching(&store, "s");
        store.append(&first.event).unwrap();
        assert!(store.is_latest(&second.written()).unwrap());
        assert!(!store.is_latest(&first.written()).unwrap());
        assert!(second.finds(2));
        assert!(!first.record(tmux(1)));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(2));

        // The own line twice, and then really a later event.
        store.append(&second.event).unwrap();
        assert!(second.record(tmux(3)));
        let third = Hook::new(&store, "codex", "s");
        store.append(&first.event).unwrap();
        assert!(!second.record(tmux(2)));
        assert!(third.record(tmux(4)));
        assert_eq!(pane_of(&store, "codex", "s"), tmux(4));
    }

    /// An older hook that has the lock may be about to replace the file, which does not show in it yet.
    #[test]
    fn a_pane_that_is_on_record_already_waits_for_its_turn_too() {
        let (_dir, store) = store();
        for pane in [None, tmux(1)] {
            let event = of("claude", "s");
            let written = store.append(&event).unwrap();
            store.record_pane(&written, pane.clone(), PATIENCE).unwrap();
            let lock = store.lock("panes.lock", "", PATIENCE).unwrap();
            let again = store.record_pane(&written, pane.clone(), Duration::ZERO);
            assert_eq!(again.unwrap_err().kind(), ErrorKind::TimedOut);
            drop(lock);
            assert!(store.record_pane(&written, pane, PATIENCE).unwrap());
        }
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

    #[test]
    fn concurrent_first_runs_agree_on_the_device_and_keep_every_line() {
        let (_dir, store) = store();
        let ids: Vec<String> = thread::scope(|scope| {
            let runs: Vec<_> = (0..8)
                .map(|run| {
                    let store = &store;
                    scope.spawn(move || {
                        let device = store.device().unwrap();
                        for n in 0..25 {
                            let event = event(&device, &format!("{run}-{n}"), Kind::Working);
                            store.append(&event).unwrap();
                        }
                        device
                    })
                })
                .collect();
            runs.into_iter().map(|run| run.join().unwrap()).collect()
        });
        assert!(ids.iter().all(|id| *id == ids[0]));
        let mut reader = store.reader();
        reader.poll();
        assert_eq!(reader.logs()[&ids[0]].len(), 200);
        // The ID, the logs and their lock.
        assert_eq!(fs::read_dir(&store.home).unwrap().count(), 3);
    }
}
