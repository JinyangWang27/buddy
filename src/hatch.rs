//! The commands `buddy hatch`, `buddy rename`, `buddy species` and `buddy evolve`: bring the Buddy into the logs, give
//! it another name or species, and take it to its next form.

mod evolve;

use std::io;

use crate::appearance::choice::{Choice, choose, title};
use crate::appearance::form::drawn_with;
use crate::base::names::new_id;
use crate::base::stdio::{self, say};
use crate::base::text::{clean, days_ago};
use crate::base::time;
use crate::companion::identity::Buddy;
use crate::companion::progression::Progress;
use crate::companion::species::Species;
use crate::events::{Event, Kind, Logs, OwnDevice, SCHEMA};
use crate::store::{self, Reader, Store};
use crate::sync::{self, HeldBack};

pub use evolve::evolve;

/// What to say instead of asking for a hatch if a Buddy may be among the events that only the sync repository
/// holds.
pub fn maybe_there(why: HeldBack, own: Option<&str>) -> String {
    if why.is_loss() && own.is_some() {
        return "this device's log lacks events that the sync repository holds, and your Buddy may be among them. \
                Take them back with `buddy sync restore`"
            .into();
    }
    format!("the sync repository may hold your Buddy: {}", why.text(own))
}

/// Hatches a Buddy unless the logs hold one or may have lost it. Then it writes nothing. `asked` is the species the user chose.
pub fn hatch(name: &str, asked: Option<Species>) -> io::Result<()> {
    let store = Store::open()?;
    let species = asked.unwrap_or_default();
    if let Some(text) = present(&store)? {
        return say(&format!("{text} Nothing was changed."));
    }
    // An older hatch would win once it is back, and this one would count for nothing.
    if let Some(why) = sync::held_back(&store).filter(|why| why.may_hide_events()) {
        return Err(io::Error::other(maybe_there(
            why,
            store.known_device().as_deref(),
        )));
    }
    // Of two that hatch at once, the second one finds the Buddy of the first.
    let _lock = store.lock_hatch()?;
    if let Some(text) = present(&store)? {
        return say(&format!("{text} Nothing was changed."));
    }
    let kind = Kind::Hatched {
        buddy: new_id(),
        name: name.into(),
        species: species.key(),
    };
    let id = append(&store, time::now(), kind)?;
    // From here on, nothing is a failure, because the hatch is recorded.
    let mut reader = store.reader();
    reader.poll();
    store::tell_gaps("hatch", reader.gaps());
    say(&after_hatch(&store, &reader, &id, name, asked))
}

/// What came of a hatch that is recorded. The logs decide who the Buddy is, and an older hatch may have come
/// with a sync. A log that cannot be read may hold one too.
fn after_hatch(
    store: &Store,
    reader: &Reader,
    id: &str,
    name: &str,
    asked: Option<Species>,
) -> String {
    let Some(buddy) = decided(reader) else {
        return format!(
            "The hatch of {} is recorded. Whether it counts cannot be told until all event logs can be read.",
            clean(name)
        );
    };
    if buddy.hatched.id != id {
        let here = already_here(store, reader.logs(), &buddy);
        return format!("{here} The new hatch counts for nothing.");
    }
    let choice = choice(store, reader.logs());
    let species = asked.unwrap_or_default().key();
    let title = title(name, &species, &choice);
    format!("{title} has hatched.{}", drawn(&choice, &species, asked))
}

/// One more sentence if this device draws anything else than this species. `asked` is the species the user chose.
fn drawn(choice: &Choice, species: &str, asked: Option<Species>) -> String {
    let instead = choice.instead_of(species, asked);
    instead.map_or_else(String::new, |instead| format!(" It is drawn {instead}."))
}

/// The Buddy, if the last look at the logs can tell who it is. With a gap it cannot: the reader then keeps
/// what it knew before, which may lack the newest events.
fn decided(reader: &Reader) -> Option<Buddy<'_>> {
    let is_complete = reader.gaps().is_empty();
    is_complete.then(|| Buddy::find(reader.logs())).flatten()
}

/// Writes an event that belongs to no session, asks for a sync and returns the event's ID.
fn append(store: &Store, at: u64, kind: Kind) -> io::Result<String> {
    let id = new_id();
    let device = store.device()?;
    store.append(&Event {
        schema: SCHEMA,
        id: id.clone(),
        device_label: store.device_name(&device),
        device,
        at,
        host: String::new(),
        session: String::new(),
        project: String::new(),
        kind,
    })?;
    sync::request(store);
    Ok(id)
}

