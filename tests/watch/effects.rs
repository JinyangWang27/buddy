//! The effects around the pet, and how an open view follows `buddy look --effects` and `--form`.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use tempfile::tempdir;

use super::desk::{block_sheet, watch_sized};
use super::images::{QUESTION, SENT, YES, watch_for_images};
use crate::earned::{earn, earn_level, evolve};
use crate::sheet::install;
use crate::terminal::{LIMIT, read_in_background, wait};

fn look(home: &Path, args: &[&str]) {
    let output = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .arg("look")
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}");
}

/// What a terminal does with the output of the view, as far as one cell goes. Columns and rows count from 1.
struct Cell<'a> {
    output: &'a Receiver<u8>,
    place: (usize, usize),
    cursor: (usize, usize),
    /// The last command for each of the two colors.
    colors: [String; 2],
}

impl<'a> Cell<'a> {
    fn new(output: &'a Receiver<u8>, place: (usize, usize)) -> Self {
        Self {
            output,
            place,
            cursor: (1, 1),
            colors: Default::default(),
        }
    }

    fn byte(&self, until: Instant) -> Option<u8> {
        let left = until.saturating_duration_since(Instant::now());
        self.output.recv_timeout(left).ok()
    }

    /// The colors with which the cell is drawn next, or `None` if that does not happen in time.
    fn next(&mut self, until: Instant) -> Option<[String; 2]> {
        loop {
            let first = self.byte(until)?;
            if first == 0x1b {
                if self.byte(until)? != b'[' {
                    continue;
                }
                let mut command = String::new();
                while !command.ends_with(|c: char| c.is_ascii_alphabetic()) {
                    command.push(self.byte(until)?.into());
                }
                let numbers = command.trim_end_matches(|c: char| c.is_ascii_alphabetic());
                if command.ends_with('H') {
                    let mut parts = numbers.split(';').map(|n| n.parse().unwrap_or(1));
                    let row = parts.next().unwrap_or(1);
                    self.cursor = (parts.next().unwrap_or(1), row);
                } else if command.ends_with('m') {
                    // Both colors may come in one command.
                    if let Some((fore, back)) = numbers.split_once(";48;2;") {
                        self.colors = [fore.into(), format!("48;2;{back}")];
                    } else if numbers.starts_with("38;") {
                        self.colors[0] = numbers.into();
                    } else if numbers.starts_with("48;") {
                        self.colors[1] = numbers.into();
                    }
                }
                continue;
            }
            // The first byte of a character, and no byte that controls the terminal.
            if first >= 0x20 && first & 0xc0 != 0x80 {
                let is_here = self.cursor == self.place;
                self.cursor.0 += 1;
                if is_here {
                    return Some(self.colors.clone());
                }
            }
        }
    }
}

/// How long an open view may take to follow. It should be about half a second, and the rest is for a busy machine.
const FOLLOWS: Duration = Duration::from_secs(2);

#[test]
fn an_open_view_loses_its_effects_and_gets_them_back() {
    let home = tempdir().unwrap();
    let home = home.path();
    earn(home, 4500, "legendary");
    install(home, "mine", "sheet.png", &block_sheet(200));
    for args in [&["--species", "sprout"][..], &["--pet=mine"], &[]] {
        look(home, &["--effects=on"]);
        assert!(!home.join("form.json").exists());
        let (mut child, _tty, mut master) = watch_sized(home, args, (80, 24));
        let output = read_in_background(master.try_clone().unwrap());
        // On the sand just left of the pet, where nothing but the glow is ever drawn: only a change draws it again.
        let left = if args.contains(&"sprout") { 16 } else { 13 };
        let mut cell = Cell::new(&output, (left, 22));
        let mut next = |what: &str, limit: Duration| {
            let colors = cell.next(Instant::now() + limit);
            colors.unwrap_or_else(|| panic!("{args:?}: {what}"))
        };
        let glow = next("never drew the cell", LIMIT);
        look(home, &["--effects=off"]);
        let bare = next("kept its effects", FOLLOWS);
        assert_ne!(bare, glow, "{args:?}");
        look(home, &["--effects=on"]);
        assert_eq!(next("got no effects again", FOLLOWS), glow, "{args:?}");
        // The first form has none either.
        look(home, &["--form=hatchling"]);
        assert_eq!(next("kept its form", FOLLOWS), bare, "{args:?}");
        look(home, &["--form=latest"]);
        assert_eq!(next("did not get its form back", FOLLOWS), glow, "{args:?}");
        master.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
    }
}

