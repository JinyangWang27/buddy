//! Which pet is drawn, decided once for every view, and how a command says it.

use std::io;

use serde::{Deserialize, Serialize};

use crate::base::text::clean;
use crate::companion::Facts;
use crate::companion::species::Species;
use crate::store::Store;

use super::pet::Pet;
use super::sheet;

/// What Buddy looks like on this device in every view that was not asked for anything else. `buddy look` sets it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeviceLook {
    /// A pet of the user's own.
    Pet {
        id: String,
    },
    Species {
        species: Species,
    },
    /// The species of the hatched Buddy, also beside a pet of the user's own.
    Hatched,
}

impl DeviceLook {
    /// What to keep in the file. With the time, each choice changes it, also the same one again. So an open view
    /// reads a pet anew that was repaired or repainted.
    pub(super) fn file(&self, now: u64) -> io::Result<Vec<u8>> {
        #[derive(Serialize)]
        struct Chosen<'a> {
            #[serde(flatten)]
            look: &'a DeviceLook,
            at: u64,
        }
        Ok(serde_json::to_vec(&Chosen {
            look: self,
            at: now,
        })?)
    }

    /// `None` if the user has set none. Fails with one line that says why it cannot be told.
    pub fn of(store: &Store) -> Result<Option<Self>, String> {
        Self::parse(store, store.look())
    }

    fn parse(store: &Store, file: io::Result<Option<Vec<u8>>>) -> Result<Option<Self>, String> {
        let not_used = |why: &str| format!("look.json not used: {why}");
        let text = match file {
            Ok(Some(text)) => text,
            Ok(None) => return Ok(None),
            // The whole data directory is out of reach then, and one line about that is enough.
            Err(_) if store.is_away() => return Ok(None),
            Err(e) => return Err(not_used(&e.to_string())),
        };
        // An ID is printed, so nothing but an ID gets in.
        let is_sound = |look: &Self| !matches!(look, Self::Pet { id } if !sheet::is_id(id));
        let look = serde_json::from_slice(&text).ok().filter(is_sound);
        look.map(Some)
            .ok_or_else(|| not_used("it is damaged, or a newer version of Buddy wrote it"))
    }
}

/// What is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drawn<'a> {
    /// The user's own pet with this ID.
    Own(&'a str),
    Species(Species),
}

/// What was chosen to be drawn. `drawn` says what follows from it.
#[derive(Default)]
pub struct Choice {
    /// The ID of the user's own pet, or `None` for a species. It stays when a view has taken `pet`.
    own: Option<String>,
    /// The pet with that ID, for a view to take.
    pub pet: Option<Pet>,
    /// The species somebody asked for. Without one it is that of the hatched Buddy.
    species: Option<Species>,
    /// One line that says why no pet of the user's own is drawn, although there is or was asked for one.
    pub why: Option<String>,
    /// Whether `why` is about something the user asked for, and not only about what lies in the data directory.
    pub is_asked: bool,
}

impl Choice {
    /// The user's own pet, else the species somebody asked for, else that of the Buddy in the logs.
    pub fn drawn(&self, facts: &Facts) -> Drawn<'_> {
        match &self.own {
            Some(id) => Drawn::Own(id),
            None => Drawn::Species(self.species.or(facts.species).unwrap_or_default()),
        }
    }

    /// How it is drawn, in words, if that is anything else than this species, which is one from the logs. `stand_in`
    /// is drawn where the user's own pet cannot be.
    pub fn instead_of(&self, species: &str, stand_in: Option<Species>) -> Option<String> {
        match &self.own {
            Some(id) => Some(own_text(id, stand_in)),
            None => self.other_species(species).map(look_text),
        }
    }

    /// The species that `buddy look` chose, if it is another one than this.
    fn other_species(&self, species: &str) -> Option<Species> {
        self.species.filter(|chosen| chosen.key() != species)
    }

    /// The pet with this ID. If it cannot be read, a species stands in for it, and never another pet.
    fn of_pet(store: Option<&Store>, id: &str) -> Self {
        match load(store, id) {
            Ok(pet) => Self {
                own: Some(id.into()),
                pet: Some(pet),
                ..Self::default()
            },
            Err(why) => Self::missed(why),
        }
    }

    /// Something the user asked for cannot be drawn.
    fn missed(why: String) -> Self {
        Self {
            why: Some(why),
            is_asked: true,
            ..Self::default()
        }
    }
}

