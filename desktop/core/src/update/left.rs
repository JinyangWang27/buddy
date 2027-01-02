//! What the pet leaves for the new one that takes its place: what else the user has agreed to have updated.
//!
//! The file lies beside the settings. It names the version it is for and the parts, by words that are known here, and never
//! a command. The pet takes it away at each start, before it does any of it. So nothing happens twice, and what was left by
//! an update that did not come about is gone.

use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::{Part, Version};
use crate::file;

/// The name of the file. Like all that is in it, it has to stay as it is: one version writes it and a later one reads it.
pub const NAME: &str = "update.json";
/// Most bytes of one that the pet wrote.
const LARGEST: u64 = 200;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Left {
    version: String,
    parts: Vec<Part>,
}

/// Leaves it for that version. Also if there is nothing else to update, so that the new pet need not ask.
pub fn leave(file: &Path, version: Version, parts: &[Part]) -> io::Result<()> {
    let left = Left {
        version: version.to_string(),
        parts: parts.into(),
    };
    file::replace(file, &serde_json::to_vec(&left)?)
}

/// Takes the file away, and gives what it says to this version. `None` if there is none for it, or not one that the pet has
/// written, or if it would still be there the next time.
pub fn take(file: &Path, own: Version) -> Option<Vec<Part>> {
    let meta = fs::symlink_metadata(file).ok()?;
    let content = (meta.is_file() && meta.len() <= LARGEST).then(|| fs::read(file));
    fs::remove_file(file).ok()?;
    let left: Left = serde_json::from_slice(&content?.ok()?).ok()?;
    let is_wanted = |part: &Part| left.parts.contains(part);
    (left.version.parse() == Ok(own)).then(|| Part::ALL.into_iter().filter(is_wanted).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: &[Part] = &[Part::Program, Part::Mod];

    fn version(text: &str) -> Version {
        text.parse().unwrap()
    }

    #[test]
    fn the_new_pet_takes_what_the_old_one_left_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("folder").join(NAME);
        let new = version("0.9.0");
        assert_eq!(take(&file, new), None);
        for parts in [BOTH, &[Part::Mod], &[]] {
            leave(&file, new, parts).unwrap();
            assert_eq!(take(&file, new).as_deref(), Some(parts));
            assert!(!file.exists());
            assert_eq!(take(&file, new), None);
        }
        // As a later version has to read it.
        leave(&file, new, BOTH).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            r#"{"version":"0.9.0","parts":["program","mod"]}"#
        );
    }

    #[test]
    fn one_for_another_version_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NAME);
        for own in ["0.8.0", "0.9.1"] {
            leave(&file, version("0.9.0"), BOTH).unwrap();
            assert_eq!(take(&file, version(own)), None);
            assert!(!file.exists());
        }
    }

    #[test]
    fn only_known_words_count_and_anything_else_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NAME);
        let long = format!(
            r#"{{"version":"0.9.0","parts":["mod"]{}}}"#,
            " ".repeat(200)
        );
        for content in [
            "",
            "{",
            "null",
            r#"{"version":"0.9.0"}"#,
            r#"{"version":"0.9.0 ","parts":["mod"]}"#,
            r#"{"version":"0.9.0","parts":["mod","rm -rf /"]}"#,
            r#"{"version":"0.9.0","parts":["mod"],"command":"rm"}"#,
            &long,
        ] {
            fs::write(&file, content).unwrap();
            assert_eq!(take(&file, version("0.9.0")), None, "{content:?}");
            assert!(!file.exists(), "{content:?}");
        }
        // Each is done once, in the order of this version.
        let content = r#"{"version":"0.9.0","parts":["mod","program","mod"]}"#;
        fs::write(&file, content).unwrap();
        assert_eq!(take(&file, version("0.9.0")).as_deref(), Some(BOTH));
    }

    #[test]
    fn what_is_no_file_or_cannot_be_taken_away_counts_for_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NAME);
        fs::create_dir(&file).unwrap();
        assert_eq!(take(&file, version("0.9.0")), None);
        #[cfg(unix)]
        {
            assert!(leave(&file, version("0.9.0"), BOTH).is_err());
            fs::remove_dir(&file).unwrap();
            let other = dir.path().join("other.json");
            leave(&other, version("0.9.0"), BOTH).unwrap();
            std::os::unix::fs::symlink(&other, &file).unwrap();
            assert_eq!(take(&file, version("0.9.0")), None);
            // The link is gone, and not what it led to.
            assert!(other.exists() && fs::symlink_metadata(&file).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn what_would_still_be_there_the_next_time_is_not_done() {
        use std::os::unix::fs::PermissionsExt;
        if rustix::process::geteuid().is_root() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(NAME);
        leave(&file, version("0.9.0"), BOTH).unwrap();
        let allow = |mode| fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode));
        allow(0o500).unwrap();
        let taken = take(&file, version("0.9.0"));
        allow(0o700).unwrap();
        assert_eq!(taken, None);
        assert!(file.exists());
        assert_eq!(take(&file, version("0.9.0")).as_deref(), Some(BOTH));
    }
}
