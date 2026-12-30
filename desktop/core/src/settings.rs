//! The pet's own settings, a small JSON file in the app's configuration folder. They are for this device and this
//! view only, and never go into Buddy's data directory, which may sync.
//!
//! The pet keeps no choice of pet: it draws what `buddy frames` draws without `--pet` and `--species`, like the strip
//! and `buddy watch`, so that every view shows the same one.

use std::fs;
use std::io;
use std::ops::Not;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::remind::After;
use crate::resize;
use crate::shortcut::{self, Shortcut};
use crate::unlock::Reward;

/// From the smallest to the largest.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// What unlocks it. `None` for the one that every pet has.
    pub fn reward(self) -> Option<Reward> {
        match self {
            Self::Small => None,
            Self::Medium => Some(Reward::MediumSize),
            Self::Large => Some(Reward::LargeSize),
        }
    }

    /// As in the menu.
    pub fn title(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    /// The height the pet aims for, in CSS pixels.
    pub const fn height(self) -> u32 {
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
    /// What the levels have unlocked here. It only grows: a level may fall with an update or a lost log, and is not known at
    /// the start. `None` in a file from before this was kept, or without a file.
    #[serde(
        deserialize_with = "known_rewards",
        skip_serializing_if = "Option::is_none"
    )]
    pub unlocked: Option<Vec<Reward>>,
    /// Whether every size can be chosen at any level, for whoever cannot see a small pet well. Only the user sets it.
    /// `false` is written out, so that it is found in the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_sizes: Option<bool>,
    /// Whether the pet takes each size as it is unlocked.
    #[serde(skip_serializing_if = "Not::not")]
    pub grows: bool,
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
    /// In points, if the user gave the pet a height that is none of the sizes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// In minutes.
    pub remind_after: After,
}

/// Leaves out what only a newer app knows, rather than refuse the whole file.
fn known_rewards<'de, D: Deserializer<'de>>(names: D) -> Result<Option<Vec<Reward>>, D::Error> {
    let names = Option::<Vec<Value>>::deserialize(names)?;
    let known = |name| serde_json::from_value(name).ok();
    Ok(names.map(|names| names.into_iter().filter_map(known).collect()))
}

impl Settings {
    /// Prepares the file at the start of the app. A pet that is new on this device begins small and grows with its level.
    /// One that was here before keeps its size, and gets no other by itself. A file that cannot be read or written stays as
    /// it is.
    pub fn begin(file: &Path, is_new: bool) -> io::Result<()> {
        if is_new {
            let new = Self {
                unlocked: Some(Vec::new()),
                grows: true,
                size: Size::Small,
                ..Self::default()
            };
            return new.adopted().save(file);
        }
        let settings = Self::load(file)?;
        if settings.unlocked.is_none() {
            settings.adopted().save(file)?;
        }
        Ok(())
    }

    /// These settings by the rules of the levels. Without a record of what is unlocked, the pet is from before there was one,
    /// and has all up to its size. A size that is locked, as after an edit, becomes the largest that is not.
    pub fn adopted(mut self) -> Self {
        let up_to_now = Size::ALL.into_iter().filter(|size| *size <= self.size);
        self.unlocked
            .get_or_insert_with(|| up_to_now.filter_map(Size::reward).collect());
        self.all_sizes.get_or_insert(false);
        if !self.can_have(self.size) {
            self.size = self.largest();
        }
        self.height = self
            .height
            .filter(|_| self.can_resize())
            .map(|height| height.clamp(resize::LEAST, resize::MOST));
        self.grows &= self.height.is_none();
        self
    }

    /// The height the pet aims for, in points.
    pub fn pet_height(&self) -> u32 {
        self.height.unwrap_or(self.size.height())
    }

    /// Whether a level has unlocked this.
    pub fn has(&self, reward: Reward) -> bool {
        self.unlocked
            .as_ref()
            .is_some_and(|unlocked| unlocked.contains(&reward))
    }

    /// Whether the pet may have this size.
    pub fn can_have(&self, size: Size) -> bool {
        self.all_sizes == Some(true) || self.is_unlocked(size)
    }

    /// Whether the pet may have any size between small and large.
    pub fn can_resize(&self) -> bool {
        self.all_sizes == Some(true) || self.has(Reward::AnySize)
    }

    fn is_unlocked(&self, size: Size) -> bool {
        size.reward().is_none_or(|reward| self.has(reward))
    }

    /// The largest size that a level has unlocked.
    fn largest(&self) -> Size {
        let unlocked = Size::ALL.into_iter().filter(|size| self.is_unlocked(*size));
        unlocked.max().unwrap_or(Size::Small)
    }

