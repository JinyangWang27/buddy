//! `Check for updates…` in the menu: which release is the newest, whether the pet and the `buddy` it runs are older, and
//! how each of them is updated. Nothing here asks anything before the user clicks.
//!
//! [`release`] asks GitHub. [`replace`] puts a new app into the place of the one that runs, where [`signature`] can tell
//! that both are from the same hands. That is only so for the signed app on a Mac. Everywhere else, the user gets a
//! command.

use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;
use std::time::Duration;

use crate::{locate, process};

pub mod release;
#[cfg(unix)]
pub mod replace;
#[cfg(unix)]
pub mod restart;
pub mod signature;

/// How long `buddy --version` may take. The first start of a new program can be slow, because macOS looks at it.
const PATIENCE: Duration = Duration::from_secs(30);

/// Updates the pet, and the `buddy` that it brought.
pub const NPX: &str = "npx buddy-pet@latest";

/// The button that puts a command into the clipboard.
pub const COPY: &str = "Copy the command";

/// The argument of the new app when an update starts it, and that of the old one if the new one did not run.
pub const UPDATED: &str = "--updated";
pub const NOT_UPDATED: &str = "--not-updated";

/// The version of a release. Buddy has no others, such as one with `-beta`.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Version(u64, u64, u64);

impl Version {
    /// That of the pet that runs.
    pub fn own() -> Self {
        env!("CARGO_PKG_VERSION")
            .parse()
            .expect("the package has a version of three numbers")
    }

    /// That of a `buddy`. `None` if it does not run, or is another program of that name.
    pub fn of_program(buddy: &Path, env: &[(OsString, OsString)]) -> Option<Self> {
        let mut command = Command::new(buddy);
        command.arg("--version").envs(env.iter().cloned());
        let finished = process::run(command, PATIENCE).ok()?;
        let said = String::from_utf8(finished.stdout).ok()?;
        said.trim().strip_prefix("buddy ")?.parse().ok()
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

impl FromStr for Version {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let number = |part: &str| {
            // A number may have a plus sign in Rust.
            let is_plain = part.bytes().all(|byte| byte.is_ascii_digit());
            part.parse().ok().filter(|_| is_plain).ok_or(())
        };
        let mut parts = text.split('.').map(number);
        let mut next = || parts.next().unwrap_or(Err(()));
        let version = Self(next()?, next()?, next()?);
        if parts.next().is_some() {
            return Err(());
        }
        Ok(version)
    }
}

/// The `buddy` that the pet runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub file: PathBuf,
    pub version: Version,
}

/// Whoever brought a program also updates it. A further way is one more entry in `WAYS`.
struct Way {
    /// What one of them has in its path.
    marks: &'static [&'static str],
    command: &'static str,
}

const WAYS: &[Way] = &[
    Way {
        marks: &["/.cargo/", r"\.cargo\"],
        command: "cargo install buddy-cli",
    },
    Way {
        marks: &["/homebrew/", "/.linuxbrew/", "/Cellar/"],
        command: "brew upgrade buddy",
    },
];

impl Program {
    /// Whether it lies where a download goes, as npx does it too. The pet may replace that one, but no link to one of
    /// somebody else.
    pub fn is_download(&self, home: Option<&Path>) -> bool {
        let is_link = |file: &Path| file.symlink_metadata().is_ok_and(|meta| meta.is_symlink());
        locate::download(home).is_some_and(|file| file == self.file) && !is_link(&self.file)
    }

    /// The command that updates it. `None` if nothing tells how it came here.
    fn command(&self, home: Option<&Path>) -> Option<&'static str> {
        if self.is_download(home) {
            return Some(NPX);
        }
        // Homebrew has a link in a folder that others use too.
        let target = self.file.canonicalize().unwrap_or_default();
        let names = [&self.file, &target].map(|file| file.to_string_lossy());
        let is_in = |mark: &&str| names.iter().any(|name| name.contains(mark));
        let way = WAYS.iter().find(|way| way.marks.iter().any(is_in))?;
        Some(way.command)
    }
}

/// What to tell the user. `U` is what can put a new version into the place of this one.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer<U> {
    /// Nothing to do, or nothing the pet can help with.
    Tell(String),
    /// Something is older than the newest release.
    Ask { text: String, offer: Offer<U> },
}

