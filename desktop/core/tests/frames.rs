//! Reads the stream of the real `buddy frames` and answers of the real `buddy open` and `buddy status`. Set
//! `BUDDY_BIN` to a built `buddy`, as the workflow of the desktop pet does. Without it, these tests pass without
//! running anything and say so. In CI, where nobody reads that, they fail.

use std::env;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use buddy_desktop_core::again;
use buddy_desktop_core::evolve;
use buddy_desktop_core::form;
use buddy_desktop_core::icon::{self, Size};
use buddy_desktop_core::locate::child_env;
use buddy_desktop_core::look;
use buddy_desktop_core::marks::Inset;
use buddy_desktop_core::menu::{self, Asked, Choice};
use buddy_desktop_core::note::{self, Whom};
use buddy_desktop_core::open::{Answer, Opener};
use buddy_desktop_core::process;
use buddy_desktop_core::remind::After;
use buddy_desktop_core::status;
use buddy_desktop_core::stream::{LONGEST_LINE, Read, Stream, read_line};

/// The program.
fn buddy() -> Option<PathBuf> {
    let found = env::var_os("BUDDY_BIN").map(PathBuf::from);
    if found.is_none() {
        assert!(
            env::var_os("CI").is_none(),
            "BUDDY_BIN is not set, so the real buddy would not be tried. In CI, set it to the path of a built buddy"
        );
        eprintln!("BUDDY_BIN is not set, so the real buddy is not tried");
    }
    found
}

/// A data directory with one session that waits.
fn home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let events = home.path().join("events");
    fs::create_dir(&events).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let device = "00000000-0000-4000-8000-00000000000a";
    fs::write(home.path().join("device-id"), device).unwrap();
    let line = format!(
        "{{\"v\":1,\"id\":\"00000000-0000-4000-8000-0000000000e1\",\"device\":\"{device}\",\"device_label\":\"desk\",\
         \"at\":{now},\"host\":\"claude\",\"session\":\"s1\",\"project\":\"web\",\"kind\":\"needs_you\"}}\n"
    );
    fs::write(events.join(format!("{device}.jsonl")), line).unwrap();
    home
}

fn command(buddy: &Path, home: &Path) -> Command {
    let mut command = Command::new(buddy);
    command
        .env("HOME", home)
        .envs(child_env(None, None, Some(home), None));
    command
}

/// Starts `buddy frames` with these options.
fn frames(buddy: &Path, home: &Path, options: &[&str]) -> Child {
    let mut command = command(buddy, home);
    command
        .arg("frames")
        .args(options)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    process::start(&mut command).unwrap()
}

#[test]
fn the_real_stream_becomes_live_and_shows_the_waiting_session() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    let mut child = frames(&buddy, home.path(), &[]);
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut stream = Stream::new(1, Instant::now());
    let mut buffer = Vec::new();
    let mut still = None;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !stream.is_live() && Instant::now() < deadline {
        assert_eq!(
            read_line(&mut reader, &mut buffer, LONGEST_LINE).unwrap(),
            Read::Line
        );
        still = stream.take(&buffer).still.or(still);
    }
    assert!(stream.is_live(), "{:?}", stream.phase);
    // By then, it has also said how the pet looks at rest.
    let icon = icon::icon(&still.unwrap(), Size { side: 32, room: 32 }).unwrap();
    let opaque = icon
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] == 255);
    // An infant fills more than a quarter, see docs/evolution.md.
    assert!(opaque.count() > 32 * 32 / 4);
    let image = stream.image().unwrap();
    assert_eq!((image.width, image.height), (20, 16));
    let state = stream.state.as_ref().unwrap();
    assert_eq!(state.waiting, 1);
    assert!(state.bottles[0].lines[0].contains("waiting for you"));
    let list = stream.sessions.as_ref().unwrap();
    assert_eq!(list.sessions[0].line, state.bottles[0].lines[0]);
    // Closing its output ends it, as when the app quits.
    drop(reader);
    let _ = child.kill();
    child.wait().unwrap();
}

