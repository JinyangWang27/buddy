//! Writes down what the real binary says to other programs: the stream of `buddy frames`, the answers of `buddy open`,
//! `buddy status --json` and `buddy notes --sessions`. The files are in `tests/contract/`, and `desktop/core/tests/contract.rs` reads them with
//! the parsers of the desktop pet. Those in `tests/contract/mod/` are what the tests of `claude-mod/` replay.
//! `tests/contract/README.md` tells how to write them anew.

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

use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use sheet::{install, png, sheet_size};

/// With this variable set, the files are written instead of compared.
const WRITE: &str = "BUDDY_WRITE_CONTRACT";
/// When to give up on a message. Only a failing test waits this long.
const LIMIT: Duration = Duration::from_secs(30);
/// The same for a pose. Those that are waited for come back at least every 40 seconds.
const POSE_LIMIT: Duration = Duration::from_secs(180);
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
         cd desktop && cargo test -p buddy-desktop-core --test contract\nand give them to the tests of claude-mod, \
         with\n    python3 claude-mod/tests/record.py > claude-mod/tests/recorded.ts",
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

/// The line of a log with which the user evolves that Buddy.
fn evolved(device: &str, form: &str, at: u64) -> String {
    let event = json!({
        "v": 1, "id": format!("evolve-{form}"), "device": device, "device_label": "desk", "at": at, "host": "",
        "session": "", "project": "", "kind": "evolved", "buddy": BUDDY, "form": form,
    });
    format!("{event}\n")
}

/// Turns that were long enough to earn something. Ten are enough for level 2.
fn turns(device: &str, count: u64) -> String {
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
    (0..count).map(turn).collect()
}

