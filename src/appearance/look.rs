//! The command `buddy look`: what Buddy looks like on this device, in every view that was not asked for anything
//! else, in which form, and whether there are effects around it. What follows from the look is decided in `choice`.

use std::io;

use clap::{Args, ValueEnum};

use crate::base::stdio::say;
use crate::base::time;
use crate::companion::Facts;
use crate::companion::form::{FORMS, Form};
use crate::companion::identity::Buddy;
use crate::companion::progression::Progress;
use crate::companion::species::Species;
use crate::store::Store;

use super::choice::{DeviceLook, load};
use super::form::{Shown, drawn_with};

/// At most one of these.
// No doc comment for the command, because `main` has it.
#[derive(Args)]
#[group(multiple = false)]
pub struct Request {
    /// The pet of your own in this folder of `pets/` in the data directory.
    #[arg(long, value_name = "ID")]
    pet: Option<String>,
    /// This species, whichever hatched.
    #[arg(long, value_enum)]
    species: Option<Species>,
    /// The species of the hatched Buddy, also beside a pet of your own.
    #[arg(long)]
    hatched: bool,
    /// No choice, as before the first `buddy look`: the only pet of your own, else the species of the hatched Buddy.
    #[arg(long)]
    reset: bool,
    /// Whether there are effects around the pet, whichever that is. They grow with the form. `buddy watch` and the
    /// desktop pet draw them. The look stays as it is, and `--reset` changes nothing about them.
    #[arg(long, value_enum)]
    effects: Option<OnOff>,
    /// A form that your Buddy has evolved to, by its key, such as `evolved`, whichever pet is drawn. `latest` is the
    /// one that it has, as without a choice. The look and `--reset` change nothing about it.
    // Checked later, because a key that no form has is no usage error, as for `buddy evolve`.
    #[arg(long, value_name = "KEY")]
    form: Option<String>,
}

/// In place of a key: no choice. So no form may have it.
const LATEST: &str = "latest";

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum OnOff {
    On,
    Off,
}

impl Request {
    fn wanted(&self) -> Option<DeviceLook> {
        let pet = self.pet.clone().map(|id| DeviceLook::Pet { id });
        let species = self.species.map(|species| DeviceLook::Species { species });
        pet.or(species)
            .or_else(|| self.hatched.then_some(DeviceLook::Hatched))
    }
}

pub fn run(request: &Request) -> io::Result<()> {
    let store = Store::open()?;
    if store.is_away() {
        // Says which link leads nowhere, before a pet seems to be missing.
        store.look()?;
    }
    if let Some(look) = request.wanted() {
        return choose(&store, &look);
    }
    if request.reset {
        store
            .forget_look()
            .map_err(|e| not_replaced("look.json", &e))?;
        return say(&format!("{} {FOLLOW}", describe(None)));
    }
    if let Some(effects) = request.effects {
        let are_on = effects == OnOff::On;
        Shown::keep_effects(&store, are_on).map_err(|e| not_replaced("form.json", &e))?;
        return say(&format!("{} {ALL_FOLLOW}", describe_effects(are_on)));
    }
    if let Some(key) = &request.form {
        let form = (key != LATEST).then(|| form(&store, key)).transpose()?;
        Shown::keep_form(&store, form).map_err(|e| not_replaced("form.json", &e))?;
        return say(&format!("{} {ALL_FOLLOW}", describe_form(form)));
    }
    let look = DeviceLook::of(&store).map_err(|why| {
        io::Error::other(format!(
            "{why}. Choose again, or forget it with `buddy look --reset`"
        ))
    })?;
    say(&describe(look.as_ref()))?;
    if let Some(DeviceLook::Pet { id }) = &look {
        let mut reader = store.reader();
        reader.poll();
        match load(Some(&store), id, drawn_with(&store, reader.logs())) {
            Ok((_, None)) => {}
            Ok((_, Some(why))) => say(&format!("Its main sheet stands in: {why}."))?,
            // It could be read when it was chosen, but may be gone since.
            Err(why) => say(&format!("A species stands in for it: {why}."))?,
        }
    }
    // Only what was chosen. `buddy status` tells of a damaged file.
    let shown = Shown::of(&store).unwrap_or_default();
    if shown.chosen.is_some() {
        say(&describe_form(shown.chosen))?;
    }
    if !shown.has_effects {
        say(describe_effects(false))?;
    }
    Ok(())
}

