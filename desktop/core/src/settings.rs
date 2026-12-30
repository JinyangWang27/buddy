//! The pet's own settings, a small JSON file in the app's configuration folder. They are for this device and this
//! view only, and never go into Buddy's data directory, which may sync.
//!
//! The pet keeps no choice of pet: it draws what `buddy frames` draws without `--pet` and `--species`, like the strip
//! and `buddy watch`, so that every view shows the same one.

use std::fs;
use std::io;
use std::ops::Not;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::remind::After;
use crate::shortcut::{self, Shortcut};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    /// The height the pet aims for, in CSS pixels.
    pub fn height(self) -> u32 {
        match self {
            Self::Small => 64,
            Self::Medium => 96,
            Self::Large => 128,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    /// The `buddy` to run, if it is not found by itself.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buddy: Option<PathBuf>,
    /// The data directory, passed on as `BUDDY_HOME`. For a `BUDDY_HOME` that only the shell sets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buddy_home: Option<PathBuf>,
    /// The Rex app to use with several connected, passed on as `REX_CLIENT`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rex_client: Option<String>,
    /// The key for the next session, if it is not the default one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    /// Whether the pet takes that key from all apps. Only the user turns it on.
    #[serde(skip_serializing_if = "Not::not")]
    pub shortcut_on: bool,
    pub size: Size,
    /// In minutes.
    pub remind_after: After,
}

impl Settings {
    /// The key for the next session, whether or not it is turned on, or why what the file says is none.
    pub fn shortcut(&self) -> Result<Shortcut, String> {
        Shortcut::parse(self.shortcut.as_deref().unwrap_or(shortcut::DEFAULT))
    }

    /// The settings in the file. Without a file, the defaults. A file that cannot be read is an error, so that it is
    /// never overwritten with the defaults.
    pub fn load(file: &Path) -> io::Result<Self> {
        match fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Changes the file and gives what is in it now. It is read first, so that what was edited meanwhile stays. A file
    /// that cannot be read is an error and stays as it is, since it may hold settings that the user can still repair.
    pub fn change(file: &Path, change: impl FnOnce(&mut Self)) -> io::Result<Self> {
        let mut settings = Self::load(file)?;
        change(&mut settings);
        settings.save(file)?;
        Ok(settings)
    }

    /// Writes the file whole, through a file beside it, so that a crash leaves the old one.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        text.push('\n');
        let new = file.with_extension("json.new");
        fs::write(&new, text)?;
        fs::rename(new, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip_and_start_as_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("folder/settings.json");
        assert_eq!(Settings::load(&file).unwrap(), Settings::default());
        let settings = Settings {
            buddy_home: Some("/data/buddy".into()),
            size: Size::Large,
            ..Settings::default()
        };
        settings.save(&file).unwrap();
        assert_eq!(Settings::load(&file).unwrap(), settings);
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(
            text,
            "{\n  \"buddy_home\": \"/data/buddy\",\n  \"size\": \"large\",\n  \"remind_after\": 5\n}\n"
        );
        // Fields that are left out keep their defaults, and unknown ones are ignored.
        fs::write(&file, r#"{"size":"small","later":1}"#).unwrap();
        assert_eq!(Settings::load(&file).unwrap().size, Size::Small);
        assert_eq!(Settings::load(&file).unwrap().remind_after, After(5));
        fs::write(&file, "{").unwrap();
        assert!(Settings::load(&file).is_err());
    }

    #[test]
    fn a_change_keeps_the_rest_of_the_file_and_never_replaces_a_broken_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let small = |settings: &mut Settings| settings.size = Size::Small;
        // Edited by the user while the pet runs.
        fs::write(&file, r#"{"buddy_home":"/data/buddy","rex_client":"r1"}"#).unwrap();
        let changed = Settings::change(&file, small).unwrap();
        assert_eq!(changed.rex_client.as_deref(), Some("r1"));
        assert_eq!(Settings::load(&file).unwrap(), changed);
        // A comma too many.
        let broken = r#"{"buddy_home":"/data/buddy","rex_client":"r1",}"#;
        fs::write(&file, broken).unwrap();
        assert!(Settings::change(&file, small).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), broken);
    }

    #[test]
    fn the_key_is_off_until_it_is_turned_on_and_a_wrong_one_spoils_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let settings = Settings::load(&file).unwrap();
        assert!(!settings.shortcut_on);
        assert_eq!(settings.shortcut().unwrap().to_string(), shortcut::DEFAULT);
        // Turned off and on in the menu, the user's own key stays.
        fs::write(&file, r#"{"shortcut":"Ctrl+Alt+J","shortcut_on":true}"#).unwrap();
        for is_on in [false, true] {
            let changed = Settings::change(&file, |settings| settings.shortcut_on = is_on).unwrap();
            assert_eq!(changed.shortcut().unwrap().to_string(), "Ctrl+Alt+J");
            assert_eq!(Settings::load(&file).unwrap().shortcut_on, is_on);
        }
        fs::write(&file, r#"{"shortcut":"J","size":"small"}"#).unwrap();
        let settings = Settings::load(&file).unwrap();
        assert!(settings.shortcut().is_err());
        assert_eq!(settings.size, Size::Small);
    }

    #[test]
    fn each_size_aims_for_a_height() {
        let heights = [Size::Small, Size::Medium, Size::Large].map(Size::height);
        assert_eq!(heights, [64, 96, 128]);
    }
}
