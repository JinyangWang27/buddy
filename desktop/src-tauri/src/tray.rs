//! The menu, in the menu bar and at the pointer on a right click. It shows which pet is drawn and the data
//! directory, and has the settings of this view. It offers no other pet: the pet draws what every view draws by
//! default, so that all show the same one.

use std::path::Path;
use std::sync::Arc;

use buddy_desktop_core::settings::Size;
use buddy_desktop_core::shell::{self, Found};
use buddy_desktop_core::status::Status;
use buddy_desktop_core::switch::Switch;
use buddy_desktop_core::text;
use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::app::{self, PET, Shared};

/// The item of the switch, `buddy desktop on` and `off`.
const ON: &str = "Show on this device";
const OFF: &str = "Show on this device (turned off now)";

/// The items that change, kept to change their text.
pub struct Menus {
    pub menu: Menu<Wry>,
    name: MenuItem<Wry>,
    drawn: MenuItem<Wry>,
    why_not: MenuItem<Wry>,
    data: MenuItem<Wry>,
    switch: CheckMenuItem<Wry>,
    hide: MenuItem<Wry>,
    sizes: [(Size, CheckMenuItem<Wry>); 3],
    autostart: CheckMenuItem<Wry>,
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let info = |id: &str, text: &str| MenuItem::with_id(app, id, text, false, None::<&str>);
    let action = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let name = info("name", "Buddy")?;
    let drawn = info("drawn", "Starting…")?;
    let why_not = info("why-not", "")?;
    let data = info("data", "Data directory: not known yet")?;
    let size = app.state::<Arc<Shared>>().lock().settings.size;
    let check = |id: &str, text: &str, checked| {
        CheckMenuItem::with_id(app, id, text, true, checked, None::<&str>)
    };
    let sizes = [
        (
            Size::Small,
            check("size-small", "Small", size == Size::Small)?,
        ),
        (
            Size::Medium,
            check("size-medium", "Medium", size == Size::Medium)?,
        ),
        (
            Size::Large,
            check("size-large", "Large", size == Size::Large)?,
        ),
    ];
    let size_menu =
        Submenu::with_items(app, "Size", true, &[&sizes[0].1, &sizes[1].1, &sizes[2].1])?;
    let switch = check("switch", ON, true)?;
    let hide = action("hide", "Hide for an hour")?;
    let is_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = check("autostart", "Open at login", is_enabled)?;
    let shell_home = action("shell-home", "Read BUDDY_HOME from your shell")?;
    let settings = action("settings", "Edit settings…")?;
    let restart = action("restart", "Restart")?;
    let quit = action("quit", "Quit Buddy")?;
    let separator = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(
        app,
        &[
            &name,
            &drawn,
            &why_not,
            &data,
            &separator()?,
            &size_menu,
            &switch,
            &hide,
            &autostart,
            &separator()?,
            &shell_home,
            &settings,
            &restart,
            &separator()?,
            &quit,
        ],
    )?;
    if !shell::CAN_ASK {
        menu.remove(&shell_home)?;
    }
    let _ = why_not.set_enabled(false);
    let mut tray = TrayIconBuilder::with_id("buddy")
        .tooltip("Buddy")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(on_menu);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(Menus {
        menu,
        name,
        drawn,
        why_not,
        data,
        switch,
        hide,
        sizes,
        autostart,
    });
    Ok(())
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    let shared = app.state::<Arc<Shared>>();
    match event.id.as_ref() {
        "size-small" => set_size(app, Size::Small),
        "size-medium" => set_size(app, Size::Medium),
        "size-large" => set_size(app, Size::Large),
        "switch" => {
            let switch = shared.lock().switch;
            // The click has already changed the mark. It follows once the command has worked.
            show_switch(app, switch);
            app::turn(app, !switch.is_on());
        }
        "hide" => {
            let is_hidden = shared.lock().hidden;
            app::set_hidden(app, !is_hidden);
        }
        "autostart" => {
            let launch = app.autolaunch();
            let wanted = !launch.is_enabled().unwrap_or(false);
            let _ = if wanted {
                launch.enable()
            } else {
                launch.disable()
            };
            let menus = app.state::<Menus>();
            let _ = menus
                .autostart
                .set_checked(launch.is_enabled().unwrap_or(false));
        }
        "shell-home" => read_shell_home(app),
        "settings" => edit_settings(app, &shared.settings_file),
        "restart" => shared.request_restart(),
        "quit" => app.exit(0),
        _ => {}
    }
}

