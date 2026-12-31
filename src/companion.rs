//! Who the Buddy is and how far it has come, from the event logs alone. How it looks is no matter of these modules.

pub mod evolution;
pub mod form;
pub mod identity;
pub mod journal;
pub mod progression;
pub mod species;

use evolution::Evolution;
use identity::Buddy;
use progression::Progress;
use species::Species;

/// What the logs say about the Buddy that matters for how it looks. Whoever wants to know its form or what is ready
/// asks here.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Facts {
    /// `None` before one has hatched. For one that this version does not know, see `Buddy::drawn_as`.
    pub species: Option<Species>,
    /// It decides the form, and with that the effects around the pet.
    pub evolution: Evolution,
}

impl Facts {
    pub fn of(buddy: Option<&Buddy>, progress: &Progress) -> Self {
        Self {
            species: buddy.map(Buddy::drawn_as),
            evolution: Evolution::of(buddy, progress.level),
        }
    }
}

impl Default for Facts {
    /// Those of empty logs.
    fn default() -> Self {
        Self::of(None, &Progress::default())
    }
}