/// Two colors of a cell of a species, or `None` for any others.
type Look = Option<[&'static str; 2]>;

// In the second column at the feet of the sprout, an infant leaves the sand free, the evolved look has its skin, and
// the ascended one two shades of its leaves.
const SKIN: [&str; 2] = ["38;2;142;208;128", "48;2;142;208;128"];
const LEAVES: [&str; 2] = ["38;2;122;200;104", "48;2;70;160;80"];
const INFANT: Look = None;
const EVOLVED: Look = Some(SKIN);
const ASCENDED: Look = Some(LEAVES);

/// A view with these arguments opens with the first look, and goes on to the second one after the step.
fn follow(home: &Path, args: &[&str], what: &str, first: Look, step: &dyn Fn(), second: Look) {
    let check = |colors: [String; 2], wanted: Look| match wanted {
        Some(wanted) => assert_eq!(colors, wanted, "{what}"),
        None => assert!(colors != SKIN && colors != LEAVES, "{what}"),
    };
    let (mut child, _tty, mut master) = watch_sized(home, args, (80, 24));
    let output = read_in_background(master.try_clone().unwrap());
    let mut cell = Cell::new(&output, (18, 22));
    let drawn = cell.next(Instant::now() + LIMIT);
    check(drawn.unwrap_or_else(|| panic!("{what}: not drawn")), first);
    step();
    match cell.next(Instant::now() + FOLLOWS) {
        Some(colors) => check(colors, second),
        // Only what changes is drawn again.
        None => assert_eq!(first, second, "{what}"),
    }
    master.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}

#[test]
fn an_open_view_draws_a_species_as_the_form_that_it_has_and_goes_on_with_a_new_one_at_once() {
    let home = tempdir().unwrap();
    let home = home.path();
    look(home, &["--effects=off"]);
    // The species is that of the Buddy itself.
    let follow = |what: &str, first, step: &dyn Fn(), second| {
        follow(home, &[], what, first, step, second);
    };
    let reach = |level| move || earn_level(home, level, "hatchling");
    reach(9)();
    follow("a level alone", INFANT, &reach(30), INFANT);
    follow("the first evolution", INFANT, &|| evolve(home), EVOLVED);
    follow("the second", EVOLVED, &|| evolve(home), EVOLVED);
    follow("the third", EVOLVED, &|| evolve(home), ASCENDED);
    follow("a level that falls", ASCENDED, &reach(9), INFANT);
    follow("a level that comes back", INFANT, &reach(30), ASCENDED);
}

#[test]
fn an_open_view_draws_a_species_as_the_chosen_form_also_while_the_buddy_evolves() {
    for args in [&[][..], &["--species=sprout"]] {
        let home = tempdir().unwrap();
        let home = home.path();
        look(home, &["--effects=off"]);
        earn_level(home, 30, "awakened");
        let follow = |what: &str, first, step: &dyn Fn(), second| {
            follow(
                home,
                args,
                &format!("{args:?}: {what}"),
                first,
                step,
                second,
            );
        };
        let choose = |form: &'static str| move || look(home, &[form]);
        let write = |form: &'static str| {
            move || {
                let text = format!(r#"{{"form":"{form}","effects":false}}"#);
                fs::write(home.join("form.json"), text).unwrap();
            }
        };
        follow("a choice", EVOLVED, &choose("--form=hatchling"), INFANT);
        follow("an evolution", INFANT, &|| evolve(home), INFANT);
        follow("no choice", INFANT, &choose("--form=latest"), ASCENDED);
        // By hand, a form that the Buddy has not evolved to, and one that this version does not know.
        earn_level(home, 9, "ascended");
        follow("by hand", INFANT, &write("legendary"), ASCENDED);
        follow("an unknown form", ASCENDED, &write("cosmic"), INFANT);
    }
}

#[test]
fn an_open_view_marks_what_is_ready_and_names_the_evolution() {
    for width in [40, 80] {
        let home = tempdir().unwrap();
        let home = home.path();
        // Level 30, with two evolutions to go.
        earn(home, 43_500, "evolved");
        let (mut child, _tty, mut master) = watch_sized(home, &[], (width, 24));
        let output = read_in_background(master.try_clone().unwrap());
        // The text without the commands between its letters, which each have a color of the sky behind them.
        let (mut seen, mut in_command) = (Vec::new(), false);
        let mut wait_for = |text: &str| {
            let until = Instant::now() + LIMIT;
            while !seen.ends_with(text.as_bytes()) {
                let left = until.saturating_duration_since(Instant::now());
                let byte = output.recv_timeout(left);
                match byte.unwrap_or_else(|_| panic!("no {text} at {width} columns")) {
                    0x1b => in_command = true,
                    byte if in_command => in_command = !byte.is_ascii_alphabetic(),
                    byte => seen.push(byte),
                }
            }
        };
        wait_for("Lv 30 ✦");
        evolve(home);
        wait_for("Awakening");
        master.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
    }
}

/// Prints how many bytes the view writes in a second, for the table in docs/evolution.md. All views run side by side
/// for half a minute, and see the same waves. Run it alone:
///
/// ```sh
/// cargo test --release --test watch -- --ignored --nocapture what_the_effects_cost
/// ```
#[test]
#[ignore = "measures for half a minute and checks nothing"]
fn what_the_effects_cost() {
    const BEGIN: Duration = Duration::from_secs(8);
    const LENGTH: Duration = Duration::from_secs(22);
    let measure = |xp: u64, has_effects: bool, is_image: bool| {
        let home = tempdir().unwrap();
        let home = home.path();
        earn(home, xp, "legendary");
        install(home, "mine", "sheet.png", &block_sheet(200));
        if !has_effects {
            look(home, &["--effects=off"]);
        }
        let args: &[&str] = if is_image { &[] } else { &["--blocks"] };
        let (mut child, _tty, mut master) = watch_for_images(home, args, &[], (80, 24));
        let mut reader = master.try_clone().unwrap();
        let (start, mut bytes) = (Instant::now(), 0);
        let (mut early, mut is_asked) = (Vec::new(), false);
        let has =
            |seen: &[u8], wanted: &[u8]| seen.windows(wanted.len()).any(|part| part == wanted);
        let mut chunk = [0; 65536];
        while start.elapsed() < BEGIN + LENGTH {
            let count = reader.read(&mut chunk).unwrap();
            if start.elapsed() >= BEGIN {
                bytes += count;
                continue;
            }
            early.extend(&chunk[..count]);
            if !is_asked && has(&early, QUESTION) {
                is_asked = true;
                master.write_all(YES).unwrap();
            }
        }
        assert_eq!(has(&early, SENT), is_image);
        master.write_all(b"q").unwrap();
        // It could not end while nobody reads what it still writes.
        thread::spawn(move || while reader.read(&mut chunk).is_ok_and(|count| count > 0) {});
        assert!(wait(&mut child).success());
        bytes as f64 / LENGTH.as_secs_f64() / 1000.0
    };
    let forms = [
        ("ascended-3, effects off", 277_500, false),
        ("evolved", 4500, true),
        ("awakened", 19_000, true),
        ("ascended", 43_500, true),
        ("ascended-2", 122_500, true),
        ("ascended-3", 277_500, true),
        ("legendary", 495_000, true),
    ];
    thread::scope(|scope| {
        let runs = forms.map(|(name, xp, has_effects)| {
            let run = |is_image| scope.spawn(move || measure(xp, has_effects, is_image));
            (name, run(false), run(true))
        });
        for (name, blocks, image) in runs {
            let [blocks, image] = [blocks, image].map(|run| run.join().unwrap());
            println!("{name}: {blocks:.0} kB/s in blocks, {image:.0} kB/s as an image");
        }
    });
}
