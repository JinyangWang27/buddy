//! Reads what the CLI's own tests wrote down in `tests/contract/`: the stream of `buddy frames`, the answers of
//! `buddy open`, `buddy status --json` and `buddy notes --sessions`. It needs no `buddy`.
//!
//! What the core understood is turned back into JSON and has to be the line it came from. So a field with another name
//! is noticed too, also one that may be left out.

use std::collections::BTreeSet;
use std::fs;
use std::iter;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use buddy_desktop_core::again;
use buddy_desktop_core::alpha::is_visible;
use buddy_desktop_core::look::Look;
use buddy_desktop_core::note::sessions;
use buddy_desktop_core::open::{self, Answer};
use buddy_desktop_core::status;
use buddy_desktop_core::stream::{
    self, Color, Fault, Image, LONGEST_LINE, Message, Read, Stream, read_line,
};
use serde_json::{Map, Value, json};

const HELP: &str = "The CLI now says something the desktop pet does not read like that. If the file was edited by \
                    hand, write it anew (tests/contract/README.md). If the CLI changed, teach desktop/core/src to read \
                    it, or say in desktop/core/tests/contract.rs that it is skipped on purpose";

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/contract")
}

/// What more than one of the programs has as a value or a rule of its own.
fn shared() -> Value {
    serde_json::from_str(&fs::read_to_string(folder().join("shared.json")).unwrap()).unwrap()
}

fn lines(name: &str) -> Vec<String> {
    let text = fs::read_to_string(folder().join(name)).unwrap();
    let lines: Vec<_> = text.lines().map(String::from).collect();
    assert!(!lines.is_empty(), "{name} is empty");
    lines
}

/// An object without the fields that are `null` here, which stand for those the CLI leaves out.
fn object(fields: Value) -> Value {
    let Value::Object(fields) = fields else {
        panic!("no object")
    };
    let is_there = |(_, value): &(String, Value)| !value.is_null();
    Value::Object(fields.into_iter().filter(is_there).collect())
}

/// `true`, or nothing for a flag that is left out.
fn flag(is_set: bool) -> Value {
    if is_set { json!(true) } else { Value::Null }
}

/// The same for a number.
fn unless_zero(number: u64) -> Value {
    if number > 0 {
        json!(number)
    } else {
        Value::Null
    }
}

fn image(kind: &str, image: &Image) -> Value {
    assert_eq!(image.alpha.len() as u32, image.width * image.height);
    assert!(image.alpha.contains(&255), "{kind}");
    json!({"type": kind, "width": image.width, "height": image.height, "pixels": image.pixels})
}

/// The same for a list.
fn unless_empty(list: &[String]) -> Value {
    if list.is_empty() {
        Value::Null
    } else {
        json!(list)
    }
}

/// What a message says, as the CLI writes it.
fn written(message: &Message) -> Value {
    match message {
        Message::Frame(frame) => image("frame", frame),
        Message::Picture(id, picture) => {
            let mut message = image("picture", picture);
            message["id"] = json!(id);
            message
        }
        Message::Show(picture) => json!({"type": "show", "picture": picture}),
        Message::Still(still) => image("still", still),
        Message::Notice(text) => json!({"type": "notice", "text": text}),
        Message::Desktop(on) => json!({"type": "desktop", "on": on}),
        Message::Buddy(name) => json!({"type": "buddy", "name": name}),
        Message::State(state) => {
            let bottle = |bottle: &stream::Bottle| {
                object(json!({
                    "urgent": bottle.urgent, "id": bottle.id, "here": bottle.here, "at": bottle.at,
                    "lines": bottle.lines, "notes": unless_empty(&bottle.notes),
                }))
            };
            object(json!({
                "type": "state", "waiting": state.waiting, "finished": state.finished,
                "working": state.working, "bottles": state.bottles.iter().map(bottle).collect::<Vec<_>>(),
                "incomplete": flag(state.incomplete), "napping": flag(state.napping),
                "notes": unless_empty(&state.notes),
            }))
        }
        Message::Sessions(list) => {
            let visit = |visit: &stream::Visit| object(json!({"id": visit.id, "line": visit.line}));
            let sessions: Vec<_> = list.sessions.iter().map(visit).collect();
            json!({"type": "sessions", "sessions": sessions, "rest": list.rest})
        }
        Message::Level(level) => object(json!({
            "type": "level", "level": level.level, "xp": level.xp, "level_xp": level.level_xp,
            "next_level_xp": level.next_level_xp, "rose": level.rose,
            "milestone": level.milestone,
        })),
        Message::Form(form) => {
            let hex = |[r, g, b]: Color| format!("#{r:02x}{g:02x}{b:02x}");
            let ready = form
                .ready
                .iter()
                .map(|next| json!({"key": next.key, "milestone": next.milestone}));
            let ready: Vec<_> = ready.collect();
            object(json!({
                "type": "form", "key": form.key, "glow": form.glow, "aura": form.aura, "particles": form.particles,
                "rim": hex(form.rim), "halo": hex(form.halo), "colors": form.colors.map(hex),
                "ready": if ready.is_empty() { Value::Null } else { json!(ready) },
                "milestone": form.milestone, "burst": flag(form.burst),
            }))
        }
        // The core reads every type there is. One that it shall skip gets an exception here.
        Message::Other => panic!("a type this app does not know. {HELP}"),
    }
}

