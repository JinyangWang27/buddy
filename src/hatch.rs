//! The commands `buddy hatch`, `buddy rename` and `buddy status`: bring the Buddy into the logs, give it
//! another name, and tell who it is.

use std::io::{self, Write};
use std::ops::Not;

use clap::ValueEnum;
use serde::Serialize;

use crate::choice::{Choice, DeviceLook, choose};
use crate::events::{Event, Kind, Logs, OwnDevice, SCHEMA, clean, days_ago};
use crate::identity::Buddy;
use crate::pet::is_id;
use crate::progression::Progress;
use crate::species::Species;
use crate::stdio::say;
use crate::store::{self, Gap, Reader, Store};
use crate::sync::{self, HeldBack, Kind as Held};
use crate::usage;
use crate::witness::{self, Finding, Rewrite};

/// Version of the answer with `--json`. A reader refuses one it does not know.
const VERSION: u32 = 1;

/// The name of a Buddy that was given none.
pub const DEFAULT_NAME: &str = "Levey";

/// What to say instead of asking for a hatch if a Buddy may be among the events that only the sync repository
/// holds.
fn maybe_there(why: HeldBack, own: Option<&str>) -> String {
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
        buddy: store::new_id(),
        name: name.into(),
        species: species.key(),
    };
    let id = append(&store, store::now(), kind)?;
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
        let here = already_here(store, &buddy);
        return format!("{here} The new hatch counts for nothing.");
    }
    let choice = choose(Some(store), None, None);
    let species = asked.unwrap_or_default().key();
    let hatched = format!("{} has hatched.", title(name, &species, &choice));
    match (&choice.own, other_species(&choice, &species)) {
        (Some((id, _)), _) => format!("{hatched} It is drawn {}.", own_text(id, asked)),
        (None, Some(other)) => format!("{hatched} It is drawn {}.", look_text(other)),
        (None, None) => hatched,
    }
}

/// The Buddy, if the last look at the logs can tell who it is. With a gap it cannot: the reader then keeps
/// what it knew before, which may lack the newest events.
fn decided(reader: &Reader) -> Option<Buddy<'_>> {
    let is_complete = reader.gaps().is_empty();
    is_complete.then(|| Buddy::find(reader.logs())).flatten()
}

