//! Runs the real binary to check `buddy evolve`, `buddy look --form`, and what `buddy level` and `buddy status` say of
//! evolutions and forms, in temporary data directories.

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

/// The device of the made-up logs. It is not the one that runs the tests.
const OTHER: &str = "00000000-0000-4000-8000-00000000000a";
const BUDDY: &str = "00000000-0000-4000-8000-00000000000b";
const DAY: u64 = 86_400_000;
const LONG_AGO: u64 = 19_000 * DAY;
/// The totals at which levels 10, 20, 30, 50 and 100 start.
const LEVEL_10: u64 = 4500;
const LEVEL_30: u64 = 43_500;
const LEVEL_50: u64 = 122_500;
const LEVEL_100: u64 = 495_000;

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn run(home: &Path, args: &[&str]) -> Output {
    command(home, args).output().unwrap()
}

fn ok(home: &Path, args: &[&str]) -> String {
    let output = run(home, args);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {errors}");
    assert_eq!(errors, "", "{args:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn json_of(home: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&ok(home, args)).unwrap()
}

/// Fails with this line and nothing else, with and without `--json`, and writes no event.
fn fails(home: &Path, args: &[&str], why: &str) {
    let before = logs(home);
    for json in [&[][..], &["--json"]] {
        let output = run(home, &[&["evolve"], args, json].concat());
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_eq!(output.stdout, b"", "{args:?}");
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(errors, format!("buddy evolve: {why}\n"), "{args:?}");
    }
    assert_eq!(logs(home), before, "{args:?}");
}

fn event(id: &str, session: &str, at: u64, more: Value) -> String {
    let mut event = json!({
        "v": 1, "id": id, "device": OTHER, "device_label": "desk", "at": at, "host": "", "session": session,
        "project": "",
    });
    let more = more.as_object().unwrap().clone();
    event.as_object_mut().unwrap().extend(more);
    format!("{event}\n")
}

fn hatched() -> String {
    let hatched = json!({"kind": "hatched", "buddy": BUDDY, "name": "Momo", "species": "ember"});
    event("hatch", "", LONG_AGO, hatched)
}

fn evolved(id: &str, buddy: &str, form: &str) -> String {
    let evolved = json!({"kind": "evolved", "buddy": buddy, "form": form});
    event(id, "", LONG_AGO, evolved)
}

/// Made-up work that earns this many XP, a multiple of 25. On each day, 100 requests end their turns.
fn earned(xp: u64) -> String {
    let turn = |n: u64| {
        let at = LONG_AGO + n / 100 * DAY + n % 100 * 60_000;
        event(&format!("{n}-asks"), "s", at, json!({"kind": "needs_you"}))
            + &event(
                &format!("{n}-ends"),
                "s",
                at + 20_000,
                json!({"kind": "finished"}),
            )
    };
    (0..xp / 25).map(turn).collect()
}

/// A data directory with this log of another device.
fn home(log: &str) -> TempDir {
    let home = tempdir().unwrap();
    fs::create_dir(home.path().join("events")).unwrap();
    put(home.path(), log);
    home
}

fn put(home: &Path, log: &str) {
    fs::write(home.join(format!("events/{OTHER}.jsonl")), log).unwrap();
}

/// Every log with what is in it.
fn logs(home: &Path) -> Vec<(String, String)> {
    let Ok(entries) = fs::read_dir(home.join("events")) else {
        return Vec::new();
    };
    let mut logs: Vec<_> = entries
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            (
                path.display().to_string(),
                String::from_utf8_lossy(&fs::read(&path).unwrap()).into(),
            )
        })
        .collect();
    logs.sort();
    logs
}

/// The events of evolutions in all logs.
fn evolutions(home: &Path) -> Vec<Value> {
    let logs = logs(home);
    let lines = logs.iter().flat_map(|(_, log)| log.lines());
    let events = lines.map(|line| serde_json::from_str::<Value>(line).unwrap());
    events.filter(|event| event["kind"] == "evolved").collect()
}

