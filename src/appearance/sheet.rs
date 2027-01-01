//! The format of a pet of the user's own: a sprite sheet and the file that names it, cut into pictures, and the IDs of
//! pets.
//!
//! The sheet has the layout of Codex and ChatGPT pets, one row of frames for each action. A pet may have more of
//! them, for its forms. The caller supplies the files.

use std::io::{self, Cursor};
use std::ops::Range;

use image_webp::WebPDecoder;
use png::{ColorType, Decoder, Transformations};
use serde_json::value::to_raw_value;

use crate::companion::form::{Color, FORMS, Form};

use super::alpha::is_visible;
use super::fields::Fields;
use super::mood::Mood;
use super::pet::Pet;

/// Size of a frame in the sheet, in pixels.
const FRAME: (usize, usize) = (192, 208);
const COLUMNS: usize = 8;
/// Sheets exist with 9, 11 and 17 rows.
const ROWS: Range<usize> = 9..18;

/// Longest files that are read, in bytes. The largest sheet takes 21 MB as plain pixels.
const LONGEST_MANIFEST: u64 = 64 * 1024;
pub(super) const LONGEST_SHEET: u64 = 32 * 1024 * 1024;
const LONGEST_ID: usize = 64;

/// A frame with fewer visible pixels is empty. Image tools leave specks behind.
const SPECKS: usize = 64;

/// The file that names the sheets, and those of its fields that Buddy uses. It keeps all others.
const MANIFEST: &str = "pet.json";
const MAIN: &str = "spritesheetPath";
const FORM_SHEETS: &str = "forms";
const AURA: &str = "aura";

/// What reads a file of a pet: it gets a name inside the pet's folder and the most bytes to accept. The name may come
/// from the pet, so it must keep it from leading elsewhere.
pub(super) trait ReadFile: Fn(&str, u64) -> Result<Vec<u8>, String> {}

impl<F: Fn(&str, u64) -> Result<Vec<u8>, String>> ReadFile for F {}

/// What `pet.json` says.
pub(super) struct Manifest {
    /// The file with the sheet of every form that has none of its own.
    pub(super) main: String,
    fields: Fields,
}

impl Manifest {
    pub(super) fn read(read: impl ReadFile) -> Result<Self, String> {
        let text = read(MANIFEST, LONGEST_MANIFEST).map_err(|e| format!("{MANIFEST} {e}"))?;
        let fields: Option<Fields> = serde_json::from_slice(&text).ok();
        fields
            .and_then(|fields| {
                let main = text_in(&fields, MAIN)?;
                Some(Self { main, fields })
            })
            .ok_or_else(|| "pet.json does not name a spritesheetPath".into())
    }

    /// The sheets of the forms. Anything but an object holds none.
    fn forms(&self) -> Fields {
        let forms = self.fields.get(FORM_SHEETS);
        let forms = forms.and_then(|forms| serde_json::from_str(forms.get()).ok());
        forms.unwrap_or_default()
    }

    /// The file with the sheet to draw for this form, and the form that it was made for, unless it is the main one.
    pub(super) fn sheet(&self, drawn: &Form) -> (String, Option<&'static Form>) {
        let own = highest(drawn, |form| Some((self.sheet_of(form)?, Some(form))));
        own.unwrap_or_else(|| (self.main.clone(), None))
    }

    /// The file with the sheet of just this form. Everybody starts as the first one, so that has the main sheet. What
    /// is no text names no file, which shows when it is read.
    pub(super) fn sheet_of(&self, form: &Form) -> Option<String> {
        let forms = self.forms();
        let is_named = *form != FORMS[0] && forms.get(form.key).is_some();
        is_named.then(|| text_in(&forms, form.key).unwrap_or_default())
    }