/// The form with this key, if the Buddy has evolved to it and its level is there.
fn form(store: &Store, key: &str) -> io::Result<&'static Form> {
    let stays = "The form on this device stays as it was";
    let Some(form) = Form::from_key(key) else {
        let keys = FORMS.each_ref().map(|form| form.key).join(", ");
        return Err(io::Error::other(format!(
            "no form has this key. There are {keys}, and {LATEST} for the one that the Buddy has. {stays}"
        )));
    };
    let mut reader = store.reader();
    reader.poll();
    let buddy = Buddy::find(reader.logs());
    let evolution = Facts::of(buddy.as_ref(), &Progress::fold(reader.logs())).evolution;
    let (title, level) = (form.title, form.level);
    let why = if !evolution.has_reached(form) {
        format!("{title} needs level {level}")
    } else if evolution.has_evolved_to(form) {
        return Ok(form);
    } else if buddy.is_none() {
        "there is no Buddy yet, hatch one with `buddy hatch [NAME]`".into()
    } else {
        format!(
            "{title} is ready, but the Buddy has not evolved to it yet. Do that with `buddy evolve`"
        )
    };
    // What is missing could only have made more possible.
    let gap = reader.gaps().first();
    let gap = gap.map_or_else(String::new, |gap| format!(". Not all could be read: {gap}"));
    Err(io::Error::other(format!("{why}{gap}. {stays}")))
}

/// Sets the look of this device and says so.
pub(super) fn choose(store: &Store, look: &DeviceLook) -> io::Result<()> {
    // A choice that cannot be drawn is most likely a typo. The one before stays. The main sheet decides, because it
    // stands in for every other.
    if let DeviceLook::Pet { id } = look {
        load(Some(store), id, &FORMS[0]).map_err(|why| {
            io::Error::other(format!("{why}. The look of this device stays as it was"))
        })?;
    }
    let file = look.file(time::now())?;
    store
        .set_look(&file)
        .map_err(|e| not_replaced("look.json", &e))?;
    say(&format!("{} {FOLLOW}", describe(Some(look))))
}

/// Most likely there is a folder with that name, which the system calls only a directory.
fn not_replaced(name: &str, e: &io::Error) -> io::Error {
    io::Error::other(format!("cannot replace {name}: {e}"))
}

const FOLLOW: &str = "Open views follow, except those with a pet or species of their own.";

/// The form and the effects hold for whatever is drawn.
const ALL_FOLLOW: &str = "Every open view follows.";

fn describe_form(chosen: Option<&Form>) -> String {
    match chosen {
        Some(form) => format!("This device shows the form {}.", form.title),
        None => "This device shows the form that the Buddy has.".into(),
    }
}

fn describe_effects(are_on: bool) -> &'static str {
    match are_on {
        true => "The effects around the pet are on.",
        false => "The effects around the pet are off on this device.",
    }
}

fn describe(look: Option<&DeviceLook>) -> String {
    let what = match look {
        Some(DeviceLook::Pet { id }) => format!("your own pet {id}"),
        Some(DeviceLook::Species { species }) => format!("the {}", species.key()),
        Some(DeviceLook::Hatched) => "its own species".into(),
        None => {
            return "No look is chosen on this device. Buddy looks like your own pet if there is exactly one, \
                    else like its own species."
                .into();
        }
    };
    format!("Buddy looks like {what} on this device.")
}
