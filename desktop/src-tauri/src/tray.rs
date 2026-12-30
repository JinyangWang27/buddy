//! The menu, in the menu bar and at the pointer on a right click. What follows the state comes first, and `menu` of the
//! core crate decides what that is. The rest are the settings of this view. Another pet is chosen with `buddy look`, so
//! that every view on this device changes and all show the same one.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

use buddy_desktop_core::icon;
use buddy_desktop_core::menu::{Action, Choice, Entry, Submenu as Wanted};
use buddy_desktop_core::shell::{self, Found};
use buddy_desktop_core::shortcut::CAN_TAKE;
use buddy_desktop_core::sizes;
use buddy_desktop_core::stream::Image;
use buddy_desktop_core::switch::Switch;
use buddy_desktop_core::text;
use buddy_desktop_core::update::Step;
use tauri::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::choice::choose;
use crate::page::tell;
use crate::settings::change_settings;
use crate::shared::{Shared, on_main};
use crate::showing::turn;
use crate::{platform, shortcut, supervisor, update};

/// The one icon.
const TRAY: &str = "buddy";

/// The item of the switch, `buddy desktop on` and `off`.
const ON: &str = "Show on this device";
const OFF: &str = "Show on this device (turned off now)";

/// The items that change, kept to change their text.
pub struct Menus {
    pub menu: Menu<Wry>,
    follows: Mutex<Follows>,
    switch: CheckMenuItem<Wry>,
    sizes: Mutex<Group>,
    autostart: CheckMenuItem<Wry>,
    shortcut: CheckMenuItem<Wry>,
    update: MenuItem<Wry>,
}

/// What follows the state.
#[derive(Default)]
struct Follows {
    lines: Vec<MenuItem<Wry>>,
    actions: Vec<MenuItem<Wry>>,
    groups: Vec<Group>,
}

struct Group {
    menu: Submenu<Wry>,
    entries: Vec<(Entry, Item)>,
}

enum Item {
    Plain(MenuItem<Wry>),
    Marked(CheckMenuItem<Wry>),
    Separator(PredefinedMenuItem<Wry>),
}

impl Item {
    fn new(app: &AppHandle, entry: &Entry) -> tauri::Result<Self> {
        Ok(match entry {
            Entry::Separator => Self::Separator(PredefinedMenuItem::separator(app)?),
            Entry::Text(_) => Self::Plain(MenuItem::new(app, "", false, None::<&str>)?),
            Entry::Choice { choice, mark, .. } => match mark {
                None => Self::Plain(MenuItem::with_id(app, choice.id(), "", true, None::<&str>)?),
                Some(mark) => Self::Marked(CheckMenuItem::with_id(
                    app,
                    choice.id(),
                    "",
                    true,
                    *mark,
                    None::<&str>,
                )?),
            },
        })
    }

    fn as_item(&self) -> &dyn IsMenuItem<Wry> {
        match self {
            Self::Plain(item) => item,
            Self::Marked(item) => item,
            Self::Separator(item) => item,
        }
    }

    fn show(&self, entry: &Entry) {
        match (self, entry) {
            (Self::Plain(item), Entry::Text(text) | Entry::Choice { text, .. }) => {
                let _ = item.set_text(label(text));
            }
            (Self::Marked(item), Entry::Choice { text, mark, .. }) => {
                let _ = item.set_text(label(text));
                let _ = item.set_checked(*mark == Some(true));
            }
            _ => {}
        }
    }
}

/// A single ampersand would mark a letter for the keyboard, as in a name like "Tom & Jerry".
fn label(text: &str) -> String {
    text.replace('&', "&&")
}