fn set_size(app: &AppHandle, size: Size) {
    app::change_settings(app, |settings| settings.size = size);
    show_size(app);
}

/// Marks the size in the settings, which may have been edited in the file.
pub fn show_size(app: &AppHandle) {
    let size = app.state::<Arc<Shared>>().lock().settings.size;
    let menus = app.state::<Menus>();
    for (each, item) in &menus.sizes {
        let _ = item.set_checked(*each == size);
    }
}

/// Runs the user's shell once, only on this click, and takes its `BUDDY_HOME` into the settings.
fn read_shell_home(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
        let answer = match shell::ask(&shell) {
            Found::Set(home) => {
                app::change_settings(&app, |settings| settings.buddy_home = Some(home.clone()));
                app.state::<Arc<Shared>>().request_restart();
                format!(
                    "Your shell sets BUDDY_HOME to {}. The pet reads it now.",
                    home.display()
                )
            }
            Found::NotSet => {
                let shared = app.state::<Arc<Shared>>();
                let setting = shared.lock().settings.buddy_home.clone();
                match setting {
                    None => {
                        "Your shell sets no BUDDY_HOME, so the default data directory is right."
                            .into()
                    }
                    Some(home) => format!(
                        "Your shell sets no BUDDY_HOME, but the settings of the pet name {}. If that is wrong, remove buddy_home there.",
                        home.display()
                    ),
                }
            }
            Found::Relative(home) => format!(
                "Your shell sets BUDDY_HOME to {home}, which means another folder in each place. Set it to an absolute path."
            ),
            Found::Unknown => format!(
                "{} did not say whether it sets BUDDY_HOME. If you know that it does, set buddy_home in the settings yourself.",
                shell.display()
            ),
        };
        let answer = text::clean(&answer, text::LONGEST_LINE * 2);
        app::on_main(&app, move |app| app::tell(app, &answer));
    });
}

/// Opens the settings file in the text editor, written with the defaults first if there is none. Restart applies
/// what was changed.
fn edit_settings(app: &AppHandle, file: &Path) {
    if !file.exists() {
        let settings = app.state::<Arc<Shared>>().lock().settings.clone();
        let _ = settings.save(file);
    }
    #[cfg(target_os = "macos")]
    let opener = (
        "/usr/bin/open",
        vec!["-t".into(), file.as_os_str().to_owned()],
    );
    #[cfg(windows)]
    let opener = ("notepad.exe", vec![file.as_os_str().to_owned()]);
    #[cfg(not(any(windows, target_os = "macos")))]
    let opener = ("xdg-open", vec![file.as_os_str().to_owned()]);
    let _ = std::process::Command::new(opener.0).args(opener.1).spawn();
}

pub fn show_status(app: &AppHandle, status: Option<&Status>) {
    let Some(menus) = app.try_state::<Menus>() else {
        return;
    };
    let Some(status) = status else {
        let _ = menus.drawn.set_text("buddy status gave no answer");
        return;
    };
    let _ = menus.drawn.set_text(status.drawn_text());
    // With several pets of the user's own and none chosen, `buddy status` tells how to choose.
    let _ = menus
        .why_not
        .set_text(status.why_not.as_deref().unwrap_or(""));
    let data = status.data_directory.as_ref().map_or_else(
        || "Data directory: update buddy to see it".into(),
        |directory| format!("Data directory: {}", directory.display()),
    );
    let _ = menus.data.set_text(data);
}

pub fn show_name(app: &AppHandle, name: &str) {
    if let Some(menus) = app.try_state::<Menus>() {
        let _ = menus.name.set_text(name);
    }
    if let Some(window) = app.get_webview_window(PET) {
        let _ = window.set_title(name);
    }
}

/// Shows how `buddy desktop` is set. With an older `buddy` there is nothing to change.
pub fn show_switch(app: &AppHandle, switch: Switch) {
    if let Some(menus) = app.try_state::<Menus>() {
        let _ = menus.switch.set_checked(switch.is_on());
        let _ = menus.switch.set_enabled(switch.is_there());
        let _ = menus.switch.set_text(if switch.is_on() { ON } else { OFF });
    }
}

pub fn set_hidden(app: &AppHandle, is_hidden: bool) {
    if let Some(menus) = app.try_state::<Menus>() {
        let _ = menus.hide.set_text(if is_hidden {
            "Show Buddy"
        } else {
            "Hide for an hour"
        });
    }
}