#[test]
fn the_marks_stand_beside_each_look_of_a_species() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    // How far they move in: from the left, from above and from the right, for an infant, an evolved and an ascended
    // look.
    // `tests/page.test.js` of the page has the same numbers.
    for (species, looks) in [
        ("sprout", [[3, 3, 3], [0, 0, 0], [0, 0, 0]]),
        ("ripple", [[3, 6, 3], [0, 0, 0], [0, 0, 0]]),
        ("ember", [[3, 6, 3], [1, 0, 1], [0, 0, 0]]),
        ("glint", [[2, 5, 2], [0, 1, 0], [0, 0, 0]]),
        ("pebble", [[2, 8, 2], [0, 1, 0], [0, 0, 0]]),
        ("dragon", [[0, 5, 3], [0, 0, 0], [0, 0, 0]]),
    ] {
        for (form, wanted) in ["hatchling", "evolved", "ascended"].into_iter().zip(looks) {
            // By hand, so that no Buddy has to get that far.
            let choice = format!(r#"{{"form":"{form}"}}"#);
            fs::write(home.path().join("form.json"), choice).unwrap();
            let mut child = frames(&buddy, home.path(), &["--species", species]);
            let mut reader = BufReader::new(child.stdout.take().unwrap());
            let mut stream = Stream::new(1, Instant::now());
            let mut buffer = Vec::new();
            while !stream.is_live() {
                let read = read_line(&mut reader, &mut buffer, LONGEST_LINE).unwrap();
                assert_eq!(read, Read::Line);
                stream.take(&buffer);
            }
            let Inset { left, top, right } = stream.inset();
            assert_eq!([left, top, right], wanted, "{species} as {form}");
            let _ = child.kill();
            child.wait().unwrap();
        }
    }
}