/// Something about the Buddy that a command changes after the hatch. `change` holds what is the same for all.
trait Change {
    const COMMAND: &'static str;
    /// What changes, as in "The new name counts for nothing".
    const WHAT: &'static str;

    /// What it changes to, to be shown.
    fn value(&self) -> String;
    fn is_true_of(&self, buddy: &Buddy) -> bool;
    /// Fails if this may not change now.
    fn check(&self, buddy: &Buddy, logs: &Logs, store: &Store) -> io::Result<()>;
    /// The earliest time at which the event would count.
    fn earliest(&self, buddy: &Buddy) -> u64;
    /// The event for the Buddy with this ID.
    fn kind(&self, buddy: String) -> Kind;
    /// Says that nothing has to change.
    fn already(&self) -> String;
    /// Says that this Buddy has changed.
    fn done(&self, before: &Buddy, choice: &Choice) -> String;
}

/// Its new name, as `parse_name` returns it.
struct Name<'a>(&'a str);

impl Change for Name<'_> {
    const COMMAND: &'static str = "rename";
    const WHAT: &'static str = "name";

    fn value(&self) -> String {
        clean(self.0)
    }

    fn is_true_of(&self, buddy: &Buddy) -> bool {
        buddy.name == self.0
    }

    fn check(&self, _: &Buddy, _: &Logs, _: &Store) -> io::Result<()> {
        Ok(())
    }

    /// Later than the name it replaces, also if that came from a device whose clock runs ahead.
    fn earliest(&self, buddy: &Buddy) -> u64 {
        let last = buddy.renamed;
        last.map_or(0, |event| event.at.saturating_add(1))
    }

    fn kind(&self, buddy: String) -> Kind {
        let name = self.0.into();
        Kind::Renamed { buddy, name }
    }

    fn already(&self) -> String {
        format!("Your Buddy is already called {}.", self.value())
    }

    fn done(&self, before: &Buddy, choice: &Choice) -> String {
        let before = title(before.name, before.species, choice);
        format!("{before} is now called {}.", self.value())
    }
}

/// Its new species. Of these, the first one counts.
impl Change for Species {
    const COMMAND: &'static str = "species";
    const WHAT: &'static str = "species";

    fn value(&self) -> String {
        self.key()
    }

    fn is_true_of(&self, buddy: &Buddy) -> bool {
        buddy.species == self.key()
    }

    /// The level is only checked here, and never by whoever reads the event: a reader may lack part of the logs or
    /// count XP by other rules, and all devices have to agree on the species.
    fn check(&self, buddy: &Buddy, logs: &Logs, store: &Store) -> io::Result<()> {
        let own = store.known_device();
        let why = why_it_stays(
            buddy,
            &Progress::fold(logs),
            sync::held_back(store),
            own.as_deref(),
        );
        why.map_or(Ok(()), |why| {
            Err(io::Error::other(format!("your Buddy {why}")))
        })
    }

    fn earliest(&self, _: &Buddy) -> u64 {
        0
    }

    fn kind(&self, buddy: String) -> Kind {
        let species = self.key();
        Kind::Transformed { buddy, species }
    }

    fn already(&self) -> String {
        format!("The species of your Buddy is already {}.", self.value())
    }

    /// With the species, whatever the views draw, because that is what it is about.
    fn done(&self, before: &Buddy, _: &Choice) -> String {
        let (name, old) = (before.shown_name(), before.species);
        format!("{name} the {old} is now {name} the {}.", self.key())
    }
}

/// Gives the Buddy another name.
pub fn rename(name: &str) -> io::Result<()> {
    change(&Name(name), |_, _| Ok(true))
}

/// Turns the Buddy into another species, if the user agrees or `is_agreed` already. Without a species, tells which it
/// is and whether it can still change.
pub fn species(wanted: Option<Species>, is_agreed: bool) -> io::Result<()> {
    if let Some(species) = wanted {
        return change(&species, |buddy, choice| {
            let (name, old, new) = (buddy.shown_name(), buddy.species, species.key());
            say(&format!(
                "{name} the {old} becomes {name} the {new}, on all your devices.{}\n\
                 This works only once and cannot be undone.",
                drawn(choice, &new, Some(species))
            ))?;
            Ok(is_agreed || stdio::confirm("Change its species?")?)
        });
    }
    let store = Store::open()?;
    let mut reader = store.reader();
    reader.read()?;
    let buddy = find(&store, reader.logs())?;
    let why = why_it_stays(
        &buddy,
        &Progress::fold(reader.logs()),
        sync::held_back(&store),
        store.known_device().as_deref(),
    );
    let can_change = why.map_or(CAN_CHANGE.into(), |why| format!("It {why}"));
    let (name, species) = (buddy.shown_name(), buddy.species);
    say(&format!("{name} the {species}\n{can_change}"))
}