/// Compares what was understood with the line, whose version the parser has checked.
fn same(place: &str, understood: Value, line: &Value) {
    let mut understood = understood;
    understood["v"] = json!(1);
    assert_eq!(understood, *line, "{place}. {HELP}");
}

#[test]
fn every_line_of_the_stream_is_understood() {
    let mut seen = BTreeSet::new();
    for name in ["stream.jsonl", "stream-from.jsonl", "stream-own-pet.jsonl"] {
        let mut whole = Stream::new(1, Instant::now());
        for (i, line) in lines(name).iter().enumerate() {
            let place = format!("{name}, line {}", i + 1);
            let message = stream::parse(line.as_bytes())
                .unwrap_or_else(|fault| panic!("{place}: {fault}. {HELP}"));
            let mut line: Value = serde_json::from_str(line).unwrap();
            if let Message::Form(form) = &message {
                // No text names a form. The item in the menu and the moment have the name of the evolution.
                let fields = line.as_object_mut().unwrap();
                skip(fields, &["title"], &place);
                for next in fields
                    .get_mut("ready")
                    .into_iter()
                    .flat_map(|ready| ready.as_array_mut().unwrap())
                {
                    skip(next.as_object_mut().unwrap(), &["title"], &place);
                }
                seen.extend((!form.ready.is_empty()).then(|| "form with ready".into()));
                seen.extend(
                    form.milestone
                        .as_ref()
                        .map(|_| "form with milestone".into()),
                );
                seen.extend(form.burst.then(|| "form with burst".into()));
            }
            if let Message::Level(_) = message {
                // `ready` of the form says the same, also later.
                let can_evolve = line.as_object_mut().unwrap().remove("can_evolve");
                seen.extend(can_evolve.map(|_| "level that can evolve".into()));
            }
            same(&place, written(&message), &line);
            // What the CLI can leave out or say in several ways has to be in the files in each of them.
            let kind = line["type"].as_str().unwrap();
            seen.insert(match &message {
                Message::Desktop(on) => format!("{kind} {on:?}"),
                Message::Buddy(name) => format!("{kind} {}", name.is_some()),
                Message::Level(level) => {
                    let milestone = level.milestone.is_some();
                    format!("{kind} {} {milestone}", level.rose)
                }
                Message::Form(form) => format!("{kind} {}", form.glow > 0),
                Message::Notice(text) => format!("{kind} {}", !text.is_empty()),
                _ => kind.into(),
            });
            if let Message::State(state) = &message {
                for bottle in &state.bottles {
                    seen.insert(format!("bottle {} {}", bottle.urgent, bottle.id.is_some()));
                    seen.extend((!bottle.notes.is_empty()).then(|| "bottle with notes".into()));
                }
                seen.extend((!state.notes.is_empty()).then(|| "state with notes".into()));
                seen.extend(state.incomplete.then(|| "incomplete".into()));
                seen.extend(state.napping.then(|| "napping".into()));
            }
        }
        // Together they are a stream that the pet shows.
        for line in lines(name) {
            whole.take(line.as_bytes());
        }
        assert!(whole.is_live(), "{name}: {:?}", whole.phase);
        assert!(whole.image().is_some());
        assert_eq!(whole.is_frame(), name != "stream-own-pet.jsonl");
    }
    let expected = [
        "bottle false false",
        "bottle false true",
        "bottle true true",
        "bottle with notes",
        "buddy false",
        "buddy true",
        "desktop None",
        "desktop Some(false)",
        "desktop Some(true)",
        "form false",
        "form true",
        "form with burst",
        "form with milestone",
        "form with ready",
        "frame",
        "incomplete",
        "level false false",
        "level that can evolve",
        "level true false",
        "level true true",
        "napping",
        "notice false",
        "notice true",
        "picture",
        "sessions",
        "show",
        "state",
        "state with notes",
        "still",
    ];
    assert_eq!(seen.iter().collect::<Vec<_>>(), expected);
}