fn step(key: &str, title: &str, milestone: &str) -> Value {
    json!({"key": key, "title": title, "milestone": milestone})
}

fn keys(steps: &Value) -> Vec<&str> {
    let steps = steps.as_array().unwrap().iter();
    steps.map(|step| step["key"].as_str().unwrap()).collect()
}

#[test]
fn each_call_does_one_step_until_nothing_is_ready() {
    let home = home(&(hatched() + &earned(LEVEL_30)));
    let home = home.path();
    let form = |home: &Path| {
        let level = json_of(home, &["level", "--json"]);
        let ready = level["ready"].clone();
        (level["form"].as_str().unwrap().to_owned(), ready)
    };
    let steps = [
        step("evolved", "Evolved", "Evolution"),
        step("awakened", "Awakened", "Awakening"),
        step("ascended", "Ascended", "First Ascension"),
    ];
    assert_eq!(form(home), ("hatchling".into(), json!(steps)));
    fails(
        home,
        &["ascended"],
        "First Ascension is not the next evolution: Momo is now Hatchling",
    );
    fails(
        home,
        &["hatchling"],
        "hatchling is not the next evolution: Momo is now Hatchling",
    );
    for strange in ["", "n\u{1b}o", "Evolved", &"x".repeat(300)] {
        let keys = "evolved, awakened, ascended, ascended-2, ascended-3, legendary";
        let why = format!("no form has this key. Those to evolve to are {keys}");
        fails(home, &[strange], &why);
    }

    assert_eq!(
        ok(home, &["evolve"]),
        "Evolution: Momo is now Evolved\nReady: Awakening and 1 more, with buddy evolve\n"
    );
    assert_eq!(form(home), ("evolved".into(), json!(steps[1..])));
    let answer = ok(home, &["evolve", "awakened", "--json"]);
    assert_eq!(
        answer,
        "{\"v\":1,\"evolved\":{\"key\":\"awakened\",\"title\":\"Awakened\",\"milestone\":\"Awakening\"},\
         \"form\":{\"key\":\"awakened\",\"title\":\"Awakened\"},\
         \"ready\":[{\"key\":\"ascended\",\"title\":\"Ascended\",\"milestone\":\"First Ascension\"}]}\n"
    );
    assert_eq!(form(home), ("awakened".into(), json!(steps[2..])));
    let last = ok(home, &["evolve", "ascended"]);
    assert_eq!(last, "First Ascension: Momo is now Ascended\n");
    assert_eq!(form(home), ("ascended".into(), json!([])));

    let none = "nothing to evolve: Second Ascension is ready at level 50";
    fails(home, &[], none);
    let done = "First Ascension is not the next evolution: Momo is now Ascended";
    fails(home, &["ascended"], done);

    // One event each, which belongs to no session.
    let events = evolutions(home);
    let forms: Vec<_> = events.iter().map(|event| &event["form"]).collect();
    assert_eq!(forms, ["evolved", "awakened", "ascended"]);
    for event in &events {
        let mut names: Vec<_> = event.as_object().unwrap().keys().collect();
        names.sort();
        let expected = [
            "at",
            "buddy",
            "device",
            "device_label",
            "form",
            "host",
            "id",
            "kind",
            "project",
            "session",
            "v",
        ];
        assert_eq!(names, expected);
        assert_eq!((&event["v"], &event["buddy"]), (&json!(1), &json!(BUDDY)));
        for empty in ["host", "session", "project"] {
            assert_eq!(event[empty], "");
        }
    }

    // The level falls, and the message stays.
    put(home, &(hatched() + &earned(LEVEL_10)));
    assert_eq!(form(home), ("evolved".into(), json!([])));
    fails(home, &[], none);
    put(home, &(hatched() + &earned(LEVEL_50)));
    let next = step("ascended-2", "Ascended II", "Second Ascension");
    assert_eq!(form(home), ("ascended".into(), json!([next])));
}

