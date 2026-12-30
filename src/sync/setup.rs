//! `buddy sync setup`: finds or makes the repository for the user, so that they only have to agree.

use std::io;

use crate::base::stdio::say;
use crate::git;
use crate::github::{self, Access, Content, Repository};
use crate::store::Store;

use super::{Consent, Setup, run, use_git};

/// The same on every device, because by it the second one finds what the first one made.
const NAME: &str = "buddy-events";
const DESCRIPTION: &str = "Event logs of Buddy, for its sync. Keep this private.";

const WHAT_IT_HOLDS: &str = "It holds what your agent sessions did and when, the names of their folders and of \
                             your devices, and your Buddy, but no prompts, messages or code.";

const BY_HAND: &str = "\
Or without it:

  1. Make an empty private repository: https://github.com/new?name=buddy-events&visibility=private
     Keep it private, because it will show the names of your project folders.
  2. See to it that git can sign in to GitHub here, with an ssh key or a credential helper.
  3. Run this here and on your other devices, with your name on GitHub for YOU:
     buddy sync git git@github.com:YOU/buddy-events.git";

/// Sets up sync with a private repository of the user on GitHub, after a yes. If sync is set up already, syncs once.
/// Returns whether nothing is left for the user to do first.
pub fn set_up(store: &Store, consent: Consent) -> io::Result<bool> {
    // One that is damaged is set up again.
    if store.sync_setup()?.is_some()
        && let Ok(Setup::Git { url }) = Setup::load(store)
    {
        let address = git::without_login(&url);
        say(&format!("Sync is set up with {address} already."))?;
        run(store).map_err(|e| with_way_in(&url, e))?;
        return Ok(true);
    }
    let account = match github::access()? {
        Access::Open(account) => account,
        Access::NoProgram => {
            say(&format!(
                "Buddy finds or makes the repository through `gh`, GitHub's own program, which is not here.\n\n\
                 Install it from https://cli.github.com, run `gh auth login`, and then `buddy sync setup` again.\n\n\
                 {BY_HAND}"
            ))?;
            return Ok(false);
        }
        Access::SignedOut(variable) => {
            let why = variable.map_or(String::new(), |name| {
                format!(
                    "\nThe login in {name} does not count, because a sync runs without it. `gh auth login` asks for \
                     one only where {name} is not set."
                )
            });
            say(&format!(
                "`gh`, GitHub's own program, is not signed in here. Run `gh auth login`, and then `buddy sync setup` \
                 again.{why}\n\n{BY_HAND}"
            ))?;
            return Ok(false);
        }
    };
    let found = account.find(NAME)?;
    let question = match &found {
        Some(repository) => {
            let count = logs_in(repository, &account.login)?;
            let holds = match count {
                0 => "which is empty".into(),
                1 => "with the log of 1 device".into(),
                _ => format!("with the logs of {count} devices"),
            };
            say(&format!(
                "Found your private repository {} on GitHub, {holds}.\n\n{WHAT_IT_HOLDS}",
                repository.name
            ))?;
            "Sync this device with it?"
        }
        None => {
            say(&format!(
                "Your devices can share one Buddy and show the sessions of all, through a private repository. Your \
                 account {} on GitHub has no {NAME} yet, so Buddy would make it. If another device of yours \
                 syncs with a repository already, answer no, and use that one with `buddy sync git <URL>`.\n\n\
                 {WHAT_IT_HOLDS}",
                account.login
            ))?;
            "Make the private repository and sync this device with it?"
        }
    };
    if !consent.is_given && !(consent.ask)(question)? {
        say("Nothing was changed.")?;
        return Ok(true);
    }
    let repository = match found {
        Some(repository) => repository,
        None => {
            let made = account.create(NAME, DESCRIPTION)?;
            if !made.is_private {
                return Err(io::Error::other(format!(
                    "GitHub made {}, but not as a private repository, so nothing was sent there",
                    made.name
                )));
            }
            say(&format!("\nMade the private repository {}.", made.name))?;
            made
        }
    };
    let address = repository.address()?;
    use_git(store, &address).map_err(|e| with_way_in(&address, e))?;
    say("From now on, Buddy syncs by itself. Run `buddy sync setup` on your other devices too.")?;
    Ok(true)
}

/// How many logs a repository holds that was there before. Fails if it is not one for them.
fn logs_in(repository: &Repository, login: &str) -> io::Result<usize> {
    let refuse = |why: String| {
        Err(io::Error::other(format!(
            "{why}. Nothing was changed. For another repository, there is `buddy sync git <URL>`"
        )))
    };
    let name = &repository.name;
    // One that somebody else owns now would show them everything.
    if !name.eq_ignore_ascii_case(&format!("{login}/{NAME}")) {
        return refuse(format!("{login}/{NAME} has moved to {name}"));
    }
    if !repository.is_private {
        return refuse(format!(
            "{name} is there already, but not private, and the logs show the names of your project folders. Make it \
             private in its settings on GitHub"
        ));
    }
    match repository.content()? {
        Content::Nothing => Ok(0),
        Content::Logs(count) => Ok(count),
        Content::Other => refuse(format!(
            "{name} is there already and holds something that is not from Buddy"
        )),
    }
}

/// Adds what may help if git could not reach the repository. That can be tried again and again, because the
/// repository is there and remembered by now.
fn with_way_in(address: &str, e: io::Error) -> io::Error {
    let text = e.to_string();
    // Every sync begins with that, so a login that is missing shows there.
    let is_out_of_reach = text.starts_with("git fetch failed");
    match github::way_in(address).filter(|_| is_out_of_reach) {
        Some(way) => io::Error::other(format!(
            "{text}. {way}. Then run `buddy sync setup` again. If that repository is gone or the wrong one, run \
             `buddy sync off` before that"
        )),
        None => e,
    }
}
