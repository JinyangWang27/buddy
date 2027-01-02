//! The start of the app.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{env, process};

use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::start::{self, AT_LOGIN, Second};
use tauri::{AppHandle, Context, Manager, RunEvent, Runtime, WindowEvent};

use crate::jump::{click, press_key};
use crate::platform::Calls;
use crate::present::{publish, settle, tell};
use crate::showing::opened_again;
use crate::state::{PET, Shared};
use crate::threads::on_main;
use crate::{
    actions, commands, desk, note, platform, pointer, remind, settings, status, supervisor, tray,
};

/// Names another folder for `settings.json` and `position.json`.
const FOLDER: &str = "BUDDY_DESKTOP_HOME";

/// What `platform` calls in the rest of the app.
const CALLS: Calls = Calls {
    press_key,
    go_to: remind::go_to,
    tell,
    click,
    hover: pointer::hover,
    pull: settings::pull,
    end_pull: settings::end_pull,
    publish,
    settle,
    read_screens: desk::read_screens,
    aim: desk::aim,
    begin_menu: tray::begin_menu,
    end_menu: tray::end_menu,
};

/// Where `settings.json` and `position.json` are.
fn folder(app: &AppHandle) -> PathBuf {
    // The variable keeps a test away from the settings of whoever runs it.
    env::var_os(FOLDER).map(PathBuf::from).unwrap_or_else(|| {
        app.path()
            .app_config_dir()
            .unwrap_or_else(|_| env::temp_dir().join("buddy-desktop"))
    })
}

/// Whether the pet has run on this device before, by its own files and those of its web view.
fn has_run(app: &AppHandle, folder: &Path) -> bool {
    let mut web_view = Vec::new();
    if env::var_os(FOLDER).is_none() {
        let paths = app.path();
        if cfg!(target_os = "macos") {
            // Outside of an app, as with `cargo run`, the web view goes by the name of the program.
            let names = [app.config().identifier.as_str(), env!("CARGO_PKG_NAME")];
            if let Ok(home) = paths.home_dir() {
                web_view.extend(start::web_view_on_a_mac(&home, names));
            }
        } else {
            web_view.extend(paths.app_local_data_dir());
        }
    }
    start::has_run(folder, &web_view)
}

/// What happens to the window for a note. Its button to close hides it, as `Cancel` does, so that its text stays.
fn on_note_event(app: &AppHandle, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        note::close(app);
    }
}

/// The settings and the pages of the app. Only once in the program, because it also holds what macOS reads of it.
fn context<R: Runtime>() -> Context<R> {
    tauri::generate_context!()
}

pub fn run() {
    let app = tauri::Builder::default()
        // A second start shows the pet that runs instead of a second one.
        .plugin(tauri_plugin_single_instance::init(
            |app, args, _cwd| match Second::of(&args) {
                Second::Next => on_main(app, press_key),
                Second::Pet => opened_again(app),
                Second::Nothing => {}
            },
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AT_LOGIN]),
        ))
        .invoke_handler(tauri::generate_handler![
            commands::ready,
            commands::layout,
            commands::hold,
            commands::release,
            commands::dragging,
            commands::open,
            commands::menu,
            commands::note_ready,
            commands::note_sessions,
            commands::add_note_folder,
            commands::remove_note_folder,
            commands::save_note,
            commands::close_note
        ])
        .on_window_event(|window, event| {
            if window.label() != PET {
                return on_note_event(window.app_handle(), event);
            }
            platform::on_window_event(event);
            // The page draws the pet anew for a screen with another scale.
            if let WindowEvent::ScaleFactorChanged { .. } = event {
                publish(window.app_handle());
                // Windows has sized the window anew, and may have moved it.
                if platform::SHARES_PIXELS {
                    on_main(window.app_handle(), settle);
                }
            }
        })
        .setup(|app| {
            let hears_mouse = platform::set_up(app, CALLS).unwrap_or_else(|why| {
                // Not read any further than that: an argument after it that is no UTF-8 would end the app without a word.
                platform::refuse(&why, env::args().any(|arg| arg == AT_LOGIN));
                process::exit(1);
            });
            let folder = folder(app.handle());
            let shared = Arc::new(Shared::new(
                folder.join("settings.json"),
                folder.join("position.json"),
            ));
            app.manage(Arc::clone(&shared));
            // The menu may open once the cursor is on the icon.
            tray::build(app.handle(), actions::on_menu, status::ask_status_soon)?;
            if shared.lock().settings.now().remind_after.0 > 0 {
                platform::ask_to_notify(app.handle(), false);
            }
            settle(app.handle());
            supervisor::start(app.handle().clone(), shared);
            if !hears_mouse {
                pointer::start(app.handle().clone());
            }
            Ok(())
        })
        .build(context())
        .expect("the app could not be built");
    // Before it runs, because the window comes first then, and its web view makes a folder.
    let own = folder(app.handle());
    let is_new = !has_run(app.handle(), &own);
    // What is wrong with a file that is there is told once it is read.
    let _ = Settings::begin(&own.join("settings.json"), is_new);
    app.run(|app, event| match event {
        // The user opened the app while it runs. macOS then starts no second one.
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => opened_again(app),
        // `buddy frames` ends by itself when its parent is gone, but not on every system.
        RunEvent::Exit => app.state::<Arc<Shared>>().stop_child(),
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
    use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder};
    use tauri::webview::InvokeRequest;
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    use super::*;
    use crate::state::NOTE;

    /// Whether the page of this window gets through to a command of the app, which a stand-in answers.
    fn may_call(window: &str, command: &str) -> bool {
        let app = mock_builder()
            .invoke_handler(|invoke| {
                invoke.resolver.resolve(true);
                true
            })
            .build(context())
            .unwrap();
        let window = app.get_webview_window(window).unwrap_or_else(|| {
            WebviewWindowBuilder::new(&app, window, WebviewUrl::default())
                .build()
                .unwrap()
        });
        let request = InvokeRequest {
            cmd: command.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: if cfg!(windows) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: InvokeBody::default(),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.into(),
        };
        matches!(get_ipc_response(&window, request), Ok(InvokeResponseBody::Json(yes)) if yes == "true")
    }

    #[test]
    fn each_page_calls_its_own_commands_and_none_of_the_other() {
        let pet = [
            "ready", "layout", "hold", "release", "dragging", "open", "menu",
        ];
        let note = [
            "note_ready",
            "note_sessions",
            "add_note_folder",
            "remove_note_folder",
            "save_note",
            "close_note",
        ];
        for (own, other, commands) in [(PET, NOTE, &pet[..]), (NOTE, PET, &note[..])] {
            for command in commands {
                assert!(may_call(own, command), "{own} cannot call {command}");
                assert!(!may_call(other, command), "{other} can call {command}");
            }
        }
    }
}