/// Turns of several sessions and days, as only a hundred of a session count on a day.
fn many_turns(device: &str, count: u64) -> String {
    let turn = |i: u64| {
        let (session, at) = (format!("{device}-{}", i / 100), LONG_AGO + i * 300_000);
        event(
            device,
            &format!("{device}-begin-{i}"),
            &session,
            "working",
            at,
        ) + &event(
            device,
            &format!("{device}-end-{i}"),
            &session,
            "finished",
            at + 20_000,
        )
    };
    (0..count).map(turn).collect()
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
    fn start(home: &Path, args: &[&str]) -> Self {
        let mut command = command(home, &[&["frames"], args].concat());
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

    /// The next line, whatever it is. `wanted` is what the caller looks for until `deadline`.
    fn next(&self, deadline: Instant, wanted: &str) -> String {
        let left = deadline.saturating_duration_since(Instant::now());
        self.lines
            .recv_timeout(left)
            .unwrap_or_else(|_| panic!("no {wanted} came: {:?}", self.kept))
    }

    /// Reads on until a line of this type, the last one of what a step changes. All of that comes at once.
    fn read_to(&mut self, last: &str) {
        let deadline = Instant::now() + LIMIT;
        loop {
            let line = self.next(deadline, last);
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

fn parsed(line: &str) -> Value {
    serde_json::from_str(line).expect("a line is not JSON")
}

fn kind(line: &str) -> String {
    let message = parsed(line);
    message["type"].as_str().expect("a line has no type").into()
}

#[test]
fn the_stream_says_what_the_file_holds() {
    let dir = tempdir().unwrap();
    let home = dir.path().join("home");
    let began = now();
    let at = began - AGE;

    // Without a data directory, nobody knows whether the desktop pet is wanted.
    let mut stream = Stream::start(&home, &[]);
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
    let own = turns(OWN, 10)
        + &event(OWN, &id(1), "s1", "finished", at)
        + &event(OWN, &id(2), "s2", "working", began);
    put(&log(OWN), &own);
    stream.read_to("level");
    // On another one a session waits. The ID of the other bottle is none that Buddy makes.
    let other = event(OTHER, &id(3), "s3", "needs_you", at)
        + &event(OTHER, "strange", "s4", "finished", at);
    put(&log(OTHER), &other);
    stream.read_to("state");
    // Work on a third one arrives, which crosses a milestone. Its first ten turns have the IDs of those above, so they
    // count once.
    put(&log("work"), &turns("work", 100));
    stream.read_to("level");
    // The session goes on, and the next milestone makes an evolution ready.
    let other = other + &event(OTHER, &id(5), "s3", "working", began);
    put(&log(OTHER), &other);
    stream.read_to("level");
    put(&log("more"), &many_turns("more", 400));
    stream.read_to("level");
    // The user starts it on this device.
    put(&log(OWN), &(own + &evolved(OWN, "evolved", now())));
    stream.read_to("form");
    fs::write(home.join("form.json"), "{\"effects\":false}").unwrap();
    stream.read_to("form");
    // The Buddy is gone, and it looks like one that never hatched.
    fs::remove_file(log("elsewhere")).unwrap();
    stream.read_to("still");
    put(&log("damaged"), "no event\n");
    stream.read_to("state");
    // A note was taken for this session before its turn ended.
    let notes = json!([noted("s1", at - 1, "check the lock file too")]);
    put(&home.join("session-notes.json"), &notes.to_string());
    stream.read_to("state");
    check("stream.jsonl", &stream.fixed(began));
}

/// What is kept of a note for a session.
fn noted(session: &str, at: u64, text: &str) -> Value {
    json!({"host": "claude", "session": session, "at": at, "text": text})
}

/// Seen from inside a session whose turn has ended: its own bottle is left out, and its notes are in the state.
#[test]
fn the_stream_of_a_session_says_what_the_file_holds() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    let began = now();
    let at = began - AGE;
    fs::create_dir(home.join("events")).unwrap();
    fs::write(home.join("device-id"), OWN).unwrap();
    fs::write(home.join("device-name"), "desk").unwrap();
    let own =
        event(OWN, &id(1), &id(9), "finished", at) + &event(OWN, &id(2), "s2", "finished", at);
    let log = home.join(format!("events/{OWN}.jsonl"));
    put(&log, &own);
    let notes = json!([
        noted(&id(9), at - 3, "ask about the flag"),
        noted(&id(9), at - 2, "check the lock file too"),
        noted("s2", at - 1, "look at the log"),
    ]);
    put(&home.join("session-notes.json"), &notes.to_string());
    let mut stream = Stream::start(home, &[&format!("--from={}", id(9))]);
    stream.read_to("state");
    // It goes on.
    put(&log, &(own + &event(OWN, &id(3), &id(9), "working", began)));
    stream.read_to("state");
    check("stream-from.jsonl", &stream.fixed(began));
}

#[test]
fn the_stream_of_a_pet_of_the_users_own_says_what_the_file_holds() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    install(home, "mine", "sheet.png", &small_sheet());
    install(home, "torn", "sheet.png", b"no picture");
    put(&home.join("look.json"), &look("torn"));
    let mut stream = Stream::start(home, &[]);
    stream.read_to("state");
    // The notice is taken back with the pet that can be drawn.
    put(&home.join("look.json"), &look("mine"));
    stream.read_to("still");
    check("stream-own-pet.jsonl", &stream.fixed(now()));
}

/// An evolution that is played again, of a species and of a pet of the user's own that looks the same in both forms.
#[test]
fn an_evolution_that_is_played_again_is_what_the_files_hold() {
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::create_dir(home.join("events")).unwrap();
    let log = hatched() + &many_turns("work", 500) + &evolved("work", "evolved", LONG_AGO);
    fs::write(home.join("events/work.jsonl"), log).unwrap();
    let again = || {
        let text = printed(&mut command(home, &["frames", "--again=evolved"]));
        text.lines().map(String::from).collect::<Vec<_>>()
    };
    check("again.jsonl", &again());
    install(home, "mine", "sheet.png", &small_sheet());
    fs::write(home.join("form.json"), "{\"effects\":false}").unwrap();
    check("again-own-pet.jsonl", &again());
}

/// What a command prints that succeeds and has nothing to complain about.
fn printed(command: &mut Command) -> String {
    let output = command.output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && errors.is_empty(),
        "{}: {errors}",
        output.status
    );
    String::from_utf8(output.stdout).unwrap()
}

/// The only line a command prints.
fn only_line(command: &mut Command) -> String {
    let text = printed(command);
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
        hatched() + &turns("elsewhere", 10),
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
    fs::write(home.join("form.json"), "no object").unwrap();
    lines.push(status(home));

    // One evolution is done, and another one is ready.
    fs::remove_file(home.join("form.json")).unwrap();
    fs::write(home.join("look.json"), look("mine")).unwrap();
    let work = many_turns("work", 2000) + &evolved("work", "evolved", LONG_AGO);
    fs::write(home.join("events/work.jsonl"), work).unwrap();
    lines.push(status(home));

    // This device shows an earlier form.
    fs::write(home.join("form.json"), "{\"form\":\"hatchling\"}").unwrap();
    lines.push(status(home));
    check("status.jsonl", &lines);
}

#[test]
fn the_sessions_for_a_note_are_what_the_file_holds() {
    let list = |home: &Path| only_line(&mut command(home, &["notes", "--sessions"]));
    let dir = tempdir().unwrap();
    let home = dir.path();
    let mut lines = vec![list(home)];

    fs::create_dir(home.join("events")).unwrap();
    fs::write(home.join("device-id"), OWN).unwrap();
    let (now, half) = (now(), 30_000);
    // The IDs of the last two are alike up to their ends, so they show as a whole.
    let log = [
        event(OWN, "1", &id(1), "finished", now - AGE),
        event(OWN, "2", &id(2), "working", now - 7 * 60_000 - half),
        event(OWN, "3", &id(2), "working", now - 1000),
        event(OWN, "4", &id(3), "needs_you", now - AGE),
        event(OWN, "5", &id(4), "working", now - 8 * 60_000 - half),
        event(OWN, "6", &id(5), "working", now - 8 * 60_000 - half),
        event(OTHER, "7", &id(6), "needs_you", now - AGE),
        event(OWN, "8", &id(7), "working", now - AGE),
        event(OWN, "9", &id(8), "ended", now - AGE),
    ];
    fs::write(home.join(format!("events/{OWN}.jsonl")), log.concat()).unwrap();
    let names = json!([{"host": "claude", "session": id(3), "name": "login"}]);
    fs::write(home.join("session-names.json"), names.to_string()).unwrap();
    lines.push(list(home));

    // Absolute on every system. Nothing has to be there.
    let root = if cfg!(windows) { "C:/" } else { "/" };
    let started = |number: u8, folder: &str| json!({"host": "claude", "session": id(number), "folder": format!("{root}{folder}")});
    // A folder in another one, and one without a session.
    let folders = ["data/web", "data/web/app", "data/docs"];
    let folders = folders.map(|folder| json!({"path": format!("{root}{folder}")}));
    let started = json!([
        started(1, "data/web"),
        started(2, "data/web/app/src"),
        started(3, "data")
    ]);
    fs::write(home.join("note-folders.json"), json!(folders).to_string()).unwrap();
    fs::write(home.join("session-folders.json"), started.to_string()).unwrap();
    lines.push(list(home).replace(&format!("\"{root}"), "\"/"));
    check("note-sessions.jsonl", &lines);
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

    // Two notes were taken before this session asked, and one after it.
    note(OWN, &id(10), "needs_you");
    let noted =
        |text: &str, at: u64| json!({"host": "claude", "session": id(10), "at": at, "text": text});
    let notes = json!([
        noted("check the lock file too", now() - AGE - 120_000),
        noted("ask about the flag", now() - AGE - 60_000),
        noted("not yet", now()),
    ]);
    fs::write(desk.path("home/session-notes.json"), notes.to_string()).unwrap();
    // The bottle, and then the session that still waits.
    for _ in 0..2 {
        lines.push(only_line(&mut desk.open(&[&chosen(10)])));
    }
    check("open.jsonl", &lines);
}

/// The age of an event of the mod's recordings. For the next 55 seconds, longer than `LIMIT`, its text tells the same.
fn minutes(minutes: u64) -> u64 {
    minutes * 60_000 + 5_000
}

/// A data directory with one session per entry, all on another device: its project, what it does, and since when.
fn sessions(began: u64, sessions: &[(&str, &str, u64)]) -> TempDir {
    let dir = tempdir().unwrap();
    let line = |(number, (project, kind, age)): (u8, &(&str, &str, u64))| {
        let id = id(number);
        let event = json!({
            "v": 1, "id": id, "device": OTHER, "device_label": "laptop", "at": began - age, "host": "claude",
            "session": id, "project": project, "kind": kind,
        });
        format!("{event}\n")
    };
    let log: String = (1..).zip(sessions).map(line).collect();
    fs::create_dir(dir.path().join("events")).unwrap();
    fs::write(dir.path().join("events/other.jsonl"), log).unwrap();
    dir
}

const CALM: [(&str, &str, u64); 2] = [("site", "working", 0), ("docs", "working", 60_000)];

fn waiting() -> [(&'static str, &'static str, u64); 3] {
    [
        ("site", "finished", minutes(7)),
        ("buddy", "needs_you", minutes(2)),
        ("docs", "working", 0),
    ]
}

/// The rows of a species in a `frame` or a `still`, each with the bytes of its pixels.
fn rows(line: &str) -> Vec<Vec<u8>> {
    let message = parsed(line);
    let pixels = STANDARD.decode(message["pixels"].as_str().unwrap());
    let width = message["width"].as_u64().unwrap() as usize;
    let rows = pixels.unwrap();
    rows.chunks(width * 4).map(<[u8]>::to_vec).collect()
}

/// Tells a pose by the rows of a frame and those of the pet at rest.
type IsPose = fn(&[Vec<u8>], &[Vec<u8>]) -> bool;

impl Stream {
    /// The start of the stream, up to the first state. In place of the first frame, which can show any pose, it has the
    /// first of these poses, and the others follow at the end. Each is a frame that the program really sent, sooner or
    /// later.
    fn with_poses(mut self, poses: &[IsPose]) -> Vec<String> {
        self.read_to("state");
        let still = self.kept.iter().find(|line| kind(line) == "still");
        let still = rows(still.unwrap());
        let mut found = vec![None; poses.len()];
        let deadline = Instant::now() + POSE_LIMIT;
        while found.contains(&None) {
            let line = self.next(deadline, "frame with the pose");
            // Once a minute, a text gets older.
            if kind(&line) != "frame" {
                continue;
            }
            let frame = rows(&line);
            for (found, is_pose) in found.iter_mut().zip(poses) {
                if is_pose(&frame, &still) {
                    found.get_or_insert(line.clone());
                }
            }
        }
        let mut found = found.into_iter().flatten();
        let first = self.kept.iter().position(|line| kind(line) == "frame");
        self.kept[first.unwrap()] = found.next().unwrap();
        self.kept.extend(found);
        std::mem::take(&mut self.kept)
    }
}

/// Puts `FIXED` in place of the time `began`.
fn fix_times(lines: &mut [String], began: u64) {
    for line in lines {
        for age in [minutes(2), minutes(7)] {
            let at = |time: u64| format!("\"at\":{}", time - age);
            *line = line.replace(&at(began), &at(FIXED));
        }
    }
}

fn is_at_rest(frame: &[Vec<u8>], still: &[Vec<u8>]) -> bool {
    frame == still
}

/// Whether a waiting species breathes in, without wind and with open eyes, as at rest. Then only the arm can differ.
fn waves(frame: &[Vec<u8>], still: &[Vec<u8>]) -> bool {
    /// The rows above the body.
    const TOP: usize = 5;
    const EYES: [u8; 4] = [44, 62, 58, 255];
    let dark = |rows: &[Vec<u8>]| {
        let pixels = rows.iter().flat_map(|row| row.as_chunks::<4>().0);
        pixels.filter(|pixel| **pixel == EYES).count()
    };
    frame[..TOP] == still[..TOP] && dark(frame) == dark(still)
}

/// Whether the hand of an infant is in the farther one of its two places.
fn is_hand_out(frame: &[Vec<u8>]) -> bool {
    const FARTHER: usize = 16;
    frame.iter().any(|row| row[FARTHER * 4 + 3] > 0)
}

#[test]
fn the_mod_replays_a_calm_species() {
    let dir = sessions(now(), &CALM);
    let stream = Stream::start(dir.path(), &[]);
    check("mod/calm.jsonl", &stream.with_poses(&[is_at_rest]));
}

#[test]
fn the_mod_replays_a_species_that_waves() {
    let began = now();
    let dir = sessions(began, &waiting());
    let stream = Stream::start(dir.path(), &[]);
    let mut lines = stream.with_poses(&[
        |frame, still| waves(frame, still) && is_hand_out(frame),
        |frame, still| waves(frame, still) && !is_hand_out(frame),
    ]);
    fix_times(&mut lines, began);
    check("mod/waiting.jsonl", &lines);
}

/// Seen from inside a session that has finished, beside one that waits. Both have notes.
#[test]
fn the_mod_replays_notes() {
    let began = now();
    let dir = tempdir().unwrap();
    let home = dir.path();
    fs::create_dir(home.join("events")).unwrap();
    fs::write(home.join("device-id"), OWN).unwrap();
    fs::write(home.join("device-name"), "desk").unwrap();
    let log = event(OWN, &id(1), &id(9), "finished", began - minutes(7))
        + &event(OWN, &id(2), "s2", "needs_you", began - minutes(2));
    fs::write(home.join(format!("events/{OWN}.jsonl")), log).unwrap();
    let before = began - minutes(8);
    let notes = json!([
        noted(&id(9), before, "ask about the flag"),
        noted("s2", before, "check the lock file too"),
    ]);
    fs::write(home.join("session-notes.json"), notes.to_string()).unwrap();
    let stream = Stream::start(home, &[&format!("--from={}", id(9))]);
    let mut lines = stream.with_poses(&[|frame, still| waves(frame, still) && is_hand_out(frame)]);
    fix_times(&mut lines, began);
    check("mod/notes.jsonl", &lines);
}

#[test]
fn the_mod_replays_a_hatched_buddy() {
    let dir = sessions(now(), &CALM);
    fs::write(dir.path().join("events/elsewhere.jsonl"), hatched()).unwrap();
    let stream = Stream::start(dir.path(), &[]);
    check("mod/hatched.jsonl", &stream.with_poses(&[is_at_rest]));
}

#[test]
fn the_mod_replays_a_pet_that_is_missing() {
    let dir = sessions(now(), &CALM);
    let stream = Stream::start(dir.path(), &["--pet=nobody"]);
    check("mod/no-pet.jsonl", &stream.with_poses(&[is_at_rest]));
}

/// Two frames in every row, each a block of 32 by 40 pixels with a gradient.
fn block_sheet() -> Vec<u8> {
    let (width, height) = sheet_size(9);
    let pixel = |i: u32| {
        let (x, y) = (i % width, i / width);
        let (column, row) = (x / 192, y / 208);
        match (x % 192, y % 208) {
            (x @ 80..112, y @ 90..130) if column < 2 => {
                [(x - 80) * 8, (y - 90) * 6, row * 20 + column * 90, 255].map(|v| v as u8)
            }
            _ => [0; 4],
        }
    };
    let pixels: Vec<u8> = (0..width * height).flat_map(pixel).collect();
    png(&pixels, (width, height))
}

/// A mood starts with its first picture, and one is only named when another was shown before. So two pictures always
/// take turns, whatever a slow machine misses. Each lasts a quarter of a second. A machine that looked exactly every
/// half second, again and again, would see only one of them, and then this test fails after its 30 seconds.
#[test]
fn the_mod_replays_a_pet_of_the_users_own() {
    let began = now();
    let dir = sessions(began, &waiting());
    install(dir.path(), "block", "sheet.png", &block_sheet());
    let mut stream = Stream::start(dir.path(), &["--pet=block"]);
    stream.read_to("state");
    let deadline = Instant::now() + LIMIT;
    // Each picture twice.
    while stream
        .kept
        .iter()
        .filter(|line| kind(line) == "show")
        .count()
        < 4
    {
        let line = stream.next(deadline, "show");
        // Once a minute, a text gets older.
        if ["picture", "show"].contains(&kind(&line).as_str()) {
            stream.kept.push(line);
        }
    }
    let mut lines = std::mem::take(&mut stream.kept);
    fix_times(&mut lines, began);
    check("mod/own-pet.jsonl", &lines);
}

/// The sessions are on another device, so nothing is jumped to and no terminal is needed.
#[test]
fn the_mod_replays_answers_of_buddy_open() {
    let open = |home: &TempDir| only_line(&mut command(home.path(), &["open"]));
    let asks = sessions(now(), &[("buddy", "needs_you", minutes(2))]);
    // A bottle, and then the session that still waits.
    check("mod/answers.jsonl", &[open(&asks), open(&asks)]);
    let calm = sessions(now(), &CALM);
    check("mod/no-answer.jsonl", &[open(&calm)]);
}