/// Writes an event that belongs to no session, asks for a sync and returns the event's ID.
fn append(store: &Store, at: u64, kind: Kind) -> io::Result<String> {
    let id = store::new_id();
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

/// Gives the Buddy another name. Without a Buddy it fails, and if that is its name already, it writes
/// nothing.
pub fn rename(name: &str) -> io::Result<()> {
    let store = Store::open()?;
    let same = || {
        say(&format!(
            "Your Buddy is already called {}. Nothing was changed.",
            clean(name)
        ))
    };
    let mut reader = store.reader();
    read_to_decide(&store, &mut reader)?;
    if find(&store, reader.logs())?.name == name {
        return same();
    }
    // Only one hatch or rename at a time, so each sees the one before.
    let _lock = store.lock_hatch()?;
    read_to_decide(&store, &mut reader)?;
    let buddy = find(&store, reader.logs())?;
    if buddy.name == name {
        return same();
    }
    let choice = choose(Some(&store), None, None);
    let (id, before) = (
        buddy.id.to_string(),
        title(buddy.name, buddy.species, &choice),
    );
    // Later than the name it replaces, also if that came from a device whose clock runs ahead.
    let after = buddy.renamed.map_or(0, |event| event.at.saturating_add(1));
    let kind = Kind::Renamed {
        buddy: id.clone(),
        name: name.into(),
    };
    append(&store, store::now().max(after), kind)?;
    // As after a hatch, nothing is a failure.
    reader.poll();
    store::tell_gaps("rename", reader.gaps());
    say(&after_rename(&reader, &id, name, &before, &choice))
}

/// What came of a rename that is recorded. `id` and `before` are the Buddy it was meant for.
fn after_rename(reader: &Reader, id: &str, name: &str, before: &str, choice: &Choice) -> String {
    match decided(reader) {
        None => format!(
            "The name {} is recorded. Whether it counts cannot be told until all event logs can be read.",
            clean(name)
        ),
        Some(buddy) if buddy.id == id && buddy.name == name => {
            format!("{before} is now called {}.", clean(name))
        }
        Some(buddy) => format!(
            "Your Buddy is {}. The new name counts for nothing.",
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
    Ok(Buddy::find(reader.logs()).map(|buddy| already_here(store, &buddy)))
}

/// The name, with the species only if that is what the views draw. Beside a pet of the user's own, it would
/// seem to say what that is.
fn title(name: &str, species: &str, choice: &Choice) -> String {
    let name = clean(name);
    if choice.own.is_some() || other_species(choice, species).is_some() {
        return name;
    }
    format!("{name} the {species}")
}

/// The species that `buddy look` chose, if it is another one than this.
fn other_species(choice: &Choice, species: &str) -> Option<Species> {
    choice.species.filter(|chosen| chosen.key() != species)
}

fn look_text(species: Species) -> String {
    format!("as the {}, which `buddy look` chose", species.key())
}

/// `species` stands in for the pet, for example on a device that does not have it.
fn own_text(id: &str, species: Option<Species>) -> String {
    let instead = species.map(|species| {
        let species = species.key();
        format!(", and as the {species} where that cannot be drawn")
    });
    format!("as your own pet {id}{}", instead.unwrap_or_default())
}

fn already_here(store: &Store, buddy: &Buddy) -> String {
    format!(
        "{} is already here, {}.",
        title(buddy.name, buddy.species, &choose(Some(store), None, None)),
        hatched(buddy.hatched, store.own_device().as_ref(), store::now())
    )
}

/// The answer with `--json`.
#[derive(Serialize)]
struct Answer<'a> {
    v: u32,
    buddy: Option<Identity<'a>>,
    level: u64,
    xp: u64,
    /// What `buddy look` chose. Left out if that is nothing or cannot be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    look: Option<DeviceLook>,
    /// What `buddy look` can choose from, for a menu.
    looks: Looks,
    /// A line about the limits of Claude Code, from [`usage`]. Left out if nothing is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<String>,
    /// Left out if the data directory holds no pet of the user's own and none was chosen.
    #[serde(skip_serializing_if = "Option::is_none")]
    own_pet: Option<OwnPet<'a>>,
    /// Whether this device's log would not be sent. Left out if not. `held_back` says more.
    #[serde(skip_serializing_if = "Not::not")]
    lost_events: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    held_back: Option<Difference>,
    /// Logs of other devices that changed their past, whenever that was. Left out if there are none.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    rewritten_logs: &'a [Finding],
    /// What could not be read. The rest is then worked out without it. Left out if that is nothing.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    gaps: &'a [Gap],
    /// The data directory this answer comes from, as an absolute path. `null` if its path is no text. A program
    /// started elsewhere, such as from the Finder, may lack the `BUDDY_HOME` of the user's shell and read another one.
    data_directory: Option<String>,
}

#[derive(Serialize)]
struct Looks {
    /// What the views draw now if they are not asked for anything else, also when nothing was chosen.
    drawn: DeviceLook,
    species: Vec<String>,
    /// The IDs of the user's own pets. Whether each can be drawn shows when it is chosen.
    pets: Vec<String>,
}

/// How this device's log and the copy in the sync repository disagree.
#[derive(Serialize)]
struct Difference {
    kind: Held,
    /// Whether the copy is the one that this device sent last. `None` if that is not known.
    is_copy_own: Option<bool>,
    #[serde(flatten)]
    counts: Rewrite,
}

impl From<HeldBack> for Difference {
    fn from(why: HeldBack) -> Self {
        Self {
            kind: why.kind,
            is_copy_own: why.is_copy_own,
            counts: why.difference,
        }
    }
}

/// What the views draw if they are not asked for anything else.
#[derive(Serialize)]
struct OwnPet<'a> {
    /// Its ID, or `None` if they draw a species.
    drawn: Option<&'a str>,
    why_not: Option<&'a str>,
}

#[derive(Serialize)]
struct Identity<'a> {
    id: &'a str,
    name: String,
    species: &'a str,
    /// Milliseconds since the Unix epoch.
    hatched_at: u64,
    /// The name of the device it hatched on.
    hatched_on: String,
}