/// `pet` and `species` are what the user asked this view for. A pet by its ID comes first, then a species. Without
/// either, the look of this device decides. Without one too, the only readable pet in the data directory is drawn,
/// and with none or several a species.
pub fn choose(store: Option<&Store>, pet: Option<&str>, species: Option<Species>) -> Choice {
    let look = store.map_or(Ok(None), DeviceLook::of);
    decide(store, pet, species, look)
}

fn decide(
    store: Option<&Store>,
    pet: Option<&str>,
    species: Option<Species>,
    look: Result<Option<DeviceLook>, String>,
) -> Choice {
    let of_device = match &look {
        Ok(Some(DeviceLook::Species { species })) => Some(*species),
        _ => None,
    };
    let choice = match (pet, species, look) {
        (Some(id), ..) => Choice::of_pet(store, id),
        (None, Some(_), _) => Choice::default(),
        (None, None, Ok(Some(DeviceLook::Pet { id }))) => Choice::of_pet(store, &id),
        (None, None, Ok(Some(_))) => Choice::default(),
        (None, None, Ok(None)) => only_pet(store),
        (None, None, Err(why)) => Choice::missed(why),
    };
    Choice {
        species: species.or(of_device),
        ..choice
    }
}

/// The only pet in the data directory that can be read.
fn only_pet(store: Option<&Store>) -> Choice {
    let mut choice = Choice::default();
    for id in store.map(Store::pets).unwrap_or_default() {
        match load(store, &id) {
            Ok(_) if choice.own.is_some() => {
                let why = "no pet of your own shown: there are several, choose one with `buddy look --pet`";
                return Choice {
                    why: Some(why.into()),
                    ..Choice::default()
                };
            }
            Ok(pet) => {
                choice = Choice {
                    own: Some(id),
                    pet: Some(pet),
                    ..Choice::default()
                }
            }
            Err(why) if choice.own.is_none() => choice.why = choice.why.or(Some(why)),
            Err(_) => {}
        }
    }
    choice
}

/// What one view was asked for. It tells the view what to draw, also when the look of this device changes.
#[derive(Default)]
pub struct Wish {
    pet: Option<String>,
    species: Option<Species>,
    /// What the last choice found in the file with the look of this device. `None` before the first one, and an
    /// error if the file could not be read.
    seen: Option<Result<Option<Vec<u8>>, ()>>,
    /// Nothing the look says can change what is drawn.
    is_settled: bool,
}

impl Wish {
    pub fn new(pet: Option<&str>, species: Option<Species>) -> Self {
        Self {
            pet: pet.map(Into::into),
            species,
            ..Self::default()
        }
    }

    /// What to draw from now on, or `None` if that is what it was. The first time there is always something. It
    /// reads one small file, and the pet only if that changed.
    pub fn look(&mut self, store: Option<&Store>) -> Option<Choice> {
        if self.is_settled {
            return None;
        }
        let file = store.map_or(Ok(None), Store::look);
        match (&file, &self.seen) {
            (Ok(file), Some(Ok(seen))) if file == seen => return None,
            // It may be back soon, for example on a disk that is away.
            (Err(_), Some(_)) => return None,
            _ => self.seen = Some(file.as_ref().map(Clone::clone).map_err(drop)),
        }
        let look = store.map_or(Ok(None), |store| DeviceLook::parse(store, file));
        let choice = decide(store, self.pet.as_deref(), self.species, look);
        self.is_settled = self.species.is_some() || self.pet.is_some() && choice.own.is_some();
        Some(choice)
    }
}

/// A pet from the data directory, or one line that says why the species appears instead.
pub(super) fn load(store: Option<&Store>, id: &str) -> Result<Pet, String> {
    if !sheet::is_id(id) {
        return Err("pet not shown: an ID has only letters, digits, - and _, at most 64".into());
    }
    let read = |name: &str, longest| match store {
        Some(store) => store.pet_file(id, name, longest),
        None => Err("is missing".into()),
    };
    sheet::load(read).map_err(|why| format!("pet {id} not shown: {why}"))
}

