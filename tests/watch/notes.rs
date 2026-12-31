//! Notes that come back with the bottles of their session, in `buddy open` and in the view.

use std::fs;
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::desk::{Desk, OWN, report, tmux_pane, watch_sized};
use crate::terminal::{read_in_background, wait, wait_for};

const TEXT: &str = "check the lock file too";

/// Puts these notes in place, each of the session `s1`, with this text and taken so many seconds ago.
fn keep(desk: &Desk, notes: &[(&str, u64)]) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now = now.as_millis() as u64;
    let note = |(text, ago): &(&str, u64)| {
        let at = now - ago * 1000;
        json!({"host": "claude", "session": "s1", "at": at, "text": text})
    };
    let notes: Vec<Value> = notes.iter().map(note).collect();
    fs::write(
        desk.path("home/session-notes.json"),
        json!(notes).to_string(),
    )
    .unwrap();
}

/// The files of the notes. Nothing but `buddy note` may change them, or create the lock.
fn files(desk: &Desk) -> [Option<Vec<u8>>; 3] {
    ["session-notes.json", "session-notes.lock", "notes/Buddy.md"]
        .map(|name| fs::read(desk.path("home").join(name)).ok())
}

#[test]
fn an_answer_has_the_notes_and_opening_changes_none_of_their_files() {
    let desk = Desk::new(OWN, "[]");
    fs::create_dir(desk.path("home/notes")).unwrap();
    fs::write(desk.path("home/notes/Buddy.md"), "- [ ] `14:05` mine\n").unwrap();
    // The bottle is 125 seconds old. Another one is of a session without a note.
    desk.note(OWN, "done", "s2", "web", "finished", 300);
    // One is too old, and one is from after the bottle.
    let week = 7 * 24 * 60 * 60;
    let notes = [
        ("old", week),
        ("a\u{1b}[2J\u{202e}", 400),
        (TEXT, 200),
        ("later", 60),
    ];
    keep(&desk, &notes);
    let before = files(&desk);
    let shown = json!(["a?[2J?", TEXT]);
    let first = desk.answer(&[]);
    assert_eq!(
        (&first["type"], &first["notes"]),
        (&json!("opened"), &shown)
    );
    // They are no version of the text.
    assert_eq!(first["lines"].as_array().unwrap().len(), 4);
    assert!(!first["lines"].to_string().contains("lock file"));
    let second = desk.answer(&[]);
    assert_eq!(second["type"], "opened");
    assert_eq!(second.get("notes"), None);
    let third = desk.answer(&[]);
    assert_eq!(
        (&third["type"], &third["notes"]),
        (&json!("waiting"), &shown)
    );
    assert_eq!(files(&desk), before);
}

#[test]
fn a_file_of_notes_that_cannot_be_used_costs_only_the_notes() {
    let desk = Desk::new(OWN, "[]");
    keep(&desk, &[(TEXT, 200)]);
    let file = desk.path("home/session-notes.json");
    let mine = desk.path("mine");
    let good = fs::read(&file).unwrap();
    assert_eq!(desk.answer(&[])["notes"], json!([TEXT]));
    let long = [good.as_slice(), &b" ".repeat(1024 * 1024)].concat();
    for content in [&long[..], b"{"] {
        fs::write(&file, content).unwrap();
        assert_eq!(desk.answer(&[]).get("notes"), None);
        assert_eq!(fs::read(&file).unwrap(), content);
    }
    fs::write(&mine, &good).unwrap();
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink(&mine, &file).unwrap();
    assert_eq!(desk.answer(&[]).get("notes"), None);
}

#[test]
fn a_text_that_buddy_never_wrote_is_cut() {
    let desk = Desk::new(OWN, "[]");
    keep(&desk, &[(&"x".repeat(40_000), 200)]);
    let cut = "x".repeat(119) + "…";
    let line = format!("claude · buddy · laptop — waiting for you · 2m ago · note: {cut}\n");
    assert_eq!(report(&desk.path("home")), line);
    assert_eq!(desk.answer(&[])["notes"], json!([cut]));
    // The view shows as much of it as fits, for the session that still waits.
    let (mut child, _tty, mut keys) = watch_sized(&desk.path("home"), &[], (80, 10));
    let output = read_in_background(keys.try_clone().unwrap());
    assert!(wait_for(&output, b"\x1b[?1049h"));
    keys.write_all(b"\r").unwrap();
    let text = format!(" buddy — waiting for you · {}… ", "x".repeat(51));
    assert!(wait_for(&output, text.as_bytes()));
    keys.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}

