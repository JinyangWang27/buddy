//! Puts a new `Buddy.app` into the place of this one.

use std::env;
use std::path::{Path, PathBuf};

use buddy_desktop_core::update::release::Releases;
use buddy_desktop_core::update::replace::{WORK, Wanted, prepare};
use buddy_desktop_core::update::restart::Restart;
use buddy_desktop_core::update::signature::Signature;
use buddy_desktop_core::update::{Failure, Version};

pub struct Updater {
    app: PathBuf,
    /// The way to its program, from there on.
    program: PathBuf,
    signature: Signature,
}

/// `None` for an app that was built on this Mac, and for a program outside of an app.
pub fn updater() -> Option<Updater> {
    let program = env::current_exe().ok()?.canonicalize().ok()?;
    // In `Buddy.app/Contents/MacOS`.
    let app = program.ancestors().nth(3)?;
    // An app that was opened right where a browser put it runs from a copy that nobody can change.
    // An old app that could not come back to its place runs from the folder of the update.
    let is_copy = app
        .iter()
        .any(|part| part == "AppTranslocation" || part.to_string_lossy().starts_with(WORK));
    if is_copy || app.extension()? != "app" {
        return None;
    }
    Some(Updater {
        signature: Signature::of(app)?,
        program: program.strip_prefix(app).ok()?.into(),
        app: app.into(),
    })
}

impl Updater {
    /// Replaces the app, and `buddy` if it is given. The new app then starts as soon as this one ends. After an error,
    /// everything is as before.
    pub fn replace(
        &self,
        releases: &Releases,
        version: Version,
        program: Option<&Path>,
    ) -> Result<(), Failure> {
        let target = format!("{}-apple-darwin", env::consts::ARCH);
        let wanted = Wanted {
            version,
            app: &self.app,
            program,
            target: &target,
        };
        let check = |new: &Path, version| self.signature.check(new, version);
        prepare(releases, &wanted, check)?
            .put()?
            .restart(&self.program)
    }
}

/// Does the last part of an update, if this program was started for that and not as the pet.
pub fn finish_update() -> bool {
    let restart = Restart::of(env::args_os().skip(1));
    restart.inspect(Restart::finish).is_some()
}