#[test]
fn it_says_when_the_first_evolution_comes_and_when_there_is_none_left() {
    let young = home(&(hatched() + &earned(LEVEL_10 - 25)));
    let first = "nothing to evolve: Evolution is ready at level 10";
    fails(young.path(), &[], first);

    let old = home(&(hatched() + &earned(LEVEL_100)));
    for _ in 0..6 {
        ok(old.path(), &["evolve"]);
    }
    let last = "nothing to evolve: Momo has had every evolution";
    fails(old.path(), &[], last);
    let text = ok(old.path(), &["level"]);
    assert!(text.starts_with("Level 100 · Legendary\n495000 XP, "));
}

#[test]
fn two_calls_at_once_with_one_evolution_ready_write_one_event() {
    let work = hatched() + &earned(LEVEL_10);
    for _ in 0..5 {
        let home = home(&work);
        let calls = [(); 2].map(|()| command(home.path(), &["evolve"]).spawn().unwrap());
        let mut ends = calls.map(|call| {
            let output = call.wait_with_output().unwrap();
            let errors = String::from_utf8(output.stderr).unwrap();
            (output.status.code(), errors)
        });
        ends.sort();
        let why = "buddy evolve: nothing to evolve: Awakening is ready at level 20\n";
        assert_eq!(ends, [(Some(0), String::new()), (Some(1), why.into())]);
        assert_eq!(evolutions(home.path()).len(), 1);
    }
}

#[test]
fn without_a_buddy_it_fails_and_leaves_no_trace() {
    let why = "there is no Buddy yet, hatch one with `buddy hatch [NAME]`";
    let empty = tempdir().unwrap();
    let missing = empty.path().join("missing");
    fails(&missing, &[], why);
    assert!(!missing.exists());
    // Whatever its level, nothing is ready then.
    let home = home(&earned(LEVEL_30));
    fails(home.path(), &["evolved"], why);
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
    let level = json_of(home.path(), &["level", "--json"]);
    assert_eq!(level["ready"], json!([]));
    assert_eq!(
        json_of(home.path(), &["status", "--json"])["forms"]["ready"],
        json!([])
    );
}

#[test]
fn what_cannot_be_read_stops_it() {
    let home = home(&(hatched() + &earned(LEVEL_30)));
    let damaged = home.path().join("events/damaged.jsonl");
    fs::write(&damaged, "no event\n").unwrap();
    let before = logs(home.path());
    for args in [&["evolve"][..], &["evolve", "--json"]] {
        let output = run(home.path(), args);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(output.stdout, b"");
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(errors.lines().count(), 1, "{errors}");
        assert!(errors.contains("damaged.jsonl"), "{errors}");
    }
    assert_eq!(logs(home.path()), before);
    fs::remove_file(damaged).unwrap();
    ok(home.path(), &["evolve"]);
}

#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_written_stops_it() {
    use std::os::unix::fs::PermissionsExt;

    let home = home(&(hatched() + &earned(LEVEL_30)));
    let home = home.path();
    ok(home, &["evolve"]);
    let id = fs::read_to_string(home.join("device-id")).unwrap();
    let log = home.join(format!("events/{}.jsonl", id.trim()));
    let allow = |mode| fs::set_permissions(&log, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o400);
    // Whoever may do everything can write all the same.
    if fs::OpenOptions::new().append(true).open(&log).is_ok() {
        return;
    }
    let before = logs(home);
    for args in [&["evolve"][..], &["evolve", "--json"]] {
        let output = run(home, args);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(output.stdout, b"");
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(errors.lines().count(), 1, "{errors}");
    }
    assert_eq!(logs(home), before);
    let level = json_of(home, &["level", "--json"]);
    assert_eq!(level["form"], "evolved");
    allow(0o600);
}