    /// Unlocks what this level has, and gives what is new. A pet that grows takes the largest size.
    pub fn reach(&mut self, level: u64) -> Vec<Reward> {
        let is_new = |reward: &Reward| reward.level() <= level && !self.has(*reward);
        let new: Vec<_> = Reward::ALL.into_iter().filter(is_new).collect();
        if !new.is_empty() {
            self.unlocked.get_or_insert_default().extend(&new);
            self.grow_by_level(self.grows);
        }
        new
    }

    /// Turns the growing on or off. It never brings a smaller one of the sizes.
    pub fn grow_by_level(&mut self, grows: bool) {
        self.grows = grows;
        if grows {
            self.height = None;
            self.size = self.size.max(self.largest());
        }
    }

    /// The user chose this size. Another one than it has stays, also at the next level.
    pub fn choose(&mut self, size: Size) {
        self.grows &= size == self.size;
        self.size = size;
        self.height = None;
    }

    /// The user gave the pet this height with the mouse.
    pub fn resize(&mut self, height: u32) {
        // The file may have changed meanwhile.
        if !self.can_resize() {
            return;
        }
        if let Some(size) = Size::ALL.into_iter().find(|size| size.height() == height) {
            return self.choose(size);
        }
        self.grows = false;
        self.height = Some(height);
        // For an app that does not know the height.
        let smaller = Size::ALL.into_iter().filter(|size| size.height() < height);
        self.size = smaller.max().unwrap_or(Size::Small);
    }

    /// The key for the next session, whether or not it is turned on, or why what the file says is none.
    pub fn shortcut(&self) -> Result<Shortcut, String> {
        Shortcut::parse(self.shortcut.as_deref().unwrap_or(shortcut::DEFAULT))
    }

    /// The settings in the file, by the rules of the levels.
    pub fn read(file: &Path) -> io::Result<Self> {
        Ok(Self::load(file)?.adopted())
    }

    /// What the file says. Without a file, the defaults. A file that cannot be read is an error, so that it is never
    /// overwritten with the defaults.
    fn load(file: &Path) -> io::Result<Self> {
        match fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::other),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Changes the file and gives what is in it now. It is read first, so that what was edited meanwhile stays. A file
    /// that cannot be read is an error and stays as it is, since it may hold settings that the user can still repair.
    pub fn change(file: &Path, change: impl FnOnce(&mut Self)) -> io::Result<Self> {
        // One at a time, or one thread could write over what another has just changed.
        static CHANGING: Mutex<()> = Mutex::new(());
        let _changing = CHANGING.lock();
        let mut settings = Self::read(file)?;
        change(&mut settings);
        settings.save(file)?;
        Ok(settings)
    }

    /// Writes the file whole, through a file beside it, so that a crash leaves the old one. A link stays one, and the file
    /// it leads to is replaced.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        let real = fs::canonicalize(file);
        let file = real.as_deref().unwrap_or(file);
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

    /// The size, whether it grows, and the sizes that can be chosen.
    fn sizes(settings: &Settings) -> (Size, bool, Vec<Size>) {
        let open = Size::ALL
            .into_iter()
            .filter(|size| settings.can_have(*size));
        (settings.size, settings.grows, open.collect())
    }