    /// The files that a new sheet for this form may not replace, or a new main one without a form, and what each is.
    pub(super) fn in_use_beside(&self, form: Option<&Form>) -> Vec<(String, &'static str)> {
        let forms = self.forms();
        // What is said of the first form counts for nothing.
        let own = [Some(FORMS[0].key), form.map(|form| form.key)];
        let others = forms.iter().filter(|(key, _)| !own.contains(&Some(key)));
        let others = others.filter_map(|(_, name)| {
            let name = serde_json::from_str(name.get()).ok()?;
            Some((name, "the sheet for another form"))
        });
        let main = form.map(|_| (self.main.clone(), "the main sheet"));
        main.into_iter().chain(others).collect()
    }

    /// The color that the effects have in place of that of the pet. `None` if it is no color.
    fn aura(&self) -> Option<Color> {
        let text = text_in(&self.fields, AURA)?;
        let digits = text.strip_prefix('#')?;
        let is_color = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
        let color = is_color.then(|| u32::from_str_radix(digits, 16).ok())??;
        let [_, r, g, b] = color.to_be_bytes();
        Some([r, g, b])
    }

    /// Fails if it would be too long to be read again.
    fn file(fields: &Fields) -> io::Result<(String, Vec<u8>)> {
        let text = format!("{}\n", serde_json::to_string(fields)?);
        if text.len() as u64 > LONGEST_MANIFEST {
            return Err(io::Error::other("its pet.json would be too large"));
        }
        Ok((MANIFEST.into(), text.into()))
    }
}

fn text_in(fields: &Fields, name: &str) -> Option<String> {
    serde_json::from_str(fields.get(name)?.get()).ok()
}

