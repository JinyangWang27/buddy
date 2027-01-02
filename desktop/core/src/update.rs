//! `Check for updates…` in the menu: which release is the newest, whether the pet, the `buddy` it runs and the mod in Claude
//! Code can be updated, and how. Nothing here asks anything before the user clicks.
//!
//! [`release`] asks GitHub. [`replace`] puts a new app into the place of the one that runs, where [`signature`] can tell
//! that both are from the same hands. That is only so for the signed app on a Mac. Everywhere else, the user gets a
//! command. [`rest`] has cargo, Homebrew and Claude Code update what is theirs. If the pet itself is updated by the same
//! click, the new one does that, and [`left`] tells it so.

use std::ffi::OsString;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::locate;
use crate::process::{self, Finished};

pub mod left;
pub mod release;
#[cfg(unix)]
pub mod replace;
pub mod rest;
#[cfg(unix)]
pub mod restart;
pub mod signature;

/// How long `buddy --version` may take. The first start of a new program can be slow, because macOS looks at it.
const PATIENCE: Duration = Duration::from_secs(30);

/// Updates the pet, and the `buddy` that it brought.
pub const NPX: &str = "npx buddy-pet@latest";

/// The button that puts a command into the clipboard.
pub const COPY: &str = "Copy the command";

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
    /// `None` if it did not say it. Then nothing is claimed about it, and nothing is done to it.
    pub version: Option<Version>,
}

/// Whoever brought a program also updates it. A further way is one more entry in `WAYS`.
struct Way {
    /// Its name, for the user.
    name: &'static str,
    /// What one of them has in its path.
    marks: &'static [&'static str],
    /// What the user can type.
    command: &'static str,
    /// Whether the pet may have it done: only if this way then renews the very file that the pet runs.
    renews: fn(&Program, Option<&Path>) -> bool,
    /// The program that does it, its arguments, in which `NEWEST` stands for the version and `ROOT` for the folder of
    /// cargo, and its variables.
    tool: &'static str,
    args: &'static [&'static str],
    env: &'static [(&'static str, &'static str)],
    /// Starts that one, and decides whether it ends with the pet.
    run: fn(Command, Duration) -> io::Result<Finished>,
    /// What to know before, if anything.
    takes: &'static str,
    /// Why there can be no new version although it has worked.
    stays: &'static str,
}

const NEWEST: &str = "NEWEST";
const ROOT: &str = "ROOT";