#[test]
fn an_evolution_that_is_played_again_is_understood() {
    for (name, pictures, sharp) in [("again.jsonl", 2, true), ("again-own-pet.jsonl", 1, false)] {
        let lines = lines(name);
        let again = again::read(lines.join("\n").as_bytes());
        let again = again.unwrap_or_else(|| panic!("{name}. {HELP}"));
        assert_eq!(again.milestone, "Evolution");
        // The effects are on in the first one only.
        assert_eq!(again.burst, sharp);
        let glows = [&again.before, &again.after].map(|look| look.form.glow);
        assert_eq!(glows, [0, u64::from(sharp)]);

        let messages: Vec<Value> = (lines.iter())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let sent = messages.iter().filter(|line| line["type"] != "form");
        let sent: Vec<_> = sent.map(|line| &line["pixels"]).collect();
        assert_eq!(sent.len(), pictures, "{name}");
        let shown = serde_json::to_value(&again).unwrap();
        for (look, pixels) in [("before", sent[0]), ("after", sent[pictures - 1])] {
            let image = &shown[look]["image"];
            assert_eq!((&image["pixels"], &image["sharp"]), (pixels, &json!(sharp)));
        }
        // The marks stand close to the infant, and at their usual places beside a pet of the user's own.
        assert_eq!(again.before.inset.top > 0, sharp);
    }
}

#[test]
fn every_answer_of_buddy_open_is_understood() {
    let mut seen = BTreeSet::new();
    for (i, line) in lines("open.jsonl").iter().enumerate() {
        let place = format!("open.jsonl, line {}", i + 1);
        let answer = open::parse(line.as_bytes()).unwrap_or_else(|| panic!("{place}. {HELP}"));
        let mut line: Value = serde_json::from_str(line).unwrap();
        let shown = |kind: &str, shown: &open::Shown| {
            object(json!({
                "type": kind, "id": shown.id, "lines": shown.lines, "notes": unless_empty(&shown.notes),
                "jump": shown.jump,
                "terminal": shown.terminal, "inferred": flag(shown.inferred),
                "raised": flag(shown.raised), "app": shown.app, "xp": unless_zero(shown.xp),
            }))
        };
        let understood = match &answer {
            Answer::Opened(opened) => shown("opened", opened),
            Answer::Waiting(waiting) => shown("waiting", waiting),
            Answer::Nothing { working } => json!({"type": "nothing", "working": working}),
            Answer::OpenedFinished {
                opened,
                waiting,
                xp,
            } => object(json!({
                "type": "opened_finished", "opened": opened, "waiting": waiting, "xp": unless_zero(*xp),
            })),
        };
        // The CLI leaves `raised` out if nothing could be raised, and says `false` if that did not work. To the core,
        // both are `false`.
        if line["raised"] == false {
            line.as_object_mut().unwrap().remove("raised");
        }
        same(&place, understood, &line);

        let kind = line["type"].as_str().unwrap();
        let (Answer::Opened(shown) | Answer::Waiting(shown)) = &answer else {
            seen.insert(kind.to_string());
            continue;
        };
        seen.insert(format!("{kind} {}", shown.jump));
        seen.extend((!shown.notes.is_empty()).then(|| format!("{kind} with notes")));
        // What the bubble says about each jump, so that none falls through to a text for another.
        let outcome = open::outcome(&answer);
        assert_eq!(outcome.notes, shown.notes, "{place}");
        let note = outcome.note.unwrap_or_default();
        let expected = match (shown.jump.as_str(), &shown.app) {
            ("done", _) if shown.inferred => "guessed pane",
            // The pet belongs to no session, so it never gets `here`.
            ("done" | "here", _) => "",
            ("failed", _) => "tmux did not switch",
            ("elsewhere", _) => "On another device",
            ("unknown", Some(_)) => "It ran in Example",
            ("unknown", None) => "Buddy does not know its pane",
            (jump, _) => panic!("{place}: the jump {jump}. {HELP}"),
        };
        assert!(
            note.starts_with(expected) && note.is_empty() == expected.is_empty(),
            "{place}: {note}"
        );
    }
    let expected = [
        "nothing",
        "opened done",
        "opened elsewhere",
        "opened failed",
        "opened here",
        "opened unknown",
        "opened with notes",
        "opened_finished",
        "waiting done",
        "waiting unknown",
        "waiting with notes",
    ];
    assert_eq!(seen.iter().collect::<Vec<_>>(), expected);
}

