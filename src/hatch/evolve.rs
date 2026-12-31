//! The command `buddy evolve`: one step on the way through the forms.

use std::io;

use serde::Serialize;

use crate::base::stdio::say;
use crate::base::time;
use crate::companion::Facts;
use crate::companion::evolution::{Evolution, Step, ready_line};
use crate::companion::form::{FORMS, Form, Milestone};
use crate::companion::identity::Buddy;
use crate::companion::progression::Progress;
use crate::events::{Kind, Logs};
use crate::store::{self, Reader, Store};

use super::{append, decided, find, read_to_decide};

/// Version of the answer with `--json`. A reader refuses one it does not know.
const VERSION: u32 = 1;

/// The answer with `--json`.
#[derive(Serialize)]
struct Answer {
    v: u32,
    /// The step that was done.
    evolved: Step,
    /// The form that the Buddy has now. `None` if a log cannot be read any more.
    form: Option<Title>,
    /// The evolutions that are still ready. `None` as for the form.
    ready: Option<Vec<Step>>,
}

#[derive(Serialize)]
struct Title {
    key: &'static str,
    title: &'static str,
}

/// Evolves the Buddy to the next form that is ready. With the key of a form, only if that is the next one. If it
/// cannot, it fails and writes nothing.
pub fn evolve(wanted: Option<&str>, json: bool) -> io::Result<()> {
    let wanted = wanted.map(form).transpose()?;
    let store = Store::open()?;
    let mut reader = store.reader();
    read_to_decide(&store, &mut reader)?;
    // Before the lock, which would leave its file behind.
    next(&find(&store, reader.logs())?, reader.logs(), wanted)?;
    // Only one at a time, so each sees the step of the one before.
    let _lock = store.lock_hatch()?;
    read_to_decide(&store, &mut reader)?;
    let buddy = find(&store, reader.logs())?;
    let step = next(&buddy, reader.logs(), wanted)?;
    let kind = Kind::Evolved {
        buddy: buddy.id.into(),
        form: step.key.into(),
    };
    append(&store, time::now(), kind)?;
    // As after a hatch, nothing is a failure.
    reader.poll();
    store::tell_gaps("evolve", reader.gaps());
    say(&match json {
        true => serde_json::to_string(&answer(&reader, step))?,
        false => describe(&reader, step),
    })
}

fn evolution(buddy: &Buddy, logs: &Logs) -> Evolution {
    Facts::of(Some(buddy), &Progress::fold(logs)).evolution
}

/// The form with this key.
fn form(key: &str) -> io::Result<&'static Form> {
    Form::from_key(key).ok_or_else(|| {
        let forms = FORMS.iter().filter(|form| Milestone::of(form).is_some());
        let keys: Vec<_> = forms.map(|form| form.key).collect();
        let keys = keys.join(", ");
        io::Error::other(format!(
            "no form has this key. Those to evolve to are {keys}"
        ))
    })
}

/// The step to do, or why there is none.
fn next(buddy: &Buddy, logs: &Logs, wanted: Option<&Form>) -> io::Result<Step> {
    let evolution = evolution(buddy, logs);
    let next = evolution.ready().first().copied();
    let name = buddy.shown_name();
    if let Some(wanted) = wanted.filter(|wanted| next.is_none_or(|next| next.key != wanted.key)) {
        let step = Milestone::of(wanted).map_or(wanted.key, |milestone| milestone.name);
        let title = evolution.form().title;
        return Err(io::Error::other(format!(
            "{step} is not the next evolution: {name} is now {title}"
        )));
    }
    next.ok_or_else(|| {
        let why = match evolution.later() {
            Some(later) => format!("{} is ready at level {}", later.name, later.level),
            None => format!("{name} has had every evolution"),
        };
        io::Error::other(format!("nothing to evolve: {why}"))
    })
}

/// What came of a step that is recorded. The logs decide, and an older hatch may have come with a sync.
fn answer(reader: &Reader, step: Step) -> Answer {
    let evolution = decided(reader).map(|buddy| evolution(&buddy, reader.logs()));
    Answer {
        v: VERSION,
        evolved: step,
        form: evolution.map(|evolution| {
            let Form { key, title, .. } = *evolution.form();
            Title { key, title }
        }),
        ready: evolution.map(|evolution| evolution.ready()),
    }
}

fn describe(reader: &Reader, step: Step) -> String {
    let Some(buddy) = decided(reader) else {
        return format!(
            "{} is recorded. Whether it counts cannot be told until all event logs can be read.",
            step.milestone
        );
    };
    let evolution = evolution(&buddy, reader.logs());
    let (form, name) = (evolution.form(), buddy.shown_name());
    let done = match form.key == step.key {
        true => format!("{}: {name} is now {}", step.milestone, form.title),
        false => format!(
            "{} is recorded, but {name} is now {}",
            step.milestone, form.title
        ),
    };
    let ready = ready_line(&evolution.ready()).map(|line| format!("\n{line}"));
    done + &ready.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;
    use tempfile::tempdir;

    use super::*;
    use crate::events::{Event, SCHEMA};

    const DEVICE: &str = "00000000-0000-4000-8000-00000000000a";

    /// The moment between the write and the look after it cannot be hit from outside.
    #[test]
    fn what_the_logs_say_after_the_write_is_told_and_nothing_if_they_cannot_be_read() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().into());
        let log = dir.path().join(format!("events/{DEVICE}.jsonl"));
        fs::create_dir_all(&log).unwrap();
        let step = Step {
            key: "evolved",
            title: "Evolved",
            milestone: "Evolution",
        };
        let mut reader = store.reader();
        reader.poll();
        assert_eq!(
            describe(&reader, step),
            "Evolution is recorded. Whether it counts cannot be told until all event logs can be read."
        );
        let unknown = json!({
            "v": 1, "evolved": {"key": "evolved", "title": "Evolved", "milestone": "Evolution"},
            "form": null, "ready": null,
        });
        assert_eq!(
            serde_json::to_value(answer(&reader, step)).unwrap(),
            unknown
        );

        // An older hatch has arrived, and that Buddy has not evolved.
        fs::remove_dir(&log).unwrap();
        let event = |id: &str, buddy: &str, at, kind: fn(String) -> Kind| {
            let event = Event {
                schema: SCHEMA,
                id: id.into(),
                device: DEVICE.into(),
                device_label: "desk".into(),
                at,
                host: String::new(),
                session: String::new(),
                project: String::new(),
                kind: kind(buddy.into()),
            };
            serde_json::to_string(&event).unwrap() + "\n"
        };
        let hatched = |buddy| Kind::Hatched {
            buddy,
            name: "Momo".into(),
            species: "ember".into(),
        };
        let evolved = |buddy| Kind::Evolved {
            buddy,
            form: "evolved".into(),
        };
        let older = "00000000-0000-4000-8000-0000000000aa";
        let newer = "00000000-0000-4000-8000-0000000000bb";
        let lines = [
            event("1", newer, 2, hatched),
            event("2", newer, 3, evolved),
            event("3", older, 1, hatched),
        ];
        fs::write(&log, lines.concat()).unwrap();
        reader.poll();
        assert_eq!(
            describe(&reader, step),
            "Evolution is recorded, but Momo is now Hatchling"
        );
        let answer = serde_json::to_value(answer(&reader, step)).unwrap();
        assert_eq!(
            answer["form"],
            json!({"key": FORMS[0].key, "title": "Hatchling"})
        );
    }
}