const WAYS: &[Way] = &[
    Way {
        name: "cargo",
        marks: &["/.cargo/", r"\.cargo\"],
        command: "cargo install buddy-cli",
        renews: Program::is_from_cargo,
        tool: "cargo",
        // The folder is named, because the variables and the settings of cargo can name another one.
        args: &[
            "install",
            "buddy-cli",
            "--version",
            NEWEST,
            "--locked",
            "--root",
            ROOT,
        ],
        env: &[("CARGO_TERM_COLOR", "never")],
        // It has changed nothing until it has compiled all of it, which nobody waits for once the pet is gone.
        run: process::run,
        takes: " from crates.io, which takes some minutes",
        stays: "Maybe something else has put an older file in the place of the one that cargo installed",
    },
    Way {
        name: "Homebrew",
        marks: &["/homebrew/", "/.linuxbrew/", "/Cellar/"],
        command: "brew upgrade buddy",
        renews: Program::is_from_homebrew,
        tool: "brew",
        args: &["upgrade", "buddy"],
        // Otherwise, it looks for new versions only once a day, and would not see a release of today.
        env: &[("HOMEBREW_AUTO_UPDATE_SECS", "1")],
        // Between the old version and the new one, there is none.
        run: process::run_apart,
        takes: "",
        stays: "Homebrew gets a new version some time after its release",
    },
];

fn is_link(file: &Path) -> bool {
    file.symlink_metadata().is_ok_and(|meta| meta.is_symlink())
}

/// Where a file lies, which may itself be a link, without links on the way to it.
fn place(file: &Path) -> Option<PathBuf> {
    Some(file.parent()?.canonicalize().ok()?.join(file.file_name()?))
}

/// The file, and if it is a link, each that it leads to, one after the other.
fn links(file: &Path) -> impl Iterator<Item = PathBuf> {
    let next = |file: &PathBuf| Some(file.parent()?.join(file.read_link().ok()?));
    // Nobody has more, unless they go round in a circle.
    std::iter::successors(Some(file.to_path_buf()), next).take(40)
}

impl Program {
    pub fn is_older(&self, newest: Version) -> bool {
        self.version.is_some_and(|version| version < newest)
    }

    /// Whether it lies where a download goes, as npx does it too. The pet may replace that one, but no link to one of
    /// somebody else.
    pub fn is_download(&self, home: Option<&Path>) -> bool {
        locate::download(home).is_some_and(|file| file == self.file) && !is_link(&self.file)
    }

    /// Whether it is the one that cargo installs for this user, or a link to it. One that is itself a link leads to a build
    /// of the user's own.
    fn is_from_cargo(&self, home: Option<&Path>) -> bool {
        self.cargo_root(home).is_some()
    }

    /// The folder that cargo has to install into to renew this one, which has it in its `bin`.
    fn cargo_root(&self, home: Option<&Path>) -> Option<PathBuf> {
        let own = locate::from_cargo(home).filter(|own| !is_link(own))?;
        let is_own = own.canonicalize().ok()? == self.file.canonicalize().ok()?;
        let root = own.parent()?.parent()?;
        is_own.then(|| root.into())
    }

    /// Whether it leads through a link that Homebrew sets anew with each version, in its `bin` or its `opt`. The folder of
    /// one version goes with the next, so whoever named that in the settings, or in a link of their own, keeps it.
    fn is_from_homebrew(&self, _: Option<&Path>) -> bool {
        let Ok(target) = self.file.canonicalize() else {
            return false;
        };
        let kegs = target.ancestors().find(|one| one.ends_with("Cellar/buddy"));
        let Some(prefix) = kegs.and_then(|kegs| kegs.parent()?.parent()) else {
            return false;
        };
        let [bin, opt] = ["bin/buddy", "opt/buddy"].map(|link| place(&prefix.join(link)));
        links(&self.file).any(|file| {
            let keg = file.parent().and_then(Path::parent);
            let is_at =
                |one: Option<PathBuf>, link: &Option<PathBuf>| one.is_some() && one == *link;
            is_at(place(&file), &bin) || is_at(keg.and_then(place), &opt)
        })
    }

    /// Who brought it. `None` for a download, and if nothing tells.
    fn way(&self, home: Option<&Path>) -> Option<&'static Way> {
        if self.is_download(home) {
            return None;
        }
        // Homebrew has a link in a folder that others use too.
        let target = self.file.canonicalize().unwrap_or_default();
        let names = [&self.file, &target].map(|file| file.to_string_lossy());
        let is_in = |mark: &&str| names.iter().any(|name| name.contains(mark));
        WAYS.iter().find(|way| way.marks.iter().any(is_in))
    }

    /// How the user can update it.
    fn how(&self, home: Option<&Path>) -> String {
        match self.command(home) {
            Some(command) => format!("To update it, run this in a terminal:\n{command}"),
            None => format!(
                "Update it the way you installed it: {}",
                self.file.display()
            ),
        }
    }

    /// The same for one that the pet leaves alone.
    fn stays(&self, version: Version, home: Option<&Path>) -> String {
        let how = self.how(home);
        format!("The program buddy stays {version}. {how}")
    }

    /// The command that updates it. `None` if nothing tells how it came here.
    fn command(&self, home: Option<&Path>) -> Option<String> {
        if self.is_download(home) {
            return Some(NPX.into());
        }
        let command = self.way(home)?.command;
        // In a shell too, cargo can be set to install into another folder.
        Some(match self.cargo_root(home) {
            Some(root) if cfg!(windows) => format!("{command} --root \"{}\"", root.display()),
            Some(_) => format!("{command} --root ~/.cargo"),
            None => command.into(),
        })
    }

    /// The way by which the pet can have it updated. On Windows there is none: a program that runs cannot be replaced, and
    /// the pet runs this one all the time.
    fn own_way(&self, home: Option<&Path>) -> Option<&'static Way> {
        let way = self.way(home).filter(|_| cfg!(not(windows)))?;
        (way.renews)(self, home).then_some(way)
    }
}

