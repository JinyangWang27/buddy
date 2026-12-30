//! Whether a new app is from the same hands as the one that runs, as macOS tells it.
//!
//! Each signed app has a "designated requirement", by which macOS knows a later version of it: for a Developer ID, the
//! same identifier and the same team, also once the certificate is a new one. The new app has to fulfil that of the app
//! that runs. So nothing here names the owner, and an app that is signed for one Mac only, whose requirement is that very
//! build, can never take another for a version of itself.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::Version;
use crate::{process, text};

/// The first look at a new app takes macOS some time.
const PATIENCE: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, PartialEq)]
pub struct Signature {
    requirement: String,
    /// Whether Apple has notarized it. Then a new one has to be, too.
    is_notarized: bool,
}

impl Signature {
    /// That of an app that is there. `None` if no other app could fulfil it.
    pub fn of(app: &Path) -> Option<Self> {
        let mut command = Command::new("/usr/bin/codesign");
        command.args(["--display", "-r-"]).arg(app);
        let finished = process::run(command, PATIENCE).ok()?;
        if finished.code != Some(0) {
            return None;
        }
        Some(Self {
            requirement: requirement(&String::from_utf8_lossy(&finished.stdout))?,
            is_notarized: is_notarized(app),
        })
    }

    /// Whether the new app is one of the same hands, unchanged since, and of this very version. Otherwise an old app with
    /// a good signature could be passed off as a new one.
    pub fn check(&self, new: &Path, version: Version) -> Result<(), String> {
        let mut verify = Command::new("/usr/bin/codesign");
        verify.args(["--verify", "--strict", "--all-architectures"]);
        verify.arg(format!("-R={}", self.requirement)).arg(new);
        let finished = process::run(verify, PATIENCE).map_err(|e| e.to_string())?;
        if finished.code != Some(0) {
            let why = String::from_utf8_lossy(&finished.stderr);
            // The first line begins with the place of the app, which tells the user nothing.
            let why = why.lines().next().unwrap_or_default();
            let why = why.rsplit_once(": ").map_or(why, |(_, why)| why);
            let why = text::clean(why, text::LONGEST_LINE);
            return Err(format!("its signature is not that of this Buddy: {why}"));
        }
        if self.is_notarized && !is_notarized(new) {
            return Err("Apple has not notarized it".into());
        }
        let mut read = Command::new("/usr/libexec/PlistBuddy");
        read.args(["-c", "Print :CFBundleShortVersionString"]);
        read.arg(new.join("Contents/Info.plist"));
        let said = process::run(read, PATIENCE).map_err(|e| e.to_string())?;
        let said = String::from_utf8_lossy(&said.stdout);
        if said.trim().parse() != Ok(version) {
            return Err("it is another version".into());
        }
        Ok(())
    }
}

/// Reads what `codesign` tells. A `#` stands before a requirement that it works out by itself.
fn requirement(said: &str) -> Option<String> {
    let requirement = said
        .lines()
        .find_map(|line| line.trim_start_matches("# ").strip_prefix("designated => "))?;
    // That of a single build.
    (!requirement.starts_with("cdhash")).then(|| requirement.trim().to_string())
}

fn is_notarized(app: &Path) -> bool {
    let mut command = Command::new("/usr/sbin/spctl");
    command
        .args(["--assess", "--type", "execute", "--verbose=2"])
        .arg(app);
    process::run(command, PATIENCE).is_ok_and(|finished| {
        let said = String::from_utf8_lossy(&finished.stderr);
        // It names the source also where Gatekeeper is turned off.
        finished.code == Some(0)
            && said
                .lines()
                .any(|line| line == "source=Notarized Developer ID")
    })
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
}
