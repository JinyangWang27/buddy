use crate::appearance::art;
use crate::companion::form::ArtForm;
use crate::companion::species::Species;
use crate::view::daylight::contrast;

use super::bottles::glass;
use super::buddy::room;
use super::*;

pub(super) fn frame(w: u16, h: u16, t: f32) -> Buffer {
    frame_of(Species::Sprout, w, h, t)
}

pub(super) fn frame_of(species: Species, w: u16, h: u16, t: f32) -> Buffer {
    frame_with(species, w, h, t, &Scene::default())
}

/// With the evolved look.
pub(super) fn frame_with(species: Species, w: u16, h: u16, t: f32, scene: &Scene) -> Buffer {
    frame_in(art::of(species, ArtForm::Evolved), w, h, t, scene)
}

pub(super) fn frame_in(art: &'static Art, w: u16, h: u16, t: f32, scene: &Scene) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    render(area, &mut buf, t, Body::Species(art), scene);
    buf
}

pub(super) fn bottles(count: usize, arrival: Option<f32>) -> Scene {
    let bottle = |slot| Bottle {
        urgent: slot == 0,
        slot,
        arrival,
    };
    Scene {
        bottles: (0..count).map(bottle).collect(),
        ..Scene::default()
    }
}

/// Every pixel of a color, as column and row.
pub(super) fn find(buf: &Buffer, wanted: Rgb) -> Vec<(u16, u16)> {
    let quiet = is_quiet(buf.area);
    let wanted = color(if quiet {
        soften(wanted, 0.08, 0.92)
    } else {
        wanted
    });
    let mut found = Vec::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let cell = &buf[(x, y)];
            found.extend((cell.fg == wanted).then_some((x, y * 2)));
            found.extend((cell.bg == wanted).then_some((x, y * 2 + 1)));
        }
    }
    found
}

pub(super) fn corks(buf: &Buffer) -> Vec<(u16, u16)> {
    find(buf, glass(b'K', false).unwrap())
}

pub(super) fn drawn_area(w: u16, h: u16) -> Rect {
    drawn(Rect::new(0, 0, w, h))
}

/// A smaller picture of the same shape, from the pixel in the middle of each part.
pub(super) fn shrunk(from: &[[u8; 4]], (w, h): (usize, usize), room: (usize, usize)) -> Picture {
    let (width, height) = if room.0 * h < room.1 * w {
        (room.0, room.0 * h / w)
    } else {
        (room.1 * w / h, room.1)
    };
    let middle = |at: usize, size: usize, whole: usize| (at * 2 + 1) * whole / (size * 2);
    let pixel = |i: usize| from[middle(i / width, height, h) * w + middle(i % width, width, w)];
    Picture {
        width,
        height,
        pixels: (0..width * height).map(pixel).collect(),
    }
}

pub(super) fn columns(pixels: &[(u16, u16)]) -> Vec<(u16, u16)> {
    let mut pixels = pixels.to_vec();
    pixels.sort_unstable();
    pixels
}

pub(super) fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

pub(super) fn with_level(is_new: bool) -> Scene {
    Scene {
        level: Some(Level {
            number: 6,
            steps: 2,
            is_ready: false,
            news: is_new.then_some(News::Level {
                milestone: None,
                can_evolve: false,
            }),
        }),
        ..Scene::default()
    }
}

pub(super) fn at_sea(slots: Vec<usize>, more: usize) -> Scene {
    Scene {
        boats: Boats { slots, more },
        ..Scene::default()
    }
}

#[test]
fn survives_any_pane_size() {
    for w in [0, 1, 7, 80, 300] {
        for h in [0, 1, 2, 5, 24, 100] {
            for second in 0..20 {
                let mut scene = bottles(9, Some(3.0));
                scene.mood = Mood::Waiting;
                scene.message = vec!["claude · 海 — finished".into(), "海".into()];
                frame(w, h, second as f32);
                frame_with(Species::Sprout, w, h, second as f32, &scene);
                scene.mood = Mood::Napping;
                frame_with(Species::Sprout, w, h, second as f32, &scene);
                own_frame(&block(w, h, [9, 9, 9, 255]), w, h, &scene);
            }
        }
    }
}

#[test]
fn every_species_is_visible_and_the_beach_moves() {
    let cheek = color([246.0, 168.0, 160.0]);
    for (name, art) in art::tests::all() {
        let buf = frame_in(art, 80, 24, 0.0, &Scene::default());
        let has_cheek = buf.content.iter().any(|c| c.fg == cheek || c.bg == cheek);
        assert!(has_cheek, "{name}");
        assert_ne!(buf, frame_in(art, 80, 24, 1.0, &Scene::default()));
    }
}

