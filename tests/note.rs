//! Runs the real binary to check `buddy note` and `buddy notes` with folders and logs that are made up. How an entry
//! looks for each text and time is checked beside its code, in `src/view/note/entry.rs`.

#[cfg(unix)]
mod terminal;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

const SESSION: &str = "00000000-0000-4000-8000-000000000001";
const DEVICE: &str = "00000000-0000-4000-8000-00000000000a";

/// A folder with the data directory `home`, which is not there yet, and the folder `vault`.
struct Setup {
    dir: TempDir,
}

impl Setup {
    fn new() -> Self {
        let dir = tempdir().unwrap();
        fs::create_dir(dir.path().join("vault")).unwrap();
        Self { dir }
    }

    /// From its parts, because the program prints a path with the separators of the system.
    fn path(&self, name: &str) -> PathBuf {
        let mut path = self.dir.path().to_path_buf();
        path.extend(name.split('/'));
        path
    }

    fn command<S: AsRef<OsStr>>(&self, args: &[S]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
        command
            .args(args)
            .current_dir(self.dir.path())
            .env("BUDDY_HOME", self.path("home"))
            // Nothing of the person who runs the tests is found.
            .env("HOME", self.dir.path())
            .env("TZ", noon())
            .stdin(Stdio::null());
        command
    }

    /// The exit code, stdout and stderr.
    fn run<S: AsRef<OsStr>>(&self, args: &[S]) -> (i32, String, String) {
        texts(self.command(args).output().unwrap())
    }

    /// The same with this on stdin.
    fn pipe(&self, args: &[&str], input: &[u8]) -> (i32, String, String) {
        let mut command = self.command(args);
        command.stdin(Stdio::piped());
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        // It may not read all of it.
        let _ = child.stdin.take().unwrap().write_all(input);
        texts(child.wait_with_output().unwrap())
    }

    /// Notes `args` and checks the answer.
    fn notes(&self, args: &[&str], answer: &str) {
        let args = [&["note"], args].concat();
        assert_eq!(self.run(&args), said(answer), "{args:?}");
    }

    /// Sends the notes to `vault/Chat.md`.
    fn choose(&self) -> PathBuf {
        let vault = self.path("vault");
        let args = [
            "notes",
            "--folder",
            vault.to_str().unwrap(),
            "--file=Chat.md",
        ];
        let (code, _, errors) = self.run(&args);
        assert_eq!((code, errors.as_str()), (0, ""));
        vault.join("Chat.md")
    }

    /// Checks that a note is refused for this reason, that the text comes back and that no file has changed.
    fn refuses(&self, reason: &str) {
        let before = contents(self.dir.path());
        let expected = format!(
            "buddy note: {reason}. Nothing was noted. The text was:\ncheck the lock file too\nand *this*\n"
        );
        let (code, out, errors) = self.run(&["note", "check the lock", "file too\r\nand *this*\n"]);
        assert_eq!((code, out.as_str(), errors), (1, "", expected));
        assert_eq!(contents(self.dir.path()), before);
    }

    /// What `buddy hook` would have left of a session in the folder `web`.
    fn log(&self) {
        let events = self.path("home/events");
        fs::create_dir_all(&events).unwrap();
        fs::write(self.path("home/device-id"), DEVICE).unwrap();
        let lines = [
            event(DEVICE, SESSION, "claude", "old"),
            event(DEVICE, SESSION, "claude", "web"),
            // Another agent's session may have the same ID.
            event(DEVICE, SESSION, "codex", "wrong"),
        ];
        fs::write(events.join(format!("{DEVICE}.jsonl")), lines.concat()).unwrap();
        let other = "00000000-0000-4000-8000-00000000000b";
        let elsewhere = "00000000-0000-4000-8000-000000000002";
        let line = event(other, elsewhere, "claude", "far");
        fs::write(events.join(format!("{other}.jsonl")), line).unwrap();
    }

    /// Ends the notes of the session and checks the answer. The Markdown file and what is on stdin do not matter to it.
    fn done(&self, answer: &str) {
        assert_eq!(self.end(), said(answer));
    }

    fn end(&self) -> (i32, String, String) {
        self.pipe(&["note", "--done", "--session", SESSION], b"a text")
    }

    /// Adds an event of the session to the log of this device.
    fn event(&self, id: &str, kind: &Value, at: u64) {
        let mut event = json!({
            "v": 1, "id": id, "device": DEVICE, "device_label": "desk", "at": at, "host": "claude",
            "session": SESSION, "project": "web",
        });
        let event = event.as_object_mut().unwrap();
        event.extend(kind.as_object().unwrap().clone());
        let log = self.path(&format!("home/events/{DEVICE}.jsonl"));
        let mut log = fs::OpenOptions::new().append(true).open(log).unwrap();
        let line = format!("{}\n", json!(event));
        log.write_all(line.as_bytes()).unwrap();
    }

    /// The session and the text of each note that is kept, in their order.
    fn kept(&self) -> Vec<(String, String)> {
        let kept = fs::read(self.path("home/session-notes.json")).unwrap();
        let kept: Vec<Value> = serde_json::from_slice(&kept).unwrap();
        let text = |note: &Value, field: &str| note[field].as_str().unwrap().to_owned();
        kept.iter()
            .map(|note| (text(note, "session"), text(note, "text")))
            .collect()
    }

    fn name_session(&self, name: &str) {
        let names = json!([
            {"host": "codex", "session": SESSION, "name": "wrong"},
            {"host": "claude", "session": SESSION, "name": name},
        ]);
        fs::write(self.path("home/session-names.json"), names.to_string()).unwrap();
    }
}

/// A time zone in which it is about noon, so that no day ends during a test.
fn noon() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let hour = i64::try_from(now.as_secs() / 3600 % 24).unwrap();
    format!("XXX{}", hour - 12)
}

fn event(device: &str, session: &str, host: &str, project: &str) -> String {
    let event = json!({
        "v": 1, "id": format!("{device}/{session}/{host}/{project}"), "device": device, "device_label": "desk",
        "at": 1_800_000_000_000_u64, "host": host, "session": session, "project": project, "kind": "working",
    });
    format!("{event}\n")
}

fn texts(output: Output) -> (i32, String, String) {
    let text = |bytes| String::from_utf8(bytes).unwrap();
    let code = output.status.code().unwrap();
    (code, text(output.stdout), text(output.stderr))
}

fn said(answer: &str) -> (i32, String, String) {
    (0, format!("{answer}\n"), String::new())
}

fn failed(reason: &str) -> (i32, String, String) {
    (1, String::new(), format!("{reason}\n"))
}

/// A file with `DAY` for each heading of today and `TIME` for each time of an entry.
fn read(path: &Path) -> String {
    let is_time = |time: &str| {
        let time: Vec<char> = time.chars().collect();
        time.len() == 5 && time[2] == ':' && [0, 1, 3, 4].iter().all(|&i| time[i].is_ascii_digit())
    };
    let shown = |line: &str| {
        if let Some(day) = line.strip_prefix("#### ")
            && day.contains(", ")
            && !day.starts_with("31 February")
        {
            return "DAY\n".into();
        }
        let entry = line
            .strip_prefix("- [ ] `")
            .and_then(|rest| rest.split_once("` "));
        match entry {
            Some((time, text)) if is_time(time) => format!("TIME {text}"),
            _ => line.to_owned(),
        }
    };
    let text = fs::read_to_string(path).unwrap();
    text.split_inclusive('\n').map(shown).collect()
}

/// Every plain file below `dir` with what is in it, and everything else that is there.
fn contents(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            let bytes = match kind.is_file() {
                true => fs::read(entry.path()).unwrap_or_default(),
                false => Vec::new(),
            };
            if kind.is_dir() {
                folders.push(entry.path());
            }
            all.insert(entry.path(), bytes);
        }
    }
    all
}

#[test]
fn the_first_note_works_at_once_and_a_day_is_told_once() {
    let setup = Setup::new();
    setup.notes(&["check", "the lock  file", "too"], "Noted in Buddy.md.");
    setup.notes(&["ask about the flag"], "Noted in Buddy.md.");
    let file = setup.path("home/notes/Buddy.md");
    assert_eq!(
        read(&file),
        "DAY\nTIME check the lock  file too\nTIME ask about the flag\n"
    );
    // Not even an ID for this device.
    let made: Vec<PathBuf> = contents(&setup.path("home")).into_keys().collect();
    assert_eq!(made, [setup.path("home/notes"), file.clone()]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let modes =
            ["home", "home/notes", "home/notes/Buddy.md"].map(|name| mode(&setup.path(name)));
        assert_eq!(modes, [0o700, 0o700, 0o600]);
    }
}

