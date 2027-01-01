//! What moves in the stream, and what the reader has of it: a species, or a pet of the user's own.

use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};

use crate::appearance::art;
use crate::appearance::choice::Drawn;
use crate::appearance::mood::Mood;
use crate::appearance::pet::{Pet, Play};
use crate::companion::form::{self, ArtForm, Color};
use crate::companion::species::Species;
use crate::view::beach;

use super::message::{Message, rgba};

/// What moves, and what the reader has of it.
pub(super) enum Figure {
    Species {
        /// The pixels that were sent last.
        pixels: Option<Vec<Option<[u8; 3]>>>,
        /// What was sent at rest.
        still: Option<(Species, ArtForm)>,
    },
    Pet(Box<Player>),
}

impl Figure {
    /// A species of which the reader has nothing yet.
    pub(super) const NEW: Self = Self::Species {
        pixels: None,
        still: None,
    };

    /// That of the effects around it.
    pub(super) fn color(&self, drawn: Drawn) -> Color {
        match (self, drawn) {
            (Self::Pet(player), _) => player.color,
            (Self::Species { .. }, Drawn::Species(species)) => form::color(species),
            // Never, as in `still`.
            (Self::Species { .. }, Drawn::Own(_)) => form::color(Species::default()),
        }
    }

    /// The pet at rest, unless the reader has it.
    pub(super) fn still(&mut self, drawn: Drawn, form: ArtForm) -> Option<Message> {
        let (size, pixels) = match (self, drawn) {
            (Self::Species { still, .. }, Drawn::Species(species)) => {
                if still.replace((species, form)) == Some((species, form)) {
                    return None;
                }
                (beach::PORTRAIT, rgba(&beach::still(art::of(species, form))))
            }
            // Never: the figure and the choice change together.
            (Self::Species { .. }, Drawn::Own(_)) => return None,
            (Self::Pet(player), _) => {
                let size = (player.pet.width, player.pet.height);
                (size, player.still.take()?)
            }
        };
        Some(Message::Still {
            width: size.0,
            height: size.1,
            pixels: STANDARD.encode(pixels),
        })
    }
}

/// Plays the pictures of a pet and remembers what the reader has.
pub(super) struct Player {
    pet: Pet,
    color: Color,
    play: Play,
    shown: Option<usize>,
    sent: Vec<bool>,
    /// The pet at rest, until it is sent.
    still: Option<Vec<u8>>,
}

impl Player {
    pub(super) fn new(mut pet: Pet) -> Self {
        pet.add_naps();
        Self {
            play: Play::default(),
            shown: None,
            sent: vec![false; pet.pictures.len()],
            still: Some(pet.at_rest().to_vec()),
            color: pet.color(),
            pet,
        }
    }

    /// What to send now.
    pub(super) fn messages(&mut self, mood: Mood, now: Duration) -> Vec<Message> {
        let picture = self.play.picture(&self.pet, mood, now);
        if self.shown == Some(picture) {
            return Vec::new();
        }
        self.shown = Some(picture);
        let mut messages = Vec::new();
        if !self.sent[picture] {
            self.sent[picture] = true;
            // The reader keeps it from now on.
            let pixels = std::mem::take(&mut self.pet.pictures[picture]);
            messages.push(Message::Picture {
                id: picture,
                width: self.pet.width,
                height: self.pet.height,
                pixels: STANDARD.encode(pixels),
            });
        }
        messages.push(Message::Show { picture });
        messages
    }
}