/// What a click can update beside the pet, each by who brought it. The new pet reads these names in the file of an older
/// one, so they have to stay as they are.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    /// The `buddy` that the pet runs.
    Program,
    /// The plugin in Claude Code.
    Mod,
}

impl Part {
    /// In the order in which they are updated.
    const ALL: [Self; 2] = [Self::Program, Self::Mod];

    fn name(self) -> &'static str {
        match self {
            Self::Program => "the program buddy",
            Self::Mod => "the mod in Claude Code",
        }
    }
}

/// What is on this device.
pub struct Here<'a> {
    pub pet: Version,
    pub program: Option<&'a Program>,
    /// Whether the mod is installed. Nothing tells whether it is the newest: its version is that of a commit.
    pub has_mod: bool,
    pub home: Option<&'a Path>,
}

impl Here<'_> {
    fn older_program(&self, newest: Version) -> Option<(&Program, Version)> {
        let program = self.program.filter(|program| program.is_older(newest))?;
        Some((program, program.version?))
    }

    /// Whether the newest release has something for this device.
    pub fn is_older(&self, newest: Version) -> bool {
        self.pet < newest || self.older_program(newest).is_some()
    }

    /// What can be updated beside the pet, apart from what comes with it.
    pub fn parts(&self, newest: Version) -> Vec<Part> {
        let program = self.older_program(newest);
        let has_way = program.is_some_and(|(program, _)| program.own_way(self.home).is_some());
        let can = |part: &Part| match part {
            Part::Program => has_way,
            Part::Mod => self.has_mod,
        };
        Part::ALL.into_iter().filter(can).collect()
    }

    /// These parts as lines of a list, each with who updates it.
    fn list(&self, parts: &[Part]) -> Vec<String> {
        let way = self.program.and_then(|program| program.own_way(self.home));
        let line = |part: &Part| match (part, way) {
            (Part::Program, Some(way)) => {
                format!("• {}, with {}{}", part.name(), way.name, way.takes)
            }
            _ => format!("• {}", part.name()),
        };
        parts.iter().map(line).collect()
    }
}

/// What to tell the user. `U` is what can put a new version into the place of this one.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer<U> {
    /// Nothing to do, or nothing the pet can help with.
    Tell(String),
    /// Something that the user has to do now, and would miss in a line that goes by itself.
    Note(String),
    /// Something can be updated.
    Ask { text: String, offer: Offer<U> },
}

/// What the pet can do about it.
#[derive(Clone, Debug, PartialEq)]
pub enum Offer<U> {
    /// Put the new version into the place of this one. That then has the rest updated.
    Update(U, Vec<Part>),
    /// Have these updated. The pet stays.
    Rest(Vec<Part>),
    /// Put this command into the clipboard.
    Copy(String),
}

impl<U> Offer<U> {
    /// The text of its button.
    pub fn title(&self) -> &'static str {
        match self {
            Self::Rest(parts) if parts[..] == [Part::Mod] => "Update the mod",
            Self::Update(..) | Self::Rest(_) => "Update",
            Self::Copy(_) => COPY,
        }
    }
}

