//! The menu, in the menu bar and at the pointer on a right click. Its first lines tell about the Buddy, as `menu` of the
//! core crate words them, and the rest are the settings of this view. Another pet is chosen with `buddy look`, so that
//! every view on this device changes and all show the same one.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

use buddy_desktop_core::look::{Look, Looks};
use buddy_desktop_core::settings::Size;
use buddy_desktop_core::shell::{self, Found};
use buddy_desktop_core::switch::Switch;
use buddy_desktop_core::text;
use tauri::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::app::{self, Shared};
use crate::supervisor;

/// The item of the switch, `buddy desktop on` and `off`.
const ON: &str = "Show on this device";
const OFF: &str = "Show on this device (turned off now)";

/// The items that change, kept to change their text.
pub struct Menus {
    pub menu: Menu<Wry>,
    /// Those at the top, which only tell something. What each says is decided in `menu` of the core crate.
    lines: Mutex<Vec<MenuItem<Wry>>>,
    switch: CheckMenuItem<Wry>,
    hide: MenuItem<Wry>,
    sizes: [(Size, CheckMenuItem<Wry>); 3],
    autostart: CheckMenuItem<Wry>,
    look_menu: Submenu<Wry>,
    looks: Mutex<LookItems>,
}

/// What the menu offers to look like.
#[derive(Default)]
struct LookItems {
    all: Vec<(Look, CheckMenuItem<Wry>)>,
    drawn: Option<Look>,
}

fn lock<T>(items: &Mutex<T>) -> MutexGuard<'_, T> {
    items
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let action = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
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
    // Empty and gray until `buddy status` says what there is.
    let look_menu = Submenu::new(app, "Change pet", false)?;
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
            &separator()?,
            &look_menu,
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
    let mut tray = TrayIconBuilder::with_id("buddy")
        .tooltip("Buddy")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(on_menu)
        .on_tray_icon_event(|tray, event| {
            // Before a click. On Linux, no icon tells of it.
            if let TrayIconEvent::Enter { .. } = event {
                supervisor::ask_status_soon(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(Menus {
        menu,
        lines: Mutex::default(),
        switch,
        hide,
        sizes,
        autostart,
        look_menu,
        looks: Mutex::default(),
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
        _ => choose_look(app, &event.id),
    }
}

/// Does nothing if no look has this item.
fn choose_look(app: &AppHandle, id: &MenuId) {
    let menus = app.state::<Menus>();
    // The click has already changed the mark. It follows once the command has worked.
    show_drawn(&menus);
    let chosen = {
        let looks = lock(&menus.looks);
        let mut all = looks.all.iter();
        all.find(|(_, item)| item.id() == id)
            .map(|(look, _)| look.clone())
    };
    if let Some(look) = chosen {
        app::change_look(app, look);
    }
}

/// Marks what is drawn now.
fn show_drawn(menus: &Menus) {
    let looks = lock(&menus.looks);
    for (look, item) in &looks.all {
        let _ = item.set_checked(looks.drawn.as_ref() == Some(look));
    }
}

/// Offers the looks that `buddy status` named last. An older `buddy` names none, and then the item is gray.
pub fn show_looks(app: &AppHandle) {
    let menus = app.state::<Menus>();
    let new: Option<Looks> = {
        let shared = app.state::<Arc<Shared>>();
        let inner = shared.lock();
        inner
            .status
            .answer()
            .and_then(|status| status.looks.clone())
    };
    let all = new.as_ref().map(Looks::all).unwrap_or_default();
    let is_same = {
        let looks = lock(&menus.looks);
        looks.all.iter().map(|(look, _)| look).eq(&all)
    };
    if !is_same {
        if !may_change(app) {
            return;
        }
        let items = offer(app, &menus.look_menu, all).unwrap_or_default();
        let _ = menus.look_menu.set_enabled(!items.is_empty());
        lock(&menus.looks).all = items;
    }
    lock(&menus.looks).drawn = new.map(|new| new.drawn);
    show_drawn(&menus);
}

/// Fills the submenu anew: the species, a line and the user's own pets.
fn offer(
    app: &AppHandle,
    menu: &Submenu<Wry>,
    all: Vec<Look>,
) -> tauri::Result<Vec<(Look, CheckMenuItem<Wry>)>> {
    while menu.remove_at(0)?.is_some() {}
    let mut items: Vec<(Look, CheckMenuItem<Wry>)> = Vec::new();
    for look in all {
        let is_first_pet = matches!(look, Look::Pet { .. })
            && matches!(items.last(), Some((Look::Species { .. }, _)));
        if is_first_pet {
            menu.append(&PredefinedMenuItem::separator(app)?)?;
        }
        let item =
            CheckMenuItem::with_id(app, look.item(), look.title(), true, false, None::<&str>)?;
        menu.append(&item)?;
        items.push((look, item));
    }
    Ok(items)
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

/// Shows the lines that hold now.
pub fn show_lines(app: &AppHandle) {
    let menus = app.state::<Menus>();
    let texts = app.state::<Arc<Shared>>().lock().shown_lines.clone();
    let mut items = lock(&menus.lines);
    if texts.len() != items.len() && may_change(app) {
        let _ = resize(app, &menus.menu, &mut items, texts.len());
    }
    if texts.len() == items.len() {
        for (item, text) in items.iter().zip(texts) {
            // A single one would mark a letter for the keyboard, as in a name like "Tom & Jerry".
            let _ = item.set_text(text.replace('&', "&&"));
        }
    }
}

/// Has the menu begin with that many lines.
fn resize(
    app: &AppHandle,
    menu: &Menu<Wry>,
    items: &mut Vec<MenuItem<Wry>>,
    wanted: usize,
) -> tauri::Result<()> {
    while items.len() < wanted {
        let item = MenuItem::new(app, "", false, None::<&str>)?;
        menu.insert(&item, items.len())?;
        items.push(item);
    }
    while items.len() > wanted
        && let Some(item) = items.pop()
    {
        menu.remove(&item)?;
    }
    Ok(())
}

/// Whether items may come and go now. They do not while the menu is open at the pointer, where another one would slip
/// under the cursor. Whatever changes them is called again once the menu closes. Of the menu at the icon, nothing tells
/// whether it is open.
fn may_change(app: &AppHandle) -> bool {
    !app.state::<Arc<Shared>>().has_menu.load(Ordering::Acquire)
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
