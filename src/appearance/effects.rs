//! Whether this device draws effects around the pet. How strong they are and in which colors follows from the form, see
//! `companion::form`.

use std::io;

use serde_json::{Map, Value};

use crate::store::Store;

/// The field of `form.json` that this is about.
const EFFECTS: &str = "effects";

/// What `form.json` says. It holds for whatever is drawn, so `buddy look` keeps it apart from the look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Switch {
    pub is_on: bool,
}

impl Default for Switch {
    /// Without a file.
    fn default() -> Self {
        Self { is_on: true }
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

/// Every field of the file, also those that this version does not know. There are none without a file.
fn fields(store: &Store) -> Result<Map<String, Value>, Refused> {
    match store.form() {
        Ok(Some(text)) => serde_json::from_slice(&text).map_err(|_| Refused::damaged()),
        Ok(None) => Ok(Map::new()),
        Err(e) => Err(Refused {
            // Something that is no file, or too long, is not the system's error.
            is_passing: e.raw_os_error().is_some() || store.is_away(),
            why: e.to_string(),
        }),
    }
}

impl Switch {
    /// Fails with one line that says why the file does not count.
    pub fn of(store: &Store) -> Result<Self, String> {
        match Self::read(store) {
            // The whole data directory is out of reach then, and one line about that is enough.
            Err(_) if store.is_away() => Ok(Self::default()),
            read => read.map_err(|refused| format!("form.json not used: {}", refused.why)),
        }
    }

    /// A field that is not there is one without a choice.
    fn read(store: &Store) -> Result<Self, Refused> {
        let is_on = match fields(store)?.get(EFFECTS) {
            Some(value) => value.as_bool().ok_or_else(Refused::damaged)?,
            None => true,
        };
        Ok(Self { is_on })
    }

    /// Keeps it, and every other field as it is. Without any field left, there is no file.
    pub(super) fn keep(self, store: &Store) -> io::Result<()> {
        let mut fields = match fields(store) {
            Ok(fields) => fields,
            // What it says could get lost.
            Err(refused) if refused.is_passing => return Err(io::Error::other(refused.why)),
            Err(_) => Map::new(),
        };
        match self.is_on {
            true => fields.remove(EFFECTS),
            false => fields.insert(EFFECTS.into(), false.into()),
        };
        match fields.is_empty() {
            true => store.forget_form(),
            false => store.set_form(&serde_json::to_vec(&fields)?),
        }
    }

    /// Takes over what the file says now, for an open view. It agrees with `of`, but while the system cannot read the
    /// file, everything stays as it was.
    pub fn follow(&mut self, store: &Store) {
        match Self::read(store) {
            Ok(switch) => *self = switch,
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

    const OFF: Switch = Switch { is_on: false };

    #[test]
    fn a_file_that_makes_no_sense_counts_as_not_there() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let on = Switch::default();
        let mut open = on;
        assert!(on.is_on && Switch::of(&store) == Ok(on));
        for (text, is_on) in [
            (r#"{"effects":false}"#, Some(false)),
            // As a version may write it that lets a form be chosen.
            (r#"{"form":"evolved","effects":false}"#, Some(false)),
            (r#"{"form":"evolved"}"#, Some(true)),
            (r#"{"effects":true}"#, Some(true)),
            (r#"{"effects":"off"}"#, None),
            (r#"{"effects":null}"#, None),
            ("[false]", None),
            ("{", None),
            ("", None),
        ] {
            // Before each, they are off.
            OFF.keep(&store).unwrap();
            open.follow(&store);
            assert!(!open.is_on);
            store.set_form(text.as_bytes()).unwrap();
            open.follow(&store);
            assert_eq!(open.is_on, is_on.unwrap_or(true), "{text}");
            match is_on {
                Some(is_on) => assert_eq!(Switch::of(&store), Ok(Switch { is_on }), "{text}"),
                None => assert_eq!(
                    Switch::of(&store).unwrap_err(),
                    "form.json not used: it is damaged, or a newer version of Buddy wrote it",
                    "{text}"
                ),
            }
        }
    }

    #[test]
    fn something_that_is_no_file_or_too_long_counts_as_not_there_in_an_open_view_too() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        let (file, other) = (dir.path().join("home/form.json"), dir.path().join("other"));
        fs::write(&other, r#"{"effects":false}"#).unwrap();
        let mut open = Switch::default();
        let mut check = |why: &str| {
            open.is_on = false;
            open.follow(&store);
            assert!(open.is_on, "{why}");
            assert_eq!(
                Switch::of(&store),
                Err(format!("form.json not used: {why}"))
            );
        };
        OFF.keep(&store).unwrap();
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
        OFF.keep(&store).unwrap();
        let mut open = OFF;
        fs::rename(&disk, &away).unwrap();
        open.follow(&store);
        assert_eq!(open, OFF);
        assert!(OFF.keep(&store).is_err());
        fs::rename(&away, &disk).unwrap();
        Switch::default().keep(&store).unwrap();
        open.follow(&store);
        assert!(open.is_on);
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
            Switch::default().keep(&store).unwrap();
            assert_eq!(says().unwrap(), r#"{"form":"evolved"}"#);
        }
        for _ in 0..2 {
            OFF.keep(&store).unwrap();
            assert_eq!(says().unwrap(), both);
        }
        // Without another field, nothing is left.
        store.set_form(br#"{"effects":false}"#).unwrap();
        Switch::default().keep(&store).unwrap();
        assert_eq!(says(), None);
        // What makes no sense is replaced.
        store.set_form(b"[1]").unwrap();
        OFF.keep(&store).unwrap();
        assert_eq!(says().unwrap(), r#"{"effects":false}"#);
    }
}