#[test]
fn a_note_ends_once_its_bottle_was_opened_and_the_session_went_on() {
    let desk = Desk::new(OWN, "[]");
    keep(&desk, &[(TEXT, 500)]);
    let notes = |desk: &Desk| desk.answer(&[]).get("notes").cloned();
    // An approval ends nothing.
    assert_eq!(notes(&desk), Some(json!([TEXT])));
    desk.note(OWN, "on", "s1", "buddy", "working", 100);
    desk.note(OWN, "first", "s1", "buddy", "finished", 90);
    // Nobody opened that one.
    desk.note(OWN, "again", "s1", "buddy", "working", 80);
    desk.note(OWN, "second", "s1", "buddy", "finished", 70);
    assert_eq!(notes(&desk), Some(json!([TEXT])));
    desk.note(OWN, "gone on", "s1", "buddy", "working", 60);
    desk.note(OWN, "third", "s1", "buddy", "finished", 50);
    let last = desk.answer(&[]);
    assert_eq!((&last["type"], last.get("notes")), (&json!("opened"), None));
}

#[test]
fn the_view_shows_a_note_behind_the_text_as_far_as_it_fits() {
    let long =
        "a thought that is longer than any pane of eighty columns has room for behind a bottle";
    for (kind, notes, columns, text) in [
        (
            "finished",
            &[(TEXT, 200)][..],
            80,
            format!(" buddy · laptop — finished · 2m ago · {TEXT} "),
        ),
        (
            "finished",
            &[(TEXT, 300), ("b", 250), ("c", 200)],
            80,
            format!(" buddy · laptop — finished · 2m ago · {TEXT} · +2 more "),
        ),
        // Of the bottle, only the shortest text is left before the note is cut.
        (
            "finished",
            &[(long, 200)],
            80,
            " buddy — finished · a thought that is longer than any pane of eighty columns h… "
                .into(),
        ),
        (
            "finished",
            &[("a", 200)],
            40,
            " buddy · laptop — finished · 2m ago · a ".into(),
        ),
        // Exactly 20 characters and the mark fit, and one column less has no room for a note.
        (
            "finished",
            &[(long, 200)],
            42,
            " buddy — finished · a thought that is lo… ".into(),
        ),
        (
            "finished",
            &[(long, 200)],
            41,
            " buddy · laptop — finished · 2m ago ".into(),
        ),
        (
            "needs_you",
            &[(TEXT, 200)],
            40,
            " buddy — waiting for you · 2m ago ".into(),
        ),
    ] {
        let desk = Desk::new(OWN, "[]");
        let log = desk.path(&format!("home/events/{OWN}.jsonl"));
        fs::remove_file(log).unwrap();
        desk.note(OWN, "1", "s1", "buddy", kind, 125);
        keep(&desk, notes);
        let before = files(&desk);
        let (mut child, _tty, mut keys) = watch_sized(&desk.path("home"), &[], (columns, 10));
        let output = read_in_background(keys.try_clone().unwrap());
        assert!(wait_for(&output, b"\x1b[?1049h"));
        keys.write_all(b"\r").unwrap();
        assert!(wait_for(&output, text.as_bytes()), "{columns}: {text}");
        keys.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
        assert_eq!(files(&desk), before);
    }
}

#[test]
fn a_guessed_pane_goes_before_the_note() {
    let panes = tmux_pane("%12").replace("}]", r#","inferred":true}]"#);
    let desk = Desk::new(OWN, &panes);
    keep(&desk, &[("a", 200)]);
    let (mut child, _tty, mut keys) = watch_sized(&desk.path("home"), &[], (80, 10));
    let output = read_in_background(keys.try_clone().unwrap());
    assert!(wait_for(&output, b"\x1b[?1049h"));
    keys.write_all(b"\r").unwrap();
    let text = "claude · buddy · laptop — waiting for you · 2m ago · guessed pane · a ";
    assert!(wait_for(&output, text.as_bytes()));
    keys.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}

#[test]
fn a_pipe_gets_one_line_for_each_bottle() {
    let desk = Desk::new(OWN, "[]");
    desk.note(OWN, "2", "s2", "web", "finished", 125);
    let ask = "claude · buddy · laptop — waiting for you · 2m ago";
    let done = "claude · web · laptop — finished · 2m ago";
    assert_eq!(report(&desk.path("home")), format!("{ask}\n{done}\n"));
    keep(&desk, &[(TEXT, 200)]);
    let before = files(&desk);
    let expected = format!("{ask} · note: {TEXT}\n{done}\n");
    assert_eq!(report(&desk.path("home")), expected);
    assert_eq!(files(&desk), before);
    keep(&desk, &[("a\nb", 300), (TEXT, 200)]);
    let expected = format!("{ask} · note: a?b · +1 more\n{done}\n");
    assert_eq!(report(&desk.path("home")), expected);
}
