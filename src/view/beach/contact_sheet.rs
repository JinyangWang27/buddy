//! One picture of every look in every pose, for a person to judge. `CONTRIBUTING.md` says how to make it.

use std::env;
use std::fs::File;

use clap::ValueEnum;

use crate::appearance::art::{self, tests::ART_FORMS};
use crate::appearance::mood::Mood;
use crate::companion::species::Species;

use super::{PORTRAIT, portrait};

/// Where to write it.
const PATH: &str = "BUDDY_CONTACT_SHEET";
const ENLARGED: usize = 8;
/// Around every picture.
const GAP: usize = 8;
/// The height of a line of labels.
const LABEL: usize = 14;
/// Each with a time at which it can be seen best: breathing in, with hardly any wind, and with the arm up.
const POSES: [(&str, Mood, f32); 4] = [
    ("awake", Mood::Idle, 39.5),
    ("eyes open", Mood::Idle, 16.7),
    ("waving", Mood::Waiting, 0.8),
    ("napping", Mood::Napping, 0.0),
];
const BACKGROUNDS: [[u8; 3]; 2] = [[244, 244, 246], [28, 30, 38]];

struct Sheet {
    width: usize,
    pixels: Vec<[u8; 3]>,
}

impl Sheet {
    fn fill(&mut self, (left, top): (usize, usize), (w, h): (usize, usize), color: [u8; 3]) {
        for y in top..top + h {
            self.pixels[y * self.width + left..][..w].fill(color);
        }
    }

    fn write(&mut self, text: &str, (left, top): (usize, usize), color: [u8; 3]) {
        for (i, letter) in text.chars().enumerate() {
            for (y, row) in rows(letter).iter().enumerate() {
                for x in (0..3).filter(|x| row >> (2 - x) & 1 == 1) {
                    self.fill((left + (i * 4 + x) * 2, top + y * 2), (2, 2), color);
                }
            }
        }
    }

    fn draw(&mut self, picture: &[Option<[u8; 3]>], (left, top): (usize, usize), scale: usize) {
        for (i, color) in picture.iter().enumerate() {
            if let Some(color) = color {
                let at = (left + i % PORTRAIT.0 * scale, top + i / PORTRAIT.0 * scale);
                self.fill(at, (scale, scale), *color);
            }
        }
    }
}

/// The letters of the labels, three dots wide.
fn rows(letter: char) -> [u8; 5] {
    match letter.to_ascii_lowercase() {
        'a' => [2, 5, 7, 5, 5],
        'b' => [6, 5, 6, 5, 6],
        'c' => [3, 4, 4, 4, 3],
        'd' => [6, 5, 5, 5, 6],
        'e' => [7, 4, 6, 4, 7],
        'f' => [7, 4, 6, 4, 4],
        'g' => [3, 4, 5, 5, 3],
        'i' => [7, 2, 2, 2, 7],
        'k' => [5, 5, 6, 5, 5],
        'l' => [4, 4, 4, 4, 7],
        'm' => [5, 7, 7, 5, 5],
        'n' => [6, 5, 5, 5, 5],
        'o' => [2, 5, 5, 5, 2],
        'p' => [6, 5, 6, 4, 4],
        'r' => [6, 5, 6, 5, 5],
        's' => [3, 4, 2, 1, 6],
        't' => [7, 2, 2, 2, 2],
        'u' => [5, 5, 5, 5, 7],
        'v' => [5, 5, 5, 5, 2],
        'w' => [5, 5, 7, 7, 5],
        'y' => [5, 5, 2, 2, 2],
        _ => [0; 5],
    }
}

#[test]
#[ignore = "it only writes a picture, to the path in BUDDY_CONTACT_SHEET"]
fn contact_sheet() {
    let path = env::var_os(PATH).expect(PATH);
    let (wide, high) = PORTRAIT;
    let (cell, line) = (wide * ENLARGED + GAP, high * ENLARGED + LABEL + GAP);
    let species = Species::value_variants();
    // The pictures at their real size stand in rows of one form at the right end.
    let real = GAP + cell * ART_FORMS.len() * POSES.len();
    let width = real + (wide + GAP) * POSES.len();
    let height = line * species.len();
    let mut sheet = Sheet {
        width,
        pixels: Vec::new(),
    };
    for (panel, background) in BACKGROUNDS.into_iter().enumerate() {
        sheet
            .pixels
            .resize(width * height * (panel + 1), background);
        let ink = background.map(|v| if v > 128 { 90 } else { 170 });
        for (row, &species) in species.iter().enumerate() {
            let top = panel * height + row * line;
            for (column, form) in ART_FORMS.into_iter().enumerate() {
                for (pose, (name, mood, t)) in POSES.into_iter().enumerate() {
                    let picture = portrait(t, art::of(species, form), mood);
                    let left = GAP + (column * POSES.len() + pose) * cell;
                    let label = match pose {
                        0 => format!("{} {form:?}", species.key()),
                        _ => name.into(),
                    };
                    sheet.write(&label, (left, top + 2), ink);
                    sheet.draw(&picture, (left, top + LABEL), ENLARGED);
                    let at = (
                        real + pose * (wide + GAP),
                        top + LABEL + column * (high + GAP),
                    );
                    sheet.draw(&picture, at, 1);
                }
            }
        }
    }
    let (width, height) = (width as u32, sheet.pixels.len() / width);
    let mut encoder = png::Encoder::new(File::create(path).unwrap(), width, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer
        .write_image_data(sheet.pixels.as_flattened())
        .unwrap();
    writer.finish().unwrap();
}
