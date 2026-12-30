//! The start of the app.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{env, process};

use buddy_desktop_core::settings::Settings;
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};

use crate::jump::press_key;
use crate::page::publish;
use crate::shared::{AT_LOGIN, Shared, is_by_user, on_main};
use crate::showing::opened_again;
use crate::{commands, desk, platform, pointer, shortcut, supervisor, tray};

/// Names another folder for `settings.json` and `position.json`.
const FOLDER: &str = "BUDDY_DESKTOP_HOME";

/// Where `settings.json` and `position.json` are.
fn folder(app: &AppHandle) -> PathBuf {
    // The variable keeps a test away from the settings of whoever runs it.
    env::var_os(FOLDER).map(PathBuf::from).unwrap_or_else(|| {
        app.path()
            .app_config_dir()
            .unwrap_or_else(|_| env::temp_dir().join("buddy-desktop"))
    })
}

/// Whether the pet has run on this device before. Whoever never changed a setting and never dragged it has none of its
/// files, but the folder that its web view made.
fn has_run(app: &AppHandle, folder: &Path) -> bool {
    let mut traces = vec![folder.join("settings.json"), folder.join("position.json")];
    if env::var_os(FOLDER).is_none() {
        let paths = app.path();
        if cfg!(target_os = "macos") {
            // Outside of an app, as with `cargo run`, the web view goes by the name of the program.
            let names = [app.config().identifier.as_str(), env!("CARGO_PKG_NAME")];
            if let Ok(home) = paths.home_dir() {
                for folder in ["Library/WebKit", "Library/Caches"] {
                    traces.extend(names.map(|name| home.join(folder).join(name)));
                }
            }
        } else {
            traces.extend(paths.app_local_data_dir());
        }
    }
    traces.iter().any(|trace| trace.exists())
}

pub fn run() {
    let app = tauri::Builder::default()
        // A second start shows the pet that runs instead of a second one.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|arg| arg == shortcut::NEXT) {
                on_main(app, press_key);
            } else if is_by_user(&args) {
                opened_again(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![AT_LOGIN]),
        ))
        .invoke_handler(tauri::generate_handler![
            commands::ready,
            commands::layout,
            commands::hold,
            commands::dragging,
            commands::open,
            commands::menu
        ])
        .on_window_event(|window, event| {
            platform::on_window_event(event);
            // The page draws the pet anew for a screen with another scale.
            if let WindowEvent::ScaleFactorChanged { .. } = event {
                publish(window.app_handle());
                // Windows has sized the window anew, and may have moved it.
                if platform::SHARES_PIXELS {
                    on_main(window.app_handle(), desk::settle);
                }
            }
        })
        .setup(|app| {
            let hears_mouse = platform::prepare(app).unwrap_or_else(|why| {
                platform::refuse(&why, env::args().any(|arg| arg == AT_LOGIN));
                process::exit(1);
            });
            let folder = folder(app.handle());
            let shared = Arc::new(Shared::new(
                folder.join("settings.json"),
                folder.join("position.json"),
            ));
            app.manage(Arc::clone(&shared));
            tray::build(app.handle())?;
            if shared.lock().settings.remind_after.0 > 0 {
                platform::ask_to_notify(app.handle(), false);
            }
            desk::settle(app.handle());
            supervisor::start(app.handle().clone(), shared);
            if !hears_mouse {
                pointer::start(app.handle().clone());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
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
