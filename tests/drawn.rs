//! Runs the real binary to check that `buddy status`, `buddy frames` and `buddy watch` agree on what is drawn: a pet
//! of the user's own, or which species.
#![cfg(unix)]

// `desk` has it for the commands of terminals, of which none is run here.
mod executable;
mod sheet;
mod terminal;

#[allow(dead_code)]
#[path = "watch/desk.rs"]
mod desk;

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tempfile::tempdir;

use desk::{all_output, block_sheet, code, color, hatch, watch_sized};
use sheet::install;
use terminal::{LIMIT, read_in_background, wait};

const PEBBLE: Option<&str> = Some(r#"{"kind":"species","species":"pebble","at":1}"#);
const HATCHED: Option<&str> = Some(r#"{"kind":"hatched","at":1}"#);
const MINE: Option<&str> = Some(r#"{"kind":"pet","id":"mine","at":1}"#);
const OTHER: Option<&str> = Some(r#"{"kind":"pet","id":"other","at":1}"#);
const DAMAGED: Option<&str> = Some("{");

/// A species that this version does not know.
const UNKNOWN: Option<&str> = Some("unicorn");
const EMBER: Option<&str> = Some("ember");

/// What lies in `look.json`, the pets in the data directory, the species that hatched, what the view was asked for,
/// what is then drawn, and what a view draws that was asked for nothing. The pet `torn` cannot be read. What is drawn
/// has the ID of a pet or the name of a species.
type Case = (
    Option<&'static str>,
    &'static [&'static str],
    Option<&'static str>,
    &'static [&'static str],
    &'static str,
    &'static str,
);

const CASES: &[Case] = &[
    // No look was chosen.
    (None, &[], None, &[], "sprout", "sprout"),
    (None, &[], EMBER, &[], "ember", "ember"),
    (None, &[], UNKNOWN, &[], "sprout", "sprout"),
    (None, &["mine"], None, &[], "mine", "mine"),
    (None, &["mine"], EMBER, &[], "mine", "mine"),
    (None, &["mine"], UNKNOWN, &[], "mine", "mine"),
    (None, &["mine", "torn"], EMBER, &[], "mine", "mine"),
    (None, &["torn"], EMBER, &[], "ember", "ember"),
    (None, &["mine", "other"], None, &[], "sprout", "sprout"),
    (None, &["mine", "other"], EMBER, &[], "ember", "ember"),
    (None, &["mine", "other"], UNKNOWN, &[], "sprout", "sprout"),
    // One was.
    (PEBBLE, &[], None, &[], "pebble", "pebble"),
    (PEBBLE, &["mine"], EMBER, &[], "pebble", "pebble"),
    (PEBBLE, &["mine"], UNKNOWN, &[], "pebble", "pebble"),
    (HATCHED, &["mine"], None, &[], "sprout", "sprout"),
    (HATCHED, &["mine"], EMBER, &[], "ember", "ember"),
    (HATCHED, &["mine"], UNKNOWN, &[], "sprout", "sprout"),
    (OTHER, &["mine", "other"], EMBER, &[], "other", "other"),
    (OTHER, &["mine", "other"], UNKNOWN, &[], "other", "other"),
    // It names a pet that is gone, or makes no sense.
    (OTHER, &["mine"], EMBER, &[], "ember", "ember"),
    (OTHER, &["mine"], UNKNOWN, &[], "sprout", "sprout"),
    (DAMAGED, &["mine"], EMBER, &[], "ember", "ember"),
    // The view was asked for something.
    (
        None,
        &["mine"],
        EMBER,
        &["--species=pebble"],
        "pebble",
        "mine",
    ),
    (None, &["mine"], EMBER, &["--pet=nowhere"], "ember", "mine"),
    (
        None,
        &["mine"],
        UNKNOWN,
        &["--pet=nowhere"],
        "sprout",
        "mine",
    ),
    (
        None,
        &["mine", "other"],
        None,
        &["--species=ember"],
        "ember",
        "sprout",
    ),
    (
        None,
        &["mine", "other"],
        EMBER,
        &["--pet=mine"],
        "mine",
        "ember",
    ),
    (PEBBLE, &["mine"], EMBER, &["--pet=mine"], "mine", "pebble"),
    (
        PEBBLE,
        &["mine"],
        EMBER,
        &["--pet=nowhere"],
        "pebble",
        "pebble",
    ),
    (
        HATCHED,
        &["mine"],
        EMBER,
        &["--species=sprout"],
        "sprout",
        "ember",
    ),
    (
        MINE,
        &["mine", "other"],
        EMBER,
        &["--pet=other"],
        "other",
        "mine",
    ),
    (
        MINE,
        &["mine"],
        UNKNOWN,
        &["--pet=nowhere", "--species=pebble"],
        "pebble",
        "mine",
    ),
];

/// All that can be drawn here, each with a color that nothing else has: that of its body.
const COLORS: [(&str, [u8; 3]); 5] = [
    ("sprout", [142, 208, 128]),
    ("ember", [240, 132, 78]),
    ("pebble", [178, 134, 100]),
    ("mine", [255, 0, 200]),
    ("other", [255, 0, 100]),
];

fn is_pet(drawn: &str) -> bool {
    ["mine", "other"].contains(&drawn)
}

fn buddy(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .env("BUDDY_HOME", home)
        // Nothing of the person who runs the tests is found.
        .env("HOME", home)
        .stdin(Stdio::null());
    command
}

fn status(home: &Path) -> Value {
    let output = buddy(home, &["status", "--json"]).output().unwrap();
    assert!(output.status.success());
    serde_json::from_slice(&output.stdout).unwrap()
}

/// `buddy frames`, which ends with this.
struct Stream {
    child: Child,
    messages: Receiver<Value>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Stream {
    fn start(home: &Path, args: &[&str]) -> Self {
        let args = [&["frames"], args].concat();
        let mut child = buddy(home, &args).stdout(Stdio::piped()).spawn().unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let (sender, messages) = channel();
        thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let _ = sender.send(serde_json::from_str(&line).unwrap());
            }
        });
        Self { child, messages }
    }

    /// Everything up to the next state in which this many sessions wait. A reader draws after a state.
    fn until_state(&self, waiting: u64) -> Vec<Value> {
        let mut messages = Vec::new();
        let deadline = Instant::now() + LIMIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = self.messages.recv_timeout(left).unwrap_or_else(|_| {
                let seen = types(&messages);
                panic!("no state in which {waiting} sessions wait came, but {seen:?}")
            });
            let is_last = message["type"] == "state" && message["waiting"] == waiting;
            messages.push(message);
            if is_last {
                return messages;
            }
        }
    }
}

