//! What a click in the menu does. `menu` of the core crate decides which items there are and what each asks for, and `tray`
//! shows them.

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;

use buddy_desktop_core::again;
use buddy_desktop_core::evolve;
use buddy_desktop_core::form;
use buddy_desktop_core::look::{self, Look};
use buddy_desktop_core::menu::{Choice, Chosen, Fixed};
use buddy_desktop_core::open::{Opener, Outcome};
use buddy_desktop_core::process;
use buddy_desktop_core::remind::After;
use buddy_desktop_core::shell::{self, Found};
use tauri::menu::MenuEvent;
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::jump::jump_by_choice;
use crate::present::tell;
use crate::settings::{begin_resizing, change_settings, change_size};
use crate::showing::{hide, opened, turn};
use crate::state::Shared;
use crate::threads::{on_main, run_buddy};
use crate::{note, page, platform, shortcut, status, tray, update};

/// Does what the user chose in the menu, at the icon or at the pointer.
pub fn on_menu(app: &AppHandle, event: MenuEvent) {
    let shared = app.state::<Arc<Shared>>();
    let id = event.id.as_ref();
    let Some(chosen) = Chosen::of(id) else {
        // Every item that can be clicked has its ID from `Fixed` or `Choice`.
        debug_assert!(false, "an item of the menu asks for nothing: {id}");
        return;
    };
    match chosen {
        Chosen::Fixed(Fixed::Switch) => {
            let switch = shared.lock().showing.switch;
            // The click has already changed the mark. It follows once the command has worked.
            tray::show_switch(app, switch);
            turn(app, !switch.is_on());
        }
        Chosen::Fixed(Fixed::Effects) => {
            // As with the switch.
            tray::follow(app);
            turn_effects(app);
        }
        Chosen::Fixed(Fixed::Autostart) => {
            let launch = app.autolaunch();
            let wanted = !launch.is_enabled().unwrap_or(false);
            let _ = if wanted {
                launch.enable()
            } else {
                launch.disable()
            };
            tray::show_autostart(app, launch.is_enabled().unwrap_or(false));
        }
        Chosen::Fixed(Fixed::Shortcut) => shortcut::toggle(app),
        Chosen::Fixed(Fixed::ShellHome) => read_shell_home(app),
        Chosen::Fixed(Fixed::Settings) => edit_settings(app),
        Chosen::Fixed(Fixed::Update) => update::check(app),
        Chosen::Fixed(Fixed::Restart) => shared.request_restart(),
        Chosen::Fixed(Fixed::Quit) => app.exit(0),
        Chosen::Choice(choice) => {
            // The click has already changed the mark. It follows what comes of the choice.
            tray::follow(app);
            choose(app, choice);
        }
    }
}

/// Does what the user chose among what follows the state, the sizes included.
fn choose(app: &AppHandle, choice: Choice) {
    match choice {
        // Whoever chose it at the icon sees no bubble of a hidden pet, so a window says all there is to say.
        Choice::Session(id) => jump_by_choice(app, move |opener, buddy, env| {
            let outcome = opener.open_this(&id, buddy, env)?;
            Ok(Outcome {
                is_there: false,
                ..outcome
            })
        }),
        Choice::OpenFinished => jump_by_choice(app, Opener::open_finished),
        Choice::Note => note::open(app),
        Choice::Evolve(key) => begin_evolution(app, key),
        Choice::Again(key) => play_again(app, key),
        Choice::Look(look) => change_look(app, look),
        Choice::Form(key) => change_form(app, key),
        Choice::Size(size) => change_size(app, |settings| settings.choose(size)),
        Choice::Resize => begin_resizing(app),
        Choice::Grow => change_size(app, |settings| settings.grow_by_level(!settings.grows)),
        Choice::Hide(minutes) => hide(app, Some(minutes)),
        Choice::Show => opened(app),
        Choice::Remind(minutes) => {
            change_settings(app, |settings| settings.remind_after = After(minutes));
            if minutes > 0 {
                platform::ask_to_notify(app, true);
            }
        }
    }
}

/// Runs `buddy evolve` for the form that the item stood for. All that follows comes with the stream, also the burst.
fn begin_evolution(app: &AppHandle, key: String) {
    let run = move |buddy: &Path, env: &[_]| evolve::evolve(&key, buddy, env);
    run_buddy(app, run, |app, done| {
        if let Err(why) = done {
            tell(app, &why);
        }
    });
}

/// Has the page play an evolution once more. Nothing but the page knows of it.
fn play_again(app: &AppHandle, key: String) {
    let run = move |buddy: &Path, env: &[_]| again::ask(&key, buddy, env);
    run_buddy(app, run, |app, answer| match answer {
        Ok(again) => page::show_again(app, again),
        Err(why) => tell(app, &why),
    });
}

/// Runs `buddy look`. The stream then brings the new pet, as to every view.
fn change_look(app: &AppHandle, look: Look) {
    run_look(app, move |buddy, env| look.choose(buddy, env));
}

/// Runs `buddy look --form`. The stream brings the form, as to every view.
fn change_form(app: &AppHandle, key: String) {
    run_look(app, move |buddy, env| form::choose(&key, buddy, env));
}

/// Turns the effects around the pet off or on, for every view on this device.
fn turn_effects(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let effects = shared.lock().page.shown_menu.effects;
    if let Some(is_on) = effects {
        run_look(app, move |buddy, env| {
            look::turn_effects(!is_on, buddy, env)
        });
    }
}

/// Has a command change what every view draws, and then the menu tell how it is.
fn run_look(
    app: &AppHandle,
    run: impl FnOnce(&Path, &[(OsString, OsString)]) -> Result<(), String> + Send + 'static,
) {
    run_buddy(app, run, |app, done| {
        if let Err(why) = done {
            tell(app, &why);
        }
        status::ask_status(app);
    });
}

/// Runs the user's shell once, only on this click, and takes its `BUDDY_HOME` into the settings.
fn read_shell_home(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
        let found = shell::ask(&shell);
        let shared = app.state::<Arc<Shared>>();
        if let Found::Set(home) = &found {
            change_settings(&app, |settings| settings.buddy_home = Some(home.clone()));
            shared.request_restart();
        }
        let setting = shared.lock().settings.now().buddy_home.clone();
        let answer = found.answer(&shell, setting.as_deref());
        on_main(&app, move |app| tell(app, &answer));
    });
}

/// Opens the settings file in the text editor, written with the defaults first if there is none. Restart applies
/// what was changed.
fn edit_settings(app: &AppHandle) {
    let file = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        inner.settings.write_if_missing();
        inner.settings.file().to_path_buf()
    };
    #[cfg(target_os = "macos")]
    let opener = (
        "/usr/bin/open",
        vec!["-t".into(), file.as_os_str().to_owned()],
    );
    #[cfg(windows)]
    let opener = ("notepad.exe", vec![file.as_os_str().to_owned()]);
    #[cfg(not(any(windows, target_os = "macos")))]
    let opener = ("xdg-open", vec![file.as_os_str().to_owned()]);
    let mut command = std::process::Command::new(opener.0);
    let _ = process::start(command.args(opener.1));
}
