//! Whether a new app is from the same hands as the one that runs, as macOS tells it.
//!
//! Each signed app has a "designated requirement", by which macOS knows a later version of it: for a Developer ID, the
//! same identifier and the same team, also once the certificate is a new one. The new app has to fulfil that of the app
//! that runs. So nothing here names the owner, and an app that is signed for one Mac only, whose requirement is that very
//! build, can never take another for a version of itself.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::{Failure, Version};
use crate::process::{self, Finished};
use crate::text;

/// The first look at a new app takes macOS some time.
const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    requirement: String,
    /// Whether Apple has notarized it. Then a new one has to be, too.
    is_notarized: bool,
}

impl Signature {
    /// That of an app that is there. `None` if no other app could fulfil it, or if macOS does not tell.
    pub fn of(app: &Path) -> Option<Self> {
        let mut command = Command::new("/usr/bin/codesign");
        command.args(["--display", "-r-"]).arg(app);
        let finished = ask(command).ok()?;
        if finished.code != Some(0) {
            return None;
        }
        Some(Self {
            requirement: requirement(&String::from_utf8_lossy(&finished.stdout))?,
            is_notarized: is_notarized(app).ok()?,
        })
    }

    /// Whether the new app is one of the same hands, unchanged since, of this very version, and one for this macOS. An
    /// old app has a good signature as well, and could be passed off as a new one.
    pub fn check(&self, new: &Path, version: Version) -> Result<(), Failure> {
        let mut verify = Command::new("/usr/bin/codesign");
        verify.args(["--verify", "--strict", "--all-architectures"]);
        verify.arg(format!("-R={}", self.requirement)).arg(new);
        let finished = ask(verify)?;
        if finished.code != Some(0) {
            let why = String::from_utf8_lossy(&finished.stderr);
            // The first line begins with the place of the app, which tells the user nothing.
            let why = why.lines().next().unwrap_or_default();
            let why = why.rsplit_once(": ").map_or(why, |(_, why)| why);
            let why = text::clean(why, text::LONGEST_LINE);
            return Err(Failure::Refused(format!(
                "The signature of the new app is not that of this one: {why}"
            )));
        }
        if self.is_notarized && !is_notarized(new)? {
            return Err(Failure::Refused(
                "Apple has not notarized the new app".into(),
            ));
        }
        if value(new, "CFBundleShortVersionString")?.parse() != Ok(version) {
            return Err(Failure::Refused("The new app is another version".into()));
        }
        let needed = value(new, "LSMinimumSystemVersion")?;
        let mut here = Command::new("/usr/bin/sw_vers");
        here.arg("-productVersion");
        let here = said(&ask(here)?);
        if is_older(&here, &needed) {
            return Err(Failure::Unfit(format!(
                "Buddy {version} needs macOS {needed} or later, and this is {here}"
            )));
        }
        Ok(())
    }
}

/// Runs a tool of macOS. One that did not come to an end says nothing about an app.
fn ask(command: Command) -> Result<Finished, Failure> {
    let name = command.get_program().display().to_string();
    match process::run(command, PATIENCE) {
        Ok(finished) if finished.code.is_some() => Ok(finished),
        Ok(_) => Err(Failure::Broken(format!("{name} was ended"))),
        Err(e) => Err(Failure::Broken(format!("{name} did not work: {e}"))),
    }
}

/// A value of the `Info.plist` of an app. Empty if there is none.
fn value(app: &Path, name: &str) -> Result<String, Failure> {
    let mut read = Command::new("/usr/libexec/PlistBuddy");
    read.args(["-c", &format!("Print :{name}")]);
    read.arg(app.join("Contents/Info.plist"));
    // What it prints without such a value goes to the other output.
    Ok(said(&ask(read)?))
}

fn said(finished: &Finished) -> String {
    let said = String::from_utf8_lossy(&finished.stdout);
    text::clean(&said, text::LONGEST_NAME)
}

/// Compares versions of macOS, which have two or three numbers. One that cannot be read is no reason to stop.
fn is_older(here: &str, needed: &str) -> bool {
    let numbers = |text: &str| -> Option<Vec<u32>> {
        text.split('.').map(|part| part.parse().ok()).collect()
    };
    matches!((numbers(here), numbers(needed)), (Some(here), Some(needed)) if here < needed)
}

/// Reads what `codesign` tells. A `#` stands before a requirement that it works out by itself.
fn requirement(said: &str) -> Option<String> {
    let requirement = said
        .lines()
        .find_map(|line| line.trim_start_matches("# ").strip_prefix("designated => "))?;
    // That of a single build.
    (!requirement.starts_with("cdhash")).then(|| requirement.trim().to_string())
}

fn is_notarized(app: &Path) -> Result<bool, Failure> {
    let mut command = Command::new("/usr/sbin/spctl");
    command
        .args(["--assess", "--type", "execute", "--verbose=2"])
        .arg(app);
    let finished = ask(command)?;
    let said = String::from_utf8_lossy(&finished.stderr);
    // It names the source also where Gatekeeper is turned off.
    let is_named = said
        .lines()
        .any(|line| line == "source=Notarized Developer ID");
    Ok(finished.code == Some(0) && is_named)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_signed_for_one_mac_only_has_no_later_version() {
        let team = r#"identifier "com.example" and anchor apple generic and certificate leaf[subject.OU] = TEAM"#;
        let said = format!("designated => {team}\n");
        assert_eq!(requirement(&said).as_deref(), Some(team));
        assert_eq!(requirement(&format!("# {said}")).as_deref(), Some(team));
        assert_eq!(
            requirement("# designated => cdhash H\"00\" or cdhash H\"11\"\n"),
            None
        );
        assert_eq!(requirement("nothing\n"), None);
    }

    #[test]
    fn an_app_for_a_later_macos_is_not_for_this_one() {
        for (here, needed) in [("12.7.6", "13.0"), ("9.1", "10.0"), ("26.0", "26.1")] {
            assert!(is_older(here, needed) && !is_older(needed, here));
        }
        for needed in ["", "soon", "11.0"] {
            assert!(!is_older("11.0", needed), "{needed}");
        }
    }
}