/// Compares what is here with the newest release. Without an `updater`, the pet cannot replace itself.
pub fn answer<U>(newest: Version, here: &Here, updater: Option<U>) -> Answer<U> {
    let pet = here.pet;
    if pet >= newest {
        return rest(newest, here)
            .unwrap_or_else(|| Answer::Tell(format!("You have the newest Buddy, {pet}")));
    }
    let news = format!("Buddy {newest} is out. You have {pet}.");
    let parts = here.parts(newest);
    let Some(updater) = updater else {
        let later = later(&parts);
        return Answer::Ask {
            text: format!("{news}\n\nTo update, run this in a terminal:\n{NPX}{later}"),
            offer: Offer::Copy(NPX.into()),
        };
    };
    let program = here.older_program(newest);
    let is_download = program.is_some_and(|(program, _)| program.is_download(here.home));
    let mut lines = here.list(&parts);
    if is_download {
        lines.insert(0, format!("• {}", Part::Program.name()));
    }
    let mut text = if lines.is_empty() {
        format!("{news}\n\nThe pet will be gone for a moment and then come back.")
    } else {
        let pet = "• the pet, which will be gone for a moment and then come back";
        format!("{news}\n\nThis updates:\n{pet}\n{}", lines.join("\n"))
    };
    let has_way = is_download || parts.contains(&Part::Program);
    if let Some((program, version)) = program.filter(|_| !has_way) {
        text += &format!("\n\n{}", program.stays(version, here.home));
    }
    Answer::Ask {
        text,
        offer: Offer::Update(updater, parts),
    }
}

/// What can be updated while the pet is the newest. `None` if that is nothing.
pub fn rest<U>(newest: Version, here: &Here) -> Option<Answer<U>> {
    let parts = here.parts(newest);
    let list = format!("This updates:\n{}", here.list(&parts).join("\n"));
    let Some((program, version)) = here.older_program(newest) else {
        let text = format!(
            "You have the newest Buddy, {}.\n\nNothing tells whether the mod in Claude Code is the newest too. Updating it does no harm.",
            here.pet
        );
        return (!parts.is_empty()).then_some(Answer::Ask {
            text,
            offer: Offer::Rest(parts),
        });
    };
    let news = format!(
        "The pet is up to date, but the program buddy is still {version}, and {newest} is out."
    );
    let how = program.how(here.home);
    Some(if parts.contains(&Part::Program) {
        Answer::Ask {
            text: format!("{news}\n\n{list}"),
            offer: Offer::Rest(parts),
        }
    } else if !parts.is_empty() {
        // Whoever keeps a build of their own would otherwise never come to the mod.
        let stays = program.stays(version, here.home);
        Answer::Ask {
            text: format!("{news}\n\n{list}\n\n{stays}"),
            offer: Offer::Rest(parts),
        }
    } else if let Some(command) = program.command(here.home) {
        Answer::Ask {
            text: format!("{news}\n\n{how}"),
            offer: Offer::Copy(command),
        }
    } else {
        Answer::Tell(format!("{news} {how}"))
    })
}

/// What the new pet does once it runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Next<U> {
    /// The user has agreed to it with the click that brought this pet.
    Update(Vec<Part>),
    Show(Answer<U>),
    Nothing,
}

/// Goes on with an update. `agreed` is what the old pet has left. One that did not know how has left nothing, and then the
/// new one asks. Only then does it have to know whether the mod is there.
pub fn next<U>(
    own: Version,
    program: Option<&Program>,
    home: Option<&Path>,
    agreed: Option<&[Part]>,
    has_mod: impl FnOnce() -> bool,
) -> Next<U> {
    let here = Here {
        pet: own,
        program,
        has_mod: agreed.map_or_else(has_mod, |agreed| agreed.contains(&Part::Mod)),
        home,
    };
    // A program that does not say its version, or that the pet can no longer have updated, is told and not passed over.
    let is_done = |part: &Part| {
        let version = program.and_then(|program| program.version);
        *part == Part::Program && version.is_some_and(|version| version >= own)
    };
    let agreed = agreed.unwrap_or_default().iter().copied();
    let parts: Vec<_> = agreed.filter(|part| !is_done(part)).collect();
    if !parts.is_empty() {
        return Next::Update(parts);
    }
    rest(own, &here).map_or(Next::Nothing, Next::Show)
}

/// What another click can do once the user has run a command.
fn later(parts: &[Part]) -> String {
    let names: Vec<_> = parts.iter().map(|part| part.name()).collect();
    if names.is_empty() {
        return String::new();
    }
    format!("\n\nThen check again, to update {}.", names.join(" and "))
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
    /// Something beside the pet is updated, while that can be used as always.
    Rest(Part),
}

