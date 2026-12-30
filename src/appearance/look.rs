//! The command `buddy look`: what Buddy looks like on this device, in every view that was not asked for anything
//! else. What follows from it is decided in `choice`.

use std::io;

use clap::Args;

use crate::base::stdio::say;
use crate::base::time;
use crate::companion::species::Species;
use crate::store::Store;

use super::choice::{DeviceLook, load};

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
        store.forget_look().map_err(not_replaced)?;
        return say(&format!("{} {FOLLOW}", describe(None)));
    }
    let look = DeviceLook::of(&store).map_err(|why| {
        io::Error::other(format!(
            "{why}. Choose again, or forget it with `buddy look --reset`"
        ))
    })?;
    say(&describe(look.as_ref()))?;
    // It could be read when it was chosen, but may be gone since.
    if let Some(DeviceLook::Pet { id }) = &look
        && let Err(why) = load(Some(&store), id)
    {
        say(&format!("A species stands in for it: {why}."))?;
    }
    Ok(())
}

/// Sets the look of this device and says so.
pub(super) fn choose(store: &Store, look: &DeviceLook) -> io::Result<()> {
    // A choice that cannot be drawn is most likely a typo. The one before stays.
    if let DeviceLook::Pet { id } = look {
        load(Some(store), id).map_err(|why| {
            io::Error::other(format!("{why}. The look of this device stays as it was"))
        })?;
    }
    let file = look.file(time::now())?;
    store.set_look(&file).map_err(not_replaced)?;
    say(&format!("{} {FOLLOW}", describe(Some(look))))
}

/// Most likely there is a folder with that name, which the system calls only a directory.
fn not_replaced(e: io::Error) -> io::Error {
    io::Error::other(format!("cannot replace look.json: {e}"))
}

const FOLLOW: &str = "Open views follow, except those with a pet or species of their own.";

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