#[test]
fn a_text_comes_from_the_arguments_or_from_a_pipe() {
    let setup = Setup::new();
    let file = setup.choose();
    let noted = "Noted in Chat.md.";
    let several = "one\r\n\r\n#### x\n- [ ] x\n\u{1b}[2J\n";
    let entry = "TIME one\n\n  #### x\n  - [ ] x\n  ?[2J\n";
    setup.notes(&[several], noted);
    assert_eq!(setup.pipe(&["note"], several.as_bytes()), said(noted));
    assert_eq!(setup.pipe(&["note"], b"-x is \"broken\"\n"), said(noted));
    // A lone `-` is stdin too, and with more behind it a text.
    assert_eq!(setup.pipe(&["note", "-"], b"piped\n"), said(noted));
    assert_eq!(setup.pipe(&["note", "--", "-"], b"piped"), said(noted));
    assert_eq!(setup.pipe(&["note", "-", "x"], b"b"), said(noted));
    // With a text in the arguments, stdin is left alone.
    assert_eq!(setup.pipe(&["note", "a"], b"b"), said(noted));
    assert_eq!(
        setup.pipe(&["note", ""], b"b"),
        failed("buddy note: there is nothing to note")
    );
    // An option is one only before the first word.
    setup.notes(&["--", "-x is", "broken"], noted);
    setup.notes(&["--", "- buy milk"], noted);
    setup.notes(&["--", "--", "-x"], noted);
    setup.notes(&["use", "--help", "-x", "--session", "--", "too"], noted);
    setup.notes(&["folder"], noted);
    let expected = format!(
        "DAY\n{entry}{entry}TIME -x is \"broken\"\nTIME piped\nTIME piped\nTIME - x\nTIME a\nTIME -x is broken\nTIME - buy milk\nTIME -- -x\n\
         TIME use --help -x --session -- too\nTIME folder\n"
    );
    assert_eq!(read(&file), expected);
}

#[test]
fn what_is_no_note_is_refused() {
    let setup = Setup::new();
    let nothing = failed("buddy note: there is nothing to note");
    assert_eq!(setup.run(&["note"]), nothing);
    assert_eq!(setup.run(&["note", ""]), nothing);
    assert_eq!(setup.run(&["note", "-"]), nothing);
    assert_eq!(setup.run(&["note", " ", "\n\t"]), nothing);
    assert_eq!(setup.pipe(&["note"], b" \r\n"), nothing);
    let long = |length: &str| {
        failed(&format!(
            "buddy note: the note has {length} bytes, and at most 8192 fit. Nothing was noted"
        ))
    };
    assert_eq!(setup.run(&["note", &"x".repeat(9001)]), long("9001"));
    assert_eq!(setup.run(&["note", &"x".repeat(8191), "x"]), long("8193"));
    // More is not read, and the cut may go through a character.
    let text = "é".repeat(5000);
    assert_eq!(
        setup.pipe(&["note"], text.as_bytes()),
        long("at least 8193")
    );
    let not_text = failed("buddy note: the note is not valid UTF-8. Nothing was noted");
    assert_eq!(setup.pipe(&["note"], b"a\xffb"), not_text);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let args = [OsStr::new("note"), OsStr::from_bytes(b"a\xffb")];
        assert_eq!(setup.run(&args), not_text);
    }
    for args in [
        &["note", "--sesion", SESSION, "a"][..],
        &["note", "-x is broken"],
        &["note", "-x", "is", "broken"],
        &["note", "- buy milk"],
        &["note", "--done"],
        &["note", "--done", "--session", "1"],
        &["note", "--done", "--session", SESSION, "a"],
        &["note", "--session", SESSION, "--done", "-"],
        &["note", "--session", "1", "a"],
        &["note", "--session"],
    ] {
        let (code, out, errors) = setup.run(args);
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
        assert!(errors.contains("--help"), "{errors}");
    }
    assert!(!setup.path("home").exists());
    // The longest that fits, in either way.
    let text = "x".repeat(8192);
    setup.notes(&[&text], "Noted in Buddy.md.");
    assert_eq!(
        setup.pipe(&["note"], text.as_bytes()),
        said("Noted in Buddy.md.")
    );
    let expected = format!("DAY\nTIME {text}\nTIME {text}\n");
    assert_eq!(read(&setup.path("home/notes/Buddy.md")), expected);
}

#[cfg(unix)]
#[test]
fn it_does_not_wait_for_a_text_in_a_terminal() {
    let setup = Setup::new();
    for args in [&["note"][..], &["note", "-"]] {
        let (mut child, _tty, master) = terminal::spawn(setup.command(args), true);
        let output = terminal::read_in_background(master);
        let expected = b"buddy note: there is nothing to note\r\n";
        assert!(terminal::wait_for(&output, expected), "{args:?}");
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }
}

#[test]
fn what_was_in_the_file_stays_and_it_is_the_same_file() {
    let setup = Setup::new();
    let file = setup.choose();
    // More than is read of it, no text at all, and no line break at the end.
    let long = [b"\xff\r\n# Mine\n".as_slice(), &b"text ".repeat(20_000)].concat();
    let old_day = b"#### 31 February, Monday\n- [x] `09:00` old\n".to_vec();
    for (before, start) in [
        (Vec::new(), "DAY\n"),
        (long, "\nDAY\n"),
        (old_day, "DAY\n"),
        (b"no line break".to_vec(), "\nDAY\n"),
    ] {
        fs::write(&file, &before).unwrap();
        #[cfg(unix)]
        let id = {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            // It keeps its permissions too.
            fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
            let file = file.clone();
            move || {
                let found = fs::metadata(&file).unwrap();
                (found.ino(), found.mode() & 0o777)
            }
        };
        #[cfg(unix)]
        let id_before = id();
        setup.notes(&["one"], "Noted in Chat.md.");
        setup.notes(&["two"], "Noted in Chat.md.");
        #[cfg(unix)]
        assert_eq!(id(), id_before);
        let after = fs::read(&file).unwrap();
        assert!(after.starts_with(&before));
        let added = setup.path("added");
        fs::write(&added, &after[before.len()..]).unwrap();
        assert_eq!(read(&added), format!("{start}TIME one\nTIME two\n"));
    }
    // The heading is known again without the line break after it, and after an entry without one.
    let text = fs::read_to_string(&file).unwrap();
    let heading = text.lines().find(|line| line.starts_with("#### ")).unwrap();
    for before in [heading.to_owned(), format!("{heading}\n- [ ] by hand")] {
        fs::write(&file, &before).unwrap();
        setup.notes(&["one"], "Noted in Chat.md.");
        let after = fs::read_to_string(&file).unwrap();
        assert!(after.starts_with(&format!("{before}\n- [ ] `")), "{after}");
        assert_eq!(after.matches("####").count(), 1);
    }
}

/// The text comes last, so that all of them have started and write at nearly the same moment.
#[test]
fn notes_at_once_are_all_there_and_whole() {
    const WRITERS: usize = 16;
    let setup = Setup::new();
    let file = setup.choose();
    for round in 0..5 {
        let _ = fs::remove_file(&file);
        let texts: Vec<String> = (0..WRITERS)
            .map(|n| format!("{round}-{n} {}\nend of {round}-{n}", "x".repeat(8000)))
            .collect();
        let mut children: Vec<_> = (0..WRITERS)
            .map(|_| {
                let mut command = setup.command(&["note"]);
                command.stdin(Stdio::piped());
                command.stdout(Stdio::piped()).stderr(Stdio::piped());
                command.spawn().unwrap()
            })
            .collect();
        let mut pipes: Vec<_> = children
            .iter_mut()
            .map(|child| child.stdin.take().unwrap())
            .collect();
        for (pipe, text) in pipes.iter_mut().zip(&texts) {
            pipe.write_all(text.as_bytes()).unwrap();
        }
        // Each of them reads until its pipe is closed.
        drop(pipes);
        for child in children {
            let answer = self::texts(child.wait_with_output().unwrap());
            assert_eq!(answer, said("Noted in Chat.md."));
        }
        let mut rest = read(&file);
        for text in &texts {
            let entry = format!("TIME {}\n", text.replace('\n', "\n  "));
            assert_eq!(rest.matches(&entry).count(), 1, "{}", &text[..5]);
            rest = rest.replace(&entry, "");
        }
        // Several may have seen a file without the heading, or, on some systems, an entry that was not whole yet.
        assert!(rest.contains("DAY\n"));
        let is_harmless = |line: &str| line == "DAY" || line.is_empty();
        assert!(rest.lines().all(is_harmless), "{rest}");
    }
}

#[test]
fn the_time_is_that_of_the_clock() {
    let setup = Setup::new();
    let minute = || Timestamp::now().as_second() / 60;
    let before = minute();
    let mut command = setup.command(&["note", "a"]);
    let answer = texts(command.env("TZ", "UTC0").output().unwrap());
    let after = minute();
    assert_eq!(answer, said("Noted in Buddy.md."));
    let text = fs::read_to_string(setup.path("home/notes/Buddy.md")).unwrap();
    let written_in = |minute: i64| {
        let time = Timestamp::from_second(minute * 60).unwrap();
        let time = time.to_zoned_datetime(TimeZone::UTC);
        time.strftime("#### %-d %B, %A\n- [ ] `%H:%M` a\n")
            .to_string()
    };
    assert!(
        (before..=after).any(|minute| text == written_in(minute)),
        "{text}"
    );
}