pub const CAN_CHANGE: &str = "It can change its species once, with `buddy species SPECIES`";

/// Why the species of this Buddy cannot change now, if so. `own` is the ID of this device, if it still has one.
pub fn why_it_stays(
    buddy: &Buddy,
    progress: &Progress,
    held_back: Option<HeldBack>,
    own: Option<&str>,
) -> Option<String> {
    const LOOK: &str = "`buddy look` can show another one on this device";
    if buddy.transformed.is_some() {
        return Some(format!(
            "can change its species only once, and has done so. {LOOK}"
        ));
    }
    // An older change would count once it is back, and this one for nothing.
    if let Some(why) = held_back.filter(|why| why.may_hide_events()) {
        let why = why.text(own);
        return Some(format!("may have changed its species already: {why}"));
    }
    let (level, needed) = (progress.level, Progress::LEVEL_FOR_SPECIES);
    (level < needed).then(|| {
        format!(
            "can change its species once, from level {needed} on, and is at level {level}. {LOOK}"
        )
    })
}

/// The Buddy, if this would change something about it. Fails if it may not.
fn due<'a>(change: &impl Change, store: &Store, logs: &'a Logs) -> io::Result<Option<Buddy<'a>>> {
    let buddy = find(store, logs)?;
    if change.is_true_of(&buddy) {
        return Ok(None);
    }
    change.check(&buddy, logs, store)?;
    Ok(Some(buddy))
}

/// Changes something about the Buddy, if `agree` says yes. Without a Buddy, or if it may not change, it fails. If
/// there is nothing to change, it writes nothing.
fn change<C: Change>(
    change: &C,
    agree: impl FnOnce(&Buddy, &Choice) -> io::Result<bool>,
) -> io::Result<()> {
    let store = Store::open()?;
    let same = || say(&format!("{} Nothing was changed.", change.already()));
    let mut reader = store.reader();
    read_to_decide(&store, &mut reader)?;
    let choice = choice(&store, reader.logs());
    let Some(buddy) = due(change, &store, reader.logs())? else {
        return same();
    };
    let id = buddy.id.to_string();
    if !agree(&buddy, &choice)? {
        return say("Nothing was changed.");
    }
    // Only one hatch or change at a time, so each sees the one before. Nobody holds the lock during a question.
    let _lock = store.lock_hatch()?;
    read_to_decide(&store, &mut reader)?;
    let Some(buddy) = due(change, &store, reader.logs())? else {
        return same();
    };
    // An older hatch can have arrived since, and nobody has agreed to anything about that one.
    if buddy.id != id {
        return Err(io::Error::other(format!(
            "your Buddy is {} now, because an older hatch has arrived. Nothing was changed",
            title(buddy.name, buddy.species, &choice)
        )));
    }
    let done = change.done(&buddy, &choice);
    let at = time::now().max(change.earliest(&buddy));
    append(&store, at, change.kind(id.clone()))?;
    // As after a hatch, nothing is a failure.
    reader.poll();
    store::tell_gaps(C::COMMAND, reader.gaps());
    say(&after_change(&reader, &id, change, &done, &choice))
}

/// What came of a change that is recorded. `id` is the Buddy it was meant for, and `done` what to say if it counts.
fn after_change<C: Change>(
    reader: &Reader,
    id: &str,
    change: &C,
    done: &str,
    choice: &Choice,
) -> String {
    let what = C::WHAT;
    match decided(reader) {
        None => format!(
            "The {what} {} is recorded. Whether it counts cannot be told until all event logs can be read.",
            change.value()
        ),
        Some(buddy) if buddy.id == id && change.is_true_of(&buddy) => done.into(),
        Some(buddy) => format!(
            "Your Buddy is {}. The new {what} counts for nothing.",
            title(buddy.name, buddy.species, choice)
        ),
    }
}

fn find<'a>(store: &Store, logs: &'a Logs) -> io::Result<Buddy<'a>> {
    Buddy::find(logs).ok_or_else(|| {
        io::Error::other(
            match sync::held_back(store).filter(|why| why.may_hide_events()) {
                Some(why) => maybe_there(why, store.known_device().as_deref()),
                None => "there is no Buddy yet, hatch one with `buddy hatch [NAME]`".into(),
            },
        )
    })
}