/// Reads the logs once and writes nothing but the answer. Returns whether all of them could be read. What
/// could not is told on stderr or in the JSON object, because the answer may be another one without it.
pub fn status(json: bool) -> io::Result<bool> {
    let store = Store::open()?;
    let mut reader = store.reader();
    reader.poll();
    let gaps = reader.gaps();
    let buddy = Buddy::find(reader.logs());
    let progress = Progress::fold(reader.logs());
    let own = store.own_device();
    let choice = choose(Some(&store), None, None);
    let held_back = sync::held_back(&store);
    let rewritten = witness::findings(&store);
    if !json {
        for gap in gaps {
            let _ = writeln!(io::stderr(), "buddy status: incomplete, {gap}");
        }
        let now = store::now();
        let text = describe(
            buddy.as_ref(),
            &progress,
            &choice,
            own.as_ref(),
            gaps.is_empty(),
            held_back,
            now,
        );
        say(&(text + &witness::text(&rewritten, now)))?;
        return Ok(gaps.is_empty());
    }
    let own_pet = OwnPet {
        drawn: choice.own.as_ref().map(|(id, _)| id.as_str()),
        why_not: choice.why.as_deref(),
    };
    let looks = Looks {
        drawn: match &choice.own {
            Some((id, _)) => DeviceLook::Pet { id: id.clone() },
            None => DeviceLook::Species {
                species: choice.species(buddy.as_ref().map(Buddy::drawn_as)),
            },
        },
        species: Species::value_variants()
            .iter()
            .map(|species| species.key())
            .collect(),
        pets: store.pets().into_iter().filter(|id| is_id(id)).collect(),
    };
    let buddy = buddy.map(|buddy| Identity {
        id: buddy.id,
        name: buddy.shown_name(),
        species: buddy.species,
        hatched_at: buddy.hatched.at,
        hatched_on: buddy.hatched.device_name(own.as_ref()),
    });
    say(&serde_json::to_string(&Answer {
        v: VERSION,
        buddy,
        level: progress.level,
        xp: progress.xp,
        look: DeviceLook::of(&store).ok().flatten(),
        looks,
        usage: usage::known(&store, store::now()),
        own_pet: Some(own_pet).filter(|pet| pet.drawn.or(pet.why_not).is_some()),
        lost_events: held_back.is_some(),
        held_back: held_back.map(Into::into),
        rewritten_logs: &rewritten,
        gaps,
        data_directory: store
            .absolute_home()
            .ok()
            .and_then(|home| home.to_str().map(Into::into)),
    })?)?;
    Ok(gaps.is_empty())
}

fn describe(
    buddy: Option<&Buddy>,
    progress: &Progress,
    choice: &Choice,
    own: Option<&OwnDevice>,
    is_complete: bool,
    held_back: Option<HeldBack>,
    now: u64,
) -> String {
    let level = format!("Level {}, {} XP", progress.level, progress.xp);
    let other = other_species(choice, buddy.map_or("", |buddy| buddy.species));
    let drawn = match (&choice.own, &choice.why) {
        (Some((id, _)), _) => {
            let species = buddy.map(Buddy::drawn_as);
            format!("\nDrawn {}", own_text(id, species))
        }
        (None, Some(why)) => format!("\nDrawn as a species: {why}"),
        (None, None) => {
            other.map_or_else(String::new, |other| format!("\nDrawn {}", look_text(other)))
        }
    };
    let unknown = buddy.filter(|buddy| Species::from_key(buddy.species).is_none());
    let unknown = unknown.map(|buddy| {
        // With another look, the line above says what is drawn.
        let instead = match choice.own.is_some() || other.is_some() {
            true => String::new(),
            false => format!(" and draws a {} instead", buddy.drawn_as().key()),
        };
        let species = buddy.species;
        format!("\nThis version of Buddy does not know the {species}{instead}. A newer version of Buddy may know it.")
    });
    let own_id = own.map(|own| own.id.as_str());
    let text = match buddy {
        Some(buddy) => format!(
            "{}\n{level}\nIt {}\nID {}",
            title(buddy.name, buddy.species, choice),
            hatched(buddy.hatched, own, now),
            buddy.id
        ),
        None if is_complete => match held_back.filter(|why| why.may_hide_events()) {
            Some(why) => format!("No Buddy here, but {}.\n{level}", maybe_there(why, own_id)),
            None => format!("No Buddy yet. Hatch one with `buddy hatch [NAME]`.\n{level}"),
        },
        None => format!("No Buddy in what could be read of the event logs.\n{level}"),
    };
    // A loss is told where it matters, by the commands of sync and without a Buddy. Anything else may be the work
    // of somebody who has no business there.
    let is_told = buddy.is_none() && is_complete;
    let held_back =
        held_back.filter(|why| why.is_notable() && (!is_told || !why.may_hide_events()));
    let held_back =
        held_back.map(|why| format!("\nThis device's log cannot be sent: {}.", why.text(own_id)));
    text + &drawn + &unknown.unwrap_or_default() + &held_back.unwrap_or_default()
}

/// When and where it hatched.
fn hatched(event: &Event, own: Option<&OwnDevice>, now: u64) -> String {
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
        let choice = choose(Some(&store), None, None);
        let renamed = |reader: &Reader| after_rename(reader, BUDDY, "New", "Old", &choice);
        let hatched = |reader: &Reader, id| after_hatch(&store, reader, id, "Other", None);

        fs::write(&log, &born).unwrap();
        let mut reader = store.reader();
        reader.read().unwrap();
        assert!(renamed(&reader).ends_with("The new name counts for nothing."));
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
        // Not even for a hatch that the reader knows, because an older one may be out of its sight.
        for id in ["1", "9"] {
            assert_eq!(hatched(&reader, id), format!("The hatch of Other {open}"));
        }

        fs::remove_dir(&log).unwrap();
        fs::rename(&kept, &log).unwrap();
        reader.poll();
        assert_eq!(renamed(&reader), "Old is now called New.");
        assert_eq!(hatched(&reader, "1"), "Other the sprout has hatched.");
    }
}
