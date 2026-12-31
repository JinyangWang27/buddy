//! Which pet is drawn, decided once for every view, and how a command says it.

use std::io;

use serde::{Deserialize, Serialize};

use crate::base::text::clean;
use crate::companion::Facts;
use crate::companion::form::Form;
use crate::companion::species::Species;
use crate::store::Store;

use super::pet::Pet;
use super::sheet::{self, Manifest, ReadFile};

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
    /// One line that says why no pet of the user's own is drawn, although there is or was asked for one, or why the one
    /// that is drawn has its main sheet and not that of its form.
    pub why: Option<String>,
    /// Whether `why` is about a pet or a look that the user asked for and that is not drawn.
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
    fn of_pet(store: Option<&Store>, id: &str, form: &Form) -> Self {
        load(store, id, form).map_or_else(Self::missed, |loaded| Self::loaded(id, loaded))
    }

    fn loaded(id: &str, (pet, why): (Pet, Option<String>)) -> Self {
        Self {
            own: Some(id.into()),
            pet: Some(pet),
            why,
            ..Self::default()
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
/// and with none or several a species. A pet comes with the sheet for `form`, the one that is drawn.
pub fn choose(
    store: Option<&Store>,
    pet: Option<&str>,
    species: Option<Species>,
    form: &Form,
) -> Choice {
    let look = store.map_or(Ok(None), DeviceLook::of);
    decide(store, pet, species, look, form)
}

fn decide(
    store: Option<&Store>,
    pet: Option<&str>,
    species: Option<Species>,
    look: Result<Option<DeviceLook>, String>,
    form: &Form,
) -> Choice {
    let of_device = match &look {
        Ok(Some(DeviceLook::Species { species })) => Some(*species),
        _ => None,
    };
    let choice = match (pet, species, look) {
        (Some(id), ..) => Choice::of_pet(store, id, form),
        (None, Some(_), _) => Choice::default(),
        (None, None, Ok(Some(DeviceLook::Pet { id }))) => Choice::of_pet(store, &id, form),
        (None, None, Ok(Some(_))) => Choice::default(),
        (None, None, Ok(None)) => only_pet(store, form),
        (None, None, Err(why)) => Choice::missed(why),
    };
    Choice {
        species: species.or(of_device),
        ..choice
    }
}

/// The only pet in the data directory that can be read.
fn only_pet(store: Option<&Store>, form: &Form) -> Choice {
    let mut choice = Choice::default();
    for id in store.map(Store::pets).unwrap_or_default() {
        match load(store, &id, form) {
            Ok(_) if choice.own.is_some() => {
                let why = "no pet of your own shown: there are several, choose one with `buddy look --pet`";
                return Choice {
                    why: Some(why.into()),
                    ..Choice::default()
                };
            }
            Ok(loaded) => choice = Choice::loaded(&id, loaded),
            Err(why) if choice.own.is_none() => choice.why = choice.why.or(Some(why)),
            Err(_) => {}
        }
    }
    choice
}

/// What one view was asked for. It tells the view what to draw, also when the look of this device or the form changes.
#[derive(Default)]
pub struct Wish {
    pet: Option<String>,
    species: Option<Species>,
    /// What the last choice found in the file with the look of this device. `None` before the first one, and an
    /// error if the file could not be read.
    seen: Option<Result<Option<Vec<u8>>, String>>,
    /// Nothing the look says can change what is drawn.
    is_settled: bool,
    /// The form of the last choice.
    form: Option<&'static Form>,
    own: Option<OwnSheet>,
}

/// Which sheet of the user's own pet is drawn.
struct OwnSheet {
    id: String,
    /// The file that the form asked for.
    asked: String,
    /// That one could not be drawn, so it is the main one.
    is_main_instead: bool,
}

impl Wish {
    pub fn new(pet: Option<&str>, species: Option<Species>) -> Self {
        Self {
            pet: pet.map(Into::into),
            species,
            ..Self::default()
        }
    }

    /// What to draw from now on in this form, or `None` if that is what it was. The first time there is always
    /// something. It reads one small file, and another one if the form changed. It reads a sheet only if the look
    /// changed or the form has another one.
    pub fn look(&mut self, store: Option<&Store>, form: &'static Form) -> Option<Choice> {
        let is_new_look = !self.is_settled && self.sees_new_look(store);
        if !is_new_look {
            if self.form == Some(form) {
                return None;
            }
            let is_same = match &self.own {
                // A species has no sheets, and a pet that could not be drawn cannot be in any form.
                None => true,
                Some(own) => {
                    // Without its `pet.json`, it stays as it is, and the next look tries again.
                    let (sheet, of) = sheet_for(store, &own.id, form)?;
                    sheet == own.asked || own.is_main_instead && of.is_none()
                }
            };
            if is_same {
                self.form = Some(form);
                return None;
            }
        }
        self.form = Some(form);
        let look = match self.seen.clone() {
            Some(Err(why)) => Err(io::Error::other(why)),
            seen => Ok(seen.and_then(Result::ok).flatten()),
        };
        let look = store.map_or(Ok(None), |store| DeviceLook::parse(store, look));
        // A new form is no reason for another pet, also if one has been added meanwhile.
        let shown = self.own.take().filter(|_| !is_new_look);
        let pet = shown.map(|own| own.id).or_else(|| self.pet.clone());
        let choice = decide(store, pet.as_deref(), self.species, look, form);
        self.is_settled = self.species.is_some() || self.pet.is_some() && choice.own.is_some();
        self.own = choice.own.clone().map(|id| OwnSheet {
            // If nobody can tell just now, any other form reads the pet again.
            asked: sheet_for(store, &id, form).unwrap_or_default().0,
            is_main_instead: choice.why.is_some(),
            id,
        });
        Some(choice)
    }

    /// Remembers what the look of this device says now, if that is news.
    fn sees_new_look(&mut self, store: Option<&Store>) -> bool {
        let file = store.map_or(Ok(None), Store::look);
        match (&file, &self.seen) {
            (Ok(file), Some(Ok(seen))) if file == seen => false,
            // It may be back soon, for example on a disk that is away.
            (Err(_), Some(_)) => false,
            _ => {
                self.seen = Some(file.map_err(|e| e.to_string()));
                true
            }
        }
    }
}

/// The file with the sheet that a pet has for this form, and the form it was made for, unless it is the main one.
/// `None` if its `pet.json` cannot be read.
fn sheet_for(
    store: Option<&Store>,
    id: &str,
    form: &Form,
) -> Option<(String, Option<&'static Form>)> {
    let manifest = Manifest::read(reader(store, id)).ok()?;
    Some(manifest.sheet(form))
}

/// Reads the files of a pet.
fn reader(store: Option<&Store>, id: &str) -> impl ReadFile {
    move |name: &str, longest: u64| match store {
        Some(store) => store.pet_file(id, name, longest),
        None => Err("is missing".into()),
    }
}

/// A pet from the data directory as it is drawn in this form, or one line that says why the species appears instead.
/// With the pet comes a line if it has its main sheet because that of the form cannot be drawn.
pub(super) fn load(
    store: Option<&Store>,
    id: &str,
    form: &Form,
) -> Result<(Pet, Option<String>), String> {
    if !sheet::is_id(id) {
        return Err("pet not shown: an ID has only letters, digits, - and _, at most 64".into());
    }
    match sheet::load(reader(store, id), form) {
        Ok((pet, why)) => Ok((pet, why.map(|why| format!("sheet of pet {id} {why}")))),
        Err(why) => Err(format!("pet {id} not shown: {why}")),
    }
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
    use crate::companion::form::FORMS;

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
        assert_eq!(wish.look(store, &FORMS[0]).unwrap().species, None);
        assert_eq!(
            explicit.look(store, &FORMS[0]).unwrap().species,
            Some(Species::Ember)
        );
        assert!(lost.look(store, &FORMS[0]).unwrap().is_asked);
        assert!(wish.look(store, &FORMS[0]).is_none());

        set(r#"{"kind":"species","species":"dragon"}"#);
        assert_eq!(
            wish.look(store, &FORMS[0]).unwrap().species,
            Some(Species::Dragon)
        );
        let choice = lost.look(store, &FORMS[0]).unwrap();
        assert_eq!(choice.species, Some(Species::Dragon));
        assert!(choice.why.unwrap().starts_with("pet lost not shown"));
        assert!(wish.look(store, &FORMS[0]).is_none() && lost.look(store, &FORMS[0]).is_none());

        // It cannot be read for a while, and is then as it was.
        let (file, away) = (dir.path().join("home/look.json"), dir.path().join("away"));
        fs::rename(&file, &away).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(wish.look(store, &FORMS[0]).is_none());
        // A view that opens meanwhile says so, and follows once it is back.
        let mut late = Wish::new(None, None);
        let choice = late.look(store, &FORMS[0]).unwrap();
        let why = "look.json not used: it is a link or no file";
        assert_eq!(choice.why.unwrap(), why);
        fs::remove_dir(&file).unwrap();
        fs::rename(&away, &file).unwrap();
        assert!(wish.look(store, &FORMS[0]).is_none());
        assert_eq!(
            late.look(store, &FORMS[0]).unwrap().species,
            Some(Species::Dragon)
        );

        for unknown in [
            "",
            "{",
            r#"{"kind":"species","species":"unicorn"}"#,
            r#"{"kind":"hat"}"#,
            r#"{"kind":"pet","id":"../mine"}"#,
        ] {
            set(unknown);
            let choice = wish.look(store, &FORMS[0]).unwrap();
            assert!(choice.is_asked && choice.species.is_none(), "{unknown}");
            let why = choice.why.unwrap();
            assert!(
                why.starts_with("look.json not used: it is damaged, or"),
                "{why}"
            );
        }
        here.forget_look().unwrap();
        let choice = wish.look(store, &FORMS[0]).unwrap();
        assert!(choice.why.is_none() && !choice.is_asked);
        assert!(explicit.look(store, &FORMS[0]).is_none());
    }

    #[test]
    fn a_new_form_reads_a_pet_again_only_for_another_sheet_and_waits_for_a_pet_json_that_is_away() {
        let dir = tempdir().unwrap();
        let here = Store::at(dir.path().join("home"));
        let store = Some(&here);
        let manifest = br#"{"spritesheetPath":"main.png","forms":{"evolved":"evolved.png"}}"#;
        // Without its main sheet, it is drawn in no form, also in one with a good sheet.
        let files = [
            ("main.png", vec![0]),
            ("evolved.png", good_sheet()),
            ("pet.json", manifest.to_vec()),
        ];
        here.put_pet("mine", &files).unwrap();
        let [hatchling, evolved, awakened, ..] = &FORMS;
        let mut wish = Wish::new(Some("mine"), None);
        let choice = wish.look(store, hatchling).unwrap();
        assert!(choice.own.is_none() && choice.is_asked);
        assert!(wish.look(store, evolved).is_none());
        assert!(choose(store, Some("mine"), None, evolved).own.is_none());

        here.put_pet("mine", &[("main.png", good_sheet())]).unwrap();
        let mut wish = Wish::new(Some("mine"), None);
        assert!(wish.look(store, evolved).unwrap().why.is_none());
        // The next form has the same one.
        assert!(wish.look(store, awakened).is_none());
        let (file, away) = (
            here.pet_folder("mine").join("pet.json"),
            dir.path().join("away"),
        );
        fs::rename(&file, &away).unwrap();
        for _ in 0..2 {
            assert!(wish.look(store, hatchling).is_none());
        }
        fs::rename(&away, &file).unwrap();
        assert!(wish.look(store, hatchling).unwrap().pet.is_some());
        assert!(wish.look(store, hatchling).is_none());

        // The only pet stays when the form changes, also if there is another one by then.
        let mut open = Wish::new(None, None);
        assert_eq!(
            open.look(store, hatchling).unwrap().own.as_deref(),
            Some("mine")
        );
        let other = br#"{"spritesheetPath":"main.png"}"#.to_vec();
        here.put_pet("other", &[("main.png", good_sheet()), ("pet.json", other)])
            .unwrap();
        assert_eq!(
            open.look(store, evolved).unwrap().own.as_deref(),
            Some("mine")
        );

        // The main sheet stands in for one that is broken. To a form that has the main one, that is no change.
        here.put_pet("mine", &[("evolved.png", vec![0])]).unwrap();
        let mut broken = Wish::new(Some("mine"), None);
        assert!(broken.look(store, evolved).unwrap().why.is_some());
        for form in [hatchling, evolved, awakened] {
            assert!(broken.look(store, form).is_none());
        }
    }

    fn good_sheet() -> Vec<u8> {
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 8 * 192, 9 * 208);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&sheet::tests::sheet(&[1; 9]))
            .unwrap();
        writer.finish().unwrap();
        file
    }
}