/// Reads the logs for a decision about what to write. Fails if one cannot be read. The last event of this
/// device may lack only its line break, and counts as soon as anything closes its line. So that comes first.
fn read_to_decide(store: &Store, reader: &mut Reader) -> io::Result<()> {
    reader.read()?;
    if store.close_last_line()? {
        reader.read()?;
    }
    Ok(())
}

/// What to say if there is a Buddy already. Fails if a log that may hold one cannot be read.
fn present(store: &Store) -> io::Result<Option<String>> {
    let mut reader = store.reader();
    read_to_decide(store, &mut reader)?;
    Ok(Buddy::find(reader.logs()).map(|buddy| already_here(store, reader.logs(), &buddy)))
}

/// What this device draws, for the words about it.
fn choice(store: &Store, logs: &Logs) -> Choice {
    choose(Some(store), None, None, drawn_with(store, logs))
}

fn already_here(store: &Store, logs: &Logs, buddy: &Buddy) -> String {
    format!(
        "{} is already here, {}.",
        title(buddy.name, buddy.species, &choice(store, logs)),
        hatched(buddy.hatched, store.own_device().as_ref(), time::now())
    )
}

/// When and where it hatched.
pub fn hatched(event: &Event, own: Option<&OwnDevice>, now: u64) -> String {
    let when = days_ago(now.saturating_sub(event.at));
    format!("hatched {when} on {}", event.device_name(own))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    const DEVICE: &str = "00000000-0000-4000-8000-00000000000a";
    const BUDDY: &str = "00000000-0000-4000-8000-0000000000bb";

    /// The moment between the write and the look after it cannot be hit from outside.
    #[test]
    fn nothing_is_concluded_from_logs_that_cannot_be_read_after_the_write() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().into());
        let events = dir.path().join("events");
        fs::create_dir_all(&events).unwrap();
        fs::write(dir.path().join("device-id"), DEVICE).unwrap();
        let log = events.join(format!("{DEVICE}.jsonl"));
        let line = |id: &str, at, kind| {
            let event = Event {
                schema: SCHEMA,
                id: id.into(),
                device: DEVICE.into(),
                device_label: "desk".into(),
                at,
                host: String::new(),
                session: String::new(),
                project: String::new(),
                kind,
            };
            serde_json::to_string(&event).unwrap() + "\n"
        };
        let hatch = Kind::Hatched {
            buddy: BUDDY.into(),
            name: "Old".into(),
            species: Species::default().key(),
        };
        let rename = Kind::Renamed {
            buddy: BUDDY.into(),
            name: "New".into(),
        };
        let (born, named) = (line("1", 1, hatch), line("2", 2, rename));
        let choice = choice(&store, &Logs::default());
        let renamed = |reader: &Reader| after_change(reader, BUDDY, &Name("New"), "Done.", &choice);
        let transformed =
            |reader: &Reader| after_change(reader, BUDDY, &Species::Dragon, "Done.", &choice);
        let hatched = |reader: &Reader, id| after_hatch(&store, reader, id, "Other", None);

        fs::write(&log, &born).unwrap();
        let mut reader = store.reader();
        reader.read().unwrap();
        assert!(renamed(&reader).ends_with("The new name counts for nothing."));
        let vain = "Your Buddy is Old the sprout. The new species counts for nothing.";
        assert_eq!(transformed(&reader), vain);
        assert!(hatched(&reader, "9").ends_with("The new hatch counts for nothing."));

        // The event is written, and then the log cannot be read. The reader still knows the old name.
        let kept = dir.path().join("kept");
        fs::write(&log, born + &named).unwrap();
        fs::rename(&log, &kept).unwrap();
        fs::create_dir(&log).unwrap();
        reader.poll();
        assert_eq!(Buddy::find(reader.logs()).unwrap().name, "Old");
        let open =
            "is recorded. Whether it counts cannot be told until all event logs can be read.";
        assert_eq!(renamed(&reader), format!("The name New {open}"));
        assert_eq!(transformed(&reader), format!("The species dragon {open}"));
        // Not even for a hatch that the reader knows, because an older one may be out of its sight.
        for id in ["1", "9"] {
            assert_eq!(hatched(&reader, id), format!("The hatch of Other {open}"));
        }

        fs::remove_dir(&log).unwrap();
        fs::rename(&kept, &log).unwrap();
        reader.poll();
        assert_eq!(renamed(&reader), "Done.");
        assert_eq!(hatched(&reader, "1"), "Other the sprout has hatched.");
    }
}