impl Step {
    /// The line beside the pet.
    pub fn line(self) -> Option<String> {
        match self {
            Self::Idle | Self::Asking => None,
            Self::Looking => Some("Looking for updates…".into()),
            Self::Updating(version) => Some(format!("Updating to {version}…")),
            Self::Updated(version) => Some(format!("Updated to {version}")),
            Self::Rest(part) => Some(format!("Updating {}…", part.name())),
        }
    }

    /// The text of the item, and whether it can be chosen.
    pub fn item(self) -> (String, bool) {
        match self {
            Self::Idle | Self::Updated(_) => ("Check for updates…".into(), true),
            Self::Asking => ("Check for updates…".into(), false),
            Self::Looking | Self::Updating(_) | Self::Rest(_) => {
                (self.line().unwrap_or_default(), false)
            }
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

    fn program(file: impl Into<PathBuf>, text: &str) -> Program {
        Program {
            file: file.into(),
            version: Some(version(text)),
        }
    }

    /// The answer to the user with 0.7.0 as the newest release.
    fn told(
        pet: &str,
        program: Option<&Program>,
        has_mod: bool,
        home: &Path,
        can_update: bool,
    ) -> (String, Option<Offer<()>>) {
        let here = Here {
            pet: version(pet),
            program,
            has_mod,
            home: Some(home),
        };
        match answer(version("0.7.0"), &here, can_update.then_some(())) {
            Answer::Tell(text) | Answer::Note(text) => (text, None),
            Answer::Ask { text, offer } => (text, Some(offer)),
        }
    }

    const NO_HOME: &str = "/no/such/home";

    #[test]
    fn an_older_pet_updates_itself_or_gives_the_command() {
        let home = Path::new(NO_HOME);
        let (text, offer) = told("0.6.0", None, false, home, true);
        assert_eq!(
            text,
            "Buddy 0.7.0 is out. You have 0.6.0.\n\nThe pet will be gone for a moment and then come back."
        );
        assert_eq!(offer, Some(Offer::Update((), vec![])));
        let (text, offer) = told("0.6.0", None, false, home, false);
        assert!(text.ends_with("\nnpx buddy-pet@latest"));
        assert_eq!(offer, Some(Offer::Copy(NPX.into())));
        // With the mod there is something left for the next click.
        let (text, _) = told("0.6.0", None, true, home, false);
        assert!(text.ends_with(
            "\nnpx buddy-pet@latest\n\nThen check again, to update the mod in Claude Code."
        ));
    }

    #[test]
    fn the_newest_pet_says_so_also_if_it_is_newer_than_any_release() {
        let home = Path::new(NO_HOME);
        for pet in ["0.7.0", "0.8.0"] {
            for buddy in [None, Some(program("/x/buddy", "0.7.0"))] {
                let newest = format!("You have the newest Buddy, {pet}");
                let (text, offer) = told(pet, buddy.as_ref(), false, home, true);
                assert_eq!((&text, offer), (&newest, None));
                // Nobody knows whether the mod is old, so nothing says that it is.
                let (text, offer) = told(pet, buddy.as_ref(), true, home, true);
                assert_eq!(
                    text,
                    format!(
                        "{newest}.\n\nNothing tells whether the mod in Claude Code is the newest too. Updating it does no harm."
                    )
                );
                let offer = offer.unwrap();
                assert_eq!(offer, Offer::Rest(vec![Part::Mod]));
                assert_eq!(offer.title(), "Update the mod");
            }
        }
    }

    #[test]
    fn whoever_installed_a_program_is_known_by_its_path() {
        for (file, command) in [
            (
                "/home/pat/.cargo/bin/buddy",
                Some("cargo install buddy-cli"),
            ),
            (
                r"C:\Users\pat\.cargo\bin\buddy.exe",
                Some("cargo install buddy-cli"),
            ),
            ("/x/homebrew/bin/buddy", Some("brew upgrade buddy")),
            (
                "/x/Cellar/buddy/0.6.0/bin/buddy",
                Some("brew upgrade buddy"),
            ),
            ("/x/.linuxbrew/bin/buddy", Some("brew upgrade buddy")),
            ("/x/tools/buddy", None),
        ] {
            let buddy = program(file, "0.6.0");
            let found = buddy.command(Some(Path::new("/home/pat")));
            assert_eq!(found.as_deref(), command);
        }
    }

    #[test]
    fn an_older_program_that_the_pet_cannot_have_updated_is_told() {
        let home = Path::new(NO_HOME);
        // It is not the one that cargo would renew.
        let buddy = program("/x/.cargo/git/buddy", "0.6.0");
        let (text, offer) = told("0.7.0", Some(&buddy), false, home, true);
        let news = "The pet is up to date, but the program buddy is still 0.6.0, and 0.7.0 is out.";
        let how = "To update it, run this in a terminal:\ncargo install buddy-cli";
        assert_eq!(text, format!("{news}\n\n{how}"));
        let copy = Some(Offer::Copy("cargo install buddy-cli".into()));
        assert_eq!(offer, copy);
        // With the mod, there is something that the pet can do.
        let only_mod = Some(Offer::Rest(vec![Part::Mod]));
        let list = "This updates:\n• the mod in Claude Code";
        let stays = format!("The program buddy stays 0.6.0. {how}");
        let (text, offer) = told("0.7.0", Some(&buddy), true, home, true);
        assert_eq!(text, format!("{news}\n\n{list}\n\n{stays}"));
        assert_eq!(offer, only_mod);
        // While the pet updates itself, it says so too.
        for (has_mod, parts) in [(false, vec![]), (true, vec![Part::Mod])] {
            let (text, offer) = told("0.6.0", Some(&buddy), has_mod, home, true);
            assert!(text.ends_with(&format!("\n\n{stays}")), "{text}");
            assert_eq!(text.contains("\n• the mod in Claude Code\n"), has_mod);
            assert_eq!(offer, Some(Offer::Update((), parts)));
        }

        let buddy = program("/x/tools/buddy", "0.6.0");
        let how = "Update it the way you installed it: /x/tools/buddy";
        let (text, offer) = told("0.7.0", Some(&buddy), false, home, true);
        assert_eq!((text, offer), (format!("{news} {how}"), None));
        let (text, offer) = told("0.7.0", Some(&buddy), true, home, true);
        assert_eq!(
            text,
            format!("{news}\n\n{list}\n\nThe program buddy stays 0.6.0. {how}")
        );
        assert_eq!(offer, only_mod);
    }

    #[cfg(unix)]
    fn touch(file: &Path) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn one_click_names_all_that_it_updates() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let ask = |pet: &str, buddy: &Program, has_mod| told(pet, Some(buddy), has_mod, home, true);
        let from_cargo = program(home.join(".cargo/bin/buddy"), "0.6.0");
        touch(&from_cargo.file);

        let (text, offer) = ask("0.6.0", &from_cargo, true);
        assert_eq!(
            text,
            "Buddy 0.7.0 is out. You have 0.6.0.\n\nThis updates:\n\
             • the pet, which will be gone for a moment and then come back\n\
             • the program buddy, with cargo from crates.io, which takes some minutes\n\
             • the mod in Claude Code"
        );
        let both = vec![Part::Program, Part::Mod];
        assert_eq!(offer, Some(Offer::Update((), both.clone())));
        let (text, offer) = ask("0.7.0", &from_cargo, true);
        assert_eq!(
            text,
            "The pet is up to date, but the program buddy is still 0.6.0, and 0.7.0 is out.\n\n\
             This updates:\n\
             • the program buddy, with cargo from crates.io, which takes some minutes\n\
             • the mod in Claude Code"
        );
        let offer = offer.unwrap();
        assert_eq!((offer.title(), &offer), ("Update", &Offer::Rest(both)));
        let (_, offer) = ask("0.7.0", &from_cargo, false);
        assert_eq!(offer, Some(Offer::Rest(vec![Part::Program])));

        // The download changes with the app, and nothing is left of it for the new one.
        let download = program(home.join(".local/bin/buddy"), "0.6.0");
        touch(&download.file);
        let (text, offer) = ask("0.6.0", &download, false);
        assert!(text.ends_with("and then come back\n• the program buddy"));
        assert_eq!(offer, Some(Offer::Update((), vec![])));
        let (_, offer) = ask("0.7.0", &download, false);
        assert_eq!(offer, Some(Offer::Copy(NPX.into())));
        let (text, offer) = ask("0.7.0", &download, true);
        assert!(
            text.ends_with(
                "stays 0.6.0. To update it, run this in a terminal:\nnpx buddy-pet@latest"
            )
        );
        assert_eq!(offer, Some(Offer::Rest(vec![Part::Mod])));

        // A build of the user's own in the place of the one of cargo.
        let build = home.join("target/buddy");
        touch(&build);
        std::fs::remove_file(&from_cargo.file).unwrap();
        std::os::unix::fs::symlink(&build, &from_cargo.file).unwrap();
        let (text, offer) = ask("0.7.0", &from_cargo, true);
        assert!(
            text.contains("\n\nThe program buddy stays 0.6.0. "),
            "{text}"
        );
        assert_eq!(offer, Some(Offer::Rest(vec![Part::Mod])));
    }

    #[cfg(unix)]
    #[test]
    fn the_new_pet_does_what_was_agreed_and_asks_only_if_nobody_did() {
        let dir = tempfile::tempdir().unwrap();
        let home = Some(dir.path());
        let own = version("0.7.0");
        let old = program(dir.path().join(".cargo/bin/buddy"), "0.6.0");
        touch(&old.file);
        let new = Program {
            version: Some(own),
            ..old.clone()
        };
        let next = |program: &Program, agreed: Option<&[Part]>, has_mod: bool| {
            super::next::<()>(own, Some(program), home, agreed, || has_mod)
        };
        let all = &Part::ALL[..];
        assert_eq!(next(&old, Some(all), false), Next::Update(all.into()));
        let only_mod = Next::Update(vec![Part::Mod]);
        assert_eq!(next(&old, Some(&[Part::Mod]), false), only_mod);
        // The user has updated it meanwhile.
        assert_eq!(next(&new, Some(all), false), only_mod);
        assert_eq!(next(&new, Some(&[Part::Program]), true), Next::Nothing);
        // Nothing more was agreed to, so the mod is no news.
        assert_eq!(next(&new, Some(&[]), true), Next::Nothing);
        let offered = |next| match next {
            Next::Show(Answer::Ask { offer, .. }) => offer,
            other => panic!("{other:?}"),
        };
        let only_program = Offer::Rest(vec![Part::Program]);
        assert_eq!(offered(next(&old, Some(&[]), true)), only_program);
        assert_eq!(offered(next(&old, None, true)), Offer::Rest(all.into()));
        assert_eq!(offered(next(&old, None, false)), only_program);
        assert_eq!(next(&new, None, false), Next::Nothing);

        // What cannot be done any more is not passed over, so that the user hears why.
        let silent = Program {
            version: None,
            ..old.clone()
        };
        std::fs::remove_file(&old.file).unwrap();
        for program in [Some(&silent), Some(&old), None] {
            let next = super::next::<()>(own, program, home, Some(all), || false);
            assert_eq!(next, Next::Update(all.into()));
        }
        // Without an agreement, nothing is claimed about it.
        assert_eq!(next(&silent, None, false), Next::Nothing);
        // An older pet has asked for nothing, and the program is not one of cargo now.
        let Next::Show(Answer::Ask { text, offer }) = next(&old, None, true) else {
            panic!("the mod is not offered");
        };
        assert!(text.ends_with("run this in a terminal:\ncargo install buddy-cli"));
        assert_eq!(offer, Offer::Rest(vec![Part::Mod]));
    }

    #[cfg(unix)]
    #[test]
    fn the_pet_has_only_that_updated_which_is_then_renewed() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let way = |file: &Path| {
            let way = program(file, "0.6.0").own_way(Some(&home));
            way.map(|way| way.name)
        };
        let own = home.join(".cargo/bin/buddy");
        touch(&own);
        assert_eq!(way(&own), Some("cargo"));
        // In a terminal, cargo has to be told the folder too.
        let by_hand = program(&own, "0.6.0").command(Some(&home));
        let expected = "cargo install buddy-cli --root ~/.cargo";
        assert_eq!(by_hand.as_deref(), Some(expected));
        let link = dir.path().join("bin/buddy");
        std::fs::create_dir(link.parent().unwrap()).unwrap();
        symlink(&own, &link).unwrap();
        assert_eq!(way(&link), Some("cargo"));
        // That of somebody else, and a build of the user's own in the place of the one of cargo.
        let other = dir.path().join("other/.cargo/bin/buddy");
        touch(&other);
        assert_eq!(way(&other), None);
        std::fs::remove_file(&own).unwrap();
        symlink(&other, &own).unwrap();
        assert_eq!(way(&own), None);

        let keg = dir.path().join("homebrew/Cellar/buddy/0.6.0/bin/buddy");
        touch(&keg);
        let linked = dir.path().join("homebrew/bin/buddy");
        std::fs::create_dir(linked.parent().unwrap()).unwrap();
        symlink(&keg, &linked).unwrap();
        assert_eq!(way(&linked), Some("Homebrew"));
        // The next version has another folder, and the settings would name one that is gone.
        assert_eq!(way(&keg), None);
        // A link of the user's own, to a link of Homebrew or to the folder of one version, which the next one removes.
        let opt = dir.path().join("homebrew/opt/buddy");
        std::fs::create_dir_all(opt.parent().unwrap()).unwrap();
        symlink("../Cellar/buddy/0.6.0", &opt).unwrap();
        let in_opt = opt.join("bin/buddy");
        assert_eq!(way(&in_opt), Some("Homebrew"));
        for (name, to, expected) in [
            ("to-bin", &linked, Some("Homebrew")),
            ("to-opt", &in_opt, Some("Homebrew")),
            ("to-keg", &keg, None),
        ] {
            let own = dir.path().join(name);
            symlink(to, &own).unwrap();
            assert_eq!(way(&own), expected, "{name}");
        }
        let own = dir.path().join("bin-of-keg");
        symlink(keg.parent().unwrap(), &own).unwrap();
        assert_eq!(way(&own.join("buddy")), None);
        // Something else in a folder with that name.
        let copied = dir.path().join("homebrew/tools/buddy");
        touch(&copied);
        assert_eq!(way(&copied), None);
    }