/// What the pet can do about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Offer<U> {
    /// Put the new version into the place of this one.
    Update(U),
    /// Put this command into the clipboard.
    Copy(&'static str),
}

impl<U> Offer<U> {
    /// The text of its button.
    pub fn title(&self) -> &'static str {
        match self {
            Self::Update(_) => "Update",
            Self::Copy(_) => COPY,
        }
    }
}

/// Compares what is here with the newest release. Without an `updater`, the pet cannot replace itself.
pub fn answer<U>(
    newest: Version,
    pet: Version,
    program: Option<&Program>,
    home: Option<&Path>,
    updater: Option<U>,
) -> Answer<U> {
    if pet < newest {
        let news = format!("Buddy {newest} is out. You have {pet}.");
        return match updater {
            Some(updater) => Answer::Ask {
                text: format!("{news}\n\nThe pet will be gone for a moment and then come back."),
                offer: Offer::Update(updater),
            },
            None => Answer::Ask {
                text: format!("{news}\n\nTo update, run this in a terminal:\n{NPX}"),
                offer: Offer::Copy(NPX),
            },
        };
    }
    older_program(newest, program, home)
        .unwrap_or_else(|| Answer::Tell(format!("You have the newest Buddy, {pet}")))
}

/// The pet may be new while the `buddy` it runs is not, as after an update of one that Homebrew brought.
pub fn older_program<U>(
    newest: Version,
    program: Option<&Program>,
    home: Option<&Path>,
) -> Option<Answer<U>> {
    let program = program.filter(|program| program.version < newest)?;
    let news = format!(
        "The pet is up to date, but the program buddy is still {}, and {newest} is out.",
        program.version
    );
    Some(match program.command(home) {
        Some(command) => Answer::Ask {
            text: format!("{news}\n\nTo update it, run this in a terminal:\n{command}"),
            offer: Offer::Copy(command),
        },
        None => Answer::Tell(format!(
            "{news} Update it the way you installed it: {}",
            program.file.display()
        )),
    })
}

/// Why an update did not come about. Everything is as before then.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    /// Something did not work here. Another way may.
    Broken(String),
    /// The new version does not fit this device, so no other way does.
    Unfit(String),
    /// What came is not what the release should hold.
    Refused(String),
}

impl From<String> for Failure {
    fn from(why: String) -> Self {
        Self::Broken(why)
    }
}

/// How far it is. The pet shows it, and the item in the menu, which takes no click meanwhile.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Step {
    #[default]
    Idle,
    Looking,
    /// A window with a question is open.
    Asking,
    Updating(Version),
    /// The app has just started as the new one.
    Updated(Version),
}

impl Step {
    /// The line beside the pet.
    pub fn line(self) -> Option<String> {
        match self {
            Self::Idle | Self::Asking => None,
            Self::Looking => Some("Looking for updates…".into()),
            Self::Updating(version) => Some(format!("Updating to {version}…")),
            Self::Updated(version) => Some(format!("Updated to {version}")),
        }
    }