/// The one thing in `COLORS` that the pixels of a message show.
fn drawn_in(message: &Value) -> &'static str {
    let pixels = STANDARD.decode(message["pixels"].as_str().unwrap());
    let pixels = pixels.unwrap();
    let pixels = pixels.as_chunks::<4>().0;
    let is_shown = |[r, g, b]: [u8; 3]| pixels.contains(&[r, g, b, 255]);
    let shown: Vec<_> = COLORS
        .iter()
        .filter(|(_, color)| is_shown(*color))
        .collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    shown[0].0
}

fn types(messages: &[Value]) -> Vec<&str> {
    let types = messages.iter().map(|message| message["type"].as_str());
    types.map(Option::unwrap).collect()
}

/// Everything in `COLORS` that the live view has drawn in a quiet pane.
fn drawn_on_screen(output: &str) -> Vec<&'static str> {
    let codes = COLORS.map(|(name, color)| (name, String::from_utf8(code(color, true)).unwrap()));
    let shown = codes.iter().filter(|(_, code)| output.contains(code));
    shown.map(|(name, _)| *name).collect()
}

/// The text on a terminal of this size after this output, for the message of a test that fails.
fn screen(output: &str, (columns, rows): (u16, u16)) -> String {
    let (columns, rows) = (usize::from(columns), usize::from(rows));
    let mut cells = vec![vec![' '; columns]; rows];
    let (mut row, mut column) = (0, 0);
    for part in output.split('\x1b').skip(1) {
        // Only what starts with a bracket moves the cursor. A backslash ends a longer command.
        let text = if let Some(command) = part.strip_prefix('[') {
            let end = command.find(|c: char| c.is_ascii_alphabetic());
            let (command, text) = command.split_at(end.map_or(command.len(), |end| end + 1));
            if let Some(place) = command.strip_suffix('H') {
                let mut place = place.split(';').map(|n| n.parse().unwrap_or(1).max(1) - 1);
                (row, column) = (place.next().unwrap_or(0), place.next().unwrap_or(0));
            } else if command.ends_with('J') {
                cells.fill(vec![' '; columns]);
            }
            text
        } else {
            part.strip_prefix('\\').unwrap_or_default()
        };
        for c in text.chars() {
            if let Some(cell) = cells.get_mut(row).and_then(|row| row.get_mut(column)) {
                *cell = c;
            }
            column += 1;
        }
    }
    let lines = cells.into_iter().map(String::from_iter);
    lines.collect::<Vec<_>>().join("\n")
}

