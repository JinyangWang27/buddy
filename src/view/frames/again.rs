//! An evolution that the Buddy has had, for a program that plays it once more: the look before it and the look after it,
//! in the messages of the stream. It reads the logs once and writes nothing but the answer.

use std::io;

use base64::{Engine, engine::general_purpose::STANDARD};

use crate::appearance::art;
use crate::appearance::choice::{Choice, Drawn, choose};
use crate::appearance::form::Shown;
use crate::companion::Facts;
use crate::companion::form::{self, Color, Form, Milestone};
use crate::companion::identity::Buddy;
use crate::companion::progression::Progress;
use crate::companion::species::Species;
use crate::store::{Store, tell_gaps};
use crate::view::beach;

use super::message::{self, Message, Moment, frame, send};

/// Writes the evolution to the form with this key. The pet is the one that views draw by default. Which form was chosen
/// for this device plays no part, but whether there are effects does.
pub fn again(key: &str) -> io::Result<()> {
    let form = Form::from_key(key);
    let step = form.and_then(|form| Some((form, form.before()?, Milestone::of(form)?)));
    let Some((form, before, milestone)) = step else {
        return Err(io::Error::other("no evolution has this key"));
    };
    let store = Store::open()?;
    let mut reader = store.reader();
    reader.poll();
    tell_gaps("frames", reader.gaps());
    let buddy = Buddy::find(reader.logs());
    let facts = Facts::of(buddy.as_ref(), &Progress::fold(reader.logs()));
    let has = facts.evolution.form();
    if form.level > has.level {
        return Err(io::Error::other(format!(
            "{} cannot be played again: the Buddy is now {}",
            milestone.name, has.title
        )));
    }
    let has_effects = Shown::of(&store).unwrap_or_default().has_effects;
    let moment = Moment {
        milestone: milestone.name,
        bursts: has_effects,
    };
    let mut last = None;
    for (form, moment) in [(before, None), (form, Some(moment))] {
        let (picture, color) = at_rest(choose(&store, None, None, form), &facts, form);
        // Two forms can look the same.
        if last.as_ref() != Some(&picture) {
            send(&picture)?;
            last = Some(picture);
        }
        let effects = form.effects(color);
        let effects = if has_effects { effects } else { effects.off() };
        send(&message::form(form, &facts.evolution, &effects, moment))?;
    }
    Ok(())
}

/// The pet in this form, and the color of the effects around it.
fn at_rest(mut choice: Choice, facts: &Facts, form: &Form) -> (Message, Color) {
    if let Some(pet) = choice.pet.take() {
        let picture = Message::Picture {
            id: 0,
            width: pet.width,
            height: pet.height,
            pixels: STANDARD.encode(pet.at_rest()),
        };
        return (picture, pet.color());
    }
    let species = match choice.drawn(facts) {
        Drawn::Species(species) => species,
        // Never: such a choice comes with its pet.
        Drawn::Own(_) => Species::default(),
    };
    let still = beach::still(art::of(species, form.art));
    (frame(&still), form::color(species))
}