fn lock<T>(items: &Mutex<T>) -> MutexGuard<'_, T> {
    items
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let action = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let check = |id: &str, text: &str, checked| {
        CheckMenuItem::with_id(app, id, text, true, checked, None::<&str>)
    };
    // `show_sizes` fills it.
    let sizes = Group::new(app, "Size")?;
    let switch = check("switch", ON, true)?;
    let is_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = check("autostart", "Open at login", is_enabled)?;
    // `shortcut::follow` gives it its text.
    let shortcut = check("shortcut", "", false)?;
    let shell_home = action("shell-home", "Read BUDDY_HOME from your shell")?;
    let settings = action("settings", "Edit settings…")?;
    // `show_update` changes its text.
    let update = action("update", &Step::Idle.item().0)?;
    let restart = action("restart", "Restart")?;
    let quit = action("quit", "Quit Buddy")?;
    let separator = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(
        app,
        &[
            &separator()?,
            &sizes.menu,
            &switch,
            &autostart,
            &shortcut,
            &separator()?,
            &shell_home,
            &settings,
            &update,
            &restart,
            &separator()?,
            &quit,
        ],
    )?;
    if !CAN_TAKE {
        menu.remove(&shortcut)?;
    }
    if !shell::CAN_ASK {
        menu.remove(&shell_home)?;
    }
    let mut tray = TrayIconBuilder::with_id(TRAY)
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
    // Until the stream says how the pet looks, and with a `buddy` that does not say it.
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    app.manage(Menus {
        menu,
        follows: Mutex::default(),
        switch,
        sizes: Mutex::new(sizes),
        autostart,
        shortcut,
        update,
    });
    show_sizes(app);
    Ok(())
}

/// Has the icon show this pet, which it does until another one is drawn. It neither moves nor turns gray, and stays while
/// the pet is hidden.
pub fn draw(app: &AppHandle, still: &Image) {
    let Some(icon) = icon::icon(still, platform::ICON) else {
        return;
    };
    on_main(app, move |app| {
        if let Some(tray) = app.tray_by_id(TRAY) {
            let image = tauri::image::Image::new_owned(icon.pixels, icon.side, icon.side);
            let _ = tray.set_icon(Some(image));
        }
    });
}

