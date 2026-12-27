//! The pet's own settings, a small JSON file in the app's configuration folder. They are for this device and this
//! view only, and never go into Buddy's data directory, which may sync.
//!
//! The pet keeps no choice of pet: it draws what `buddy frames` draws without `--pet` and `--species`, like the strip
//! and `buddy watch`, so that every view shows the same one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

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
    pub size: Size,
}

impl Settings {
    /// The settings in the file. Without a file, the defaults. A file that cannot be read is an error, so that it is
    /// never overwritten with the defaults.
    pub fn load(file: &Path) -> io::Result<Self> {
        match fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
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
            "{\n  \"buddy_home\": \"/data/buddy\",\n  \"size\": \"large\"\n}\n"
        );
        // Fields that are left out keep their defaults, and unknown ones are ignored.
        fs::write(&file, r#"{"size":"small","later":1}"#).unwrap();
        assert_eq!(Settings::load(&file).unwrap().size, Size::Small);
        fs::write(&file, "{").unwrap();
        assert!(Settings::load(&file).is_err());
    }

    #[test]
    fn each_size_aims_for_a_height() {
        let heights = [Size::Small, Size::Medium, Size::Large].map(Size::height);
        assert_eq!(heights, [64, 96, 128]);
    }
}
