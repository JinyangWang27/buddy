//! The data directory: this device's identity, its settings, and the locks over them. The parts hold the event logs,
//! the record of panes and the file of the notes.

mod log;
mod notes;
mod panes;
mod reader;

use std::env;
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::ops::Not;
use std::path::{self, Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::base::files::{
    Access, create_private, create_private_dir, dead_link, private_dir, read_inside,
    read_plain_if_any, read_short_if_any, read_up_to_if_any, remove_if_any, replace_file,
};
use crate::base::home::{folder_in, home_dir};
use crate::base::names::{parse_name, short_name};
use crate::base::text::clean;
use crate::events::{Event, OwnDevice, SessionName};

#[cfg(test)]
pub use log::LONGEST_APPEND;
pub use notes::{NotesChoice, parse_file_name};
pub use panes::KnownPane;
pub use reader::{Gap, Reader, tell_gaps};

/// Sessions whose name is remembered. The one without a prompt for the longest goes first.
const NAMES: usize = 200;
/// Plans that are remembered, far more than ever wait at once. The oldest goes first.
const PLANS: usize = 200;
/// Longest session ID a pane or a name is remembered for.
const LONGEST_SESSION: usize = 256;
/// Longest file a device name is read from. Room for 32 characters of four bytes and some space.
const LONGEST_NAME_FILE: u64 = 256;
/// Longest file with the look of this device in bytes, and the one with its form. The ID of a pet has at most 64.
const LONGEST_LOOK: u64 = 1024;
/// Longest file that `read_kept` reads whole. The largest of them is `panes.json`, whose 200 panes and 200 searches stay
/// below 1.5 MiB even if every text in it is as long as it may be.
const LONGEST_OWN: u64 = 2 * 1024 * 1024;

/// How long a sync waits for another one, which may have started by itself.
const SYNC_PATIENCE: Duration = Duration::from_secs(5);
/// How long `buddy hatch`, `buddy rename` and `buddy species` wait for another one, which only has to read the logs and
/// add a line.
const HATCH_PATIENCE: Duration = Duration::from_secs(5);
/// Bytes of the file with all approvals, far more than any person gives.
const LARGEST_RECIPES: u64 = 16 * 1024 * 1024;
/// The same for `buddy learn` and `buddy forget`.
const RECIPES_PATIENCE: Duration = Duration::from_secs(5);
/// The same for `buddy look`, which only replaces a file of a few bytes.
const FORM_PATIENCE: Duration = Duration::from_secs(1);
/// The same for `buddy tokens`, which holds it while it writes the days that ccusage has counted, and for `buddy tokens on`
/// until ccusage has answered once.
const TOKENS_PATIENCE: Duration = Duration::from_secs(5);
/// The same for `buddy pet add`, which writes a sheet of up to 32 MB.
const PETS_PATIENCE: Duration = Duration::from_secs(5);

/// What could not come from Buddy counts as damaged, and is empty then.
fn damaged_if_unfit(read: io::Result<Option<Vec<u8>>>) -> io::Result<Option<Vec<u8>>> {
    match read {
        Err(e) if e.kind() == ErrorKind::InvalidData => Ok(Some(Vec::new())),
        result => result,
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

/// Removes a file that says something by being there, if it is.
fn take_away(file: &Path) -> io::Result<()> {
    remove_if_any(fs::remove_file(file))?;
    // Behind a dead link, it may still be there.
    dead_link(file).map_or(Ok(()), Err)
}

/// Names a file of the data directory that is in the way.
fn unwritable(name: &str, why: &io::Error) -> io::Error {
    let text = format!("cannot replace {name} in the data directory: {why}");
    io::Error::new(why.kind(), text)
}

/// The entries of a list in JSON that can be read. One by one, so that an entry of another version costs only itself.
/// A damaged list counts as empty.
fn entries<T: DeserializeOwned>(list: &[u8]) -> Vec<T> {
    let entries: Vec<serde_json::Value> = serde_json::from_slice(list).unwrap_or_default();
    let known = |entry| serde_json::from_value(entry).ok();
    entries.into_iter().filter_map(known).collect()
}

pub struct Store {
    home: PathBuf,
    /// Whether `BUDDY_HOME` named the data directory. It may be a folder that has other uses too.
    is_named: bool,
}

impl Store {
    /// The data directory that the environment names, whether or not it is there yet. Without a home directory, there may
    /// be no place for one. Every command that needs it fails then in the same way, before it says or does anything:
    /// whatever it answered would look like that of a user without a session.
    pub fn open() -> io::Result<Self> {
        Self::from_env().ok_or_else(|| {
            let text = "there is no usable home directory, and so no place for the data of Buddy. Set BUDDY_HOME to a folder for it";
            io::Error::other(text)
        })
    }

    /// Private, so that no command makes up an answer of its own for `None`.
    fn from_env() -> Option<Self> {
        // A relative one is up to the user, who has set it for Buddy alone.
        let named = env::var_os("BUDDY_HOME").filter(|named| !named.is_empty());
        let is_named = named.is_some();
        let home = if let Some(home) = named {
            home.into()
        } else if cfg!(target_os = "macos") {
            home_dir()?.join("Library/Application Support/buddy")
        } else if cfg!(windows) {
            // The same for a program that Git Bash starts and one that PowerShell starts.
            let local = folder_in("LOCALAPPDATA");
            let local = local.or_else(|| Some(home_dir()?.join("AppData/Local")));
            local?.join("buddy")
        } else {
            let data = folder_in("XDG_DATA_HOME");
            let data = data.or_else(|| Some(home_dir()?.join(".local/share")));
            data?.join("buddy")
        };
        // Without a slash at the end: with one, macOS creates what a dead link leads to.
        let home = home.components().collect();
        Some(Self { home, is_named })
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

    /// Reads a file that Buddy writes by itself and that its users have no reason to touch. Whatever could not come from
    /// Buddy counts as damaged, so it is empty then: a file that is longer than any of these, of which no more than that
    /// is read, and a folder or a pipe, which cannot block. What a damaged file means is up to the caller.
    fn read_kept(&self, file: &Path) -> io::Result<Option<Vec<u8>>> {
        damaged_if_unfit(read_short_if_any(file, LONGEST_OWN))
    }

    /// A list that hooks keep, the latest last. A damaged one counts as empty, and the next hooks fill it again. Views ask
    /// again and again, so nothing here can block.
    fn kept_list<T: DeserializeOwned>(&self, file: &Path) -> io::Result<Vec<T>> {
        Ok(entries(&self.read_kept(file)?.unwrap_or_default()))
    }

    /// Latest last.
    fn session_names(&self) -> io::Result<Vec<SessionName>> {
        self.kept_list(&self.session_names_file())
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

    fn waiting_plans_file(&self) -> PathBuf {
        self.home.join("waiting-plans.json")
    }

    /// The IDs of events, latest last. A file that cannot be read counts as empty too: then a plan waits like any
    /// approval.
    fn waiting_plans(&self) -> Vec<String> {
        self.kept_list(&self.waiting_plans_file())
            .unwrap_or_default()
    }

    /// Remembers that the event with this ID says that a plan waits. It stays outside `events/`, because no event tells
    /// which tool it is about. Nothing has to take it away: once the session goes on, the event is no longer its last.
    pub fn record_waiting_plan(&self, id: &str, patience: Duration) -> io::Result<()> {
        let busy = "waiting-plans.lock is busy";
        let _lock = self.lock("waiting-plans.lock", busy, patience)?;
        let mut plans = self.waiting_plans();
        plans.push(id.into());
        plans.drain(..plans.len().saturating_sub(PLANS));
        self.replace_private(&self.waiting_plans_file(), &serde_json::to_vec(&plans)?)
    }

    pub fn is_waiting_plan(&self, id: &str) -> bool {
        self.waiting_plans().iter().any(|plan| plan == id)
    }

    /// The same with the reason. The error is `NotFound` if it has none yet.
    pub fn read_device(&self) -> io::Result<String> {
        let id = self.read_kept(&self.home.join("device-id"))?;
        let id = id.ok_or_else(|| io::Error::new(ErrorKind::NotFound, "there is no device-id"))?;
        str::from_utf8(&id)
            .ok()
            .and_then(|id| Uuid::parse_str(id.trim()).ok())
            .map(|id| id.to_string())
            .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "device-id is not a UUID"))
    }

    fn name_file(&self) -> PathBuf {
        self.home.join("device-name")
    }

    /// The name this device is shown under. Without a usable one from the user, it comes from the
    /// device ID and says nothing about the machine. Never fails, so that it cannot cost an event.
    pub fn device_name(&self, device: &str) -> String {
        // A longer file holds no name.
        let text = read_short_if_any(&self.name_file(), LONGEST_NAME_FILE);
        text.ok()
            .flatten()
            .and_then(|text| parse_name(str::from_utf8(&text).ok()?).ok())
            .unwrap_or_else(|| {
                let start: String = device.chars().take(4).collect();
                format!("device-{start}")
            })
    }

    /// Keeps a name that `parse_name` returned. It stays outside `events/`.
    pub fn set_device_name(&self, name: &str) -> io::Result<()> {
        // Hooks see the old name or the new one, never a part.
        self.replace_unlocked(&self.name_file(), name.as_bytes())
    }

    fn sync_file(&self) -> PathBuf {
        self.home.join("sync.json")
    }

    /// What `set_sync_setup` kept, if anything. No view asks for it, so it may wait, as for a pipe in its place.
    pub fn sync_setup(&self) -> io::Result<Option<Vec<u8>>> {
        damaged_if_unfit(read_up_to_if_any(&self.sync_file(), LONGEST_OWN))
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

    /// The same for a file without a lock. Of two that replace it at once, either one is kept, and never a part.
    fn replace_unlocked(&self, path: &Path, content: &[u8]) -> io::Result<()> {
        self.prepare_home()?;
        let mut draft = path.as_os_str().to_owned();
        draft.push(format!(".{}", Uuid::new_v4()));
        replace_file(path, Path::new(&draft), content, &Access::Private, false)
    }

    pub fn forget_sync_setup(&self) -> io::Result<()> {
        remove_if_any(fs::remove_file(self.sync_file()))
    }

    fn sync_status_file(&self) -> PathBuf {
        self.home.join("sync-status.json")
    }

    /// What `set_sync_status` kept, if anything.
    pub fn sync_status(&self) -> io::Result<Option<Vec<u8>>> {
        self.read_kept(&self.sync_status_file())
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
        self.read_kept(&self.rewritten_logs_file())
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
        let busy =
            "another `buddy hatch`, `buddy rename`, `buddy species` or `buddy evolve` is running";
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
        self.replace_unlocked(&self.look_file(), look)
    }

    pub fn forget_look(&self) -> io::Result<()> {
        take_away(&self.look_file())
    }

    fn form_file(&self) -> PathBuf {
        self.home.join("form.json")
    }

    /// What `set_form` kept, if anything. Views ask again and again, so nothing here can block.
    pub fn form(&self) -> io::Result<Option<Vec<u8>>> {
        read_plain_if_any(&self.form_file(), LONGEST_LOOK)
    }

    /// Remembers what this device draws of the form of a Buddy. It stays outside `events/`, and apart from the look.
    /// Fails if `form` could not be read again.
    pub fn set_form(&self, form: &[u8]) -> io::Result<()> {
        if form.len() as u64 > LONGEST_LOOK {
            let why = format!("it would be longer than {LONGEST_LOOK} bytes");
            return Err(io::Error::other(why));
        }
        self.replace_unlocked(&self.form_file(), form)
    }

    pub fn forget_form(&self) -> io::Result<()> {
        take_away(&self.form_file())
    }

    /// Held from reading what `form.json` says until it is replaced, so that of two choices at once both are kept.
    /// Views only read, and need no lock.
    pub fn lock_form(&self) -> io::Result<File> {
        self.prepare_home()?;
        let busy = "another `buddy look` is running";
        self.lock("form.lock", busy, FORM_PATIENCE)
    }

    /// There while the days of `buddy tokens` are to be stored.
    fn tokens_file(&self) -> PathBuf {
        self.home.join("tokens.json")
    }

    /// What `turn_tokens_on` kept. `None` if the user has not turned it on.
    pub fn tokens_switch(&self) -> io::Result<Option<Vec<u8>>> {
        self.read_kept(&self.tokens_file())
    }

    /// Held from looking whether it is on until what depends on that is written: a stored day or the switch itself. So once
    /// it was turned off, nothing that began before stores a day or turns it on again.
    pub fn lock_tokens(&self) -> io::Result<File> {
        self.prepare_home()?;
        let busy = "another `buddy tokens` is writing. Try again in a moment";
        self.lock("tokens.lock", busy, TOKENS_PATIENCE)
    }

    /// The caller holds the lock from `lock_tokens`.
    pub fn turn_tokens_on(&self, state: &[u8]) -> io::Result<()> {
        let replaced = self.replace_unlocked(&self.tokens_file(), state);
        replaced.map_err(|e| unwritable("tokens.json", &e))
    }

    /// The same.
    pub fn turn_tokens_off(&self) -> io::Result<()> {
        let taken = take_away(&self.tokens_file());
        taken.map_err(|e| unwritable("tokens.json", &e))
    }

    fn usage_file(&self) -> PathBuf {
        self.home.join("usage.json")
    }

    /// What `set_usage` kept, if anything.
    pub fn usage(&self) -> io::Result<Option<Vec<u8>>> {
        self.read_kept(&self.usage_file())
    }

    /// Remembers what Claude Code said about its limits. It stays outside `events/`.
    pub fn set_usage(&self, usage: &[u8]) -> io::Result<()> {
        self.replace_unlocked(&self.usage_file(), usage)
    }

    /// The folder in which ccusage runs, as a path that means the same in every working directory. It holds nothing but
    /// this file with settings for ccusage, which Buddy writes again if it says anything else. Others could put programs
    /// there, so it is closed to them each time.
    pub fn ccusage_folder(&self, file: &str, settings: &[u8]) -> io::Result<PathBuf> {
        let folder = self.absolute_home()?.join("ccusage");
        let path = folder.join(file);
        let prepare = || {
            self.prepare_home()?;
            private_dir(&folder)?;
            match self.read_kept(&path)? {
                Some(known) if known == settings => Ok(()),
                _ => self.replace_unlocked(&path, settings),
            }
        };
        let named = |e: io::Error| {
            let text = format!(
                "{} cannot be prepared for ccusage: {e}",
                clean(&path.display().to_string())
            );
            io::Error::new(e.kind(), text)
        };
        prepare().map_err(named)?;
        Ok(folder)
    }

    /// The data directory as a path that means the same in every working directory.
    pub fn absolute_home(&self) -> io::Result<PathBuf> {
        path::absolute(&self.home)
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

    /// Held from reading the `pet.json` of a pet until it is replaced, so that of two sheets that are added at once
    /// both are named. Views only read, and need no lock.
    pub fn lock_pets(&self) -> io::Result<File> {
        self.prepare_home()?;
        let busy = "another `buddy pet add` is running";
        self.lock("pets.lock", busy, PETS_PATIENCE)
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
    pub fn put_pet(&self, id: &str, files: &[(impl AsRef<str>, Vec<u8>)]) -> io::Result<()> {
        self.prepare_home()?;
        let folder = self.pet_folder(id);
        create_private_dir(&folder)?;
        let mut added = Vec::new();
        let written = files.iter().try_for_each(|(name, content)| {
            let name = name.as_ref();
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
}

#[cfg(test)]
mod tests;