#[test]
fn a_note_names_its_session() {
    let setup = Setup::new();
    setup.log();
    let file = setup.choose();
    let note = |session: &str, answer: &str| {
        setup.notes(
            &["--session", session, "a\nb"],
            &format!("Noted in Chat.md. It comes back with the next bottle of {answer}."),
        );
    };
    note(SESSION, "web");
    setup.name_session("login");
    note(SESSION, "web · login");
    // Nothing in a name controls the terminal.
    setup.name_session("\u{1b}[2J\u{202e}");
    note(SESSION, "web · ?[2J?");
    // One without an event, and one of another device.
    note("00000000-0000-4000-8000-000000000009", "this session");
    note("00000000-0000-4000-8000-000000000002", "this session");
    let session = format!("--session={SESSION}");
    let answer = setup.pipe(&["note", &session], b"-c");
    let expected = "Noted in Chat.md. It comes back with the next bottle of web · ?[2J?.";
    assert_eq!(answer, said(expected));
    // Without the option, no session is looked for.
    setup.notes(&["d"], "Noted in Chat.md.");
    let expected = "DAY\nTIME a\n  b\n  from web\nTIME a\n  b\n  from web · login\nTIME a\n  b\n  from web · ?[2J?\n\
                    TIME a\n  b\nTIME a\n  b\nTIME -c\n  from web · ?[2J?\nTIME d\n";
    assert_eq!(read(&file), expected);
    // Without any log, only the name is known.
    fs::remove_dir_all(setup.path("home/events")).unwrap();
    setup.name_session("login");
    note(SESSION, "login");
}

const OTHER_SESSION: &str = "00000000-0000-4000-8000-000000000009";
const COMES_BACK: &str = "Noted in Buddy.md. It comes back with the next bottle of web · login.";

/// Milliseconds since the Unix epoch.
fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_millis() as u64
}

fn named() -> Setup {
    let setup = Setup::new();
    setup.log();
    setup.name_session("login");
    setup
}

#[test]
fn only_a_note_for_a_session_is_kept_with_its_first_line() {
    let setup = named();
    setup.notes(&["plain"], "Noted in Buddy.md.");
    assert!(!setup.path("home/session-notes.json").exists());
    let before = now();
    setup.notes(&["--session", SESSION, "a \r\nb"], COMES_BACK);
    let kept = fs::read(setup.path("home/session-notes.json")).unwrap();
    let kept: Value = serde_json::from_slice(&kept).unwrap();
    let at = kept[0]["at"].as_u64().unwrap();
    assert!((before..=now()).contains(&at));
    let note = json!({"host": "claude", "session": SESSION, "at": at, "text": "a"});
    assert_eq!(kept, json!([note]));
    setup.notes(&["--session", SESSION, &"é".repeat(130)], COMES_BACK);
    assert_eq!(setup.kept()[1].1, "é".repeat(119) + "…");
    // The whole text is in the file.
    let text = read(&setup.path("home/notes/Buddy.md"));
    assert!(text.contains(&"é".repeat(130)), "{text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = fs::metadata(setup.path("home/session-notes.json")).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
    }
}

#[test]
fn notes_at_once_for_one_session_are_all_kept() {
    let setup = named();
    let mut texts = ["1", "2", "3", "4", "5"];
    let args = |text| ["note", "--session", SESSION, text];
    let children = texts.map(|text| {
        let mut command = setup.command(&args(text));
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        command.spawn().unwrap()
    });
    for child in children {
        let answer = self::texts(child.wait_with_output().unwrap());
        assert_eq!(answer, said(COMES_BACK));
    }
    let mut kept: Vec<String> = setup.kept().into_iter().map(|(_, text)| text).collect();
    kept.sort();
    texts.sort_unstable();
    assert_eq!(kept, texts);
}

/// Checks that a note is in the file and that stderr says why it does not come back. What is there of the notes of
/// sessions stays, byte for byte.
fn is_only_noted(setup: &Setup, text: &str, reason: &str) {
    let before = contents(&setup.path("home"));
    let (code, out, errors) = setup.run(&["note", "--session", SESSION, text]);
    let why = "buddy note: it does not come back with its session";
    assert_eq!(
        (code, out.as_str(), errors),
        (0, "Noted in Buddy.md.\n", format!("{why}: {reason}\n"))
    );
    let file = setup.path("home/notes/Buddy.md");
    let entry = format!("TIME {text}\n  from web · login\n");
    assert!(read(&file).ends_with(&entry));
    let mut after = contents(&setup.path("home"));
    after.insert(file.clone(), before[&file].clone());
    assert_eq!(after, before);
}

#[test]
fn a_note_that_cannot_be_kept_is_in_the_file_all_the_same() {
    let setup = named();
    setup.notes(&["--session", SESSION, "first"], COMES_BACK);
    let file = setup.path("home/session-notes.json");
    let good = fs::read(&file).unwrap();
    // Whether or not it is a list of notes.
    let long = [good.as_slice(), &b" ".repeat(1024 * 1024)].concat();
    fs::write(&file, &long).unwrap();
    let too_long = "session-notes.json not used: it is longer than 1048576 bytes";
    is_only_noted(&setup, "a", too_long);
    let failed_to_end = failed(&format!("buddy note: {too_long}"));
    assert_eq!(setup.end(), failed_to_end);
    assert_eq!(fs::read(&file).unwrap(), long);

    let no_file = "session-notes.json not used: it is a link or no file";
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    is_only_noted(&setup, "b", no_file);
    assert_eq!(setup.end(), failed(&format!("buddy note: {no_file}")));
    fs::remove_dir(&file).unwrap();

    // Another command holds the lock for longer than this one waits.
    fs::write(&file, &good).unwrap();
    let lock = fs::File::open(setup.path("home/session-notes.lock")).unwrap();
    lock.lock().unwrap();
    let busy = "session-notes.lock not used: another `buddy note` holds it";
    is_only_noted(&setup, "c", busy);
    assert_eq!(setup.end(), failed(&format!("buddy note: {busy}")));
    assert_eq!(fs::read(&file).unwrap(), good);
    drop(lock);
    setup.done("1 note of web · login is done. It stays in your file.");
}

#[cfg(unix)]
#[test]
fn a_link_or_a_closed_file_in_place_of_the_kept_notes_stays() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let setup = named();
    setup.notes(&["--session", SESSION, "first"], COMES_BACK);
    let (file, mine) = (setup.path("home/session-notes.json"), setup.path("mine"));
    fs::rename(&file, &mine).unwrap();
    let good = fs::read(&mine).unwrap();
    let no_file = "session-notes.json not used: it is a link or no file";
    for target in [&mine, &setup.path("nowhere")] {
        symlink(target, &file).unwrap();
        is_only_noted(&setup, "a", no_file);
        assert_eq!(setup.end(), failed(&format!("buddy note: {no_file}")));
        assert_eq!(fs::read_link(&file).unwrap(), *target);
        assert_eq!(fs::read(&mine).unwrap(), good);
        fs::remove_file(&file).unwrap();
    }
    // Nothing is closed to root.
    if rustix::process::geteuid().is_root() {
        return;
    }
    fs::rename(&mine, &file).unwrap();
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(&file, 0o000);
    let closed = "session-notes.json not used: Permission denied (os error 13)";
    let (code, out, errors) = setup.run(&["note", "--session", SESSION, "b"]);
    let ended = setup.end();
    mode(&file, 0o600);
    assert_eq!((code, out.as_str()), (0, "Noted in Buddy.md.\n"));
    assert!(errors.ends_with(&format!(": {closed}\n")), "{errors}");
    assert_eq!(ended, failed(&format!("buddy note: {closed}")));
    assert_eq!(fs::read(&file).unwrap(), good);
    // It can be read and not replaced.
    let home = setup.path("home");
    mode(&home, 0o500);
    let ended = setup.end();
    mode(&home, 0o700);
    let expected = "cannot replace session-notes.json: Permission denied (os error 13)";
    assert_eq!(ended, failed(&format!("buddy note: {expected}")));
    assert_eq!(fs::read(&file).unwrap(), good);
}

#[test]
fn a_note_that_is_not_written_is_not_kept() {
    let setup = named();
    let file = setup.choose();
    fs::remove_dir(setup.path("vault")).unwrap();
    let before = contents(setup.dir.path());
    let (code, out, errors) = setup.run(&["note", "--session", SESSION, "a"]);
    let expected = format!(
        "buddy note: cannot write {file:?}: the folder is not there. Nothing was noted. The text was:\na\n"
    );
    assert_eq!((code, out.as_str(), errors), (1, "", expected));
    assert_eq!(contents(setup.dir.path()), before);
}

#[test]
fn damaged_notes_count_as_none_and_the_next_note_replaces_them() {
    let setup = named();
    setup.notes(&["--session", SESSION, "first"], COMES_BACK);
    let file = setup.path("home/session-notes.json");
    let good: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    // An entry of another version costs only itself.
    let mixed = json!([{"session": SESSION}, good[0], 1]).to_string();
    for (content, left) in [("", 0), ("{", 0), ("{\"v\":2}", 0), (&mixed, 1)] {
        fs::write(&file, content).unwrap();
        if left == 0 {
            setup.done("web · login has no notes.");
            assert_eq!(fs::read_to_string(&file).unwrap(), content);
        }
        setup.notes(&["--session", SESSION, "next"], COMES_BACK);
        assert_eq!(setup.kept().len(), left + 1, "{content}");
    }
}