/// The log of another device with this many made-up turns of 10 XP each, and a Buddy called Momo.
fn far_log(turns: u64) -> String {
    let turns = (0..turns).map(|n| {
        let at = 1_700_000_000_000 + n * 300_000;
        let event = |kind: &str, at: u64| {
            format!(
                "{{\"v\":1,\"id\":\"{kind}-{n}\",\"device\":\"far\",\"device_label\":\"far\",\"at\":{at},\
                 \"host\":\"claude\",\"session\":\"s{n}\",\"project\":\"web\",\"kind\":\"{kind}\"}}\n"
            )
        };
        event("working", at) + &event("finished", at + 20_000)
    });
    turns.collect::<String>()
        + &of_far_buddy(r#""id":"hatch","kind":"hatched","name":"Momo","species":"ember""#)
}

/// An event about that Buddy in the same log.
fn of_far_buddy(more: &str) -> String {
    format!(
        "{{\"v\":1,\"device\":\"far\",\"device_label\":\"far\",\"at\":1,\"host\":\"\",\"session\":\"\",\
         \"project\":\"\",\"buddy\":\"00000000-0000-4000-8000-0000000000ff\",{more}}}\n"
    )
}

#[test]
fn the_item_of_the_menu_evolves_one_step_and_the_stream_brings_its_moment() {
    let Some(buddy) = buddy() else {
        return;
    };
    // One session waits all the time, which takes nothing from the moment.
    let home = home();
    let log = home.path().join("events/far.jsonl");
    // Level 30, with three evolutions ready.
    fs::write(&log, far_log(4350)).unwrap();
    let env = child_env(None, None, Some(home.path()), None);
    let env = [env, vec![("HOME".into(), home.path().into())]].concat();

    let mut child = frames(&buddy, home.path(), &[]);
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut stream = Stream::new(1, Instant::now());
    let mut buffer = Vec::new();
    // Reads on until the item has this text, or is gone, and gives the key that a click on it passes.
    let mut wait_for = |stream: &mut Stream, text: Option<&str>| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let facts = menu::Facts {
                stream,
                status: &Asked::NotYet,
                hiding: None,
                is_on: true,
                remind_after: After::default(),
            };
            let begin = menu::contents(&facts).begin;
            if stream.is_live() && begin.as_ref().map(|item| item.text.as_str()) == text {
                return begin.map(|item| match item.choice {
                    Choice::Evolve(key) if item.is_enabled => key,
                    other => panic!("{other:?}"),
                });
            }
            assert!(Instant::now() < deadline, "no {text:?}, but {begin:?}");
            read_line(&mut reader, &mut buffer, LONGEST_LINE).unwrap();
            stream.take(&buffer);
        }
    };
    let moment = |stream: &Stream| {
        let evolved = stream.evolved()?;
        Some((evolved.number, evolved.milestone.clone(), evolved.burst))
    };

    let first = wait_for(&mut stream, Some("Begin Evolution")).unwrap();
    assert_eq!(moment(&stream), None);
    evolve::evolve(&first, &buddy, &env).unwrap();
    let second = wait_for(&mut stream, Some("Begin Awakening")).unwrap();
    assert_eq!(moment(&stream), Some((1, "Evolution".into(), true)));
    assert_eq!(stream.state.as_ref().unwrap().waiting, 1);

    // An item that is out of date changes nothing and says why.
    let logs = || {
        let files = fs::read_dir(home.path().join("events")).unwrap();
        let mut logs: Vec<_> = files
            .map(|f| fs::read(f.unwrap().path()).unwrap())
            .collect();
        logs.sort();
        logs
    };
    let before = logs();
    let why = evolve::evolve(&first, &buddy, &env).unwrap_err();
    assert_eq!(
        why,
        "buddy evolve did not work: Evolution is not the next evolution: Momo is now Evolved"
    );
    // Nor does a key that looks like an option.
    let why = evolve::evolve("--json", &buddy, &env).unwrap_err();
    assert!(
        why.starts_with("buddy evolve did not work: no form has this key"),
        "{why}"
    );
    assert_eq!(logs(), before);

    // With the effects off, the name comes alone.
    look::turn_effects(false, &buddy, &env).unwrap();
    evolve::evolve(&second, &buddy, &env).unwrap();
    wait_for(&mut stream, Some("Begin First Ascension")).unwrap();
    assert_eq!(moment(&stream), Some((2, "Awakening".into(), false)));

    // The last one comes from the other device, without a moment. Then there is none left.
    let evolved = of_far_buddy(r#""id":"evolve","kind":"evolved","form":"ascended""#);
    fs::write(&log, fs::read_to_string(&log).unwrap() + &evolved).unwrap();
    assert_eq!(wait_for(&mut stream, None), None);
    assert_eq!(moment(&stream), None);
    let _ = child.kill();
    child.wait().unwrap();
}

#[test]
fn the_menu_lists_what_was_evolved_and_a_click_gets_it_without_writing_anything() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    // Enough for level 20. One evolution came from another device, and the next one is only ready.
    let evolved = of_far_buddy(r#""id":"evolve","kind":"evolved","form":"evolved""#);
    let log = home.path().join("events/far.jsonl");
    fs::write(log, far_log(2000) + &evolved).unwrap();
    let env = child_env(None, None, Some(home.path()), None);
    let env = [env, vec![("HOME".into(), home.path().into())]].concat();
    let mut ask = command(&buddy, home.path());
    ask.args(["status", "--json"]);
    let finished = process::run(ask, Duration::from_secs(10)).unwrap();
    let forms = status::parse(&finished.stdout).unwrap().forms.unwrap();
    assert_eq!(forms.had().collect::<Vec<_>>(), [("evolved", "Evolution")]);

    let files = || {
        let folders = [home.path().to_path_buf(), home.path().join("events")];
        let entries = folders
            .into_iter()
            .flat_map(|dir| fs::read_dir(dir).unwrap());
        let paths = entries.map(|entry| entry.unwrap().path());
        let mut files: Vec<_> = paths
            .map(|path| (path.clone(), fs::read(path).ok()))
            .collect();
        files.sort();
        files
    };
    let before = files();
    let again = again::ask("evolved", &buddy, &env).unwrap();
    assert_eq!((again.milestone.as_str(), again.burst), ("Evolution", true));
    assert_ne!(again.before.image, again.after.image);
    let why = again::ask("awakened", &buddy, &env).unwrap_err();
    let expected =
        "buddy frames did not work: Awakening cannot be played again: the Buddy is now Evolved";
    assert_eq!(why, expected);
    // Nor does a key that looks like an option do anything else.
    let why = again::ask("--species=dragon", &buddy, &env).unwrap_err();
    assert_eq!(why, "buddy frames did not work: no evolution has this key");
    assert_eq!(files(), before);
}