    #[cfg(unix)]
    #[test]
    fn only_a_download_itself_is_one_and_not_a_link_to_another() {
        let dir = tempfile::tempdir().unwrap();
        let home = Some(dir.path());
        let file = dir.path().join(".local/bin/buddy");
        let cellar = dir.path().join("Cellar/buddy");
        touch(&cellar);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let here = program(&file, "0.6.0");

        std::os::unix::fs::symlink(&cellar, &file).unwrap();
        assert!(!here.is_download(home));
        assert_eq!(here.command(home).as_deref(), Some("brew upgrade buddy"));
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, "").unwrap();
        assert!(here.is_download(home) && !here.is_download(None));
        assert_eq!(here.command(home).as_deref(), Some(NPX));
        assert!(!program("/usr/bin/buddy", "0.6.0").is_download(home));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_tells_its_version_unless_it_is_another_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("buddy");
        let ask = |said: &str| {
            process::write_script(&file, &format!("#!/bin/sh\necho '{said}'\n"));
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
            (Step::Rest(Part::Program), "Updating the program buddy…"),
            (Step::Rest(Part::Mod), "Updating the mod in Claude Code…"),
        ] {
            assert_eq!(shown(step), (Some(text.into()), (text.into(), false)));
        }
        assert_eq!(
            shown(Step::Updated(new)),
            (Some("Updated to 0.7.0".into()), idle)
        );
    }
}
