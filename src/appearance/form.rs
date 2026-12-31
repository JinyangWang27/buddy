//! Which form this device draws, and whether there are effects around the pet. How strong they are and in which colors
//! follows from the form, see `companion::form`.

use std::{fmt, io};

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde::ser::{Serialize, Serializer};
use serde_json::value::{RawValue, to_raw_value};

use crate::companion::evolution::Evolution;
use crate::companion::form::Form;
use crate::store::Store;

/// The fields of `form.json` that this version knows.
const EFFECTS: &str = "effects";
const FORM: &str = "form";

/// What `form.json` says. It holds for whatever is drawn, so `buddy look` keeps it apart from the look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub has_effects: bool,
    /// The form that the user chose for this device.
    pub chosen: Option<&'static Form>,
    /// The file names a form that this version does not know, for example from a later one. Then none is chosen.
    pub is_unknown: bool,
}

impl Default for Shown {
    /// Without a file.
    fn default() -> Self {
        Self {
            has_effects: true,
            chosen: None,
            is_unknown: false,
        }
    }
}

/// Why `form.json` does not count.
struct Refused {
    why: String,
    /// The system could not read it, so it may be back soon, for example on a disk that is away.
    is_passing: bool,
}

impl Refused {
    fn damaged() -> Self {
        Self {
            why: "it is damaged, or a newer version of Buddy wrote it".into(),
            is_passing: false,
        }
    }
}

/// Every field of the file in its order, also those that this version does not know, each with its value as it is
/// written there. A name that is there twice has the last value.
#[derive(Default)]
struct Fields(Vec<(String, Box<RawValue>)>);

impl Fields {
    fn get(&self, name: &str) -> Option<&RawValue> {
        let field = self.0.iter().find(|(known, _)| known == name);
        field.map(|(_, value)| &**value)
    }

    /// Whether there are effects. A field that is not there is one without a choice, as for the form.
    fn effects(&self) -> Result<bool, Refused> {
        let value = self.get(EFFECTS);
        value.map_or(Ok(true), |value| {
            serde_json::from_str(value.get()).map_err(|_| Refused::damaged())
        })
    }

    /// The key of the chosen form, which this version may not know.
    fn form(&self) -> Result<Option<String>, Refused> {
        let value = self.get(FORM);
        let key = value.map(|value| serde_json::from_str(value.get()));
        key.transpose().map_err(|_| Refused::damaged())
    }

    fn take_out(&mut self, name: &str) {
        self.0.retain(|(known, _)| known != name);
    }

    /// In its place, or at the end if it is new.
    fn set(&mut self, name: String, value: Box<RawValue>) {
        match self.0.iter_mut().find(|(known, _)| *known == name) {
            Some((_, old)) => *old = value,
            None => self.0.push((name, value)),
        }
    }
}

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Object;

        impl<'de> Visitor<'de> for Object {
            type Value = Fields;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Fields, A::Error> {
                let mut fields = Fields::default();
                while let Some((name, value)) = entries.next_entry()? {
                    fields.set(name, value);
                }
                Ok(fields)
            }
        }

        from.deserialize_map(Object)
    }
}

impl Serialize for Fields {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_map(self.0.iter().map(|(name, value)| (name, value)))
    }
}

/// There are none without a file.
fn fields(store: &Store) -> Result<Fields, Refused> {
    match store.form() {
        Ok(Some(text)) => serde_json::from_slice(&text).map_err(|_| Refused::damaged()),
        Ok(None) => Ok(Fields::default()),
        Err(e) => Err(Refused {
            // Something that is no file, or too long, is not the system's error.
            is_passing: e.raw_os_error().is_some() || store.is_away(),
            why: e.to_string(),
        }),
    }
}

impl Shown {
    /// Fails with one line that says why the file does not count.
    pub fn of(store: &Store) -> Result<Self, String> {
        match Self::read(store) {
            // The whole data directory is out of reach then, and one line about that is enough.
            Err(_) if store.is_away() => Ok(Self::default()),
            read => read.map_err(|refused| format!("form.json not used: {}", refused.why)),
        }
    }