#[test]
fn the_switch_of_the_effects_reaches_the_stream_of_every_view() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    // Enough for level 10, and a Buddy that has evolved to the first form with an effect.
    let evolved = of_far_buddy(r#""id":"evolve","kind":"evolved","form":"evolved""#);
    let log = home.path().join("events/far.jsonl");
    fs::write(log, far_log(500) + &evolved).unwrap();
    let env = child_env(None, None, Some(home.path()), None);
    let env = [env, vec![("HOME".into(), home.path().into())]].concat();
    let effects = || {
        let mut status = command(&buddy, home.path());
        status.args(["status", "--json"]);
        let finished = process::run(status, Duration::from_secs(10)).unwrap();
        status::parse(&finished.stdout).unwrap().effects
    };

    let mut child = frames(&buddy, home.path(), &[]);
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut stream = Stream::new(1, Instant::now());
    let mut buffer = Vec::new();
    let mut wait_for = |glow| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while stream.form().map(|form| form.glow) != Some(glow) {
            assert!(Instant::now() < deadline, "no glow {glow}");
            read_line(&mut reader, &mut buffer, LONGEST_LINE).unwrap();
            stream.take(&buffer);
        }
    };
    wait_for(1);
    assert_eq!(effects(), Some(true));
    for (on, glow) in [(false, 0), (true, 1)] {
        look::turn_effects(on, &buddy, &env).unwrap();
        // It is that of the data directory, which `buddy watch` reads too, and not one of the app.
        assert_eq!(home.path().join("form.json").exists(), !on);
        assert_eq!(effects(), Some(on));
        wait_for(glow);
    }
    let _ = child.kill();
    child.wait().unwrap();
}

#[test]
fn a_chosen_form_reaches_the_stream_and_an_evolution_plays_around_it() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    // Enough for level 10.
    let log = home.path().join("events/far.jsonl");
    fs::write(log, far_log(500)).unwrap();
    let env = child_env(None, None, Some(home.path()), None);
    let env = [env, vec![("HOME".into(), home.path().into())]].concat();
    let chosen = || {
        let mut status = command(&buddy, home.path());
        status.args(["status", "--json"]);
        let finished = process::run(status, Duration::from_secs(10)).unwrap();
        let status = status::parse(&finished.stdout).unwrap();
        status.forms.unwrap().chosen
    };
    let choose = |key: &str| form::choose(key, &buddy, &env);
    // What the menu said may be out of date.
    let why = "buddy look did not work: Evolved is ready, but the Buddy has not evolved to it yet";
    assert!(choose("evolved").unwrap_err().starts_with(why));
    assert_eq!(chosen(), None);
    choose("hatchling").unwrap();
    assert_eq!(chosen().as_deref(), Some("hatchling"));

    let mut child = frames(&buddy, home.path(), &[]);
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut stream = Stream::new(1, Instant::now());
    let mut buffer = Vec::new();
    let mut wait_for = |stream: &mut Stream, wanted: &dyn Fn(&Stream) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !wanted(stream) {
            assert!(Instant::now() < deadline, "{:?}", stream.form());
            read_line(&mut reader, &mut buffer, LONGEST_LINE).unwrap();
            stream.take(&buffer);
        }
    };
    wait_for(&mut stream, &Stream::is_live);
    evolve::evolve("evolved", &buddy, &env).unwrap();
    wait_for(&mut stream, &|stream| stream.evolved().is_some());
    let evolved = stream.evolved().unwrap();
    assert_eq!(
        (evolved.milestone.as_str(), evolved.burst),
        ("Evolution", true)
    );
    let form = stream.form().unwrap();
    assert_eq!((form.key.as_str(), form.glow), ("hatchling", 0));

    choose(form::LATEST).unwrap();
    assert_eq!(chosen(), None);
    wait_for(&mut stream, &|stream| {
        stream.form().unwrap().key == "evolved"
    });
    assert_eq!(stream.form().unwrap().glow, 1);
    let _ = child.kill();
    child.wait().unwrap();
}