#[test]
fn every_list_of_sessions_for_a_note_is_understood() {
    let (mut count, mut in_folder) = (0, 0);
    for (i, line) in lines("note-sessions.jsonl").iter().enumerate() {
        let place = format!("note-sessions.jsonl, line {}", i + 1);
        let listed = sessions::parse(line.as_bytes()).unwrap_or_else(|| panic!("{place}. {HELP}"));
        count += listed.sessions.len();
        in_folder += listed
            .sessions
            .iter()
            .filter(|s| s.folder.is_some())
            .count();
        let line = serde_json::from_str(line).unwrap();
        same(&place, json!(listed), &line);
    }
    assert!(count > 1 && in_folder > 1);
}

/// Takes the fields out that the core skips on purpose. They have to be there under these names.
fn skip(object: &mut Map<String, Value>, fields: &[&str], place: &str) {
    for field in fields {
        assert!(object.remove(*field).is_some(), "{place}: no {field}");
    }
}

#[test]
fn every_status_is_understood() {
    let lines = lines("status.jsonl");
    for (i, line) in lines.iter().enumerate() {
        let place = format!("status.jsonl, line {}", i + 1);
        let status = status::parse(line.as_bytes()).unwrap_or_else(|| panic!("{place}. {HELP}"));
        let mut line: Value = serde_json::from_str(line).unwrap();
        let fields = line.as_object_mut().unwrap();
        // The stream tells the level.
        skip(fields, &["level", "xp"], &place);
        // The stream brings the form that is drawn. `buddy status` in a terminal says why a file
        // does not count, and that a form is not known.
        skip(
            fields["forms"].as_object_mut().unwrap(),
            &["is_chosen_unknown", "drawn", "why_not"],
            &place,
        );
        // The menu only tells that an evolution is ready. The stream names it.
        for ready in fields["forms"]["ready"].as_array_mut().unwrap() {
            skip(
                ready.as_object_mut().unwrap(),
                &["title", "milestone"],
                &place,
            );
        }
        let forms = status.forms.as_ref();
        let forms = forms.unwrap_or_else(|| panic!("{place}: no forms. {HELP}"));
        let all = forms.all.iter().map(|form| {
            json!({
                "key": form.key, "title": form.title, "milestone": form.milestone, "level": form.level,
                "reached": form.reached, "evolved": form.evolved,
            })
        });
        let ready = forms.all.iter().filter(|form| forms.is_ready(form));
        let ready = ready.map(|form| json!({"key": form.key}));
        if let Some(buddy) = fields["buddy"].as_object_mut() {
            skip(buddy, &["id", "hatched_at", "hatched_on"], &place);
            // What was chosen. `looks` says what is drawn, and only that counts.
            skip(fields, &["look"], &place);
        }

        let looks = status
            .looks
            .as_ref()
            .unwrap_or_else(|| panic!("{place}: no looks. {HELP}"));
        let look = |look: &Look| match look {
            Look::Pet { id } => json!({"kind": "pet", "id": id}),
            Look::Species { species } => json!({"kind": "species", "species": species}),
        };
        let (mut species, mut pets) = (Vec::new(), Vec::new());
        for look in looks.all() {
            match look {
                Look::Pet { id } => pets.push(id),
                Look::Species { species: name } => species.push(name),
            }
        }
        let own_pet = (status.drawn.is_some() || status.why_not.is_some())
            .then(|| json!({"drawn": status.drawn, "why_not": status.why_not}));
        let mut understood = object(json!({
            "looks": {"drawn": look(&looks.drawn), "species": species, "pets": pets},
            "forms": {
                "all": all.collect::<Vec<_>>(), "ready": ready.collect::<Vec<_>>(), "chosen": forms.chosen,
                "effects": status.effects,
            },
            "usage": status.usage, "own_pet": own_pet, "data_directory": status.data_directory,
        }));
        let buddy = status.name.as_ref();
        understood["buddy"] =
            json!(buddy.map(|name| json!({"name": name, "species": status.species})));
        same(&place, understood, &line);
    }
    let drawn: Vec<_> = lines
        .iter()
        .map(|line| status::parse(line.as_bytes()).unwrap().drawn_text())
        .collect();
    assert_eq!(
        drawn,
        [
            "No Buddy hatched yet, drawn as the sprout",
            "Drawn as your own pet mine",
            "Drawn as the ember",
            "Drawn as your own pet mine",
            "Drawn as your own pet mine",
        ]
    );
}

