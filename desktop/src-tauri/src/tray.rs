//! The menu, in the menu bar and at the pointer on a right click. What follows the state comes first, and `menu` of the
//! core crate decides what that is. The rest are the settings of this view. Another pet is chosen with `buddy look`, so
//! that every view on this device changes and all show the same one.
//!
//! The menu only shows. What a click does is in `actions`.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

use buddy_desktop_core::icon;
use buddy_desktop_core::menu::{self, Action, Choice, Entry, Fixed, Submenu as Wanted, Turn};
use buddy_desktop_core::shell;
use buddy_desktop_core::shortcut::CAN_TAKE;
use buddy_desktop_core::sizes;
use buddy_desktop_core::stream::Image;
use buddy_desktop_core::switch::Switch;
use buddy_desktop_core::update::Step;
use tauri::menu::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu,
};
use tauri::tray::{TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::platform;
use crate::state::Shared;
use crate::threads::on_main;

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
    effects: CheckMenuItem<Wry>,
    sizes: Mutex<Group>,
    autostart: CheckMenuItem<Wry>,
    shortcut: CheckMenuItem<Wry>,
    update: MenuItem<Wry>,
}

/// What follows the state.
#[derive(Default)]
struct Follows {
    /// The next evolution, and what a click on it asks for.
    begin: Option<(Choice, MenuItem<Wry>)>,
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
            Entry::Held(_) => Self::Marked(CheckMenuItem::new(app, "", false, true, None::<&str>)?),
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
            (Self::Marked(item), Entry::Held(text)) => {
                let _ = item.set_text(label(text));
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

/// Puts the icon there with its menu. `on_choice` hears of each click on an item, also in the menu at the pointer, and
/// `on_enter` that the cursor came onto the icon.
pub fn build(
    app: &AppHandle,
    on_choice: fn(&AppHandle, MenuEvent),
    on_enter: fn(&AppHandle),
) -> tauri::Result<()> {
    let action =
        |item: Fixed, text: &str| MenuItem::with_id(app, item.id(), text, true, None::<&str>);
    let check = |item: Fixed, text: &str, checked| {
        CheckMenuItem::with_id(app, item.id(), text, true, checked, None::<&str>)
    };
    // `show_sizes` fills it.
    let sizes = Group::new(app, "Size")?;
    // `follow` sets it, once `buddy status` has told how it is.
    let effects = check(Fixed::Effects, "Effects", false)?;
    effects.set_enabled(false)?;
    let switch = check(Fixed::Switch, ON, true)?;
    let is_enabled = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart = check(Fixed::Autostart, "Open at login", is_enabled)?;
    // `shortcut::follow` gives it its text.
    let shortcut = check(Fixed::Shortcut, "", false)?;
    let shell_home = action(Fixed::ShellHome, "Read BUDDY_HOME from your shell")?;
    let settings = action(Fixed::Settings, "Edit settings…")?;
    // `show_update` changes its text.
    let update = action(Fixed::Update, &Step::Idle.item().0)?;
    let restart = action(Fixed::Restart, "Restart")?;
    let quit = action(Fixed::Quit, "Quit Buddy")?;
    let separator = || PredefinedMenuItem::separator(app);
    let menu = Menu::with_items(
        app,
        &[
            &separator()?,
            &sizes.menu,
            &effects,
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
        .on_menu_event(on_choice)
        .on_tray_icon_event(move |tray, event| {
            // Before a click. On Linux, no icon tells of it.
            if let TrayIconEvent::Enter { .. } = event {
                on_enter(tray.app_handle());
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
        effects,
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

/// Shows the sizes by the settings, which may have been edited in the file.
pub fn show_sizes(app: &AppHandle) {
    let wanted = sizes::submenu(app.state::<Arc<Shared>>().lock().settings.now());
    lock(&app.state::<Menus>().sizes).follow(app, &wanted);
}

/// Shows which key goes to the next session, and whether it is turned on.
pub fn show_shortcut(app: &AppHandle, title: &str, is_on: bool) {
    let menus = app.state::<Menus>();
    let _ = menus.shortcut.set_text(title);
    let _ = menus.shortcut.set_checked(is_on);
}

/// Shows whether the app opens at login.
pub fn show_autostart(app: &AppHandle, is_on: bool) {
    let _ = app.state::<Menus>().autostart.set_checked(is_on);
}

/// Shows how far a look for updates is.
pub fn show_update(app: &AppHandle, step: Step) {
    let menus = app.state::<Menus>();
    let (text, is_enabled) = step.item();
    let _ = menus.update.set_text(text);
    let _ = menus.update.set_enabled(is_enabled);
}

/// Has the menu show what follows the state as it is now.
pub fn follow(app: &AppHandle) {
    show_sizes(app);
    let menus = app.state::<Menus>();
    let contents = app.state::<Arc<Shared>>().lock().page.shown_menu.clone();
    let _ = menus.effects.set_checked(contents.effects == Some(true));
    let _ = menus.effects.set_enabled(contents.effects.is_some());
    let mut follows = lock(&menus.follows);
    let Follows {
        begin,
        lines,
        actions,
        groups,
    } = &mut *follows;
    follow_begin(app, &menus.menu, begin, contents.begin.as_ref());
    let first = usize::from(begin.is_some());
    if lines.len() != contents.lines.len() && may_change(app) {
        let _ = resize(app, &menus.menu, lines, first, contents.lines.len());
    }
    if lines.len() == contents.lines.len() {
        for (item, text) in lines.iter().zip(&contents.lines) {
            let _ = item.set_text(label(text));
        }
    }
    // Below the lines and a separator come the actions and then the submenus, in this order. Each is put in only the
    // first time.
    let top = first + lines.len() + 1;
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

/// Has the menu begin with the next evolution, if there is one.
fn follow_begin(
    app: &AppHandle,
    menu: &Menu<Wry>,
    shown: &mut Option<(Choice, MenuItem<Wry>)>,
    wanted: Option<&Action>,
) {
    let now = shown.as_ref().map(|(choice, _)| choice);
    match menu::turn(now, wanted, may_change(app)) {
        Turn::Wait => return,
        Turn::Keep => {}
        Turn::Replace => {
            if let Some((_, item)) = shown.take() {
                let _ = menu.remove(&item);
            }
            *shown = wanted.and_then(|wanted| {
                let item = new_action(app, menu, wanted, 0).ok()?;
                Some((wanted.choice.clone(), item))
            });
        }
    }
    if let (Some((_, item)), Some(wanted)) = (shown, wanted) {
        let _ = item.set_text(label(&wanted.text));
        let _ = item.set_enabled(wanted.is_enabled);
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

/// Has the menu have that many lines, from `first` on.
fn resize(
    app: &AppHandle,
    menu: &Menu<Wry>,
    items: &mut Vec<MenuItem<Wry>>,
    first: usize,
    wanted: usize,
) -> tauri::Result<()> {
    while items.len() < wanted {
        let item = MenuItem::new(app, "", false, None::<&str>)?;
        menu.insert(&item, first + items.len())?;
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
    if begin_menu(app).is_some() {
        open();
        end_menu(app);
    }
}

/// The first half of `with_menu`, for who opens the menu in a way of its own: the menu, or `None` if it is open.
pub fn begin_menu(app: &AppHandle) -> Option<Menu<Wry>> {
    let is_open = app
        .state::<Arc<Shared>>()
        .has_menu
        .swap(true, Ordering::AcqRel);
    (!is_open).then(|| app.state::<Menus>().menu.clone())
}

/// The second half, once the menu has closed.
pub fn end_menu(app: &AppHandle) {
    app.state::<Arc<Shared>>()
        .has_menu
        .store(false, Ordering::Release);
    // What came meanwhile.
    follow(app);
}