#[test]
fn the_whole_buddy_fits_in_panes_of_any_shape() {
    let cheek = color([246.0, 168.0, 160.0]);
    for (w, h) in [(80, 24), (80, 200), (100, 300), (300, 100)] {
        let buf = frame(w, h, 0.0);
        let has_cheek = |x| (0..h).any(|y| buf[(x, y)].fg == cheek || buf[(x, y)].bg == cheek);
        let columns: Vec<u16> = (0..w).filter(|&x| has_cheek(x)).collect();
        let gaps = columns.windows(2).filter(|c| c[1] - c[0] > 1).count();
        assert_eq!(gaps, 1, "{w}x{h} should show both cheeks");
    }
}

#[test]
fn small_panes_stay_quiet() {
    let changed = |a: Buffer, b: Buffer| a.diff(&b).len();
    // Away from the lone wave, only the Buddy may move.
    for second in 0..17 {
        let t = second as f32;
        assert!(changed(frame(40, 10, t), frame(40, 10, t + 0.25)) < 80);
    }
    assert!(changed(frame(40, 10, 17.0), frame(40, 10, 21.0)) > 0);
    // Rows above the strip are left to the terminal.
    let tall = frame(40, 50, 0.0);
    assert_eq!(tall[(0, 39)].symbol(), " ");
    assert_eq!(tall[(0, 40)].symbol(), "▀");
}

pub(super) fn napping_scene() -> Scene {
    Scene {
        mood: Mood::Napping,
        ..Scene::default()
    }
}

pub(super) fn at_minute(minute: u16) -> Scene {
    Scene {
        time: TimeOfDay::from_minutes(minute),
        ..Scene::default()
    }
}

pub(super) fn rgb(color: Color) -> Rgb {
    let Color::Rgb(r, g, b) = color else {
        panic!("{color}");
    };
    [r, g, b].map(f32::from)
}

/// Times all over the day, closer together than anything changes much.
pub(super) fn minutes() -> impl Iterator<Item = u16> {
    (0..24 * 60).step_by(6)
}

#[test]
fn the_letters_of_a_nap_stand_out_at_any_time() {
    for (w, h) in [(80, 8), (60, 10), (80, 24), (100, 44)] {
        let area = Rect::new(0, 0, w, h);
        let own = shrunk(&nap::tests::dragon(), (192, 208), room(area));
        for body in [
            Body::Species(art::of(Species::Sprout, ArtForm::Evolved)),
            Body::Own(&own),
        ] {
            let (width, height) = pixels(drawn_area(w, h));
            let place = nap_place(body, width, height, is_quiet(area)).unwrap();
            let all = (0..w).flat_map(|x| (0..h * 2).map(move |y| (x, y)));
            let letters: Vec<_> = all
                .filter(|&(x, y)| place.is_drawn(x.into(), y.into(), 0))
                .collect();
            for minute in minutes() {
                let draw = |mood| {
                    let mut buf = Buffer::empty(area);
                    let mut scene = at_minute(minute);
                    scene.mood = mood;
                    render(area, &mut buf, 0.0, body, &scene);
                    buf
                };
                let (awake, nap) = (draw(Mood::Idle), draw(Mood::Napping));
                let at = |buf: &Buffer, (x, y): (u16, u16)| {
                    let cell = &buf[(x, y / 2)];
                    rgb(if y % 2 == 0 { cell.fg } else { cell.bg })
                };
                let pairs = letters
                    .iter()
                    .map(|&p| contrast(at(&nap, p), at(&awake, p)));
                let mut found: Vec<f32> = pairs.collect();
                found.sort_by(f32::total_cmp);
                // The foam and the pet itself may be as bright as a pale letter, but never most of it.
                let low = found[found.len() / 4];
                assert!(low > 1.6, "{low} at {minute} in {w}x{h}");
            }
        }
    }
}

