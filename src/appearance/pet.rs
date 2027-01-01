//! How a pet of the user's own plays: its pictures, and which one to show when. The caller supplies the time.

use std::time::Duration;

use crate::companion::form::Color;

use super::hue::color_of;
use super::mood::Mood;
use super::nap::{self, NAP_COLOR, NAP_SCALE};

#[derive(Debug)]
pub struct Pet {
    /// Size of every picture, in pixels.
    pub width: usize,
    pub height: usize,
    /// Red, green, blue and alpha of each pixel, row by row from the top. No two are equal.
    pub pictures: Vec<Vec<u8>>,
    /// The pictures of each mood in the order of `Mood::ALL`, as positions in `pictures`.
    pub(super) moods: [Vec<usize>; 5],
    /// The color that its `pet.json` names for the effects.
    pub(super) aura: Option<Color>,
}

impl Pet {
    /// One that never moves.
    #[cfg(test)]
    pub fn still(width: usize, height: usize, picture: Vec<u8>) -> Self {
        Self {
            width,
            height,
            pictures: vec![picture],
            moods: std::array::from_fn(|_| vec![0]),
            aura: None,
        }
    }

    /// Draws the "z"s into pictures of their own for a nap, for a reader that only shows pictures.
    pub fn add_naps(&mut self) {
        let still = self.pictures[self.moods[Mood::Napping as usize][0]].clone();
        let scale = (self.height / NAP_SCALE).max(1);
        let alpha: Vec<u8> = still.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        let room = nap::Room {
            left: 0,
            top: 0,
            right: self.width as i32,
            bottom: self.height as i32,
        };
        let place = nap::beside_head(&alpha, (self.width, self.height), scale, room);
        // Without a place there are none, and it only holds still.
        let Some(place) = place else { return };
        let [red, green, blue] = NAP_COLOR;
        let first = self.pictures.len();
        let ids = (0..nap::STEPS).map(|step| {
            let mut picture = still.clone();
            for (i, pixel) in picture.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = ((i % self.width) as i32, (i / self.width) as i32);
                if place.is_drawn(x, y, step) {
                    *pixel = [red, green, blue, 255];
                }
            }
            // With a single letter, all steps look the same.
            let known = self.pictures[first..].iter().position(|p| *p == picture);
            known.map_or_else(
                || {
                    self.pictures.push(picture);
                    self.pictures.len() - 1
                },
                |id| first + id,
            )
        });
        self.moods[Mood::Napping as usize] = ids.collect();
    }

    /// The pet at rest, for a picture that never moves.
    pub fn at_rest(&self) -> &[u8] {
        &self.pictures[self.moods[Mood::Idle as usize][0]]
    }

    /// The color of the effects around it: the one that was named, else its own.
    pub fn color(&self) -> Color {
        self.aura.unwrap_or_else(|| color_of(self.at_rest()))
    }

    /// The picture to show after a mood has lasted for some time, as its position in `pictures`.
    fn picture(&self, mood: Mood, elapsed: Duration) -> usize {
        let frames = &self.moods[mood as usize];
        let (step, rest) = mood.pace();
        let round = frames.len() as u64 * step + rest;
        let at = elapsed.as_millis() as u64 % round / step;
        frames.get(at as usize).copied().unwrap_or(frames[0])
    }
}

/// Plays a pet. Every mood starts with its first picture, also the one in which the pet is first seen, however
/// long it took to load.
#[derive(Default)]
pub struct Play {
    /// The mood and when it was first shown.
    begun: Option<(Mood, Duration)>,
}