#[test]
fn status_frames_and_watch_agree_on_what_is_drawn() {
    let (mine, other) = (block_sheet(200), block_sheet(100));
    for case in CASES {
        let &(look, pets, hatched, args, drawn, of_device) = case;
        let home = tempdir().unwrap();
        let home = home.path();
        for &id in pets {
            let sheet = match id {
                "mine" => &mine[..],
                "other" => &other,
                _ => b"no picture",
            };
            install(home, id, "sheet.png", sheet);
        }
        if let Some(species) = hatched {
            hatch(home, "Momo", species);
        }
        if let Some(look) = look {
            fs::write(home.join("look.json"), look).unwrap();
        }

        // It is asked for nothing, so it tells what a view draws without `args`.
        let answer = status(home);
        let (expected, own) = match is_pet(of_device) {
            true => (json!({"kind": "pet", "id": of_device}), json!(of_device)),
            false => (
                json!({"kind": "species", "species": of_device}),
                Value::Null,
            ),
        };
        assert_eq!(answer["looks"]["drawn"], expected, "{case:?}");
        assert_eq!(answer["own_pet"]["drawn"], own, "{case:?}");

        // A notice may come first. It says why something is not drawn.
        let mut messages = Stream::start(home, args).until_state(0);
        messages.retain(|message| message["type"] != "notice");
        let figure: &[&str] = match is_pet(drawn) {
            true => &["picture", "show"],
            false => &["frame"],
        };
        let name: &[&str] = if hatched.is_some() { &["buddy"] } else { &[] };
        let rest = ["level", "desktop", "still", "sessions", "state"];
        assert_eq!(types(&messages), [figure, name, &rest].concat(), "{case:?}");
        for message in &messages {
            match message["type"].as_str().unwrap() {
                "frame" | "picture" | "still" => assert_eq!(drawn_in(message), drawn, "{case:?}"),
                "show" => assert_eq!(message["picture"], messages[0]["id"], "{case:?}"),
                "buddy" => assert_eq!(message["name"], "Momo", "{case:?}"),
                _ => {}
            }
        }

        let output = all_output(home, args, (40, 10));
        assert_eq!(drawn_on_screen(&output), [drawn], "{case:?}");
    }
}

/// Both views load a pet once and keep its pictures themselves.
#[test]
fn a_pet_that_is_drawn_stays_when_a_buddy_hatches_beside_it() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    let stream = Stream::start(home, &[]);
    assert_eq!(drawn_in(&stream.until_state(0)[0]), "mine");
    let size = (40, 10);
    let (mut child, _tty, mut master) = watch_sized(home, &[], size);
    let output = read_in_background(master.try_clone().unwrap());
    let mut written = Vec::new();
    let mut screen_until = |color: [u8; 3]| {
        let (wanted, start) = (code(color, true), written.len());
        // The view never stops writing, so this is for the whole wait.
        let deadline = Instant::now() + LIMIT;
        while !written[start..].ends_with(&wanted) {
            let left = deadline.saturating_duration_since(Instant::now());
            written.push(output.recv_timeout(left).unwrap_or_else(|_| {
                let screen = screen(&String::from_utf8_lossy(&written), size);
                panic!("the view never drew the color {color:?}. The last screen:\n{screen}")
            }));
        }
        String::from_utf8_lossy(&written[start..]).into_owned()
    };
    assert_eq!(drawn_on_screen(&screen_until(color(0, 0, 200))), ["mine"]);

    // A session waits from then on too, which shows that both have read the logs.
    let events = home.join("events");
    fs::create_dir(&events).unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let mut log = String::new();
    for (kind, session, at) in [
        ("hatched", "", 1),
        ("needs_you", "s", now.as_millis() as u64),
    ] {
        let mut event = json!({
            "v": 1, "id": kind, "device": "elsewhere", "device_label": "desk", "at": at,
            "host": "claude", "session": session, "project": "", "kind": kind,
        });
        if kind == "hatched" {
            event["buddy"] = json!(desk::OWN);
            event["name"] = json!("Momo");
            event["species"] = json!("ember");
        }
        log += &format!("{event}\n");
    }
    fs::write(events.join("draft"), log).unwrap();
    fs::rename(events.join("draft"), events.join("elsewhere.jsonl")).unwrap();

    let messages = stream.until_state(1);
    let types = types(&messages);
    assert!(types.contains(&"buddy"), "{types:?}");
    assert!(
        !types.contains(&"frame") && !types.contains(&"still"),
        "{types:?}"
    );
    let screen = drawn_on_screen(&screen_until(color(6, 0, 200)));
    assert!(screen.iter().all(|drawn| *drawn == "mine"), "{screen:?}");
    assert_eq!(
        status(home)["looks"]["drawn"],
        json!({"kind": "pet", "id": "mine"})
    );
    master.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}