    fn read(store: &Store) -> Result<Self, Refused> {
        let fields = fields(store)?;
        let key = fields.form()?;
        let chosen = key.as_deref().and_then(Form::from_key);
        Ok(Self {
            has_effects: fields.effects()?,
            chosen,
            is_unknown: key.is_some() && chosen.is_none(),
        })
    }

    /// The form that every view draws: the chosen one, else the one that the Buddy has. This is the only place that
    /// decides it. Whether the Buddy has evolved to it was checked when it was chosen.
    pub fn drawn(&self, evolution: &Evolution) -> &'static Form {
        self.chosen.unwrap_or_else(|| evolution.form())
    }

    pub(super) fn keep_effects(store: &Store, are_on: bool) -> io::Result<()> {
        let value = (!are_on).then(|| to_raw_value(&false)).transpose()?;
        Self::keep(store, EFFECTS, value)
    }

    pub(super) fn keep_form(store: &Store, chosen: Option<&Form>) -> io::Result<()> {
        let value = chosen.map(|form| to_raw_value(form.key)).transpose()?;
        Self::keep(store, FORM, value)
    }

    /// Keeps the value of a field, or takes the field out. Every other one stays as it is, but for one that makes no
    /// sense, because the file would not count with it. Without any field left, there is no file.
    /// Fails and leaves the file alone if it would get too long to be read.
    fn keep(store: &Store, name: &str, value: Option<Box<RawValue>>) -> io::Result<()> {
        if value.is_none() && matches!(store.form(), Ok(None)) {
            // Nothing to take out, so not even the lock is left behind.
            return store.forget_form();
        }
        let _lock = store.lock_form()?;
        let mut fields = match fields(store) {
            Ok(fields) => fields,
            // What it says could get lost.
            Err(refused) if refused.is_passing => return Err(io::Error::other(refused.why)),
            Err(_) => Fields::default(),
        };
        match value {
            Some(value) => fields.set(name.into(), value),
            None => fields.take_out(name),
        }
        if fields.effects().is_err() {
            fields.take_out(EFFECTS);
        }
        if fields.form().is_err() {
            fields.take_out(FORM);
        }
        match fields.0.is_empty() {
            true => store.forget_form(),
            false => store.set_form(&serde_json::to_vec(&fields)?),
        }
    }

    /// Takes over what the file says now, for an open view. It agrees with `of`, but while the system cannot read the
    /// file, everything stays as it was.
    pub fn follow(&mut self, store: &Store) {
        match Self::read(store) {
            Ok(shown) => *self = shown,
            Err(refused) if refused.is_passing => {}
            Err(_) => *self = Self::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    const OFF: Shown = Shown {
        has_effects: false,
        chosen: None,
        is_unknown: false,
    };

    fn turn(store: &Store, are_on: bool) -> io::Result<()> {
        Shown::keep_effects(store, are_on)
    }

    #[test]
    fn a_file_that_makes_no_sense_counts_as_not_there() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let none = Shown::default();
        let mut open = none;
        assert!(none.has_effects && none.chosen.is_none() && Shown::of(&store) == Ok(none));
        let evolved = Form::from_key("evolved");
        assert!(evolved.is_some());
        for (text, says) in [
            (r#"{"effects":false}"#, Some((false, None, false))),
            (
                r#"{"form":"evolved","effects":false}"#,
                Some((false, evolved, false)),
            ),
            (r#"{"form":"evolved"}"#, Some((true, evolved, false))),
            (r#"{"effects":true}"#, Some((true, None, false))),
            // No form of this version, which says nothing about the effects.
            (
                r#"{"form":"mythic-9","effects":false}"#,
                Some((false, None, true)),
            ),
            (r#"{"form":"latest"}"#, Some((true, None, true))),
            (r#"{"form":"Evolved"}"#, Some((true, None, true))),
            (r#"{"effects":"off"}"#, None),
            (r#"{"effects":null}"#, None),
            // One that makes no sense takes the other with it.
            (r#"{"form":"evolved","effects":"off"}"#, None),
            (r#"{"form":"mythic-9","effects":"off"}"#, None),
            (r#"{"form":9,"effects":false}"#, None),
            (r#"{"form":null}"#, None),
            (r#"{"form":["evolved"]}"#, None),
            ("[false]", None),
            ("{", None),
            ("", None),
        ] {
            // Before each, they are off.
            store.forget_form().unwrap();
            turn(&store, false).unwrap();
            open.follow(&store);
            assert_eq!(open, OFF);
            store.set_form(text.as_bytes()).unwrap();
            open.follow(&store);
            let expected = says.map(|(has_effects, chosen, is_unknown)| Shown {
                has_effects,
                chosen,
                is_unknown,
            });
            assert_eq!(open, expected.unwrap_or_default(), "{text}");
            match expected {
                Some(shown) => assert_eq!(Shown::of(&store), Ok(shown), "{text}"),
                None => assert_eq!(
                    Shown::of(&store).unwrap_err(),
                    "form.json not used: it is damaged, or a newer version of Buddy wrote it",
                    "{text}"
                ),
            }
        }
    }

    #[test]
    fn either_choice_makes_the_file_count_again_and_keeps_what_makes_sense() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let ascended = Form::from_key("ascended");
        type Choose<'a> = &'a dyn Fn(&Store) -> io::Result<()>;
        let off: Choose = &|store| turn(store, false);
        let on: Choose = &|store| turn(store, true);
        let choose: Choose = &|store| Shown::keep_form(store, ascended);
        let latest: Choose = &|store| Shown::keep_form(store, None);
        for (before, choice, after) in [
            // A field that is there stays in its place, and a new one comes last.
            (
                r#"{"a":1,"effects":false}"#,
                choose,
                Some(r#"{"a":1,"effects":false,"form":"ascended"}"#),
            ),
            (
                r#"{"form":"evolved","a":1}"#,
                choose,
                Some(r#"{"form":"ascended","a":1}"#),
            ),
            (r#"{"form":"evolved","a":1}"#, latest, Some(r#"{"a":1}"#)),
            (r#"{"form":"evolved"}"#, latest, None),
            // A form that this version does not know stays until another choice of a form.
            (
                r#"{"form":"mythic-9","a":1}"#,
                off,
                Some(r#"{"form":"mythic-9","a":1,"effects":false}"#),
            ),
            (
                r#"{"form":"mythic-9","effects":false}"#,
                on,
                Some(r#"{"form":"mythic-9"}"#),
            ),
            (
                r#"{"form":"mythic-9","effects":false}"#,
                choose,
                Some(r#"{"form":"ascended","effects":false}"#),
            ),
            (
                r#"{"form":"mythic-9","effects":false}"#,
                latest,
                Some(r#"{"effects":false}"#),
            ),
            // The other field makes no sense.
            (
                r#"{"form":9,"a":1}"#,
                off,
                Some(r#"{"a":1,"effects":false}"#),
            ),
            (
                r#"{"effects":"dim"}"#,
                choose,
                Some(r#"{"form":"ascended"}"#),
            ),
            (r#"{"effects":"dim"}"#, latest, None),
            ("{", choose, Some(r#"{"form":"ascended"}"#)),
        ] {
            store.set_form(before.as_bytes()).unwrap();
            choice(&store).unwrap();
            let text = store.form().unwrap();
            let text = text.map(|text| String::from_utf8(text).unwrap());
            assert_eq!(text.as_deref(), after, "{before}");
            assert!(Shown::of(&store).is_ok(), "{before}");
        }
    }

    #[test]
    fn something_that_is_no_file_or_too_long_counts_as_not_there_in_an_open_view_too() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let (file, other) = (dir.path().join("home/form.json"), dir.path().join("other"));
        fs::write(&other, r#"{"effects":false}"#).unwrap();
        let mut open = Shown::default();
        let mut check = |why: &str| {
            open = OFF;
            open.follow(&store);
            assert_eq!(open, Shown::default(), "{why}");
            assert_eq!(Shown::of(&store), Err(format!("form.json not used: {why}")));
        };
        turn(&store, false).unwrap();
        fs::write(&file, " ".repeat(5000)).unwrap();
        check("it is longer than 1024 bytes");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        check("it is a link or no file");
        fs::remove_dir(&file).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&other, &file).unwrap();
            check("it is a link or no file");
            fs::remove_file(&file).unwrap();
            let made = std::process::Command::new("mkfifo").arg(&file).status();
            assert!(made.unwrap().success());
            check("it is a link or no file");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_open_view_keeps_what_it_has_while_the_data_directory_is_away() {
        let dir = tempdir().unwrap();
        let (disk, away) = (dir.path().join("disk"), dir.path().join("away"));
        let home = dir.path().join("home");
        fs::create_dir(&disk).unwrap();
        std::os::unix::fs::symlink(&disk, &home).unwrap();
        let store = Store::at(home);
        turn(&store, false).unwrap();
        let mut open = OFF;
        fs::rename(&disk, &away).unwrap();
        open.follow(&store);
        assert_eq!(open, OFF);
        assert!(turn(&store, false).is_err());
        fs::rename(&away, &disk).unwrap();
        turn(&store, true).unwrap();
        open.follow(&store);
        assert_eq!(open, Shown::default());
    }

    #[test]
    fn a_field_that_this_version_does_not_know_stays() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let says = || {
            store
                .form()
                .unwrap()
                .map(|text| String::from_utf8(text).unwrap())
        };
        let both = r#"{"form":"evolved","effects":false}"#;
        store.set_form(both.as_bytes()).unwrap();
        for _ in 0..2 {
            turn(&store, true).unwrap();
            assert_eq!(says().unwrap(), r#"{"form":"evolved"}"#);
        }
        for _ in 0..2 {
            turn(&store, false).unwrap();
            assert_eq!(says().unwrap(), both);
        }
        // Without another field, nothing is left.
        store.set_form(br#"{"effects":false}"#).unwrap();
        turn(&store, true).unwrap();
        assert_eq!(says(), None);
        // What makes no sense is replaced.
        store.set_form(b"[1]").unwrap();
        turn(&store, false).unwrap();
        assert_eq!(says().unwrap(), r#"{"effects":false}"#);
    }

    #[test]
    fn the_order_and_the_values_of_the_other_fields_stay() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let says = || String::from_utf8(store.form().unwrap().unwrap()).unwrap();
        let others = r#""b":123456789012345678901234567890,"a":1.50,"c":1e999,"d":{"z": [1E2], "a":"\u0041"}"#;
        store
            .set_form(format!(r#"{{"effects":false,{others}}}"#).as_bytes())
            .unwrap();
        turn(&store, true).unwrap();
        assert_eq!(says(), format!("{{{others}}}"));
        turn(&store, false).unwrap();
        assert_eq!(says(), format!(r#"{{{others},"effects":false}}"#));
    }

    #[test]
    fn a_file_that_would_get_too_long_to_be_read_is_not_written() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let of_length = |length: usize| format!(r#"{{"later":"{}"}}"#, "x".repeat(length - 12));
        let longer = r#","effects":false"#.len();
        for (length, fits) in [(1024 - longer, true), (1025 - longer, false), (1024, false)] {
            let before = of_length(length);
            assert_eq!(before.len(), length);
            store.set_form(before.as_bytes()).unwrap();
            for _ in 0..2 {
                assert_eq!(turn(&store, false).is_ok(), fits, "{length}");
                assert_eq!(
                    Shown::of(&store),
                    Ok(if fits { OFF } else { Shown::default() })
                );
            }
            if !fits {
                assert_eq!(store.form().unwrap().unwrap(), before.as_bytes());
            }
        }
    }
}