#[test]
fn all_notes_of_a_session_are_ended_and_stay_in_the_file() {
    let setup = Setup::new();
    // Nothing is there yet, and nothing is made.
    setup.done("This session has no notes.");
    assert!(!setup.path("home").exists());
    let this = "Noted in Buddy.md. It comes back with the next bottle of this session.";
    setup.notes(&["--session", SESSION, "a"], this);
    setup.done("1 note of this session is done. It stays in your file.");
    setup.notes(&["--session", SESSION, "a"], this);
    setup.notes(&["--session", SESSION, "b"], this);
    setup.done("2 notes of this session are done. They stay in your file.");

    setup.log();
    setup.name_session("login");
    setup.done("web · login has no notes.");
    setup.notes(&["--session", SESSION, "c"], COMES_BACK);
    setup.notes(&["--session", OTHER_SESSION, "other"], this);
    setup.notes(&["--session", SESSION, "d"], COMES_BACK);
    let file = setup.path("home/notes/Buddy.md");
    let before = fs::read(&file).unwrap();
    setup.done("2 notes of web · login are done. They stay in your file.");
    let other = (OTHER_SESSION.to_owned(), "other".to_owned());
    assert_eq!(setup.kept(), std::slice::from_ref(&other));
    setup.done("web · login has no notes.");
    assert_eq!(fs::read(&file).unwrap(), before);

    // One that has ended by itself does not count: its bottle was opened, and the session has gone on.
    setup.notes(&["--session", SESSION, "e"], COMES_BACK);
    let later = now() + 1000;
    setup.event("done", &json!({"kind": "finished"}), later);
    let opened = json!({"kind": "opened", "bottle": "done"});
    setup.event("read", &opened, later);
    setup.event("on", &json!({"kind": "working"}), later);
    setup.done("web · login has no notes.");
    assert_eq!(setup.kept(), [other]);
}

/// The test stands in for the other command: it holds the lock, and replaces the file while the command waits. Without
/// the lock, or with what it read before it had that, the command would undo this or be undone.
#[test]
fn what_is_kept_while_a_command_waits_for_the_lock_stays() {
    let done = ["note", "--done", "--session", SESSION];
    let note = ["note", "--session", SESSION, "new"];
    for (args, left) in [
        (&done[..], &["other"][..]),
        (&note, &["old", "other", "new"]),
    ] {
        let setup = named();
        setup.notes(&["--session", SESSION, "old"], COMES_BACK);
        let file = setup.path("home/session-notes.json");
        let mut notes: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let other =
            json!({"host": "claude", "session": OTHER_SESSION, "at": now(), "text": "other"});
        notes.as_array_mut().unwrap().push(other);
        let lock = fs::File::open(setup.path("home/session-notes.lock")).unwrap();
        lock.lock().unwrap();
        let mut command = setup.command(args);
        command.stdout(Stdio::null()).stderr(Stdio::piped());
        let child = command.spawn().unwrap();
        // Enough to read the file and to come to the lock, and less than a command waits for it.
        thread::sleep(Duration::from_millis(300));
        fs::write(&file, notes.to_string()).unwrap();
        drop(lock);
        let (code, _, errors) = texts(child.wait_with_output().unwrap());
        assert_eq!((code, errors.as_str()), (0, ""), "{args:?}");
        let kept: Vec<String> = setup.kept().into_iter().map(|(_, text)| text).collect();
        assert_eq!(kept, left, "{args:?}");
    }
}