#[test]
fn the_level_and_the_status_say_what_is_ready_and_what_was_evolved() {
    let work = hatched() + &earned(LEVEL_30);
    let home = home(&work);
    let home = home.path();
    let three = "Ready: Evolution and 2 more, with buddy evolve";
    let text = ok(home, &["level"]);
    let expected = format!("Level 30 · Hatchling\n{three}\n43500 XP, 3000 more for level 31\n");
    assert!(text.starts_with(&expected), "{text}");
    let status = ok(home, &["status"]);
    let expected = format!("Momo the ember\nLevel 30, 43500 XP\n{three}\n");
    assert!(status.starts_with(&expected), "{status}");

    // One that stands for those below, and one above the level.
    for (form, had, covered) in [("awakened", "awakened", 3), ("ascended-2", "ascended", 5)] {
        put(home, &(work.clone() + &evolved("e", BUDDY, form)));
        let forms = json_of(home, &["status", "--json"])["forms"].clone();
        let level = json_of(home, &["level", "--json"]);
        assert_eq!(
            (&forms["drawn"], &level["form"]),
            (&json!(had), &json!(had))
        );
        assert_eq!(forms["ready"], level["ready"]);
        let all = forms["all"].as_array().unwrap();
        let flags = |name: &str| all.iter().filter(|form| form[name] == true).count();
        assert_eq!((flags("reached"), flags("evolved")), (4, covered));
        assert!(all[..covered].iter().all(|form| form["evolved"] == true));
    }
    assert!(!ok(home, &["status"]).contains("Ready"));
    assert!(ok(home, &["level"]).starts_with("Level 30 · Ascended\n43500 XP"));

    // That of another Buddy and one that only a newer version knows count for nothing, and are no gap.
    let strange = evolved("e", OTHER, "ascended") + &evolved("f", BUDDY, "mythic-9");
    put(home, &(work + &strange));
    let level = json_of(home, &["level", "--json"]);
    assert_eq!(level["form"], "hatchling");
    assert_eq!(keys(&level["ready"]), ["evolved", "awakened", "ascended"]);
    assert_eq!(level.get("gaps"), None);
}

/// Such as from another program, or from a later version.
#[test]
fn what_an_event_of_the_buddy_does_not_need_is_ignored() {
    let common =
        json!({"buddy": BUDDY, "host": "claude", "project": "web", "bottle": "x", "more": 1});
    let with = |id: &str, more: Value| {
        let mut all = common.clone();
        let more = more.as_object().unwrap().clone();
        all.as_object_mut().unwrap().extend(more);
        event(id, "s", LONG_AGO, all)
    };
    let changes = [
        json!({"kind": "renamed", "name": "Nova", "species": "pebble", "form": "legendary"}),
        json!({"kind": "transformed", "species": "dragon", "name": "Other", "form": "legendary"}),
        json!({"kind": "evolved", "form": "evolved", "name": "Other", "species": "pebble"}),
    ];
    let lines = changes.map(|change| with(change["kind"].as_str().unwrap(), change.clone()));
    let dir = home(&(earned(43_500) + &hatched() + &lines.concat()));
    let status = json_of(dir.path(), &["status", "--json"]);
    assert_eq!(status["buddy"]["name"], "Nova");
    assert_eq!(status["buddy"]["species"], "dragon");
    assert_eq!(status["forms"]["drawn"], "evolved");
    assert_eq!(status.get("gaps"), None);
}

#[test]
fn an_evolution_earns_nothing_and_leaves_no_bottle() {
    // An hour and a half old, so that its text stays the same for a while.
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let at = now.as_millis() as u64 - 90 * 60_000;
    let asks = event(
        "asks",
        "t",
        at,
        json!({"kind": "needs_you", "project": "web"}),
    );
    let home = home(&(hatched() + &earned(LEVEL_30) + &asks));
    let home = home.path();
    // Only what the level says of forms may change, and only what the status says of them.
    let without_forms = |mut answer: Value| {
        for name in ["form", "ready", "forms"] {
            answer.as_object_mut().unwrap().remove(name);
        }
        answer
    };
    let all = || {
        (
            without_forms(json_of(home, &["level", "--json"])),
            without_forms(json_of(home, &["status", "--json"])),
            ok(home, &["line"]),
            ok(home, &["watch"]),
        )
    };
    let before = all();
    assert!(before.3.contains("waiting for you"), "{}", before.3);
    for _ in 0..3 {
        ok(home, &["evolve"]);
    }
    assert_eq!(all(), before);
}

