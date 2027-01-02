//! `Check for updates…` in the menu. `update` of the core crate has the rules, and `platform` knows whether the app can
//! put a new one into its own place. GitHub is asked only on a click, and so is everything else that is updated here.

use std::env;
use std::ffi::OsString;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use buddy_desktop_core::update::release::Releases;
use buddy_desktop_core::update::rest::{self, Event, Wanted};
use buddy_desktop_core::update::{
    self, Answer, COPY, Failure, Here, NPX, Next, Offer, Part, Program, Step, Version, left,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};

use crate::platform::{self, Updater};
use crate::present::{show_update, tell};
use crate::state::Shared;
use crate::threads::on_main;

/// Names another address with releases, for a test. A new app from there needs the same signature.
const RELEASES: &str = "BUDDY_DESKTOP_RELEASES";
/// How long the pet says that it is the new one.
const GREETING: Duration = Duration::from_secs(10);

const OPEN_PAGE: &str = "Open the release page";
const NOT_NOW: &str = "Not now";

/// The user chose it. While one click is answered, another one does nothing.
pub fn check(app: &AppHandle) {
    let is_free = app.state::<Arc<Shared>>().lock().update.step.item().1;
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
    let (program, env) = program(app);
    let home = env::home_dir();
    let here = Here {
        pet: Version::own(),
        program: program.as_ref(),
        has_mod: rest::has_mod(&env),
        home: home.as_deref(),
    };
    let mut answer = update::answer(newest, &here, platform::updater());
    let needs_files = here.is_older(newest) && matches!(answer, Answer::Ask { .. });
    if needs_files && !releases.is_complete(newest)? {
        let text = format!(
            "Buddy {newest} is out, but its files are still being made. Try again in an hour"
        );
        answer = Answer::Tell(text);
    }
    Ok((answer, newest, program))
}

/// The `buddy` that the pet runs, and the variables of its processes.
fn program(app: &AppHandle) -> (Option<Program>, Vec<(OsString, OsString)>) {
    let (file, env) = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        (inner.program.buddy.clone(), inner.program.env.clone())
    };
    let program = file.and_then(|file| {
        let version = Version::of_program(&file, &env)?;
        Some(Program { file, version })
    });
    (program, env)
}

fn show(app: &AppHandle, answer: Answer<Updater>, newest: Version, program: Option<Program>) {
    match answer {
        Answer::Tell(text) => finish(app, &text),
        Answer::Note(text) => note(app, &text),
        Answer::Ask { text, offer } => ask(app, &text, offer.title(), move |app| match offer {
            Offer::Copy(command) => copy(app, &command),
            Offer::Update(updater, parts) => replace(app, updater, newest, program, parts),
            Offer::Rest(parts) => update_rest(app, newest, parts),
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

/// Puts the new version into the place of this one and ends this one. The new one then starts by itself, and has the other
/// parts updated.
fn replace(
    app: &AppHandle,
    updater: Updater,
    newest: Version,
    program: Option<Program>,
    parts: Vec<Part>,
) {
    set(app, Step::Updating(newest));
    let app = app.clone();
    thread::spawn(move || {
        let home = env::home_dir();
        let program = program
            .filter(|program| program.version < newest && program.is_download(home.as_deref()));
        let file = program.as_ref().map(|program| program.file.as_path());
        let replaced = updater.replace(&releases(), newest, file);
        on_main(&app, move |app| match replaced {
            Ok(()) => {
                // If that does not work, the new one asks once more.
                let _ = left::leave(&app.state::<Arc<Shared>>().left_file, newest, &parts);
                app.exit(0);
            }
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

/// Has others update what is theirs, while the pet can be used as always. Then says what came of it.
fn update_rest(app: &AppHandle, newest: Version, parts: Vec<Part>) {
    // At once, so that no second click comes in between.
    if let Some(&first) = parts.first() {
        set(app, Step::Rest(first));
    }
    let app = app.clone();
    thread::spawn(move || {
        let (program, env) = program(&app);
        let home = env::home_dir();
        let wanted = Wanted {
            newest,
            program: program.as_ref(),
            home: home.as_deref(),
            env: &env,
        };
        let report = rest::run(&parts, &wanted, |event| match event {
            Event::Begins(part) => on_main(&app, move |app| set(app, Step::Rest(part))),
            // The stream still comes from the old one.
            Event::Worked(Part::Program) => app.state::<Arc<Shared>>().request_restart(),
            Event::Worked(Part::Mod) => {}
        });
        on_main(&app, move |app| show(app, report.answer(), newest, None));
    });
}

/// Says something that is too much for the line beside the pet, and that no command mends.
fn note(app: &AppHandle, text: &str) {
    set(app, Step::Idle);
    app.dialog().message(text).title("Buddy").show(|_| {});
}

/// Says what came of an update, once the supervisor has looked for `buddy`, and goes on with the rest of it.
pub fn greet(app: &AppHandle) {
    let (is_updated, agreed) = {
        let shared = app.state::<Arc<Shared>>();
        let update = &mut shared.lock().update;
        (update.is_updated.take(), update.agreed.take())
    };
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
                let (program, env) = program(&app);
                let home = env::home_dir();
                let own = Version::own();
                let next = update::next(
                    own,
                    program.as_ref(),
                    home.as_deref(),
                    agreed.as_deref(),
                    || rest::has_mod(&env),
                );
                // By then, the new app has also shown that it runs, and the old one does not come back.
                thread::sleep(GREETING);
                on_main(&app, move |app| match next {
                    // The user has clicked meanwhile.
                    _ if !matches!(step(app), Step::Updated(_)) => {}
                    Next::Update(parts) => update_rest(app, own, parts),
                    Next::Show(answer) => show(app, answer, own, None),
                    Next::Nothing => set(app, Step::Idle),
                });
            });
        }
    }
}

fn step(app: &AppHandle) -> Step {
    app.state::<Arc<Shared>>().lock().update.step
}

fn finish(app: &AppHandle, text: &str) {
    set(app, Step::Idle);
    tell(app, text);
}

/// On the main thread, like all that changes it.
fn set(app: &AppHandle, step: Step) {
    app.state::<Arc<Shared>>().lock().update.step = step;
    show_update(app, step);
}
