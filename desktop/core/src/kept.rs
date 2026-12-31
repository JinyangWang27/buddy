//! The settings that count now, together with the file they are in.
//!
//! Several threads read the file and change it: the menu, the shell that is asked for `BUDDY_HOME`, and each new stream.
//! So whoever does either holds all of this meanwhile, which `&mut self` says, and no other way leads to the file while the
//! app runs. If the file were read first and what it says were taken later, a change in between would be in the file and
//! not count.

use std::io;
use std::path::{Path, PathBuf};

use crate::settings::Settings;
use crate::stream::Level;
use crate::unlock::News;

/// The settings, and what the level unlocks in them.
#[derive(Debug)]
pub struct Kept {
    file: PathBuf,
    now: Settings,
    error: Option<String>,
    news: Option<News>,
}

impl Kept {
    pub fn read(file: PathBuf) -> Self {
        let mut kept = Self {
            file,
            now: Settings::default().adopted(),
            error: None,
            news: None,
        };
        kept.read_again();
        kept
    }

    pub fn now(&self) -> &Settings {
        &self.now
    }

    /// Why the file cannot be read. Until that is mended, changes last only as long as the app runs.
    pub fn error(&self) -> Option<&String> {
        self.error.as_ref()
    }

    /// What there was to tell when the level last rose.
    pub fn news(&self) -> Option<&News> {
        self.news.as_ref()
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    /// Takes what the file says, which the user may have edited. If it cannot be read, what counted so far still does.
    pub fn read_again(&mut self) {
        match Settings::read(&self.file) {
            Ok(settings) => {
                self.now = settings;
                self.error = None;
            }
            Err(e) => self.error = Some(complaint(&e)),
        }
    }

    /// Changes the settings, in the file too if it can be read. Whether it can be read again for the first time, and the
    /// rest of it counts from now on too.
    pub fn change(&mut self, change: impl Fn(&mut Settings)) -> bool {
        match Settings::change(&self.file, &change) {
            Ok(settings) => {
                self.now = settings;
                self.error.take().is_some()
            }
            Err(e) => {
                change(&mut self.now);
                self.error = Some(complaint(&e));
                false
            }
        }
    }

    /// Keeps what there is to tell of a level that rose, and unlocks what it has. Whether that is anything new. A file that
    /// cannot be written has its own message once the user changes something.
    pub fn reach(&mut self, level: &Level) -> bool {
        let is_new = News::follow(&mut self.news, level, &mut self.now);
        let reach = |settings: &mut Settings| {
            settings.reach(level.level);
        };
        // What is in the file counts, here as with every change.
        if is_new && let Ok(settings) = Settings::change(&self.file, reach) {
            self.now = settings;
        }
        is_new
    }

    /// Has the user find a file to edit.
    pub fn write_if_missing(&self) {
        if !self.file.exists() {
            let _ = self.now.save(&self.file);
        }
    }
}

fn complaint(e: &io::Error) -> String {
    format!(
        "settings.json cannot be read, so changes last only until you quit. Choose Edit settings, mend it, then Restart: {e}"
    )
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Mutex;
    use std::thread;

    use super::*;
    use crate::size::Size;
    use crate::unlock::Reward;

    fn kept() -> (tempfile::TempDir, Kept) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        Settings::begin(&file, true).unwrap();
        (dir, Kept::read(file))
    }

    /// As in the app: clicks in the menu while the stream starts again. Whoever takes `read_again` apart, so that the file is
    /// read without the lock, sees it fail.
    #[test]
    fn a_change_counts_also_if_the_file_is_read_again_just_then() {
        let (_dir, kept) = kept();
        let file = kept.file().to_path_buf();
        let kept = Mutex::new(kept);
        thread::scope(|scope| {
            let clicks = scope.spawn(|| {
                for minutes in 1..=300 {
                    let change = |settings: &mut Settings| settings.remind_after.0 = minutes;
                    kept.lock().unwrap().change(change);
                    let now = kept.lock().unwrap().now().remind_after.0;
                    assert_eq!(now, minutes);
                }
            });
            while !clicks.is_finished() {
                kept.lock().unwrap().read_again();
            }
        });
        let kept = kept.into_inner().unwrap();
        assert_eq!(*kept.now(), Settings::read(&file).unwrap());
    }

    #[test]
    fn a_broken_file_stays_until_it_is_mended_and_then_all_of_it_counts() {
        let (_dir, mut kept) = kept();
        let file = kept.file().to_path_buf();
        fs::write(&file, "{").unwrap();
        kept.read_again();
        assert!(kept.error().unwrap().contains("cannot be read"));
        // What counted before still does, and so does what is chosen now.
        assert_eq!(kept.now().size, Size::Small);
        assert!(!kept.change(|settings| settings.remind_after.0 = 2));
        assert_eq!(kept.now().remind_after.0, 2);
        assert!(kept.error().is_some());
        kept.write_if_missing();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{");
        // Mended by the user, with a line that the next change brings along.
        fs::write(&file, r#"{"rex_client":"r1"}"#).unwrap();
        assert!(kept.change(|settings| settings.remind_after.0 = 15));
        assert_eq!(kept.now().rex_client.as_deref(), Some("r1"));
        assert_eq!(kept.error(), None);
        assert!(!kept.change(|settings| settings.remind_after.0 = 5));
        // One that is gone is written with what counts.
        fs::remove_file(&file).unwrap();
        kept.write_if_missing();
        assert_eq!(Settings::read(&file).unwrap(), *kept.now());
    }

    #[test]
    fn what_a_level_unlocks_is_in_the_file_too() {
        let (_dir, mut kept) = kept();
        let mut level = Level {
            level: 5,
            xp: 1000,
            level_xp: 1000,
            next_level_xp: 1500,
            rose: true,
            milestone: None,
        };
        // Edited by the user meanwhile.
        let file = kept.file().to_path_buf();
        fs::write(&file, r#"{"unlocked":[],"rex_client":"r1"}"#).unwrap();
        assert!(kept.reach(&level));
        assert!(kept.news().is_some());
        assert_eq!(kept.now().rex_client.as_deref(), Some("r1"));
        assert_eq!(*kept.now(), Settings::read(&file).unwrap());
        kept.read_again();
        assert!(kept.now().has(Reward::MediumSize));
        level.rose = false;
        assert!(!kept.reach(&level));
    }
}
