//! Writes down what the real binary says to other programs: the stream of `buddy frames`, the answers of `buddy open`
//! and `buddy status --json`. The files are in `tests/contract/`, and `desktop/core/tests/contract.rs` reads them with
//! the parsers of the desktop pet. `tests/contract/README.md` tells how to write them anew.

#[cfg(unix)]
#[path = "watch/desk.rs"]
#[allow(dead_code, reason = "its other half is for `buddy watch`")]
mod desk;
#[cfg(unix)]
mod executable;
mod sheet;
#[cfg(unix)]
mod terminal;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

use serde_json::{Value, json};
use tempfile::tempdir;

use sheet::{install, png, sheet_size};

/// With this variable set, the files are written instead of compared.
const WRITE: &str = "BUDDY_WRITE_CONTRACT";
/// When to give up on a message. Only a failing test waits this long.
const LIMIT: Duration = Duration::from_secs(30);
/// What stands in the files for the moment at which a test began, in milliseconds since the Unix epoch.
const FIXED: u64 = 1_800_000_000_000;
/// Long before that. Nothing about these events depends on the clock.
const LONG_AGO: u64 = 1_700_000_000_000;
/// An age that is told as "1h ago" for the next half hour, so that a slow machine tells the same.
const AGE: u64 = 90 * 60_000;

const OWN: &str = "00000000-0000-4000-8000-00000000000a";
const OTHER: &str = "00000000-0000-4000-8000-00000000000b";
const BUDDY: &str = "00000000-0000-4000-8000-0000000000ff";

fn id(number: u8) -> String {
    format!("00000000-0000-4000-8000-0000000000{number:02x}")
}

/// Compares these lines with a file, byte for byte, or writes it.
fn check(name: &str, lines: &[String]) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/contract")
        .join(name);
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    if env::var_os(WRITE).is_some() {
        fs::write(path, text).unwrap();
        return;
    }
    let kept = fs::read_to_string(&path).unwrap_or_default();
    if kept == text {
        return;
    }
    let same = kept
        .lines()
        .zip(lines)
        .take_while(|(kept, line)| kept == line);
    let at = same.count();
    panic!(
        "tests/contract/{name} is not what buddy writes now, from line {} on.\n file: {}\nbuddy: {}\n\
         Other programs read this. If the change is meant, write the files anew with\n    \
         {WRITE}=1 cargo test --test contract\nThen see whether the desktop pet still understands them, with\n    \
         cd desktop && cargo test -p buddy-desktop-core --test contract",
        at + 1,
        kept.lines().nth(at).unwrap_or("(nothing)"),
        lines.get(at).map_or("(nothing)", String::as_str),
    );
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_millis() as u64
}

/// Puts a file in place as a whole, so that a stream never sees half of it.
fn put(path: &Path, content: &str) {
    let draft = path.with_extension("draft");
    fs::write(&draft, content).unwrap();
    fs::rename(draft, path).unwrap();
}

/// One line of an event log.
fn event(device: &str, id: &str, session: &str, kind: &str, at: u64) -> String {
    let event = json!({
        "v": 1, "id": id, "device": device, "device_label": "laptop", "at": at, "host": "claude",
        "session": session, "project": "web", "kind": kind,
    });
    format!("{event}\n")
}

/// The line of a log with which a Buddy hatches.
fn hatched() -> String {
    let event = json!({
        "v": 1, "id": "hatch", "device": "elsewhere", "device_label": "desk", "at": LONG_AGO, "host": "",
        "session": "", "project": "", "kind": "hatched", "buddy": BUDDY, "name": "Momo", "species": "ember",
    });
    format!("{event}\n")
}

/// Ten turns that were long enough to earn something, which is enough for level 2.
fn turns(device: &str) -> String {
    let turn = |i: u64| {
        let at = LONG_AGO + i * 60_000;
        event(device, &format!("begin-{i}"), "turns", "working", at)
            + &event(
                device,
                &format!("end-{i}"),
                "turns",
                "finished",
                at + 20_000,
            )
    };
    (0..10).map(turn).collect()
}

/// The sheet of a pet with a single frame of 8 by 8 pixels, the smallest that counts. Its first pixel is translucent.
fn small_sheet() -> Vec<u8> {
    let (width, height) = sheet_size(9);
    let pixel = |i: u32| match (i % width, i / width) {
        (60, 100) => [200, 40, 40, 128],
        (60..68, 100..108) => [200, 40, 40, 255],
        _ => [0; 4],
    };
    let pixels: Vec<u8> = (0..width * height).flat_map(pixel).collect();
    png(&pixels, (width, height))
}