#[test]
fn whoever_is_there_stands_out_at_any_time() {
    let things = [
        ("a dark pet", [20.0, 20.0, 30.0]),
        ("a pale pet", [250.0, 245.0, 235.0]),
        ("a bottle", glass(b'G', false).unwrap()),
        ("a sail", [255.0, 250.0, 240.0]),
        ("a hull", [120.0, 72.0, 52.0]),
    ];
    let distance = |a: Rgb, b: Rgb| {
        let squares = a.iter().zip(b).map(|(a, b)| (a - b).powi(2));
        squares.sum::<f32>().sqrt()
    };
    for minute in minutes() {
        let light = Light::at(TimeOfDay::from_minutes(minute));
        for (name, thing) in things {
            for behind in [light.sky[1], light.sea[0], light.sea[1], light.sand] {
                // A pale pet on the sand or before the sky at noon was always the hardest to see.
                let apart = distance(thing, behind);
                assert!(apart > 40.0, "{name}: {apart} at {minute}, {behind:?}");
            }
        }
    }
}

#[test]
fn only_the_time_of_day_makes_the_same_moment_look_different() {
    for (w, h) in [(80, 8), (40, 10), (80, 24)] {
        let draw = |minute| frame_with(Species::Sprout, w, h, 3.0, &at_minute(minute));
        assert_eq!(draw(12 * 60), frame(w, h, 3.0));
        for minute in [0, 390, 720, 1140] {
            assert_eq!(draw(minute), draw(minute));
            assert_eq!(draw(minute), draw(minute + 24 * 60));
        }
        let looks = [0, 390, 720, 1140].map(draw);
        for (i, look) in looks.iter().enumerate() {
            assert!(!looks[i + 1..].contains(look), "{w}x{h}");
        }
        // The pet has its own colors at any time.
        let art = art::of(Species::Sprout, ArtForm::Evolved);
        for key in *b"GKP" {
            let of = |buf: &Buffer| find(buf, art.color(key, false).unwrap());
            assert_eq!(of(&looks[0]), of(&looks[2]), "{w}x{h}");
        }
    }
}

#[test]
fn quiet_panes_are_as_quiet_at_any_time() {
    for minute in [0, 345, 390, 720, 1100, 1140, 1190] {
        let mut scene = at_minute(minute);
        scene.mood = Mood::Napping;
        let at = |t| frame_with(Species::Sprout, 40, 10, t, &scene);
        // The stars do not twinkle, and nothing blends between two looks at the clock.
        for second in 1..17 {
            assert_eq!(at(0.0), at(second as f32), "at {minute}");
        }
    }
}

/// A pet of one color that takes all the room it gets.
pub(super) fn block(w: u16, h: u16, color: [u8; 4]) -> Picture {
    let (width, height) = room(Rect::new(0, 0, w, h));
    Picture {
        width,
        height,
        pixels: vec![color; width * height],
    }
}

pub(super) fn own_frame(picture: &Picture, w: u16, h: u16, scene: &Scene) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    render(area, &mut buf, 0.0, Body::Own(picture), scene);
    buf
}

#[test]
fn the_scene_shows_through_a_pet_of_the_users_own() {
    for (w, h) in [(80, 24), (40, 8)] {
        let scene = Scene::default();
        let hidden = own_frame(&block(w, h, [9, 9, 9, 0]), w, h, &scene);
        let solid = own_frame(&block(w, h, [0, 0, 0, 255]), w, h, &scene);
        let half = own_frame(&block(w, h, [0, 0, 0, 128]), w, h, &scene);
        let red = |buf: &Buffer, at| match buf[at].fg {
            Color::Rgb(r, ..) => i32::from(r),
            other => panic!("{other:?}"),
        };
        let at = (w * 3 / 10, h - 5);
        assert_eq!(red(&solid, at), 0);
        let behind = red(&hidden, at);
        assert!(behind > 20, "{behind}");
        assert!((red(&half, at) - behind / 2).abs() <= 2, "{w}x{h}");
        // Without the pet, the beach is that of a species.
        assert_eq!(hidden[(w - 1, h - 1)], frame(w, h, 0.0)[(w - 1, h - 1)]);
    }
}

