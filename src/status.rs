//! The command `buddy status`: who the Buddy is, how far it has come, what is drawn, and what is wrong on this device.

use std::io::{self, Write};
use std::ops::Not;

use clap::ValueEnum;
use serde::Serialize;

use crate::agent::usage;
use crate::appearance::choice::{Choice, DeviceLook, Drawn, choose, title};
use crate::appearance::form::Shown;
use crate::appearance::sheet::is_id;
use crate::base::stdio::say;
use crate::base::time;
use crate::companion::Facts;
use crate::companion::evolution::{Evolution, Step, ready_line};
use crate::companion::form::{FORMS, Form, Milestone};
use crate::companion::identity::Buddy;
use crate::companion::progression::Progress;
use crate::companion::species::Species;
use crate::events::OwnDevice;
use crate::hatch::{CAN_CHANGE, hatched, maybe_there, why_it_stays};
use crate::store::{Gap, Store};
use crate::sync::witness::{self, Finding, Rewrite};
use crate::sync::{self, HeldBack, Kind as Held};

/// Version of the answer with `--json`. A reader refuses one it does not know.
const VERSION: u32 = 1;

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
    /// The forms there are, for a menu too.
    forms: Forms,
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

#[derive(Serialize)]
struct Forms {
    /// In the order of the levels.
    all: Vec<FormEntry>,
    /// The evolutions that are ready, the next one first.
    ready: Vec<Step>,
    /// The key of the one that `buddy look` chose. `None` without a choice.
    chosen: Option<&'static str>,
    /// Whether `form.json` names one that this version does not know. Then `chosen` is `None`.
    is_chosen_unknown: bool,
    /// The key of the one that the views draw: the chosen one, else the one that the Buddy has.
    drawn: &'static str,
    /// Whether there are effects around it.
    effects: bool,
    /// One line that says why `form.json` does not count. `None` if it does or is not there.
    why_not: Option<String>,
}

#[derive(Serialize)]
struct FormEntry {
    key: &'static str,
    title: &'static str,
    /// The name of its evolution. `None` for the first one, which everybody has.
    milestone: Option<&'static str>,
    /// The first level that has it.
    level: u64,
    reached: bool,
    /// Whether the Buddy has evolved to it or to a higher one, also while its level is not there.
    evolved: bool,
}

impl Forms {
    fn of(evolution: &Evolution, shown: Result<Shown, String>) -> Self {
        let entry = |form: &Form| FormEntry {
            key: form.key,
            title: form.title,
            milestone: Milestone::of(form).map(|milestone| milestone.name),
            level: form.level,
            reached: evolution.has_reached(form),
            evolved: evolution.has_evolved_to(form),
        };
        let (shown, why_not) = match shown {
            Ok(shown) => (shown, None),
            Err(why) => (Shown::default(), Some(why)),
        };
        Self {
            all: FORMS.iter().map(entry).collect(),
            ready: evolution.ready(),
            chosen: shown.chosen.map(|form| form.key),
            is_chosen_unknown: shown.is_unknown,
            drawn: shown.drawn(evolution).key,
            effects: shown.has_effects,
            why_not,
        }
    }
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
    /// Why it is not drawn, or not with the sheet for its form.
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
    let facts = Facts::of(buddy.as_ref(), &progress);
    let own = store.own_device();
    let shown = Shown::of(&store);
    let form = shown.clone().unwrap_or_default().drawn(&facts.evolution);
    let choice = choose(&store, None, None, form);
    let held_back = sync::held_back(&store);
    let rewritten = witness::findings(&store);
    if !json {
        for gap in gaps {
            let _ = writeln!(io::stderr(), "buddy status: incomplete, {gap}");
        }
        let now = time::now();
        let text = describe(
            buddy.as_ref(),
            &progress,
            &choice,
            own.as_ref(),
            gaps.is_empty(),
            held_back,
            now,
        );
        let form = match shown {
            // Without its key, which may hold anything.
            Ok(shown) if shown.is_unknown => {
                Some("\nThe chosen form is not known to this version of Buddy".into())
            }
            Ok(shown) => shown.chosen.map(|form| {
                let title = form.title;
                format!("\nDrawn in the form {title}, which `buddy look` chose")
            }),
            Err(why) => Some(format!("\n{why}")),
        };
        say(&(text + &form.unwrap_or_default() + &witness::text(&rewritten, now)))?;
        return Ok(gaps.is_empty());
    }
    let (drawn, own_id) = match choice.drawn(&facts) {
        Drawn::Own(id) => (DeviceLook::Pet { id: id.into() }, Some(id)),
        Drawn::Species(species) => (DeviceLook::Species { species }, None),
    };
    let own_pet = OwnPet {
        drawn: own_id,
        why_not: choice.why.as_deref(),
    };
    let looks = Looks {
        drawn,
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
        forms: Forms::of(&facts.evolution, shown),
        usage: usage::known(&store, time::now()),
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
    let ready =
        ready_line(&Facts::of(buddy, progress).evolution.ready()).map(|line| format!("\n{line}"));
    let level = format!(
        "Level {}, {} XP{}",
        progress.level,
        progress.xp,
        ready.unwrap_or_default()
    );
    let species = buddy.map_or("", |buddy| buddy.species);
    let instead = choice.instead_of(species, buddy.map(Buddy::drawn_as));
    let drawn = match (&instead, &choice.why) {
        (Some(instead), None) => format!("\nDrawn {instead}"),
        (Some(instead), Some(why)) => format!("\nDrawn {instead}\n{why}"),
        (None, Some(why)) => format!("\nDrawn as a species: {why}"),
        (None, None) => String::new(),
    };
    let unknown = buddy.filter(|buddy| Species::from_key(buddy.species).is_none());
    let unknown = unknown.map(|buddy| {
        // With another look, the line above says what is drawn.
        let instead = match instead.is_some() {
            true => String::new(),
            false => format!(" and draws a {} instead", buddy.drawn_as().key()),
        };
        let species = buddy.species;
        format!("\nThis version of Buddy does not know the {species}{instead}. A newer version of Buddy may know it.")
    });
    let own_id = own.map(|own| own.id.as_str());
    let text = match buddy {
        Some(buddy) => {
            // If it cannot, only `buddy species` tells why. What could not be read may hold a change.
            let can_change = match why_it_stays(buddy, progress, held_back, own_id) {
                None if is_complete => format!("\n{CAN_CHANGE}"),
                _ => String::new(),
            };
            format!(
                "{}\n{level}{can_change}\nIt {}\nID {}",
                title(buddy.name, buddy.species, choice),
                hatched(buddy.hatched, own, now),
                buddy.id
            )
        }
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