    #[test]
    fn a_new_pet_is_small_and_grows_at_levels_five_and_ten() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("folder/settings.json");
        Settings::begin(&file, true).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        // The line for whoever cannot see a small pet is there to be changed.
        assert!(text.contains("\"all_sizes\": false"), "{text}");
        let mut settings = Settings::read(&file).unwrap();
        assert_eq!(sizes(&settings), (Size::Small, true, vec![Size::Small]));
        assert_eq!(settings.reach(4), []);
        assert_eq!(settings.reach(5), [Reward::MediumSize]);
        let up_to_medium = vec![Size::Small, Size::Medium];
        assert_eq!(sizes(&settings), (Size::Medium, true, up_to_medium));
        assert_eq!(settings.reach(9), []);
        assert_eq!(settings.reach(10), [Reward::LargeSize]);
        let grown = (Size::Large, true, Size::ALL.to_vec());
        assert_eq!(sizes(&settings), grown);
        // A level that falls takes nothing back, also after a restart.
        assert_eq!(settings.reach(1), []);
        settings.save(&file).unwrap();
        Settings::begin(&file, false).unwrap();
        assert_eq!(sizes(&Settings::read(&file).unwrap()), grown);
        // A second device can get both at once with its first sync.
        Settings::begin(&file, true).unwrap();
        let mut settings = Settings::read(&file).unwrap();
        assert_eq!(settings.reach(12), [Reward::MediumSize, Reward::LargeSize]);
        assert_eq!(settings.size, Size::Large);
    }

    #[test]
    fn a_pet_from_before_keeps_its_size_and_does_not_grow_by_itself() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let up_to = |size: Size| Size::ALL.into_iter().filter(|each| *each <= size).collect();
        for (before, size) in [
            (None, Size::Medium),
            (Some("{}"), Size::Medium),
            (Some(r#"{"size":"small"}"#), Size::Small),
            (Some(r#"{"size":"large","rex_client":"r1"}"#), Size::Large),
        ] {
            let _ = fs::remove_file(&file);
            if let Some(before) = before {
                fs::write(&file, before).unwrap();
            }
            Settings::begin(&file, false).unwrap();
            let mut settings = Settings::read(&file).unwrap();
            assert_eq!(sizes(&settings), (size, false, up_to(size)));
            settings.reach(12);
            assert_eq!(sizes(&settings), (size, false, Size::ALL.to_vec()));
        }
        assert_eq!(
            Settings::read(&file).unwrap().rex_client.as_deref(),
            Some("r1")
        );
        // A file to repair stays as it is.
        fs::write(&file, "{").unwrap();
        assert!(Settings::begin(&file, false).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_the_settings_stays_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (file, real) = (
            dir.path().join("settings.json"),
            dir.path().join("dotfiles.json"),
        );
        fs::write(&real, r#"{"size":"large"}"#).unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();
        Settings::begin(&file, false).unwrap();
        assert!(fs::symlink_metadata(&file).unwrap().is_symlink());
        let settings = Settings::load(&real).unwrap();
        assert!(settings.has(Reward::LargeSize));
    }

    #[test]
    fn the_size_that_the_user_chose_stays_until_the_pet_may_grow_again() {
        let mut settings = Settings {
            unlocked: Some(vec![Reward::MediumSize]),
            grows: true,
            ..Settings::default()
        };
        // A click on the size that it has changes nothing.
        settings.choose(Size::Medium);
        assert!(settings.grows);
        settings.choose(Size::Small);
        settings.reach(10);
        assert_eq!((settings.size, settings.grows), (Size::Small, false));
        settings.grow_by_level(true);
        assert_eq!(settings.size, Size::Large);
        settings.grow_by_level(false);
        assert_eq!(settings.size, Size::Large);
    }

    #[test]
    fn any_size_comes_at_level_twenty_and_stays_as_the_user_left_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        Settings::begin(&file, true).unwrap();
        let mut settings = Settings::read(&file).unwrap();
        settings.reach(19);
        assert!(!settings.can_resize());
        assert_eq!(settings.reach(20), [Reward::AnySize]);
        assert!(settings.can_resize());
        assert_eq!((settings.pet_height(), settings.grows), (128, true));
        settings.resize(110);
        settings.save(&file).unwrap();
        let mut settings = Settings::read(&file).unwrap();
        assert_eq!((settings.pet_height(), settings.grows), (110, false));
        // An app from before draws the size below it.
        assert_eq!(settings.size, Size::Medium);
        // The height of a size is that size.
        settings.resize(96);
        assert_eq!((settings.height, settings.size), (None, Size::Medium));
        settings.resize(70);
        settings.choose(Size::Small);
        assert_eq!(settings.pet_height(), 64);
        settings.resize(70);
        settings.grow_by_level(true);
        assert_eq!(settings.pet_height(), 128);
        // By hand, and without the level.
        let read = |text: &str| {
            fs::write(&file, text).unwrap();
            Settings::read(&file).unwrap().pet_height()
        };
        assert_eq!(read(r#"{"unlocked":[],"height":110,"size":"small"}"#), 64);
        assert_eq!(read(r#"{"unlocked":["any_size"],"height":500}"#), 128);
        assert_eq!(read(r#"{"all_sizes":true,"height":70}"#), 70);
    }

    #[test]
    fn one_line_in_the_file_lifts_the_lock_and_a_size_alone_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        let read = |text: &str| {
            fs::write(&file, text).unwrap();
            Settings::read(&file).unwrap()
        };
        let locked = read(r#"{"unlocked":[],"size":"large"}"#);
        assert_eq!(sizes(&locked), (Size::Small, false, vec![Size::Small]));
        let mut lifted = read(r#"{"unlocked":[],"all_sizes":true,"size":"large","grows":true}"#);
        assert_eq!(sizes(&lifted), (Size::Large, true, Size::ALL.to_vec()));
        // It does not shrink to what the level has.
        lifted.reach(5);
        assert_eq!(lifted.size, Size::Large);
        // A reward that only a newer app knows costs nothing else.
        let newer = read(r#"{"unlocked":["medium_size","hat",7],"size":"medium"}"#);
        assert_eq!(newer.unlocked, Some(vec![Reward::MediumSize]));
        assert_eq!(newer.size, Size::Medium);
    }
}