/// What the highest form at or below this one has, of those that have any, such as a sheet of its own.
pub(super) fn highest<T>(drawn: &Form, of: impl Fn(&'static Form) -> Option<T>) -> Option<T> {
    let mut forms = FORMS.iter().rev().filter(|form| form.level <= drawn.level);
    forms.find_map(of)
}

/// Reads a pet as it is drawn in a form, or says in a few words why that is impossible. The main sheet is the pet, so
/// without that it is not drawn in any form. If the sheet of the form cannot be drawn, the main one takes its place,
/// and the text says why. No other sheet is read, and only the one to draw is kept.
pub(super) fn load(read: impl ReadFile, drawn: &Form) -> Result<(Pet, Option<String>), String> {
    let manifest = Manifest::read(&read)?;
    let pet = |name: &str| parse(&read_sheet(&read, name)?);
    let main = pet(&manifest.main)?;
    let (mut pet, why) = match manifest.sheet(drawn) {
        (_, None) => (main, None),
        (name, Some(form)) => match pet(&name) {
            Ok(pet) => (pet, None),
            Err(why) => {
                let why = format!("for the form {} not used: {why}", form.title);
                (main, Some(why))
            }
        },
    };
    pet.aura = manifest.aura();
    Ok((pet, why))
}

/// The file with the main sprite sheet of a pet, unchecked.
pub(super) fn find_sheet(read: impl ReadFile) -> Result<Vec<u8>, String> {
    let manifest = Manifest::read(&read)?;
    read_sheet(read, &manifest.main)
}

fn read_sheet(read: impl ReadFile, name: &str) -> Result<Vec<u8>, String> {
    read(name, LONGEST_SHEET).map_err(|e| format!("its sprite sheet {e}"))
}

/// The pet that a file with a sprite sheet shows.
pub(super) fn parse(sheet: &[u8]) -> Result<Pet, String> {
    Ok(cut(&decode(sheet)?)?)
}

/// The files that make a pet of a sheet that `parse` accepts, by their names. The one that names the other comes
/// last, so whoever writes them in this order never leaves a pet with half of a sheet. Of `before`, the pet that they
/// replace, the sheets of the forms and the color stay.
pub(super) fn files(
    sheet: Vec<u8>,
    before: Option<&Manifest>,
) -> io::Result<[(String, Vec<u8>); 2]> {
    let name = name_for("spritesheet", &sheet);
    let mut fields = Fields::default();
    fields.set(MAIN.into(), to_raw_value(&name)?);
    for kept in [FORM_SHEETS, AURA] {
        if let Some(value) = before.and_then(|before| before.fields.get(kept)) {
            fields.set(kept.into(), value.to_owned());
        }
    }
    Ok([(name, sheet), Manifest::file(&fields)?])
}

/// The same for a sheet that a pet gets for one of its forms. All else that its `pet.json` says stays.
pub(super) fn files_for_form(
    sheet: Vec<u8>,
    form: &Form,
    mut pet: Manifest,
) -> io::Result<[(String, Vec<u8>); 2]> {
    let name = name_for(form.key, &sheet);
    let mut forms = pet.forms();
    forms.set(form.key.into(), to_raw_value(&name)?);
    pet.fields.set(FORM_SHEETS.into(), to_raw_value(&forms)?);
    Ok([(name, sheet), Manifest::file(&pet.fields)?])
}

fn name_for(stem: &str, sheet: &[u8]) -> String {
    let format = if sheet.starts_with(PNG) {
        "png"
    } else {
        "webp"
    };
    format!("{stem}.{format}")
}

/// An ID becomes the name of a folder, so it cannot be a path.
pub fn is_id(id: &str) -> bool {
    let is_plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    (1..=LONGEST_ID).contains(&id.len()) && id.bytes().all(is_plain)
}

/// The ID that is closest to a name, such as that of a file. `None` if nothing in it can be part of one.
pub(super) fn id_from(name: &str) -> Option<String> {
    let is_other = |c: char| !c.is_ascii_alphanumeric() && c != '_';
    let words = name.split(is_other).filter(|word| !word.is_empty());
    let mut id = words.collect::<Vec<_>>().join("-");
    id.truncate(LONGEST_ID);
    // It may have been cut right behind a word.
    let id = id.trim_end_matches('-');
    (!id.is_empty()).then(|| id.into())
}

/// How every PNG file starts.
const PNG: &[u8] = b"\x89PNG";

const NOT_A_SHEET: &str = "its sprite sheet is damaged, or neither PNG nor WebP";
const OPAQUE: &str = "its sprite sheet has no transparent background";

/// The pixels of a sheet, whose size is checked before anything is unpacked.
fn decode(file: &[u8]) -> Result<Vec<u8>, String> {
    if file.starts_with(PNG) {
        let mut decoder = Decoder::new(Cursor::new(file));
        decoder
            .set_transformations(Transformations::normalize_to_color8() | Transformations::ALPHA);
        let mut reader = decoder.read_info().map_err(|_| NOT_A_SHEET)?;
        let (width, height) = reader.info().size();
        check_size(width, height)?;
        let mut pixels = vec![0; reader.output_buffer_size().ok_or(NOT_A_SHEET)?];
        let info = reader.next_frame(&mut pixels).map_err(|_| NOT_A_SHEET)?;
        return match info.color_type {
            ColorType::Rgba => Ok(pixels),
            ColorType::GrayscaleAlpha => {
                let pairs = pixels.as_chunks::<2>().0;
                Ok(pairs.iter().flat_map(|&[l, a]| [l, l, l, a]).collect())
            }
            _ => Err(NOT_A_SHEET.into()),
        };
    }
    let mut decoder = WebPDecoder::new(Cursor::new(file)).map_err(|_| NOT_A_SHEET)?;
    let (width, height) = decoder.dimensions();
    check_size(width, height)?;
    if decoder.is_animated() || decoder.is_lossy() {
        return Err("its sprite sheet is a lossy or animated WebP".into());
    }
    if !decoder.has_alpha() {
        return Err(OPAQUE.into());
    }
    let mut pixels = vec![0; decoder.output_buffer_size().ok_or(NOT_A_SHEET)?];
    decoder.read_image(&mut pixels).map_err(|_| NOT_A_SHEET)?;
    Ok(pixels)
}

fn check_size(width: u32, height: u32) -> Result<(), String> {
    let (width, height) = (width as usize, height as usize);
    let is_sheet = width == COLUMNS * FRAME.0
        && height.is_multiple_of(FRAME.1)
        && ROWS.contains(&(height / FRAME.1));
    is_sheet
        .then_some(())
        .ok_or_else(|| format!("its sprite sheet has the wrong size, {width} by {height} pixels"))
}

/// Cuts out the frames that are used. All lose the same empty margin, so the pet does not jump.
fn cut(sheet: &[u8]) -> Result<Pet, &'static str> {
    // A sheet without alpha is unpacked as opaque. Every frame would count as filled and show its
    // background.
    if sheet.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255) {
        return Err(OPAQUE);
    }
    let rows = Mood::ALL.map(|mood| filled(sheet, mood.row()));
    if rows[0] == 0 {
        return Err("its idle row is empty");
    }
    // A mood without frames of its own looks idle.
    let frames = Mood::ALL.map(|mood| match rows[mood as usize] {
        // It lies still. Who draws it adds the "z"s, at a size that suits the place.
        _ if mood == Mood::Napping => (mood.row(), 1),
        0 => (Mood::Idle.row(), rows[0]),
        count => (mood.row(), count),
    });
    let (mut left, mut right, mut top, mut bottom) = (FRAME.0, 0, FRAME.1, 0);
    for (row, count) in frames {
        for column in 0..count {
            for (x, y) in visible(sheet, row, column) {
                (left, right) = (left.min(x), right.max(x + 1));
                (top, bottom) = (top.min(y), bottom.max(y + 1));
            }
        }
    }
    let mut pictures: Vec<Vec<u8>> = Vec::new();
    let moods = frames.map(|(row, count)| {
        let frame = |column| {
            let line = |y| {
                let start = offset(row, column, left, y);
                &sheet[start..start + (right - left) * 4]
            };
            let picture = (top..bottom).flat_map(line).copied().collect();
            let known = pictures.iter().position(|p| *p == picture);
            known.unwrap_or_else(|| {
                pictures.push(picture);
                pictures.len() - 1
            })
        };
        (0..count).map(frame).collect()
    });
    Ok(Pet {
        aura: None,
        width: right - left,
        height: bottom - top,
        pictures,
        moods,
    })
}