impl Play {
    /// The picture to show now, as its position in `Pet::pictures`.
    pub fn picture(&mut self, pet: &Pet, mood: Mood, now: Duration) -> usize {
        let since = match self.begun {
            Some((begun, since)) if begun == mood => since,
            _ => now,
        };
        self.begun = Some((mood, since));
        pet.picture(mood, now.saturating_sub(since))
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::alpha::FAINTEST;
    use super::super::sheet::tests::{one_frame, pet, sheet};
    use super::*;

    /// Row and column of the frame shown at a time, read from its color.
    pub fn shown(pet: &Pet, mood: Mood, millis: u64) -> (u8, u8) {
        let picture = &pet.pictures[pet.picture(mood, Duration::from_millis(millis))];
        let pixel = picture.as_chunks::<4>().0.iter().find(|p| p[3] == 255);
        let [row, column, ..] = pixel.unwrap();
        (*row, *column)
    }

    #[test]
    fn every_mood_plays_the_filled_frames_of_its_row() {
        for rows in [9, 11, 17] {
            let mut counts = vec![8; rows];
            (counts[0], counts[6], counts[7], counts[8]) = (6, 1, 8, 3);
            let pet = pet(&sheet(&counts));
            for (mood, row, step, count) in [
                (Mood::Waiting, 6, 250, 1),
                (Mood::Working, 7, 250, 8),
                (Mood::Review, 8, 500, 3),
            ] {
                for i in 0..20 {
                    assert_eq!(shown(&pet, mood, i * step), (row, (i % count) as u8));
                    assert_eq!(shown(&pet, mood, i * step + step - 1).1, (i % count) as u8);
                }
            }
            // Idle plays once and then rests on its first frame.
            for (millis, column) in [(0, 0), (1250, 5), (1500, 0), (5499, 0), (5750, 1)] {
                assert_eq!(shown(&pet, Mood::Idle, millis), (0, column), "at {millis}");
            }
            assert_eq!(pet.pictures.len(), 6 + 1 + 8 + 3);
        }
    }

    #[test]
    fn the_first_look_and_every_new_mood_start_with_the_first_picture() {
        let pet = pet(&sheet(&[8; 9]));
        let mut play = Play::default();
        // The clock of a view has run for a while when its pet is loaded.
        for (mood, start) in [
            (Mood::Idle, 1300),
            (Mood::Working, 5000),
            (Mood::Idle, 9999),
        ] {
            for (later, column) in [(0, 0), (249, 0), (250, 1), (800, 3)] {
                let now = Duration::from_millis(start + later);
                let expected = pet.moods[mood as usize][column];
                assert_eq!(play.picture(&pet, mood, now), expected, "{mood:?} {later}");
            }
        }
    }

    #[test]
    fn a_nap_holds_the_first_idle_frame_whatever_the_other_rows_hold() {
        for counts in [vec![8; 9], vec![8; 17], [vec![3], vec![0; 8]].concat()] {
            let pet = pet(&sheet(&counts));
            for second in 0..20 {
                assert_eq!(shown(&pet, Mood::Napping, second * 1000), (0, 0));
            }
        }
    }

    #[test]
    fn naps_as_pictures_add_letters_at_the_head_and_change_nothing_else() {
        // One that fills its picture, and one with a wide margin around its head.
        let full = pet(&sheet(&[2; 9]));
        let dragon = pet(&one_frame(&nap::tests::dragon()));
        for (mut pet, count) in [(full, 1), (dragon, 2)] {
            let before = pet.pictures.clone();
            pet.add_naps();
            assert_eq!(pet.pictures[..before.len()], before);
            assert_eq!(pet.pictures.len(), before.len() + count);
            let at = |step| pet.picture(Mood::Napping, Duration::from_millis(step * nap::STEP));
            assert_eq!(at(0), at(nap::STEPS as u64));
            assert_eq!(at(0), at(1));
            assert_eq!(at(0) == at(2), count == 1);
            let still = before[0].as_chunks::<4>().0;
            for step in 0..nap::STEPS as u64 {
                let nap = pet.pictures[at(step)].as_chunks::<4>().0;
                let changed: Vec<_> = (0..nap.len()).filter(|&i| nap[i] != still[i]).collect();
                let [red, green, blue] = NAP_COLOR;
                assert!(!changed.is_empty());
                assert!(changed.iter().all(|&i| nap[i] == [red, green, blue, 255]));
                if count == 2 {
                    // The margin that was cut off is 8 columns and 10 rows.
                    let [left, top, right, _] = nap::tests::HEAD;
                    let (left, top, right) = (left - 8, top - 10, right - 8);
                    let lowest = changed.iter().map(|i| i / pet.width).max().unwrap();
                    let columns = || changed.iter().map(|i| i % pet.width);
                    let apart = if columns().min().unwrap() >= right {
                        columns().min().unwrap() - right
                    } else {
                        left - 1 - columns().max().unwrap()
                    };
                    assert_eq!(lowest, top);
                    assert!(apart <= pet.height / NAP_SCALE, "{apart}");
                }
            }
        }
    }

    #[test]
    fn a_translucent_pet_gets_its_letters_too() {
        for alpha in [FAINTEST, 127] {
            let mut sheet = sheet(&[1; 9]);
            for pixel in sheet.as_chunks_mut::<4>().0 {
                pixel[3] = pixel[3].min(alpha);
            }
            let mut pet = pet(&sheet);
            let still = pet.pictures[0].clone();
            pet.add_naps();
            let nap = &pet.pictures[pet.picture(Mood::Napping, Duration::ZERO)];
            assert_ne!(*nap, still, "alpha {alpha}");
        }
    }
}