#[test]
fn no_event_is_written_and_no_sync_is_asked_for() {
    let setup = Setup::new();
    setup.log();
    setup.name_session("login");
    // With a sync set up, what records an event would ask for one.
    let sync = json!({"transport": "git", "url": setup.path("nowhere")});
    fs::write(setup.path("home/sync.json"), sync.to_string()).unwrap();
    let before = contents(&setup.path("home"));
    setup.notes(
        &["--session", SESSION, "a"],
        "Noted in Buddy.md. It comes back with the next bottle of web · login.",
    );
    setup.done("1 note of web · login is done. It stays in your file.");
    setup.choose();
    setup.notes(&["b"], "Noted in Chat.md.");
    // A sync in the background would write its files only after the command has ended.
    let end = Instant::now() + Duration::from_secs(1);
    while Instant::now() < end {
        let mut after = contents(&setup.path("home"));
        for name in [
            "notes",
            "notes/Buddy.md",
            "notes.json",
            "session-notes.json",
            "session-notes.lock",
        ] {
            assert!(
                after.remove(&setup.path("home").join(name)).is_some(),
                "{name}"
            );
        }
        assert_eq!(after, before);
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_place_is_chosen_told_and_forgotten() {
    let setup = Setup::new();
    let default = setup.path("home/notes/Buddy.md");
    let none = said(&format!(
        "Notes go to {default:?}. No folder is chosen on this device."
    ));
    let now = |path: &Path| {
        said(&format!(
            "Notes go to {path:?} from now on. Earlier notes stay where they are."
        ))
    };
    assert_eq!(setup.run(&["notes"]), none);
    // Asking writes nothing.
    assert!(!setup.path("home").exists());
    setup.notes(&["a"], "Noted in Buddy.md.");
    let vault = setup.path("vault");
    let folder = vault.to_str().unwrap();
    let chosen = || -> Value {
        serde_json::from_slice(&fs::read(setup.path("home/notes.json")).unwrap()).unwrap()
    };
    assert_eq!(
        setup.run(&["notes", "--folder", folder]),
        now(&vault.join("Buddy.md"))
    );
    assert_eq!(chosen(), json!({"folder": folder}));
    assert_eq!(
        setup.run(&["notes", "--file", "Chat.md"]),
        now(&vault.join("Chat.md"))
    );
    assert_eq!(chosen(), json!({"folder": folder, "file": "Chat.md"}));
    let told = said(&format!("Notes go to {:?}.", vault.join("Chat.md")));
    assert_eq!(setup.run(&["notes"]), told);
    setup.notes(&["b"], "Noted in Chat.md.");
    // Earlier notes stay, and one choice leaves the other as it is.
    assert_eq!(read(&default), "DAY\nTIME a\n");
    assert_eq!(
        setup.run(&["notes", "--folder", folder]),
        now(&vault.join("Chat.md"))
    );
    for _ in 0..2 {
        assert_eq!(setup.run(&["notes", "--reset"]), now(&default));
        assert!(!setup.path("home/notes.json").exists());
    }
    assert_eq!(setup.run(&["notes"]), none);
    // Only a name, in the default folder.
    let chat = setup.path("home/notes/Chat.md");
    assert_eq!(setup.run(&["notes", "--file=Chat.md"]), now(&chat));
    let told = format!("Notes go to {chat:?}. No folder is chosen on this device.");
    assert_eq!(setup.run(&["notes"]), said(&told));
}

#[test]
fn a_relative_folder_is_kept_as_a_full_path() {
    let setup = Setup::new();
    assert_eq!(setup.run(&["notes", "--folder", "vault"]).0, 0);
    let mut command = setup.command(&["note", "a"]);
    command.current_dir(setup.path("vault"));
    assert_eq!(texts(command.output().unwrap()), said("Noted in Buddy.md."));
    assert_eq!(read(&setup.path("vault/Buddy.md")), "DAY\nTIME a\n");
}

#[test]
fn a_folder_or_name_that_cannot_be_used_is_not_chosen() {
    let setup = Setup::new();
    setup.log();
    setup.choose();
    fs::create_dir(setup.path("home/notes")).unwrap();
    fs::write(setup.path("file"), "").unwrap();
    let before = contents(setup.dir.path());
    let refuses = |name: &str, why: &str| {
        let folder = setup.path(name);
        let answer = setup.run(&["notes", "--folder", folder.to_str().unwrap()]);
        let expected =
            format!("buddy notes: the folder {folder:?} {why}. Notes go where they went");
        assert_eq!(answer, failed(&expected));
    };
    refuses("missing", "is not there");
    refuses("file", "is no folder");
    let inside = "leads into the data directory";
    for name in ["home", "home/events", "home/notes", "vault/../home/events"] {
        refuses(name, inside);
    }
    for args in [
        &["--file", "../Chat.md"][..],
        &["--file", ".Chat.md"],
        &["--file", "Chat.txt"],
        &["--folder", "vault", "--file", "a/b.md"],
        &["--reset", "--file", "Chat.md"],
        &["--reset", "--folder", "vault"],
        &["Chat.md"],
    ] {
        let (code, out, _) = setup.run(&[&["notes"], args].concat());
        assert_eq!((code, out.as_str()), (2, ""), "{args:?}");
    }
    assert_eq!(contents(setup.dir.path()), before);
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(setup.path("home/events"), setup.path("link")).unwrap();
        refuses("link", inside);
        symlink(setup.path("nowhere"), setup.path("dead")).unwrap();
        refuses("dead", "is not there");
        // The logs can be elsewhere, and are still Buddy's.
        fs::rename(setup.path("home/events"), setup.path("synced")).unwrap();
        symlink(setup.path("synced"), setup.path("home/events")).unwrap();
        refuses("synced", inside);
    }
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_looked_into_is_neither_chosen_nor_written_to() {
    use std::os::unix::fs::PermissionsExt;

    // Nothing is closed to root.
    if rustix::process::geteuid().is_root() {
        return;
    }
    let setup = Setup::new();
    let inner = setup.path("vault/inner");
    fs::create_dir(&inner).unwrap();
    let choose = || setup.run(&["notes", "--folder", inner.to_str().unwrap()]);
    let before = contents(setup.dir.path());
    let mode = |folder: &Path, mode| {
        fs::set_permissions(folder, fs::Permissions::from_mode(mode)).unwrap();
    };
    let vault = setup.path("vault");
    let denied = "Permission denied (os error 13)";
    mode(&vault, 0o000);
    let refused = choose();
    mode(&vault, 0o700);
    assert_eq!(
        refused,
        failed(&format!(
            "buddy notes: the folder {inner:?} cannot be used: {denied}. Notes go where they went"
        ))
    );
    assert_eq!(contents(setup.dir.path()), before);
    assert_eq!(choose().0, 0);
    let before = contents(setup.dir.path());
    // The folder above it is closed, or the folder itself.
    for closed in [&vault, &inner] {
        mode(closed, 0o000);
        let refused = setup.run(&["note", "a"]);
        mode(closed, 0o700);
        let file = inner.join("Buddy.md");
        let expected = format!(
            "buddy note: cannot write {file:?}: {denied}. Nothing was noted. The text was:\na"
        );
        assert_eq!(refused, failed(&expected));
        assert_eq!(contents(setup.dir.path()), before);
    }
}

/// macOS has no such names on its disks.
#[cfg(target_os = "linux")]
#[test]
fn a_folder_with_a_name_that_is_no_text_is_not_chosen() {
    use std::os::unix::ffi::OsStrExt;

    let setup = Setup::new();
    let folder = setup.dir.path().join(OsStr::from_bytes(b"a\xffb"));
    fs::create_dir(&folder).unwrap();
    let args = [
        OsStr::new("notes"),
        OsStr::new("--folder"),
        folder.as_os_str(),
    ];
    let expected = format!(
        "buddy notes: the folder {folder:?} has a path that is not valid UTF-8. Notes go where they went"
    );
    assert_eq!(setup.run(&args), failed(&expected));
    assert!(!setup.path("home").exists());
}

#[test]
fn a_damaged_choice_notes_nothing_until_it_is_replaced() {
    let setup = Setup::new();
    let file = setup.path("home/notes.json");
    fs::create_dir(setup.path("home")).unwrap();
    let hint =
        "Choose again with `buddy notes --folder PATH`, or forget it with `buddy notes --reset`";
    let damaged = "it is damaged, or a newer version of Buddy wrote it";
    let long = format!("{{}}{}", " ".repeat(16 * 1024));
    for (content, why) in [
        ("", damaged),
        ("{", damaged),
        (r#"{"folder":"vault"}"#, damaged),
        (r#"{"file":"../Chat.md"}"#, damaged),
        (r#"{"place":"/elsewhere"}"#, damaged),
        (&long, "it is longer than 16384 bytes"),
    ] {
        for again in [&["--reset"][..], &["--file=Chat.md"], &["--folder=vault"]] {
            fs::write(&file, content).unwrap();
            let reason = format!("notes.json not used: {why}. {hint}");
            setup.refuses(&reason);
            assert_eq!(
                setup.run(&["notes"]),
                failed(&format!("buddy notes: {reason}"))
            );
            assert_eq!(setup.run(&[&["notes"], again].concat()).0, 0, "{again:?}");
            assert_eq!(setup.run(&["note", "a"]).0, 0, "{again:?}");
        }
    }
    // Something else in its place, which nothing can replace.
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    setup.refuses(&format!(
        "notes.json not used: it is a link or no file. {hint}"
    ));
    for args in [["notes", "--reset"], ["notes", "--file=Chat.md"]] {
        let (code, _, errors) = setup.run(&args);
        assert_eq!(code, 1);
        assert!(
            errors.starts_with("buddy notes: cannot replace notes.json: "),
            "{errors}"
        );
    }
}

#[test]
fn without_its_folder_or_with_something_else_as_the_file_nothing_is_noted() {
    let setup = Setup::new();
    let file = setup.choose();
    fs::create_dir(&file).unwrap();
    setup.refuses(&format!("cannot write {file:?}: it is no plain file"));
    fs::remove_dir(&file).unwrap();
    fs::remove_dir(setup.path("vault")).unwrap();
    setup.refuses(&format!("cannot write {file:?}: the folder is not there"));
    // Neither the folder nor the default one was made.
    assert!(!setup.path("vault").exists() && !setup.path("home/notes").exists());
    // Once it is back, so are the notes.
    fs::create_dir(setup.path("vault")).unwrap();
    setup.notes(&["a"], "Noted in Chat.md.");
}

#[cfg(unix)]
#[test]
fn a_pipe_or_a_file_that_is_closed_gets_nothing() {
    use std::os::unix::fs::PermissionsExt;

    let setup = Setup::new();
    let file = setup.choose();
    let made = Command::new("mkfifo").arg(&file).status().unwrap();
    assert!(made.success());
    setup.refuses(&format!("cannot write {file:?}: it is no plain file"));
    fs::remove_file(&file).unwrap();
    fs::write(&file, "mine\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
    // Nothing is closed to root.
    if !rustix::process::geteuid().is_root() {
        setup.refuses(&format!(
            "cannot write {file:?}: Permission denied (os error 13)"
        ));
    }
}

#[cfg(unix)]
#[test]
fn a_link_leads_anywhere_but_into_the_data_directory() {
    use std::os::unix::fs::symlink;

    let setup = Setup::new();
    setup.log();
    let file = setup.choose();
    let inside = |file: &Path| format!("cannot write {file:?}: it leads into the data directory");
    // It is there, or it would be created.
    let own_log = format!("home/events/{DEVICE}.jsonl");
    for name in [&own_log, "home/device-id"] {
        symlink(setup.path(name), &file).unwrap();
        setup.refuses(&inside(&file));
        fs::remove_file(&file).unwrap();
    }
    let new = setup.path("home/events/new.md");
    symlink(&new, &file).unwrap();
    setup.refuses(&format!(
        "cannot write {file:?}: the link {:?} leads to something that is not there, such as a disk that is not \
         connected",
        fs::canonicalize(setup.path("vault")).unwrap().join("Chat.md")
    ));
    fs::remove_file(&file).unwrap();
    // The folder itself.
    fs::remove_dir(setup.path("vault")).unwrap();
    for name in ["home", "home/events"] {
        symlink(setup.path(name), setup.path("vault")).unwrap();
        setup.refuses(&inside(&file));
        fs::remove_file(setup.path("vault")).unwrap();
    }
    // The default folder and its file too.
    assert_eq!(setup.run(&["notes", "--reset"]).0, 0);
    let default = setup.path("home/notes/Buddy.md");
    symlink(setup.path("home/events"), setup.path("home/notes")).unwrap();
    setup.refuses(&inside(&default));
    fs::remove_file(setup.path("home/notes")).unwrap();
    fs::create_dir(setup.path("home/notes")).unwrap();
    symlink(setup.path(&own_log), &default).unwrap();
    setup.refuses(&inside(&default));
    fs::remove_file(&default).unwrap();
    // The logs can be elsewhere.
    fs::rename(setup.path("home/events"), setup.path("vault")).unwrap();
    symlink(setup.path("vault"), setup.path("home/events")).unwrap();
    let choice = json!({"folder": setup.path("vault")}).to_string();
    fs::write(setup.path("home/notes.json"), choice).unwrap();
    setup.refuses(&inside(&setup.path("vault/Buddy.md")));
    // Any other link is the user's own.
    fs::remove_file(setup.path("home/notes.json")).unwrap();
    fs::write(setup.path("mine.md"), "mine\n").unwrap();
    symlink(setup.path("mine.md"), &default).unwrap();
    setup.notes(&["a"], "Noted in Buddy.md.");
    assert_eq!(read(&setup.path("mine.md")), "mine\nDAY\nTIME a\n");
    assert!(fs::symlink_metadata(&default).unwrap().is_symlink());
}

/// With a limit for the size of a file in place of a full disk.
#[cfg(unix)]
#[test]
fn a_note_that_fits_only_in_part_is_a_failure() {
    let setup = Setup::new();
    let file = setup.choose();
    let text = "x".repeat(6000);
    let mut command = Command::new("sh");
    let buddy = setup.command::<&str>(&[]);
    // Ignored, the signal for a write beyond the limit does not end it.
    command.args([
        "-c",
        "trap '' XFSZ && ulimit -f 1 && exec \"$0\" note \"$1\"",
    ]);
    command.arg(buddy.get_program()).arg(&text);
    for (name, value) in buddy.get_envs() {
        command.env(name, value.unwrap());
    }
    // When coverage is measured, the profile would not fit either, and stderr would say so.
    command.env("LLVM_PROFILE_FILE", "/dev/null");
    let (code, out, errors) = texts(command.output().unwrap());
    let expected = format!(
        "buddy note: cannot write {file:?}: there was room for only a part of the note. That part is in the file. The \
         text was:\n{text}\n"
    );
    assert_eq!((code, out.as_str(), errors), (1, "", expected));
    let length = fs::metadata(&file).unwrap().len();
    assert!((1..6000).contains(&length), "{length}");
}

/// The answer of `buddy notes --sessions`, which has nothing to complain about.
fn listed(setup: &Setup) -> Vec<Value> {
    let (code, out, errors) = setup.run(&["notes", "--sessions"]);
    assert_eq!((code, errors.as_str()), (0, ""));
    sessions(&out)
}

fn sessions(answer: &str) -> Vec<Value> {
    parsed(answer)["sessions"].as_array().unwrap().clone()
}

fn parsed(answer: &str) -> Value {
    assert_eq!(answer.lines().count(), 1, "{answer}");
    let answer: Value = serde_json::from_str(answer).unwrap();
    assert_eq!(answer["v"], 1);
    answer
}

fn session_id(number: usize) -> String {
    format!("00000000-0000-4000-8000-{number:012}")
}

/// A line of the log of this device, for what a session did so many minutes ago. It is 20 seconds older, and a slow
/// machine has 40 more before another minute is told.
fn did(number: usize, project: &str, kind: &str, minutes: u64) -> String {
    let event = json!({
        "v": 1, "id": format!("{number}-{kind}-{minutes}"), "device": DEVICE, "device_label": "desk",
        "at": now() - minutes * 60_000 - 20_000, "host": "claude", "session": session_id(number), "project": project,
        "kind": kind,
    });
    format!("{event}\n")
}

/// With these lines in the log of this device.
fn logged(lines: &[String]) -> Setup {
    let setup = Setup::new();
    fs::create_dir_all(setup.path("home/events")).unwrap();
    fs::write(setup.path("home/device-id"), DEVICE).unwrap();
    let log = setup.path(&format!("home/events/{DEVICE}.jsonl"));
    fs::write(log, lines.concat()).unwrap();
    setup
}

#[test]
fn the_sessions_to_take_a_note_for_are_listed_with_what_they_do() {
    let on_another =
        did(8, "far", "needs_you", 1).replace(DEVICE, "00000000-0000-4000-8000-00000000000b");
    let of_codex = did(7, "docs", "working", 1).replace("\"claude\"", "\"codex\"");
    let without_id = did(6, "docs", "needs_you", 1).replace(&session_id(6), "s6");
    let setup = logged(&[
        did(1, "web", "finished", 120),
        did(2, "web", "working", 5),
        did(3, "site", "needs_you", 3),
        did(4, "web", "needs_you", 70),
        did(5, "docs", "ended", 1),
        on_another,
        of_codex,
        without_id,
        did(9, "\u{1b}[2J\u{202e}", "finished", 1),
        did(10, &"x".repeat(40), "finished", 2),
        did(11, "shop", "working", 30),
        did(12, "shop", "needs_you", 13 * 60),
        // Too long ago.
        did(13, "shop", "finished", 3 * 24 * 60),
    ]);
    let names = json!([
        {"host": "claude", "session": session_id(2), "name": "login"},
        {"host": "claude", "session": session_id(3), "name": "\u{7}\u{2066}"},
        {"host": "codex", "session": session_id(4), "name": "wrong"},
    ]);
    fs::write(setup.path("home/session-names.json"), names.to_string()).unwrap();
    // With a sync set up, what records an event would ask for one.
    let sync = json!({"transport": "git", "url": setup.path("nowhere")});
    fs::write(setup.path("home/sync.json"), sync.to_string()).unwrap();
    let before = contents(setup.dir.path());
    let entry = |number: usize, text: &str, state: &str| json!({"id": session_id(number), "text": text, "state": state});
    let long = "x".repeat(31) + "…";
    let expected = [
        entry(4, "web", "waiting for you · 1h ago"),
        entry(3, "site · ??", "waiting for you · 3m ago"),
        entry(2, "web · login", "working for 5m"),
        entry(9, "?[2J?", "finished · 1m ago"),
        entry(10, &long, "finished · 2m ago"),
        entry(1, "web", "finished · 2h ago"),
        entry(11, "shop", "idle for 30m"),
        entry(12, "shop", "idle for 13h"),
    ];
    assert_eq!(listed(&setup), expected);
    assert_eq!(listed(&setup), expected);
    // A sync in the background would write its files only after the command has ended.
    thread::sleep(Duration::from_millis(300));
    assert_eq!(contents(setup.dir.path()), before);
}

#[test]
fn two_sessions_that_read_alike_are_told_apart_by_their_ids() {
    let first = did(1, "web", "working", 2);
    // At the very same time.
    let second = first
        .replace(&session_id(1), &session_id(2))
        .replace("1-working", "2-working");
    let setup = logged(&[second, first, did(3, "web", "working", 4)]);
    let texts = listed(&setup);
    let texts: Vec<&str> = texts
        .iter()
        .map(|one| one["text"].as_str().unwrap())
        .collect();
    // Here only the last characters differ. Of real ones, the first four do.
    let whole = |number| format!("web · {}", session_id(number));
    assert_eq!(texts, [&whole(1), &whole(2), "web"]);
}

#[test]
fn a_long_list_of_sessions_keeps_the_first_twenty() {
    // Those that are idle come last, also if they were heard of after a bottle.
    for (finished, idle) in [(22, 0), (17, 2)] {
        let mut lines: Vec<String> = (1..=finished)
            .map(|i| did(i, "web", "finished", 20 + i as u64))
            .collect();
        lines.extend((41..=44).map(|i| did(i, "web", "working", i as u64 - 30)));
        lines.push(did(30, "web", "needs_you", 1));
        let listed = listed(&logged(&lines));
        let ids: Vec<&str> = listed
            .iter()
            .map(|one| one["id"].as_str().unwrap())
            .collect();
        let expected = [30].into_iter().chain(1..=19 - idle).chain(41..41 + idle);
        let expected: Vec<String> = expected.map(session_id).collect();
        assert_eq!(ids, expected);
    }
}

/// The user has read the answer of a session, and thinks of something more for it.
#[test]
fn a_note_for_an_idle_session_comes_with_its_next_bottle() {
    let setup = logged(&[
        did(1, "web", "working", 130),
        did(1, "web", "finished", 125),
    ]);
    let open = || {
        let (code, out, errors) = setup.run(&["open"]);
        assert_eq!((code, errors.as_str()), (0, ""));
        serde_json::from_str::<Value>(&out).unwrap()
    };
    let state = || listed(&setup)[0]["state"].clone();
    assert_eq!(state(), "finished · 2h ago");
    assert_eq!(open()["type"], "opened");
    assert_eq!(state(), "idle for 2h");

    setup.notes(
        &["--session", SESSION, "check the lock file too"],
        "Noted in Buddy.md. It comes back with the next bottle of web.",
    );
    assert_eq!(open()["type"], "nothing");
    setup.event("again", &json!({"kind": "working"}), now());
    assert_eq!(state(), "working");
    // Surely after the note, for which the same millisecond would be too early.
    setup.event("bottle", &json!({"kind": "finished"}), now() + 1000);
    assert_eq!(state(), "finished · just now");
    let opened = open();
    assert_eq!(opened["type"], "opened");
    assert_eq!(opened["notes"], json!(["check the lock file too"]));
}

/// A session can move to another folder after its bottle, for example with the event of its end.
#[test]
fn the_list_and_the_answer_name_the_same_folder() {
    let setup = logged(&[
        did(1, "web", "finished", 5),
        did(1, "docs", "ended", 4),
        did(2, "site", "working", 3),
        did(2, "shop", "working", 2),
    ]);
    let listed = listed(&setup);
    for (number, folder) in [(1, "docs"), (2, "shop")] {
        let id = session_id(number);
        let text = &listed.iter().find(|one| one["id"] == *id).unwrap()["text"];
        assert_eq!(text, folder);
        let answer = format!("Noted in Buddy.md. It comes back with the next bottle of {folder}.");
        setup.notes(&["--session", &id, "a"], &answer);
    }
}

/// A list without a session means that there is none, and nobody knows that here.
#[test]
fn without_its_own_log_or_its_id_a_device_lists_nothing() {
    let refuses = |setup: &Setup, reason: &str| {
        let (code, out, errors) = setup.run(&["notes", "--sessions"]);
        assert_eq!((code, out.as_str()), (1, ""), "{errors}");
        assert!(errors.starts_with("buddy notes: cannot read "), "{errors}");
        assert!(
            errors.contains(reason) && errors.lines().count() == 1,
            "{errors}"
        );
    };
    let warns = |setup: &Setup, count: usize| {
        let (code, out, errors) = setup.run(&["notes", "--sessions"]);
        assert_eq!((code, sessions(&out).len()), (0, count));
        let start = "buddy notes: part of the event logs cannot be read";
        assert!(errors.starts_with(start), "{errors}");
    };
    let setup = logged(&[did(1, "web", "needs_you", 3)]);
    let own = setup.path(&format!("home/events/{DEVICE}.jsonl"));
    let other = setup.path("home/events/00000000-0000-4000-8000-00000000000b.jsonl");
    // A folder in place of a log cannot be read on any system.
    fs::create_dir(&other).unwrap();
    warns(&setup, 1);
    fs::remove_dir(&other).unwrap();
    let log = fs::read_to_string(&own).unwrap();
    fs::write(&own, format!("no event\n{log}")).unwrap();
    warns(&setup, 1);
    fs::remove_file(&own).unwrap();
    // A new device has no log yet, and so no session.
    assert_eq!(listed(&setup), Vec::<Value>::new());
    fs::create_dir(&own).unwrap();
    refuses(&setup, DEVICE);

    let setup = logged(&[did(1, "web", "needs_you", 3)]);
    fs::write(setup.path("home/device-id"), "no ID").unwrap();
    refuses(&setup, "the ID of this device");
}

#[test]
fn a_list_of_sessions_needs_nothing_and_says_what_it_misses() {
    let setup = Setup::new();
    assert_eq!(listed(&setup), Vec::<Value>::new());
    assert!(!setup.path("home").exists());

    let setup = logged(&["no event\n".into(), did(1, "web", "needs_you", 3)]);
    let (code, out, errors) = setup.run(&["notes", "--sessions"]);
    assert_eq!((code, sessions(&out).len()), (0, 1));
    let start = "buddy notes: part of the event logs cannot be read";
    assert!(
        errors.starts_with(start) && errors.lines().count() == 1,
        "{errors}"
    );
    // The names are only for show.
    fs::write(setup.path("home/session-names.json"), "no list").unwrap();
    assert_eq!(
        sessions(&setup.run(&["notes", "--sessions"]).1)[0]["text"],
        "web"
    );

    for option in [
        &["--reset"][..],
        &["--file", "Chat.md"],
        &["--folder", "vault"],
        &["--add-folder", "vault"],
        &["--remove-folder", "vault"],
    ] {
        let (code, out, _) = setup.run(&[&["notes", "--sessions"], option].concat());
        assert_eq!((code, out.as_str()), (2, ""), "{option:?}");
    }
}

/// The folders in the answer of `buddy notes --sessions`, each with its text.
fn folders(setup: &Setup) -> Vec<(String, String)> {
    let (code, out, errors) = setup.run(&["notes", "--sessions"]);
    assert_eq!((code, errors.as_str()), (0, ""));
    let answer = parsed(&out);
    let text = |one: &Value, field: &str| one[field].as_str().unwrap().to_string();
    let folders = answer["folders"].as_array().unwrap().iter();
    folders
        .map(|one| (text(one, "path"), text(one, "text")))
        .collect()
}

/// Makes a folder below that of the setup. Returns its path as the program knows it.
fn folder(setup: &Setup, name: &str) -> String {
    let path = setup.path(name);
    fs::create_dir_all(&path).unwrap();
    path.to_str().unwrap().into()
}

fn change(setup: &Setup, option: &str, path: &str) -> (i32, String, String) {
    setup.run(&["notes", &format!("{option}={path}")])
}

/// Writes down where these sessions were started, as hooks do.
fn start(setup: &Setup, folders: &[(usize, &str)]) {
    let entry = |(number, folder): &(usize, &str)| json!({"host": "claude", "session": session_id(*number), "folder": folder});
    let entries: Vec<Value> = folders.iter().map(entry).collect();
    let file = setup.path("home/session-folders.json");
    fs::write(file, json!(entries).to_string()).unwrap();
}

/// The folder of each session in the list.
fn placed(setup: &Setup) -> Vec<Option<String>> {
    let folder = |one: Value| Some(one.get("folder")?.as_str().unwrap().into());
    listed(setup).into_iter().map(folder).collect()
}

#[test]
fn folders_are_added_and_removed_and_each_change_says_what_it_did() {
    let setup = Setup::new();
    assert_eq!(folders(&setup), []);
    let (web, docs) = (folder(&setup, "web"), folder(&setup, "docs"));
    for path in [&web, &docs] {
        let answer =
            format!("Notes can be for {path:?} from now on. They still go to the same file.");
        assert_eq!(change(&setup, "--add-folder", path), said(&answer));
    }
    let both = [(docs.clone(), "docs".into()), (web.clone(), "web".into())];
    assert_eq!(folders(&setup), both);

    let before = contents(&setup.path("home"));
    let known = said(&format!("Notes can be for {web:?} already."));
    for same in [&web, &format!("{web}/"), "web", "./docs/../web"] {
        assert_eq!(change(&setup, "--add-folder", same), known, "{same}");
    }
    assert_eq!(contents(&setup.path("home")), before);
    // Where notes go is something else.
    assert!(!setup.path("home/notes.json").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = fs::metadata(setup.path("home/note-folders.json")).unwrap();
        assert_eq!(file.permissions().mode() & 0o777, 0o600);
    }

    let gone = |path: &str| {
        said(&format!(
            "{path:?} is no longer in the list. No note and no file was deleted."
        ))
    };
    // One that is gone from the disk, and then one that is not in the list.
    fs::remove_dir(&web).unwrap();
    assert_eq!(folders(&setup), both);
    assert_eq!(change(&setup, "--remove-folder", &web), gone(&web));
    let before = contents(&setup.path("home"));
    let missing = said(&format!("{web:?} is not in the list."));
    assert_eq!(change(&setup, "--remove-folder", &web), missing);
    assert_eq!(contents(&setup.path("home")), before);
    assert_eq!(change(&setup, "--remove-folder", "docs/"), gone(&docs));
    assert_eq!(folders(&setup), []);
    assert!(setup.path("docs").is_dir());
}

#[cfg(unix)]
#[test]
fn a_note_is_for_the_folder_with_the_very_path_before_another_path_to_it() {
    use std::os::unix::fs::symlink;
    let setup = Setup::new();
    let (web, docs) = (folder(&setup, "web"), folder(&setup, "docs"));
    let link = setup.path("link");
    symlink(&web, &link).unwrap();
    assert_eq!(change(&setup, "--add-folder", &web).0, 0);
    setup.notes(
        &["--for=link", "a"],
        "Noted in Buddy.md. It is for the folder web.",
    );

    // The link comes into the list while it leads elsewhere, and then leads to another folder there.
    assert_eq!(change(&setup, "--remove-folder", &web).0, 0);
    let listed = link.to_str().unwrap().to_string();
    for path in [&listed, &docs] {
        assert_eq!(change(&setup, "--add-folder", path).0, 0);
    }
    fs::remove_file(&link).unwrap();
    symlink(&docs, &link).unwrap();
    for (path, name) in [(&docs, "docs"), (&listed, "link")] {
        let answer = format!("Noted in Buddy.md. It is for the folder {name}.");
        setup.notes(&[&format!("--for={path}"), "a"], &answer);
    }
}

/// macOS has no longer paths.
#[cfg(target_os = "linux")]
#[test]
fn a_folder_with_a_path_that_is_too_long_does_not_come_into_the_list() {
    let setup = Setup::new();
    let long = folder(&setup, &vec!["x".repeat(200); 6].join("/"));
    let why = format!("the folder {long:?} has a path of more than 1024 bytes");
    let expected = failed(&format!("buddy notes: {why}. The list stays as it is"));
    assert_eq!(change(&setup, "--add-folder", &long), expected);
}

#[test]
fn a_folder_that_cannot_be_used_does_not_come_into_the_list() {
    let setup = Setup::new();
    fs::write(setup.path("file"), "").unwrap();
    let refuses = |path: &str, why: &str| {
        let expected = format!("buddy notes: {why}. The list stays as it is");
        assert_eq!(change(&setup, "--add-folder", path), failed(&expected));
    };
    refuses("nowhere", "the folder \"nowhere\" is not there");
    refuses("file", "the folder \"file\" is no folder");
    assert!(!setup.path("home").exists());

    for i in 0..20 {
        let path = folder(&setup, &format!("f{i}"));
        assert_eq!(change(&setup, "--add-folder", &path).0, 0);
    }
    refuses("vault", "there are 20 folders in the list, and no more fit");
    assert_eq!(change(&setup, "--add-folder", "f3").0, 0);
    assert_eq!(folders(&setup).len(), 20);

    for other in [
        &["--folder", "f1"][..],
        &["--file=a.md"],
        &["--reset"],
        &["--remove-folder=f1"],
    ] {
        let (code, out, _) = setup.run(&[&["notes", "--add-folder=f1"], other].concat());
        assert_eq!((code, out.as_str()), (2, ""), "{other:?}");
    }
}

/// The file system of a Mac refuses such a name.
#[cfg(target_os = "linux")]
#[test]
fn a_folder_with_a_name_that_is_no_text_does_not_come_into_the_list() {
    use std::os::unix::ffi::OsStrExt;
    let setup = Setup::new();
    let name = OsStr::from_bytes(b"w\xffb");
    fs::create_dir(setup.dir.path().join(name)).unwrap();
    let notes = |option: &str| setup.run(&["notes".as_ref(), option.as_ref(), name]);
    let why = r#"the folder "w\xFFb" has a path that is not valid UTF-8"#;
    let expected = failed(&format!("buddy notes: {why}. The list stays as it is"));
    assert_eq!(notes("--add-folder"), expected);
    let missing = said(r#""w\xFFb" is not in the list."#);
    assert_eq!(notes("--remove-folder"), missing);
    let expected = failed(&format!(
        "buddy note: {why}. Nothing was noted. The text was:\na"
    ));
    let note = setup.run(&["note".as_ref(), "--for".as_ref(), name, "a".as_ref()]);
    assert_eq!(note, expected);
}

#[test]
fn a_list_of_folders_that_cannot_be_read_is_told_and_stays() {
    let setup = logged(&[did(1, "web", "needs_you", 3)]);
    let web = folder(&setup, "web");
    let file = setup.path("home/note-folders.json");
    let damaged = "it is damaged, or a newer version of Buddy wrote it";
    let long = " ".repeat(256 * 1024 + 1);
    let newer = json!([{"path": web, "more": 1}]).to_string();
    for (content, why) in [
        ("[{", damaged),
        ("{}", damaged),
        (r#"[{"path":"relative"}]"#, damaged),
        (&newer, damaged),
        (&long, "it is longer than 262144 bytes"),
    ] {
        fs::write(&file, content).unwrap();
        let why = format!("buddy notes: note-folders.json not used: {why}");
        for option in ["--add-folder", "--remove-folder"] {
            let expected = failed(&format!("{why}. The list stays as it is"));
            assert_eq!(change(&setup, option, &web), expected);
        }
        // The sessions are there all the same, and nothing says that there are no folders.
        let (code, out, errors) = setup.run(&["notes", "--sessions"]);
        assert_eq!((code, errors), (0, format!("{why}\n")));
        let answer = parsed(&out);
        assert_eq!(answer["sessions"].as_array().unwrap().len(), 1);
        assert!(answer.get("folders").is_none());
        assert_eq!(fs::read_to_string(&file).unwrap(), content);
    }
    let answer = "Noted in Buddy.md. It is for the folder web.";
    setup.notes(&["--for=web", "a"], answer);
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_list_of_folders_is_neither_followed_nor_replaced() {
    use std::os::unix::fs::symlink;
    let setup = Setup::new();
    let web = folder(&setup, "web");
    let (mine, list) = (setup.path("mine"), setup.path("home/note-folders.json"));
    let content = json!([{"path": web}]).to_string();
    fs::write(&mine, &content).unwrap();
    fs::create_dir(setup.path("home")).unwrap();
    symlink(&mine, &list).unwrap();
    let why = "note-folders.json not used: it is a link or no file";
    let expected = failed(&format!("buddy notes: {why}. The list stays as it is"));
    for option in ["--remove-folder", "--add-folder"] {
        assert_eq!(change(&setup, option, &web), expected);
    }
    assert!(fs::symlink_metadata(&list).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&mine).unwrap(), content);
}

#[test]
fn folders_that_are_added_at_once_are_all_there() {
    let setup = Setup::new();
    let paths: Vec<String> = (0..8).map(|i| folder(&setup, &format!("f{i}"))).collect();
    thread::scope(|scope| {
        for path in &paths {
            let setup = &setup;
            scope.spawn(move || assert_eq!(change(setup, "--add-folder", path).0, 0));
        }
    });
    let listed: Vec<String> = folders(&setup).into_iter().map(|(path, _)| path).collect();
    assert_eq!(listed, paths);

    let lock = fs::File::open(setup.path("home/note-folders.lock")).unwrap();
    lock.lock().unwrap();
    let why = "note-folders.lock not used: another `buddy notes` holds it";
    let expected = failed(&format!("buddy notes: {why}. The list stays as it is"));
    assert_eq!(change(&setup, "--remove-folder", "f1"), expected);
}

#[test]
fn each_session_is_in_the_deepest_folder_around_the_one_it_was_started_in() {
    // The events name the folder in which the session is now, which says nothing.
    let waits = |number: usize| did(number, "web", "needs_you", 30 - number as u64);
    let setup = logged(&(1..=6).map(waits).collect::<Vec<_>>());
    let app = folder(&setup, "code/web/app");
    let (web, other) = (folder(&setup, "code/web"), folder(&setup, "code/web-old"));
    // The third is gone by now, and nothing is known of the last one.
    let (gone, slash) = (format!("{web}/gone/deep"), format!("{web}/"));
    start(
        &setup,
        &[(1, &web), (2, &app), (3, &gone), (4, &other), (5, &slash)],
    );
    // Another agent has a session with the same ID.
    let file = setup.path("home/session-folders.json");
    let codex = json!({"host": "codex", "session": session_id(6), "folder": web});
    let started = fs::read_to_string(&file).unwrap();
    fs::write(&file, started.replacen('[', &format!("[{codex},"), 1)).unwrap();

    let none = vec![None; 6];
    let all = |second: &str| {
        let web = Some(web.clone());
        vec![
            web.clone(),
            Some(second.into()),
            web.clone(),
            None,
            web,
            None,
        ]
    };
    assert_eq!(placed(&setup), none);
    change(&setup, "--add-folder", &web);
    assert_eq!(placed(&setup), all(&web));
    change(&setup, "--add-folder", &app);
    assert_eq!(placed(&setup), all(&app));
    change(&setup, "--remove-folder", &app);
    assert_eq!(placed(&setup), all(&web));
    change(&setup, "--remove-folder", &web);
    assert_eq!(placed(&setup), none);

    change(&setup, "--add-folder", &web);
    // Without the record, they are all there without a folder.
    fs::write(&file, "no list").unwrap();
    assert_eq!(placed(&setup), none);
}

#[cfg(unix)]
#[test]
fn a_link_and_what_it_leads_to_are_one_folder() {
    use std::os::unix::fs::symlink;
    let setup = logged(&[did(1, "web", "needs_you", 3)]);
    let real = folder(&setup, "disk/web");
    symlink(setup.path("disk"), setup.path("link")).unwrap();
    let link = setup.path("link/web").to_str().unwrap().to_string();
    start(&setup, &[(1, &format!("{real}/src"))]);
    assert_eq!(change(&setup, "--add-folder", &link).0, 0);
    // The path stays as the user gave it.
    assert_eq!(folders(&setup), [(link.clone(), "web".into())]);
    assert_eq!(placed(&setup), [Some(link.clone())]);
    let known = said(&format!("Notes can be for {link:?} already."));
    assert_eq!(change(&setup, "--add-folder", &real), known);
    assert_eq!(change(&setup, "--remove-folder", &real).0, 0);
    assert_eq!(folders(&setup), []);
}

/// As on most Macs.
#[cfg(target_os = "macos")]
#[test]
fn another_case_is_the_same_folder_where_the_disk_says_so() {
    let setup = logged(&[did(1, "web", "needs_you", 3)]);
    let web = folder(&setup, "Web");
    let other = setup.path("wEB").to_str().unwrap().to_string();
    if !Path::new(&other).exists() {
        return;
    }
    start(&setup, &[(1, &format!("{other}/src"))]);
    change(&setup, "--add-folder", &web);
    assert_eq!(placed(&setup), [Some(web.clone())]);
    let known = said(&format!("Notes can be for {web:?} already."));
    assert_eq!(change(&setup, "--add-folder", &other), known);
}

#[test]
fn a_note_for_a_folder_names_it_and_is_kept_for_no_session() {
    let setup = logged(&[did(1, "web", "finished", 3)]);
    let (work, own) = (folder(&setup, "work/web"), folder(&setup, "own/web"));
    start(&setup, &[(1, &work)]);
    let logs = contents(&setup.path("home/events"));
    let ends = |end: &str| {
        let file = read(&setup.path("home/notes/Buddy.md"));
        assert!(file.ends_with(end), "{file}");
    };
    // It does not have to be in the list.
    let answer = "Noted in Buddy.md. It is for the folder web.";
    setup.notes(&["--for", "work/web", "a"], answer);
    ends("a\n  for web\n");
    change(&setup, "--add-folder", &work);
    change(&setup, "--add-folder", &own);
    let name = Path::new("work").join("web").display().to_string();
    let answer = format!("Noted in Buddy.md. It is for the folder {name}.");
    let option = format!("--for={work}");
    setup.notes(&[&option, "b"], &answer);
    ends(&format!("b\n  for {name}\n"));
    // One in the list may be on a disk that is away.
    fs::remove_dir_all(&work).unwrap();
    setup.notes(&[&option, "c"], &answer);
    assert_eq!(contents(&setup.path("home/events")), logs);
    assert!(!setup.path("home/session-notes.json").exists());

    let before = contents(setup.dir.path());
    for (path, why) in [("wbe", "is not there"), ("home/device-id", "is no folder")] {
        let why = format!("the folder {path:?} {why}. Nothing was noted. The text was:\nd");
        let expected = failed(&format!("buddy note: {why}"));
        assert_eq!(setup.run(&["note", "--for", path, "d"]), expected);
    }
    for more in [
        &["--session", SESSION][..],
        &["--done"],
        &["--session", SESSION, "--done"],
    ] {
        let (code, out, _) = setup.run(&[&["note", "--for", &own], more].concat());
        assert_eq!((code, out.as_str()), (2, ""), "{more:?}");
    }
    assert_eq!(contents(setup.dir.path()), before);
}

/// The name cannot control a terminal, and the path is known all the same.
#[cfg(unix)]
#[test]
fn a_folder_with_a_strange_name_is_shown_clean_and_known_by_its_path() {
    let setup = Setup::new();
    for (name, text) in [
        ("-x y", "-x y"),
        ("w\u{1b}[2J\nb", "w?[2J?b"),
        ("$(id) \"'", "$(id) \"'"),
        ("\u{202e}日本", "?日本"),
    ] {
        let path = folder(&setup, name);
        assert_eq!(change(&setup, "--add-folder", &path).0, 0);
        assert_eq!(folders(&setup), [(path.clone(), text.into())]);
        let answer = format!("Noted in Buddy.md. It is for the folder {text}.");
        setup.notes(&[&format!("--for={path}"), "a"], &answer);
        let (code, out, _) = change(&setup, "--remove-folder", &path);
        assert_eq!((code, out.lines().count()), (0, 1), "{out}");
        assert!(!out.contains(['\u{1b}', '\u{202e}']), "{out:?}");
        assert_eq!(folders(&setup), []);
    }
}