#[test]
fn two_devices_that_both_evolve_have_one_evolution() {
    let work = hatched() + &earned(LEVEL_30);
    let (one, other) = (home(&work), home(&work));
    for home in [&one, &other] {
        ok(home.path(), &["evolve"]);
    }
    // As a sync does it, in both directions.
    for (from, to) in [(&one, &other), (&other, &one)] {
        let id = fs::read_to_string(from.path().join("device-id")).unwrap();
        let log = format!("events/{}.jsonl", id.trim());
        fs::copy(from.path().join(&log), to.path().join(&log)).unwrap();
    }
    for home in [&one, &other] {
        assert_eq!(evolutions(home.path()).len(), 2);
        let level = json_of(home.path(), &["level", "--json"]);
        assert_eq!(level["form"], "evolved");
        assert_eq!(keys(&level["ready"]), ["awakened", "ascended"]);
    }
}

/// Every file in a folder and below, with what it holds.
fn files(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => files.extend(self::files(&path)),
            false => files.push((path.display().to_string(), fs::read(&path).unwrap())),
        }
    }
    files.sort();
    files
}

/// The key of the chosen form, that of the one that is drawn, and that of the one that the Buddy has.
fn shown(home: &Path) -> [Value; 3] {
    let forms = json_of(home, &["status", "--json"])["forms"].clone();
    let level = json_of(home, &["level", "--json"]);
    [&forms["chosen"], &forms["drawn"], &level["form"]].map(Value::clone)
}

/// `buddy look --form` fails with exit code 1 and this line alone, and no file is written, changed or removed.
fn refuses(home: &Path, key: &str, why: &str) {
    let before = files(home);
    let output = run(home, &["look", "--form", key]);
    assert_eq!(output.status.code(), Some(1), "{key}");
    assert_eq!(output.stdout, b"", "{key}");
    let errors = String::from_utf8(output.stderr).unwrap();
    let stays = "The form on this device stays as it was";
    assert_eq!(errors, format!("buddy look: {why}. {stays}\n"), "{key}");
    assert_eq!(files(home), before, "{key}");
}