/// The name, with the species only if that is what the views draw. Beside a pet of the user's own, it would
/// seem to say what that is.
pub fn title(name: &str, species: &str, choice: &Choice) -> String {
    let name = clean(name);
    if choice.instead_of(species, None).is_some() {
        return name;
    }
    format!("{name} the {species}")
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

#[cfg(test)]
mod tests {
    use std::fs;

    use clap::ValueEnum;
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn a_look_reads_back_and_a_species_has_the_name_it_has_in_the_logs() {
        let store = Store::at("nowhere".into());
        let own = DeviceLook::Pet { id: "mine".into() };
        let species = Species::value_variants();
        let species = species
            .iter()
            .map(|&species| DeviceLook::Species { species });
        for look in species.chain([own, DeviceLook::Hatched]) {
            let text = look.file(7).unwrap();
            if let DeviceLook::Species { species } = &look {
                let key = species.key();
                let expected = format!(r#"{{"kind":"species","species":"{key}","at":7}}"#);
                assert_eq!(String::from_utf8(text.clone()).unwrap(), expected);
            }
            assert_eq!(DeviceLook::parse(&store, Ok(Some(text))), Ok(Some(look)));
        }
    }

    #[test]
    fn what_is_drawn_stays_the_same_when_a_view_has_taken_the_pet() {
        let facts = Facts {
            species: Some(Species::Ember),
            ..Facts::default()
        };
        let mut own = Choice {
            own: Some("mine".into()),
            pet: Some(Pet::still(1, 1, vec![0; 4])),
            ..Choice::default()
        };
        for _ in 0..2 {
            assert_eq!(own.drawn(&facts), Drawn::Own("mine"));
            own.pet = None;
        }
        let mut choice = Choice::default();
        assert_eq!(choice.drawn(&facts), Drawn::Species(Species::Ember));
        assert_eq!(
            choice.drawn(&Facts::default()),
            Drawn::Species(Species::Sprout)
        );
        choice.species = Some(Species::Pebble);
        assert_eq!(choice.drawn(&facts), Drawn::Species(Species::Pebble));
    }

    #[test]
    fn a_view_is_told_once_of_each_change_and_keeps_what_it_has_while_nobody_can_tell() {
        let dir = tempdir().unwrap();
        let here = Store::at(dir.path().join("home"));
        let store = Some(&here);
        let set = |look: &str| here.set_look(look.as_bytes()).unwrap();
        let mut wish = Wish::new(None, None);
        let mut explicit = Wish::new(None, Some(Species::Ember));
        // A named pet that cannot be read leaves the species to the look.
        let mut lost = Wish::new(Some("lost"), None);
        assert_eq!(wish.look(store).unwrap().species, None);
        assert_eq!(explicit.look(store).unwrap().species, Some(Species::Ember));
        assert!(lost.look(store).unwrap().is_asked);
        assert!(wish.look(store).is_none());

        set(r#"{"kind":"species","species":"dragon"}"#);
        assert_eq!(wish.look(store).unwrap().species, Some(Species::Dragon));
        let choice = lost.look(store).unwrap();
        assert_eq!(choice.species, Some(Species::Dragon));
        assert!(choice.why.unwrap().starts_with("pet lost not shown"));
        assert!(wish.look(store).is_none() && lost.look(store).is_none());

        // It cannot be read for a while, and is then as it was.
        let (file, away) = (dir.path().join("home/look.json"), dir.path().join("away"));
        fs::rename(&file, &away).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(wish.look(store).is_none());
        // A view that opens meanwhile says so, and follows once it is back.
        let mut late = Wish::new(None, None);
        let choice = late.look(store).unwrap();
        let why = "look.json not used: it is a link or no file";
        assert_eq!(choice.why.unwrap(), why);
        fs::remove_dir(&file).unwrap();
        fs::rename(&away, &file).unwrap();
        assert!(wish.look(store).is_none());
        assert_eq!(late.look(store).unwrap().species, Some(Species::Dragon));

        for unknown in [
            "",
            "{",
            r#"{"kind":"species","species":"unicorn"}"#,
            r#"{"kind":"hat"}"#,
            r#"{"kind":"pet","id":"../mine"}"#,
        ] {
            set(unknown);
            let choice = wish.look(store).unwrap();
            assert!(choice.is_asked && choice.species.is_none(), "{unknown}");
            let why = choice.why.unwrap();
            assert!(
                why.starts_with("look.json not used: it is damaged, or"),
                "{why}"
            );
        }
        here.forget_look().unwrap();
        let choice = wish.look(store).unwrap();
        assert!(choice.why.is_none() && !choice.is_asked);
        assert!(explicit.look(store).is_none());
    }
}