    /// The text of the item, and whether it can be chosen.
    pub fn item(self) -> (String, bool) {
        match self {
            Self::Idle | Self::Updated(_) => ("Check for updates…".into(), true),
            Self::Asking => ("Check for updates…".into(), false),
            Self::Looking | Self::Updating(_) => (self.line().unwrap_or_default(), false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(text: &str) -> Version {
        text.parse().unwrap()
    }

    #[test]
    fn versions_compare_by_their_numbers_and_nothing_else_is_one() {
        assert!(version("0.10.0") > version("0.9.9"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert_eq!(version("0.6.0").to_string(), "0.6.0");
        for other in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "+1.2.3",
            "1.2.3-beta",
            " 1.2.3",
            "1..3",
        ] {
            assert_eq!(other.parse::<Version>(), Err(()), "{other:?}");
        }
        assert!(Version::own() > version("0.0.0"));
    }

    fn program(file: &str, text: &str) -> Program {
        Program {
            file: file.into(),
            version: version(text),
        }
    }

    /// The answer to the user with 0.7.0 as the newest release.
    fn told(pet: &str, buddy: Option<&Program>, can_update: bool) -> (String, Option<Offer<()>>) {
        let home = Some(Path::new("/home/pat"));
        match answer(
            version("0.7.0"),
            version(pet),
            buddy,
            home,
            can_update.then_some(()),
        ) {
            Answer::Tell(text) => (text, None),
            Answer::Ask { text, offer } => (text, Some(offer)),
        }
    }

    #[test]
    fn an_older_pet_updates_itself_or_gives_the_command() {
        let buddy = program("/opt/homebrew/bin/buddy", "0.6.0");
        let (text, offer) = told("0.6.0", Some(&buddy), true);
        assert!(text.starts_with("Buddy 0.7.0 is out. You have 0.6.0."));
        assert_eq!(offer, Some(Offer::Update(())));
        let (text, offer) = told("0.6.0", None, false);
        assert!(text.ends_with("\nnpx buddy-pet@latest"));
        assert_eq!(offer, Some(Offer::Copy(NPX)));
    }

    #[test]
    fn the_newest_pet_says_so_also_if_it_is_newer_than_any_release() {
        for pet in ["0.7.0", "0.8.0"] {
            for buddy in [None, Some(program("/x/buddy", "0.7.0"))] {
                let expected = format!("You have the newest Buddy, {pet}");
                assert_eq!(told(pet, buddy.as_ref(), true), (expected, None));
            }
        }
    }

    #[test]
    fn an_older_program_is_updated_by_whoever_installed_it() {
        for (file, command) in [
            ("/home/pat/.cargo/bin/buddy", "cargo install buddy-cli"),
            (
                r"C:\Users\pat\.cargo\bin\buddy.exe",
                "cargo install buddy-cli",
            ),
            ("/opt/homebrew/bin/buddy", "brew upgrade buddy"),
            (
                "/usr/local/Cellar/buddy/0.6.0/bin/buddy",
                "brew upgrade buddy",
            ),
            ("/home/linuxbrew/.linuxbrew/bin/buddy", "brew upgrade buddy"),
        ] {
            let (text, offer) = told("0.7.0", Some(&program(file, "0.6.0")), true);
            assert_eq!(offer, Some(Offer::Copy(command)), "{file}");
            assert!(text.contains("the program buddy is still 0.6.0") && text.ends_with(command));
        }
        let (text, offer) = told("0.7.0", Some(&program("/opt/tools/buddy", "0.6.0")), true);
        assert!(offer.is_none() && text.ends_with("the way you installed it: /opt/tools/buddy"));
    }

    #[cfg(unix)]
    #[test]
    fn only_a_download_itself_is_one_and_not_a_link_to_another() {
        let dir = tempfile::tempdir().unwrap();
        let home = Some(dir.path());
        let file = dir.path().join(".local/bin/buddy");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let cellar = dir.path().join("Cellar/buddy");
        std::fs::create_dir_all(cellar.parent().unwrap()).unwrap();
        std::fs::write(&cellar, "").unwrap();
        let here = program(file.to_str().unwrap(), "0.6.0");

        std::os::unix::fs::symlink(&cellar, &file).unwrap();
        assert!(!here.is_download(home));
        assert_eq!(here.command(home), Some("brew upgrade buddy"));
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, "").unwrap();
        assert!(here.is_download(home) && !here.is_download(None));
        assert_eq!(here.command(home), Some(NPX));
        assert!(!program("/usr/bin/buddy", "0.6.0").is_download(home));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_tells_its_version_unless_it_is_another_one() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("buddy");
        let ask = |said: &str| {
            std::fs::write(&file, format!("#!/bin/sh\necho '{said}'\n")).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
            Version::of_program(&file, &[])
        };
        assert_eq!(ask("buddy 0.6.0"), Some(version("0.6.0")));
        assert_eq!(ask("Buddy Linux 7"), None);
        assert_eq!(Version::of_program(Path::new("/no/such/buddy"), &[]), None);
    }

    #[test]
    fn the_item_takes_no_second_click_while_one_is_answered() {
        let new = version("0.7.0");
        let shown = |step: Step| (step.line(), step.item());
        let idle = ("Check for updates…".to_string(), true);
        assert_eq!(shown(Step::Idle), (None, idle.clone()));
        assert_eq!(shown(Step::Asking), (None, (idle.0.clone(), false)));
        for (step, text) in [
            (Step::Looking, "Looking for updates…"),
            (Step::Updating(new), "Updating to 0.7.0…"),
        ] {
            assert_eq!(shown(step), (Some(text.into()), (text.into(), false)));
        }
        assert_eq!(
            shown(Step::Updated(new)),
            (Some("Updated to 0.7.0".into()), idle)
        );
    }
}