#[test]
fn a_form_can_be_chosen_only_if_the_buddy_has_evolved_to_it_and_its_level_is_there() {
    let work = hatched() + &earned(LEVEL_30);
    let home = home(&(work.clone() + &evolved("e", BUDDY, "evolved")));
    let home = home.path();
    let unknown = "no form has this key. There are hatchling, evolved, awakened, ascended, ascended-2, ascended-3, \
                   legendary, and latest for the one that the Buddy has";
    let refuse_all = || {
        for (key, title) in [("awakened", "Awakened"), ("ascended", "Ascended")] {
            let why =
                "is ready, but the Buddy has not evolved to it yet. Do that with `buddy evolve`";
            refuses(home, key, &format!("{title} {why}"));
        }
        for (key, why) in [
            ("ascended-2", "Ascended II needs level 50"),
            ("ascended-3", "Ascended III needs level 75"),
            ("legendary", "Legendary needs level 100"),
        ] {
            refuses(home, key, why);
        }
        for strange in ["", "Evolved", "Latest", "n\u{1b}o", "--reset"] {
            // In one argument, so that nothing is taken for an option.
            let output = run(home, &["look", &format!("--form={strange}")]);
            assert_eq!(output.status.code(), Some(1), "{strange}");
            let errors = String::from_utf8(output.stderr).unwrap();
            assert!(
                errors.starts_with(&format!("buddy look: {unknown}. ")),
                "{errors}"
            );
        }
    };
    refuse_all();
    assert!(!home.join("form.json").exists());
    assert_eq!(ok(home, &["look"]).lines().count(), 1);
    for (key, title) in [("hatchling", "Hatchling"), ("evolved", "Evolved")] {
        let said = format!("This device shows the form {title}.");
        assert_eq!(
            ok(home, &["look", "--form", key]),
            format!("{said} Every open view follows.\n")
        );
        assert!(ok(home, &["look"]).ends_with(&format!("\n{said}\n")));
        let status = ok(home, &["status"]);
        let line = format!("\nDrawn in the form {title}, which `buddy look` chose\n");
        assert!(status.ends_with(&line), "{status}");
        assert_eq!(shown(home), [key, key, "evolved"]);
    }
    // One that was chosen before stays, byte for byte.
    refuse_all();

    // Evolved to it, but the level is gone. What cannot be read could have held it.
    let far = evolved("e", BUDDY, "ascended");
    put(home, &(hatched() + &earned(LEVEL_10) + &far));
    refuses(home, "ascended", "Ascended needs level 30");
    let damaged = home.join("events/damaged.jsonl");
    fs::write(&damaged, "no event\n").unwrap();
    let output = run(home, &["look", "--form=ascended"]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(errors.lines().count(), 1, "{errors}");
    let start = "buddy look: Ascended needs level 30. Not all could be read: ";
    assert!(
        errors.starts_with(start) && errors.contains("damaged.jsonl"),
        "{errors}"
    );
    // Enough is known for this one.
    ok(home, &["look", "--form=hatchling"]);
}

#[test]
fn without_a_buddy_only_the_first_form_can_be_chosen() {
    let empty = tempdir().unwrap();
    refuses(empty.path(), "evolved", "Evolved needs level 10");
    let home = home(&earned(LEVEL_10));
    let why = "there is no Buddy yet, hatch one with `buddy hatch [NAME]`";
    refuses(home.path(), "evolved", why);
    ok(home.path(), &["look", "--form=hatchling"]);
}

#[test]
fn a_chosen_form_stays_until_another_choice_and_belongs_to_this_device_alone() {
    let work = |xp: u64| hatched() + &earned(xp) + &evolved("e", BUDDY, "awakened");
    let (here, there) = (home(&work(LEVEL_30)), home(&work(LEVEL_30)));
    let (home, there) = (here.path(), there.path());
    ok(home, &["look", "--species=dragon"]);
    let look = fs::read(home.join("look.json")).unwrap();
    let before = logs(home);
    ok(home, &["look", "--form=awakened"]);
    assert_eq!(fs::read(home.join("look.json")).unwrap(), look);
    let form = home.join("form.json");
    let kept = || fs::read_to_string(&form).unwrap();
    assert_eq!(kept(), r#"{"form":"awakened"}"#);
    assert_eq!(shown(home), ["awakened"; 3]);
    // Another data directory with the same logs has a choice of its own.
    assert_eq!(
        shown(there),
        [json!(null), json!("awakened"), json!("awakened")]
    );
    ok(there, &["look", "--form=evolved"]);
    assert_eq!(shown(there), ["evolved", "evolved", "awakened"]);
    assert_eq!(shown(home), ["awakened"; 3]);

    // The level falls below it, and comes back.
    put(home, &work(LEVEL_10));
    assert_eq!(shown(home), ["awakened", "awakened", "evolved"]);
    assert!(ok(home, &["level"]).starts_with("Level 10 · Evolved\n"));
    put(home, &work(LEVEL_30));
    // No other look changes it, and neither do the effects.
    for choice in ["--species=ember", "--hatched", "--reset", "--effects=off"] {
        ok(home, &["look", choice]);
        assert_eq!(shown(home), ["awakened"; 3], "{choice}");
    }
    assert_eq!(kept(), r#"{"form":"awakened","effects":false}"#);
    ok(home, &["look", "--form=latest"]);
    assert_eq!(kept(), r#"{"effects":false}"#);
    ok(home, &["look", "--form=evolved"]);
    ok(home, &["look", "--effects=on"]);
    assert_eq!(kept(), r#"{"form":"evolved"}"#);
    for _ in 0..2 {
        let said = "This device shows the form that the Buddy has. Every open view follows.\n";
        assert_eq!(ok(home, &["look", "--form", "latest"]), said);
        assert!(!form.exists());
    }
    assert_eq!(
        shown(home),
        [json!(null), json!("awakened"), json!("awakened")]
    );
    assert_eq!(logs(home), before);
}

#[test]
fn an_evolution_leaves_the_chosen_form_and_says_so() {
    let home = home(&(hatched() + &earned(LEVEL_30)));
    let home = home.path();
    ok(home, &["look", "--form=hatchling"]);
    assert_eq!(
        ok(home, &["evolve"]),
        "Evolution: Momo is now Evolved\nReady: Awakening and 1 more, with buddy evolve\n\
         This device shows the form Hatchling. See the new one with `buddy look --form latest`\n"
    );
    assert_eq!(shown(home), ["hatchling", "hatchling", "evolved"]);
    let answer = ok(home, &["evolve", "--json"]);
    let forms = "\"form\":{\"key\":\"awakened\",\"title\":\"Awakened\"},\
                 \"drawn\":{\"key\":\"hatchling\",\"title\":\"Hatchling\"},\"ready\":[";
    assert!(answer.contains(forms), "{answer}");
    ok(home, &["look", "--form=latest"]);
    assert_eq!(
        shown(home),
        [json!(null), json!("awakened"), json!("awakened")]
    );
    // Without another form there is nothing to say, as in the answers of the other tests.
    let answer = json_of(home, &["evolve", "--json"]);
    assert_eq!(answer.get("drawn"), None);
}

/// It was checked when it was chosen, so a file that somebody wrote counts as it is.
#[test]
fn a_form_file_is_not_checked_again_but_has_to_name_a_form() {
    let home = home(&(hatched() + &earned(LEVEL_10)));
    let home = home.path();
    let form = home.join("form.json");
    fs::write(&form, r#"{"form":"legendary"}"#).unwrap();
    assert_eq!(shown(home), ["legendary", "legendary", "hatchling"]);

    // One that a later version may know. The effects keep what was chosen for them.
    let later = r#"{"form":"mythic-9","effects":false}"#;
    fs::write(&form, later).unwrap();
    assert_eq!(
        shown(home),
        [json!(null), json!("hatchling"), json!("hatchling")]
    );
    let says = || {
        let forms = json_of(home, &["status", "--json"])["forms"].clone();
        ["effects", "is_chosen_unknown", "why_not"].map(|name| forms[name].clone())
    };
    assert_eq!(says(), [json!(false), json!(true), json!(null)]);
    let status = ok(home, &["status"]);
    let line = "\nThe chosen form is not known to this version of Buddy\n";
    assert!(status.ends_with(line), "{status}");
    ok(home, &["look", "--effects=off"]);
    assert_eq!(fs::read_to_string(&form).unwrap(), later);
    ok(home, &["look", "--form=hatchling"]);
    assert_eq!(says(), [json!(false), json!(false), json!(null)]);
    assert_eq!(
        fs::read_to_string(&form).unwrap(),
        r#"{"form":"hatchling","effects":false}"#
    );
}

#[test]
fn a_form_goes_with_no_other_option_and_no_view_takes_one() {
    let home = home(&(hatched() + &earned(LEVEL_10) + &evolved("e", BUDDY, "evolved")));
    let home = home.path();
    let before = files(home);
    for args in [
        &["look", "--form"][..],
        &["look", "--form=evolved", "--effects=off"],
        &["look", "--form=evolved", "--species=ember"],
        &["look", "--form=latest", "--reset"],
        &["watch", "--form=evolved"],
        &["frames", "--form=evolved"],
    ] {
        let output = run(home, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(output.stdout, b"", "{args:?}");
    }
    assert_eq!(files(home), before);
}
