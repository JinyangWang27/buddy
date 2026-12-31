//! What a view keeps in memory of a pet with a sheet for each of its forms.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::Duration;

use png::{ColorType, Encoder};
use tempfile::tempdir;

use super::Watch;
use crate::appearance::choice::Wish;
use crate::appearance::sheet::tests::sheet;
use crate::companion::form::FORMS;
use crate::store::Store;
use crate::view::session::Session;

/// Counts what each thread has, so that tests that run beside this one do not matter.
struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
}

fn count(bytes: isize) {
    // A thread that ends may free something after its counter is gone.
    let _ = HELD.try_with(|held| held.set(held.get() + bytes));
}

// SAFETY: The system does all of the work, with what the caller promised.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count(layout.size().cast_signed());
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        count(-layout.size().cast_signed());
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// A sheet of blocks in this color, each a little different.
fn png_of(color: [u8; 3]) -> Vec<u8> {
    let mut pixels = sheet(&[8; 9]);
    for pixel in pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .filter(|p| p[3] > 0)
    {
        let [row, column, ..] = *pixel;
        let [r, g, b] = color;
        *pixel = [r - row, g - column, b, 255];
    }
    let mut file = Vec::new();
    let mut encoder = Encoder::new(&mut file, 8 * 192, 9 * 208);
    encoder.set_color(ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    file
}

#[test]
fn a_pet_with_sheets_for_its_forms_takes_a_view_no_more_memory_than_one_without() {
    let dir = tempdir().unwrap();
    let store = || Store::at(dir.path().join("home"));
    let manifest = |text: &str| ("pet.json", text.as_bytes().to_vec());
    let main = || ("main.png", png_of([220, 40, 30]));
    let plain = [main(), manifest(r#"{"spritesheetPath":"main.png"}"#)];
    store().put_pet("plain", &plain).unwrap();
    let forms = r#""evolved":"a.png","awakened":"b.png","ascended":"c.png","legendary":"b.png""#;
    let text = format!(r#"{{"spritesheetPath":"main.png","forms":{{{forms}}}}}"#);
    let files = [
        main(),
        ("a.png", png_of([40, 200, 30])),
        ("b.png", png_of([40, 60, 220])),
        ("c.png", png_of([220, 200, 30])),
        manifest(&text),
    ];
    store().put_pet("formed", &files).unwrap();

    // What an open view holds in each form, one after the other, and the color of what it draws.
    let held = |pet: &str| {
        let before = HELD.get();
        let session = Session::new(Some(store()), Wish::new(Some(pet), None), None);
        let mut watch = Watch::new(session);
        FORMS.each_ref().map(|form| {
            let choice = format!(r#"{{"form":"{}"}}"#, form.key);
            store().set_form(choice.as_bytes()).unwrap();
            watch.last_read = None;
            watch.look_out(Duration::ZERO);
            let color = watch.own.as_ref().unwrap().color;
            (HELD.get() - before, color)
        })
    };
    let (plain, formed) = (held("plain"), held("formed"));
    let colors = formed.map(|(_, color)| color);
    let [red, green, blue, yellow, ..] = colors;
    assert_eq!(colors, [red, green, blue, yellow, yellow, yellow, blue]);
    assert!(plain.iter().all(|(_, color)| *color == red));
    // The pictures of one sheet: four moods with eight frames each.
    let sheet = 4 * 8 * 100 * 101 * 4;
    for ((plain, _), (formed, _)) in plain.into_iter().zip(formed) {
        assert!(plain > sheet, "{plain}");
        // Beside them, only a few names may differ.
        assert!(formed - plain < 2000, "{formed} instead of {plain}");
    }
}