/// Frames in a row before the first empty one. Some sheets keep a single pose behind the gap.
fn filled(sheet: &[u8], row: usize) -> usize {
    (0..COLUMNS)
        .take_while(|&column| visible(sheet, row, column).nth(SPECKS - 1).is_some())
        .count()
}

/// Where a frame has something to show.
fn visible(sheet: &[u8], row: usize, column: usize) -> impl Iterator<Item = (usize, usize)> {
    let places = (0..FRAME.1).flat_map(|y| (0..FRAME.0).map(move |x| (x, y)));
    places.filter(move |&(x, y)| is_visible(sheet[offset(row, column, x, y) + 3]))
}

/// Where a pixel of a frame starts in the sheet.
fn offset(row: usize, column: usize, x: usize, y: usize) -> usize {
    ((row * FRAME.1 + y) * COLUMNS * FRAME.0 + column * FRAME.0 + x) * 4
}

#[cfg(test)]
pub mod tests {
    use super::super::alpha::TOO_FAINT;
    use super::super::pet::tests::shown;
    use super::*;

    /// Those of the stream refuse a picture that is larger.
    #[test]
    fn a_picture_is_as_large_as_its_readers_take() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/contract/shared.json");
        let shared: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let largest = serde_json::json!({"width": FRAME.0, "height": FRAME.1});
        assert_eq!(shared["largest_picture"], largest);
    }

    /// A sheet with this many frames in each row. Each is a square of its own color, 100 pixels wide,
    /// 40 from the left and 60 from the top, and one pixel lower in odd columns.
    pub fn sheet(counts: &[usize]) -> Vec<u8> {
        let mut sheet = vec![0; counts.len() * COLUMNS * FRAME.0 * FRAME.1 * 4];
        for (row, &count) in counts.iter().enumerate() {
            for column in 0..count {
                paint(&mut sheet, row, column, [row as u8, column as u8, 9, 255]);
            }
        }
        sheet
    }

    fn paint(sheet: &mut [u8], row: usize, column: usize, color: [u8; 4]) {
        for (x, y) in (0..100).flat_map(|x| (0..100).map(move |y| (x, y))) {
            let at = offset(row, column, 40 + x, 60 + y + column % 2);
            sheet[at..at + 4].copy_from_slice(&color);
        }
    }

    /// A sheet with this picture as its only frame.
    pub fn one_frame(picture: &[[u8; 4]]) -> Vec<u8> {
        let mut sheet = sheet(&[0; 9]);
        for (i, pixel) in picture.iter().enumerate() {
            let at = offset(0, 0, i % FRAME.0, i / FRAME.0);
            sheet[at..at + 4].copy_from_slice(pixel);
        }
        sheet
    }

    /// The pet that a sheet from here shows.
    pub fn pet(sheet: &[u8]) -> Pet {
        cut(sheet).unwrap()
    }

    #[test]
    fn the_common_margin_is_cut_off() {
        let pet = cut(&sheet(&[2; 9])).unwrap();
        // Odd columns are one pixel lower, which must stay visible.
        assert_eq!((pet.width, pet.height), (100, 101));
        assert_eq!(pet.pictures[0][3], 255);
        assert_eq!(pet.pictures[1][3], 0);
        assert!(pet.pictures.iter().all(|p| p.len() == 100 * 101 * 4));
    }

    #[test]
    fn specks_and_a_pose_behind_a_gap_are_no_frames() {
        let mut sheet = sheet(&[4, 0, 0, 0, 0, 0, 0, 0, 0]);
        paint(&mut sheet, 0, 6, [1, 2, 3, 255]);
        for x in 0..20 {
            sheet[offset(0, 4, x, 0) + 3] = 255;
        }
        for x in 0..FRAME.0 {
            sheet[offset(0, 4, x, 9) + 3] = TOO_FAINT;
        }
        let pet = cut(&sheet).unwrap();
        assert_eq!(pet.pictures.len(), 4);
        // Rows without frames look idle.
        assert_eq!(shown(&pet, Mood::Waiting, 250), (0, 1));
    }

    #[test]
    fn equal_frames_are_one_picture() {
        let mut sheet = sheet(&[0; 9]);
        for column in [0, 2, 4] {
            paint(&mut sheet, 0, column, [1, 2, 3, 255]);
            paint(&mut sheet, 0, column + 1, [1, 2, 3, 255]);
        }
        assert_eq!(cut(&sheet).unwrap().pictures.len(), 2);
    }

    #[test]
    fn a_sheet_without_an_idle_row_is_refused() {
        assert!(cut(&sheet(&[0, 8, 8, 8, 8, 8, 8, 8, 8])).is_err());
    }

    #[test]
    fn a_sheet_without_a_transparent_background_is_refused() {
        let mut sheet = sheet(&[8; 9]);
        for pixel in sheet.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
        assert_eq!(cut(&sheet).unwrap_err(), OPAQUE);
    }

    #[test]
    fn a_name_becomes_an_id() {
        let long = format!("{} b", "x".repeat(63));
        for (name, id) in [
            ("spritesheet", "spritesheet"),
            ("Levey_2-idle", "Levey_2-idle"),
            ("spritesheet (1)", "spritesheet-1"),
            ("../a b\u{1b}[2J", "a-b-2J"),
            ("caf\u{e9} cat", "caf-cat"),
            (&long, &long[..63]),
        ] {
            assert_eq!(id_from(name).as_deref(), Some(id), "{name}");
            assert!(is_id(id), "{id}");
        }
        for name in ["", " ", "..", "--", "\u{9f99}"] {
            assert_eq!(id_from(name), None, "{name}");
        }
    }

    #[test]
    fn an_id_is_never_a_path() {
        for id in ["my-pet", "A-1_b", &"x".repeat(64)] {
            assert!(is_id(id), "{id}");
        }
        for id in [
            "",
            ".",
            "..",
            "a/b",
            "a\\b",
            "a b",
            "-\n",
            "\u{e9}",
            &"x".repeat(65),
        ] {
            assert!(!is_id(id), "{id}");
        }
    }
}