#[test]
fn an_image_has_the_place_of_the_pet_and_the_beach_is_left_as_it_is() {
    const PINK: [u8; 4] = [255, 0, 200, 255];
    for (w, h) in [
        (80, 8),
        (40, 10),
        (79, 24),
        (80, 24),
        (81, 25),
        (120, 47),
        (200, 60),
        (12, 6),
        (1, 1),
    ] {
        let area = Rect::new(0, 0, w, h);
        let picture = block(w, h, PINK);
        let mut scene = with_level(false);
        scene.boats = at_sea(vec![0], 3).boats;
        let blocks = own_frame(&picture, w, h, &scene);
        let mut beach = Buffer::empty(area);
        let spot = render(area, &mut beach, 0.0, Body::Image(&picture), &scene).unwrap();
        let pink = PINK[..3].iter().map(|&v| f32::from(v)).collect::<Vec<_>>();
        assert!(find(&beach, [pink[0], pink[1], pink[2]]).is_empty());
        // Exactly the pixels of the pet are others.
        let shown = find(&blocks, [pink[0], pink[1], pink[2]]);
        let first = spot.cells.y as usize * 2 + spot.frame.above;
        let rows = first..first + spot.frame.height;
        for (cell, (before, after)) in area
            .positions()
            .zip(blocks.content.iter().zip(&beach.content))
        {
            for (half, before, after) in [(0, before.fg, after.fg), (1, before.bg, after.bg)] {
                let y = cell.y * 2 + half;
                let is_pet = spot.cells.contains(cell) && rows.contains(&usize::from(y));
                assert_eq!(shown.contains(&(cell.x, y)), is_pet, "{w}x{h}: {cell}");
                assert!(is_pet || before == after, "{w}x{h}: {cell}");
            }
        }
        assert!(spot.hidden.is_empty(), "{w}x{h}");
        let below = spot.frame.rows - spot.frame.above - spot.frame.height;
        assert!(spot.frame.above < 2 && below < 2, "{w}x{h}");
        assert_eq!(spot.frame.rows, usize::from(spot.cells.height) * 2);
    }
    let nothing = Picture {
        width: 0,
        height: 0,
        pixels: Vec::new(),
    };
    let mut buf = Buffer::empty(Rect::ZERO);
    let spot = render(
        Rect::ZERO,
        &mut buf,
        0.0,
        Body::Image(&nothing),
        &Scene::default(),
    );
    assert_eq!(spot, None);
}

#[test]
fn what_is_in_front_of_the_pet_is_left_out_of_its_image() {
    let hidden = |w, h, scene: &Scene| {
        let area = Rect::new(0, 0, w, h);
        let mut buf = Buffer::empty(area);
        let picture = block(w, h, [9, 9, 9, 255]);
        let spot = render(area, &mut buf, 0.0, Body::Image(&picture), scene).unwrap();
        (spot, buf)
    };
    // The text takes the first row of a pane in which the pet does, too.
    let message = Scene {
        message: vec![
            "claude · web — finished · 2m ago, and more than fits".into(),
            "x".repeat(36),
        ],
        ..Scene::default()
    };
    let (spot, buf) = hidden(40, 10, &message);
    assert_eq!(spot.cells.y, 0);
    assert!(spot.hidden.iter().all(|cell| cell.y == 0));
    let written = |x: &u16| buf[(*x, 0)].symbol() != PIXELS;
    let expected = (spot.cells.left()..spot.cells.right()).filter(written);
    assert!(spot.hidden.iter().map(|cell| cell.x).eq(expected));
    assert!(spot.hidden.len() > 20);
    // On the full beach it is above the pet.
    assert_eq!(hidden(80, 24, &message).0.hidden, []);
    // Without free sand, the bottle lies in front of the pet.
    let (spot, buf) = hidden(20, 10, &bottles(1, None));
    let glass = b"GLKN".map(|key| find(&buf, glass(key, true).unwrap()));
    let glass = glass.concat();
    assert!(!glass.is_empty());
    for cell in spot.cells.positions() {
        let has_glass = glass.iter().any(|&(x, y)| (x, y / 2) == (cell.x, cell.y));
        assert_eq!(spot.hidden.contains(&cell), has_glass, "{cell}");
    }
    // So do the letters of a nap if the pet leaves no room beside it. Everything there looks as without images.
    let mut covered = 0;
    for (w, h) in [(24, 10), (20, 10), (16, 8), (42, 24), (80, 24)] {
        let (spot, buf) = hidden(w, h, &napping_scene());
        let blocks = own_frame(&block(w, h, [9, 9, 9, 255]), w, h, &napping_scene());
        let letters = find(&blocks, DARK);
        assert!(!letters.is_empty());
        for (x, y) in letters {
            let cell = Position::new(x, y / 2);
            let is_beside = !spot.cells.contains(cell);
            assert!(is_beside || spot.hidden.contains(&cell), "{w}x{h}: {cell}");
        }
        covered += spot.hidden.len();
        for cell in spot.hidden {
            assert_eq!(buf[cell], blocks[cell], "{w}x{h}: {cell}");
        }
    }
    assert!(covered > 0);
}