#[test]
fn a_note_is_in_the_file_as_it_was_typed_and_nothing_else_changes() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    let env = child_env(None, None, Some(home.path()), None);
    let env = [env, vec![("HOME".into(), home.path().into())]].concat();
    let take = |text: &str| note::take(text, Whom::General, &buddy, &env);
    let logs = || {
        let files = fs::read_dir(home.path().join("events")).unwrap();
        let mut logs: Vec<_> = files
            .map(|f| fs::read(f.unwrap().path()).unwrap())
            .collect();
        logs.sort();
        logs
    };
    let before = logs();

    for text in ["--help", "- it's \"broken\" $HOME\n\nin 两行"] {
        let noted = take(text).unwrap();
        assert_eq!(noted.told, "Noted in Buddy.md.");
        assert!(!noted.has_warning);
    }
    let file = home.path().join("notes/Buddy.md");
    let notes = fs::read_to_string(&file).unwrap();
    assert!(notes.contains("` --help\n"), "{notes}");
    assert!(
        notes.contains("` - it's \"broken\" $HOME\n\n  in 两行\n"),
        "{notes}"
    );
    // A plain note, which comes back with no session.
    assert!(!home.path().join("session-notes.json").exists());

    // What it refuses, it says itself, and without the text.
    let long = "x".repeat(8193);
    assert_eq!(
        take(&long).unwrap_err(),
        "the note has at least 8193 bytes, and at most 8192 fit. Nothing was noted"
    );
    assert_eq!(take(" \n").unwrap_err(), "there is nothing to note");
    assert_eq!(fs::read_to_string(&file).unwrap(), notes);
    fs::remove_dir_all(home.path().join("notes")).unwrap();
    fs::write(home.path().join("notes"), "no folder").unwrap();
    let why = take("one\ntwo words").unwrap_err();
    assert!(why.contains("Nothing was noted"), "{why}");
    assert!(
        !why.contains("two words") && !why.contains("The text was"),
        "{why}"
    );
    assert_eq!(logs(), before);
}

#[test]
fn a_note_for_a_session_of_the_list_comes_back_with_its_next_bottle() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    let env = child_env(None, None, Some(home.path()), None);
    let env = [env, vec![("HOME".into(), home.path().into())]].concat();
    // `buddy note` takes no ID like `s1`, so that one is not in the list.
    let listed = note::sessions::list(&buddy, &env).unwrap();
    assert_eq!((listed.sessions.len(), listed.folders), (0, Some(vec![])));
    let device = fs::read_to_string(home.path().join("device-id")).unwrap();
    let log = home.path().join(format!("events/{device}.jsonl"));
    let session = "00000000-0000-4000-8000-000000000001";
    let add = |id: &str, kind: &str, later: Duration| {
        let now = std::time::SystemTime::now() + later;
        let now = now.duration_since(std::time::UNIX_EPOCH).unwrap();
        let line = format!(
            "{{\"v\":1,\"id\":\"{id}\",\"device\":\"{device}\",\"device_label\":\"desk\",\"at\":{},\"host\":\"claude\",\
             \"session\":\"{session}\",\"project\":\"web\",\"kind\":\"{kind}\"}}\n",
            now.as_millis()
        );
        let before = fs::read_to_string(&log).unwrap();
        fs::write(&log, before + &line).unwrap();
    };
    add("begin", "working", Duration::ZERO);

    let sessions = note::sessions::list(&buddy, &env).unwrap().sessions;
    let [chosen] = &sessions[..] else {
        panic!("{sessions:?}");
    };
    assert_eq!(
        (&*chosen.id, &*chosen.text, &*chosen.state),
        (session, "web", "working")
    );
    let noted = note::take(
        "check the lock file\ntoo",
        Whom::Session(&chosen.id),
        &buddy,
        &env,
    )
    .unwrap();
    assert_eq!(
        noted.told,
        "Noted in Buddy.md. It comes back with the next bottle of web."
    );
    assert!(!noted.has_warning);
    let file = fs::read_to_string(home.path().join("notes/Buddy.md")).unwrap();
    assert!(
        file.contains("` check the lock file\n  too\n  from web\n"),
        "{file}"
    );

    // Surely after the note, for which the same millisecond would be too early.
    let bottle = "00000000-0000-4000-8000-0000000000e2";
    add(bottle, "finished", Duration::from_secs(1));
    assert_eq!(
        note::sessions::list(&buddy, &env).unwrap().sessions[0].state,
        "finished · just now"
    );
    let mut command = command(&buddy, home.path());
    command.args(["open", &format!("--id={bottle}")]);
    let answer = process::run(command, process::PATIENCE).unwrap();
    let answer = String::from_utf8(answer.stdout).unwrap();
    assert!(
        answer.contains("\"check the lock file\""),
        "no note: {answer}"
    );
}

