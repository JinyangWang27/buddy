//! `Check for updates…` in the menu. `update` of the core crate has the rules, and `platform` knows whether the app can
//! put a new one into its own place. GitHub is asked only on a click.

use std::env;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use buddy_desktop_core::update::release::Releases;
use buddy_desktop_core::update::{
    self, Answer, COPY, Failure, NOT_UPDATED, NPX, Offer, Program, Step, UPDATED, Version,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};

use crate::page::{publish, tell};
use crate::platform::{self, Updater};
use crate::shared::{Shared, on_main};
use crate::tray;

/// Names another address with releases, for a test. A new app from there needs the same signature.
const RELEASES: &str = "BUDDY_DESKTOP_RELEASES";
/// How long the pet says that it is the new one.
const GREETING: Duration = Duration::from_secs(10);

const OPEN_PAGE: &str = "Open the release page";
const NOT_NOW: &str = "Not now";

/// The user chose it. While one click is answered, another one does nothing.
pub fn check(app: &AppHandle) {
    let is_free = app.state::<Arc<Shared>>().lock().update.item().1;
    if !is_free {
        return;
    }
    set(app, Step::Looking);
    let app = app.clone();
    thread::spawn(move || {
        let found = look(&app);
        on_main(&app, move |app| match found {
            Ok((answer, newest, program)) => show(app, answer, newest, program),
            Err(why) => finish(app, &format!("Could not look for updates. {why}")),
        });
    });
}

fn releases() -> Releases {
    Releases::at(env::var(RELEASES).ok())
}

/// The answer, the newest version and the `buddy` that is here.
fn look(app: &AppHandle) -> Result<(Answer<Updater>, Version, Option<Program>), String> {
    let releases = releases();
    let newest = releases.newest()?;
    let (pet, program) = (Version::own(), program(app));
    let home = env::home_dir();
    let mut answer = update::answer(
        newest,
        pet,
        program.as_ref(),
        home.as_deref(),
        platform::updater(),
    );
    if matches!(answer, Answer::Ask { .. }) && !releases.is_complete(newest)? {
        let text = format!(
            "Buddy {newest} is out, but its files are still being made. Try again in an hour"
        );
        answer = Answer::Tell(text);
    }
    Ok((answer, newest, program))
}

/// The `buddy` that the pet runs.
fn program(app: &AppHandle) -> Option<Program> {
    let (file, env) = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        (inner.buddy.clone()?, inner.env.clone())
    };
    let version = Version::of_program(&file, &env)?;
    Some(Program { file, version })
}

fn show(app: &AppHandle, answer: Answer<Updater>, newest: Version, program: Option<Program>) {
    match answer {
        Answer::Tell(text) => finish(app, &text),
        Answer::Ask { text, offer } => ask(app, &text, offer.title(), move |app| match offer {
            Offer::Copy(command) => copy(app, command),
            Offer::Update(updater) => replace(app, updater, newest, program),
        }),
    }
}

/// Asks whether to do something about a version that is older.
fn ask(
    app: &AppHandle,
    text: &str,
    yes: &'static str,
    then: impl FnOnce(&AppHandle) + Send + 'static,
) {
    set(app, Step::Asking);
    let handle = app.clone();
    app.dialog()
        .message(text)
        .title("Buddy")
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            yes.into(),
            OPEN_PAGE.into(),
            NOT_NOW.into(),
        ))
        .show_with_result(move |chosen| {
            on_main(&handle, move |app| match chosen {
                MessageDialogResult::Custom(button) if button == yes => then(app),
                MessageDialogResult::Custom(button) if button == OPEN_PAGE => {
                    set(app, Step::Idle);
                    platform::open_page(&releases().page());
                }
                _ => set(app, Step::Idle),
            });
        });
}

fn copy(app: &AppHandle, command: &str) {
    finish(
        app,
        if platform::copy(command) {
            "Copied. Paste it into a terminal"
        } else {
            "The clipboard did not take it"
        },
    );
}

/// Puts the new version into the place of this one and ends this one. The new one then starts by itself.
fn replace(app: &AppHandle, updater: Updater, newest: Version, program: Option<Program>) {
    set(app, Step::Updating(newest));
    let app = app.clone();
    thread::spawn(move || {
        let home = env::home_dir();
        let program = program
            .filter(|program| program.version < newest && program.is_download(home.as_deref()));
        let file = program.as_ref().map(|program| program.file.as_path());
        let replaced = updater.replace(&releases(), newest, file);
        on_main(&app, move |app| match replaced {
            Ok(()) => app.exit(0),
            Err(Failure::Broken(why)) => {
                let text = format!(
                    "Buddy was not updated. {why}.\n\nThis installs the newest one, in a terminal:\n{NPX}"
                );
                ask(app, &text, COPY, |app| copy(app, NPX));
            }
            Err(Failure::Unfit(why)) => note(app, &format!("Buddy was not updated. {why}.")),
            Err(Failure::Refused(why)) => note(
                app,
                &format!(
                    "Buddy was not updated. {why}.\n\nThis should not happen, so better wait until its developer knows why."
                ),
            ),
        });
    });
}

/// Says something that is too much for the line beside the pet, and that no command mends.
fn note(app: &AppHandle, text: &str) {
    set(app, Step::Idle);
    app.dialog().message(text).title("Buddy").show(|_| {});
}

/// What came of an update, by the arguments of this start. `None` if it is none by an update.
pub fn came_of(args: &[String]) -> Option<bool> {
    let has = |wanted: &str| args.iter().any(|arg| arg == wanted);
    if has(UPDATED) {
        Some(true)
    } else {
        has(NOT_UPDATED).then_some(false)
    }
}

/// Says what came of an update, once the supervisor has looked for `buddy`.
pub fn greet(app: &AppHandle) {
    let is_updated = app.state::<Arc<Shared>>().lock().is_updated.take();
    match is_updated {
        None => {}
        Some(false) => on_main(app, |app| {
            note(
                app,
                "The new Buddy did not start, so this is the one from before. Better wait for the next release.",
            );
        }),
        Some(true) => {
            let app = app.clone();
            thread::spawn(move || {
                let program = program(&app);
                thread::sleep(GREETING);
                let home = env::home_dir();
                let older =
                    update::older_program(Version::own(), program.as_ref(), home.as_deref());
                on_main(&app, move |app| match older {
                    // The user has clicked meanwhile.
                    _ if !matches!(step(app), Step::Updated(_)) => {}
                    Some(answer) => show(app, answer, Version::own(), None),
                    None => set(app, Step::Idle),
                });
            });
        }
    }
}

fn step(app: &AppHandle) -> Step {
    app.state::<Arc<Shared>>().lock().update
}

fn finish(app: &AppHandle, text: &str) {
    set(app, Step::Idle);
    tell(app, text);
}

/// On the main thread, like all that changes it.
fn set(app: &AppHandle, step: Step) {
    app.state::<Arc<Shared>>().lock().update = step;
    tray::show_update(app, step);
    publish(app);
}