fn look(pet: &str) -> String {
    json!({"kind": "pet", "id": pet}).to_string()
}

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .stdin(Stdio::null());
    command
}

/// A running stream, and what it said without the frames after the first: how many there are depends on the machine.
struct Stream {
    child: Child,
    lines: Receiver<String>,
    kept: Vec<String>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Stream {
    fn start(home: &Path) -> Self {
        let mut command = command(home, &["frames"]);
        let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let (sender, lines) = channel();
        thread::spawn(move || {
            let lines = stdout.lines().map_while(Result::ok);
            lines
                .map(|line| sender.send(line))
                .take_while(Result::is_ok)
                .for_each(drop);
        });
        Self {
            child,
            lines,
            kept: Vec::new(),
        }
    }

    /// Reads on until a line of this type, the last one of what a step changes. All of that comes at once.
    fn read_to(&mut self, last: &str) {
        let deadline = Instant::now() + LIMIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .lines
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("no {last} came: {:?}", self.kept));
            let kind = kind(&line);
            if kind != "frame" || !self.kept.iter().any(|line| self::kind(line) == "frame") {
                self.kept.push(line);
            }
            if kind == last {
                return;
            }
        }
    }

    /// What it said, with the time `began` replaced by `FIXED` and the pixels of the frame by those of the pet at rest.
    fn fixed(&self, began: u64) -> Vec<String> {
        let pixels = |wanted: &str| {
            let line = self.kept.iter().find(|line| kind(line) == wanted).unwrap();
            let message: Value = serde_json::from_str(line).unwrap();
            message["pixels"].as_str().unwrap().to_string()
        };
        // It moves, so which pose comes first depends on how long the start took.
        let (moving, still) = (pixels("frame"), pixels("still"));
        assert_eq!(moving.len(), still.len());
        let at = |time: u64| format!("\"at\":{time}");
        let fix = |line: &String| {
            line.replace(&moving, &still)
                .replace(&at(began - AGE), &at(FIXED - AGE))
        };
        self.kept.iter().map(fix).collect()
    }
}

fn kind(line: &str) -> String {
    let message: Value = serde_json::from_str(line).expect("a line is not JSON");
    message["type"].as_str().expect("a line has no type").into()
}

#[test]
fn the_stream_says_what_the_file_holds() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let began = now();
    let at = began - AGE;

    // Without a data directory, nobody knows whether the desktop pet is wanted.
    let mut stream = Stream::start(&home);
    stream.read_to("state");
    // It appears as a whole.
    let draft = dir.path().join("draft");
    fs::create_dir_all(draft.join("events")).unwrap();
    fs::write(draft.join("device-id"), OWN).unwrap();
    fs::write(draft.join("device-name"), "desk").unwrap();
    let names = json!([{"host": "claude", "session": "s1", "name": "login"}]);
    fs::write(draft.join("session-names.json"), names.to_string()).unwrap();
    fs::rename(draft, &home).unwrap();
    stream.read_to("desktop");
    fs::write(home.join("desktop-off"), "").unwrap();
    stream.read_to("desktop");

    // A Buddy that hatched long ago naps.
    let log = |name: &str| home.join(format!("events/{name}.jsonl"));
    put(&log("elsewhere"), &hatched());
    stream.read_to("state");
    // This device has something finished, works on, and has earned a level.
    let own = turns(OWN)
        + &event(OWN, &id(1), "s1", "finished", at)
        + &event(OWN, &id(2), "s2", "working", began);
    put(&log(OWN), &own);
    stream.read_to("state");
    // On another one a session waits. The ID of the other bottle is none that Buddy makes.
    let other = event(OTHER, &id(3), "s3", "needs_you", at)
        + &event(OTHER, "strange", "s4", "finished", at);
    put(&log(OTHER), &other);
    stream.read_to("state");
    // The Buddy is gone, and it looks like one that never hatched.
    fs::remove_file(log("elsewhere")).unwrap();
    stream.read_to("still");
    put(&log("damaged"), "no event\n");
    stream.read_to("state");
    check("stream.jsonl", &stream.fixed(began));
}

#[test]
fn the_stream_of_a_pet_of_the_users_own_says_what_the_file_holds() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    install(home, "mine", "sheet.png", &small_sheet());
    install(home, "torn", "sheet.png", b"no picture");
    put(&home.join("look.json"), &look("torn"));
    let mut stream = Stream::start(home);
    stream.read_to("state");
    // The notice is taken back with the pet that can be drawn.
    put(&home.join("look.json"), &look("mine"));
    stream.read_to("still");
    check("stream-own-pet.jsonl", &stream.fixed(now()));
}