fn on_menu(app: &AppHandle, event: MenuEvent) {
    let shared = app.state::<Arc<Shared>>();
    match event.id.as_ref() {
        "switch" => {
            let switch = shared.lock().switch;
            // The click has already changed the mark. It follows once the command has worked.
            show_switch(app, switch);
            turn(app, !switch.is_on());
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
        "shortcut" => shortcut::toggle(app),
        "shell-home" => read_shell_home(app),
        "settings" => edit_settings(app, &shared.settings_file),
        "update" => update::check(app),
        "restart" => shared.request_restart(),
        "quit" => app.exit(0),
        id => {
            if let Some(choice) = Choice::of(id) {
                // The click has already changed the mark. It follows what comes of the choice.
                follow(app);
                choose(app, choice);
            }
        }
    }
}

/// Shows the sizes by the settings, which may have been edited in the file.
pub fn show_sizes(app: &AppHandle) {
    let wanted = sizes::submenu(&app.state::<Arc<Shared>>().lock().settings);
    lock(&app.state::<Menus>().sizes).follow(app, &wanted);
}

/// Shows which key goes to the next session, and whether it is turned on.
pub fn show_shortcut(app: &AppHandle, title: &str, is_on: bool) {
    let menus = app.state::<Menus>();
    let _ = menus.shortcut.set_text(title);
    let _ = menus.shortcut.set_checked(is_on);
}

/// Shows how far a look for updates is.
pub fn show_update(app: &AppHandle, step: Step) {
    let menus = app.state::<Menus>();
    let (text, is_enabled) = step.item();
    let _ = menus.update.set_text(text);
    let _ = menus.update.set_enabled(is_enabled);
}

/// Runs the user's shell once, only on this click, and takes its `BUDDY_HOME` into the settings.
fn read_shell_home(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
        let answer = match shell::ask(&shell) {
            Found::Set(home) => {
                change_settings(&app, |settings| settings.buddy_home = Some(home.clone()));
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
        on_main(&app, move |app| tell(app, &answer));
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

/// Has the menu show what follows the state as it is now.
pub fn follow(app: &AppHandle) {
    show_sizes(app);
    let menus = app.state::<Menus>();
    let contents = app.state::<Arc<Shared>>().lock().shown_menu.clone();
    let mut follows = lock(&menus.follows);
    let Follows {
        lines,
        actions,
        groups,
    } = &mut *follows;
    if lines.len() != contents.lines.len() && may_change(app) {
        let _ = resize(app, &menus.menu, lines, contents.lines.len());
    }
    if lines.len() == contents.lines.len() {
        for (item, text) in lines.iter().zip(&contents.lines) {
            let _ = item.set_text(label(text));
        }
    }
    // Below the lines and a separator come the actions and then the submenus, in this order. Each is put in only the
    // first time.
    let top = lines.len() + 1;
    for (at, wanted) in contents.actions.iter().enumerate() {
        if at == actions.len() {
            let Ok(item) = new_action(app, &menus.menu, wanted, top + at) else {
                return;
            };
            actions.push(item);
        }
        let _ = actions[at].set_text(label(&wanted.text));
        let _ = actions[at].set_enabled(wanted.is_enabled);
    }
    let top = top + actions.len();
    for (at, wanted) in contents.submenus.iter().enumerate() {
        if at == groups.len() {
            let Ok(group) = Group::new(app, wanted.title) else {
                return;
            };
            if menus.menu.insert(&group.menu, top + at).is_err() {
                return;
            }
            groups.push(group);
        }
        groups[at].follow(app, wanted);
    }
}

fn new_action(
    app: &AppHandle,
    menu: &Menu<Wry>,
    action: &Action,
    at: usize,
) -> tauri::Result<MenuItem<Wry>> {
    let item = MenuItem::with_id(app, action.choice.id(), "", action.is_enabled, None::<&str>)?;
    menu.insert(&item, at)?;
    Ok(item)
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

impl Group {
    fn new(app: &AppHandle, title: &str) -> tauri::Result<Self> {
        Ok(Self {
            menu: Submenu::new(app, title, false)?,
            entries: Vec::new(),
        })
    }

    fn follow(&mut self, app: &AppHandle, wanted: &Wanted) {
        let pairs = self.entries.iter().zip(&wanted.entries);
        let same = pairs
            .take_while(|((entry, _), wanted)| entry.is_same_item(wanted))
            .count();
        if same < self.entries.len().max(wanted.entries.len()) {
            if !may_change(app) {
                return;
            }
            let _ = self.refill(app, same, &wanted.entries);
            let _ = self.menu.set_enabled(!self.entries.is_empty());
        }
        for ((entry, item), wanted) in self.entries.iter_mut().zip(&wanted.entries) {
            entry.clone_from(wanted);
            item.show(entry);
        }
    }

    /// Puts in what is wanted, and leaves the first `same` items alone. So in a menu at the icon that is open, nothing
    /// above the first change moves.
    fn refill(&mut self, app: &AppHandle, same: usize, wanted: &[Entry]) -> tauri::Result<()> {
        while self.entries.len() > same {
            self.menu.remove_at(self.entries.len() - 1)?;
            self.entries.pop();
        }
        for entry in &wanted[same..] {
            let item = Item::new(app, entry)?;
            self.menu.append(item.as_item())?;
            self.entries.push((entry.clone(), item));
        }
        Ok(())
    }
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

/// Opens the menu at the pointer, unless it is open. Opening it returns once it is closed. A second one meanwhile
/// would end the app: `muda` borrows the menu for as long as it is open.
pub fn with_menu(app: &AppHandle, open: impl FnOnce()) {
    let shared = app.state::<Arc<Shared>>();
    if !shared.has_menu.swap(true, Ordering::AcqRel) {
        open();
        shared.has_menu.store(false, Ordering::Release);
        // What came meanwhile.
        follow(app);
    }
}