#[test]
fn a_folder_comes_into_the_list_gets_a_note_and_goes_again() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    let env = child_env(None, None, Some(home.path()), None);
    let env = [env, vec![("HOME".into(), home.path().into())]].concat();
    let listed = || note::sessions::list(&buddy, &env).unwrap().folders.unwrap();
    let web = home.path().join("a b/web");
    fs::create_dir_all(&web).unwrap();
    let added = note::folders::add(&web, &buddy, &env).unwrap();
    assert_eq!((&*added.text, Path::new(&added.path)), ("web", &*web));
    assert_eq!(note::folders::add(&web, &buddy, &env).unwrap(), added);
    assert_eq!(listed(), std::slice::from_ref(&added));

    let noted = note::take("a", Whom::Folder(&added.path), &buddy, &env).unwrap();
    assert_eq!(noted.told, "Noted in Buddy.md. It is for the folder web.");
    let file = fs::read_to_string(home.path().join("notes/Buddy.md")).unwrap();
    assert!(file.ends_with("` a\n  for web\n"), "{file}");

    fs::remove_dir(&web).unwrap();
    note::folders::remove(&added.path, &buddy, &env).unwrap();
    assert_eq!(listed(), []);
    let why = note::folders::add(&web, &buddy, &env).unwrap_err();
    assert!(
        why.ends_with("is not there. The list stays as it is"),
        "{why}"
    );
}

#[test]
fn the_real_open_and_status_are_understood() {
    let Some(buddy) = buddy() else {
        return;
    };
    let home = home();
    let env = child_env(None, None, Some(home.path()), None);
    // `HOME` keeps the person who runs the tests out.
    let env = [env, vec![("HOME".into(), home.path().into())]].concat();
    let answer = Opener::default().open(&buddy, &env).unwrap();
    let Answer::Opened(shown) = answer else {
        panic!("{answer:?}")
    };
    assert_eq!(shown.jump, "unknown");
    assert!(shown.lines[0].contains("waiting for you"));

    // The one that waited is not finished, and a `buddy` from before `--finished` would say so.
    let outcome = Opener::default().open_finished(&buddy, &env).unwrap();
    assert!(outcome.note.is_some() || outcome.lines[0].contains("still wait"));

    let mut status = command(&buddy, home.path());
    status.args(["status", "--json"]);
    let finished = process::run(status, Duration::from_secs(10)).unwrap();
    let status = status::parse(&finished.stdout).unwrap();
    // A `buddy` from before `looks` leaves it out, and one that named something in it otherwise would seem to.
    if String::from_utf8_lossy(&finished.stdout).contains("\"looks\"") {
        let looks = status.looks.unwrap();
        assert!(looks.all().contains(&looks.drawn));
    }
    // A `buddy` from before `data_directory` leaves it out.
    if let Some(directory) = status.data_directory {
        assert_eq!(directory, home.path());
    }
}