/// The only line a command prints.
fn only_line(command: &mut Command) -> String {
    let output = command.output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && errors.is_empty(),
        "{}: {errors}",
        output.status
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let line = text.strip_suffix('\n').unwrap();
    assert!(!line.contains('\n'), "{text}");
    line.into()
}

#[test]
fn the_status_says_what_the_file_holds() {
    let status = |home: &Path| {
        let line = only_line(&mut command(home, &["status", "--json"]));
        let directory = serde_json::to_string(home.to_str().unwrap()).unwrap();
        assert!(line.contains(&directory), "{line}");
        line.replace(&directory, "\"/data/buddy\"")
    };
    let dir = tempdir().unwrap();
    let home = dir.path();
    let mut lines = vec![status(home)];

    fs::create_dir(home.join("events")).unwrap();
    fs::write(
        home.join("events/elsewhere.jsonl"),
        hatched() + &turns("elsewhere"),
    )
    .unwrap();
    install(home, "mine", "sheet.png", &small_sheet());
    install(home, "torn", "sheet.png", b"no picture");
    fs::write(home.join("look.json"), look("mine")).unwrap();
    let window = |used: f64| json!({"used_percentage": used, "resets_at": now() / 1000 + 86_400});
    let usage = json!([{"session": "s", "at": now() - AGE, "five_hour": window(24.0), "seven_day": window(41.0)}]);
    fs::write(home.join("usage.json"), usage.to_string()).unwrap();
    lines.push(status(home));

    fs::write(home.join("look.json"), look("torn")).unwrap();
    lines.push(status(home));
    check("status.jsonl", &lines);
}

/// The stand-in for `tmux` is a shell script, as in the other tests of a jump.
#[cfg(unix)]
#[test]
fn open_answers_what_the_file_holds() {
    use desk::Desk;

    let pane = |number: u8, pane: Value| {
        let mut entry = json!({"host": "claude", "session": id(number)});
        entry
            .as_object_mut()
            .unwrap()
            .extend(pane.as_object().unwrap().clone());
        entry
    };
    let tmux = |name: &str, inferred: bool| json!({"terminal": "tmux", "pane": name, "socket": "/tmp/t/default", "inferred": inferred});
    let app = json!({"terminal": "app", "id": "org.example.nobody", "name": "Example"});
    let panes = json!([
        pane(1, tmux("%1", false)),
        pane(2, tmux("%1", true)),
        pane(3, tmux("%2", false)),
        pane(4, app),
    ]);
    let desk = Desk::new(OWN, &panes.to_string());
    desk.stub("tmux", "case \"$*\" in *%2) exit 1;; esac");
    fs::remove_file(desk.path(&format!("home/events/{OWN}.jsonl"))).unwrap();
    let ago = u128::from(AGE / 1000);
    // The events have the IDs of their sessions.
    let note = |device: &str, id: &str, kind: &str| {
        if kind == "finished" {
            desk.note(
                device,
                &format!("begin-{id}"),
                id,
                "web",
                "working",
                ago + 20,
            );
        }
        desk.note(device, id, id, "web", kind, ago);
    };
    for (number, device, kind) in [
        (1, OWN, "needs_you"),
        (2, OWN, "finished"),
        (3, OWN, "needs_you"),
        (4, OWN, "needs_you"),
        (5, OTHER, "needs_you"),
        (6, OWN, "needs_you"),
        (7, OWN, "finished"),
        (8, OTHER, "finished"),
    ] {
        note(device, &id(number), kind);
    }
    note(OWN, "strange", "needs_you");
    desk.note(OWN, "busy", "busy", "web", "working", 0);

    let chosen = |number: u8| format!("--id={}", id(number));
    let from = format!("--from={}", id(6));
    let mut lines: Vec<String> = [
        // The jump works, and nobody knows the app around tmux.
        &[&chosen(1), "--raise"][..],
        // It still waits.
        &[&chosen(1)],
        // A pane that was guessed.
        &[&chosen(2)],
        // The jump fails.
        &[&chosen(3)],
        // Only the app is known, and it does not run.
        &[&chosen(4), "--raise"],
        // The session is on another device.
        &[&chosen(5)],
        // It is the session that asks.
        &[&chosen(6), &from],
        // The last bottle of those that wait. Its ID is none that Buddy makes, and no pane is known.
        &[],
        &["--finished"],
        // None is left.
        &["--finished"],
        // Nobody has this ID.
        &[&chosen(9)],
    ]
    .iter()
    .map(|args| only_line(&mut desk.open(args)))
    .collect();
    let nobody = Desk {
        dir: tempdir().unwrap(),
    };
    lines.push(only_line(&mut nobody.open(&[])));
    check("open.jsonl", &lines);
}