#[test]
fn a_pixel_counts_as_drawn_from_the_shared_alpha_on() {
    let least = u8::try_from(shared()["visible_alpha"].as_u64().unwrap()).unwrap();
    for alpha in 0..=u8::MAX {
        assert_eq!(is_visible(alpha), alpha >= least, "{alpha}");
    }
}

#[test]
fn a_double_click_is_as_long_as_in_the_mod() {
    let shared = shared()["double_click_ms"].as_u64().unwrap();
    assert_eq!(open::DOUBLE_CLICK, Duration::from_millis(shared));
    let start = Instant::now();
    for presses in self::shared()["presses"].as_array().unwrap() {
        let mut clicks = open::Clicks::default();
        let mut counted = presses["at"].as_array().unwrap().clone();
        counted.retain(|at| clicks.take(start + Duration::from_millis(at.as_u64().unwrap())));
        assert_eq!(presses["count"], json!(counted));
    }
}

#[test]
fn a_line_may_be_as_long_as_in_the_mod() {
    let longest = shared()["longest_line"].as_u64().unwrap() as usize;
    assert_eq!(LONGEST_LINE, longest);
    // Counted in bytes, of which this letter has two.
    let line = |more: usize| {
        let mut line = r#"{"v":1,"type":"notice","text":"ä"}"#.to_string();
        line.extend(iter::repeat_n(' ', longest + more - line.len()));
        line
    };
    assert!(stream::parse(line(0).as_bytes()).is_ok());
    assert_eq!(stream::parse(line(1).as_bytes()), Err(Fault::TooLong));
    let read = |line: String| {
        let line = format!("{line}\n");
        read_line(&mut line.as_bytes(), &mut Vec::new(), LONGEST_LINE).unwrap()
    };
    assert_eq!(read(line(0)), Read::Line);
    assert_eq!(read(line(1)), Read::TooLong);
}

#[test]
fn pictures_and_bottles_have_the_same_limits_as_in_the_mod() {
    let shared = shared();
    let largest = json!({"width": stream::WIDEST, "height": stream::HIGHEST});
    assert_eq!(shared["largest_picture"], largest);
    assert_eq!(shared["most_picture_bytes"], stream::CACHE);
    assert_eq!(shared["most_bottles"], stream::MOST_BOTTLES);
}

#[test]
fn a_level_counts_only_with_xp_between_its_bounds() {
    let levels = &shared()["levels"];
    let read = |level: &Value| {
        let mut line = level.clone();
        (line["v"], line["type"], line["rose"]) = (json!(1), json!("level"), json!(false));
        stream::parse(line.to_string().as_bytes())
    };
    for level in levels["taken"].as_array().unwrap() {
        assert!(matches!(read(level), Ok(Message::Level(_))), "{level}");
    }
    for level in levels["refused"].as_array().unwrap() {
        assert_eq!(read(level), Err(Fault::Malformed("level")), "{level}");
    }
}

#[test]
fn no_file_is_left_unread() {
    let entries = fs::read_dir(folder()).unwrap();
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.contains(".json"))
        .collect();
    names.sort();
    let read = [
        "again-own-pet.jsonl",
        "again.jsonl",
        "note-sessions.jsonl",
        "open.jsonl",
        "shared.json",
        "status.jsonl",
        "stream-from.jsonl",
        "stream-own-pet.jsonl",
        "stream.jsonl",
    ];
    assert_eq!(names, read, "a test in this file has to read each of them");
}
