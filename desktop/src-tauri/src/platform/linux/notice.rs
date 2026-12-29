//! Notifications through the service `org.freedesktop.Notifications` on the session bus, which mako, dunst and the
//! desktops have. All of this runs on the main thread.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use buddy_desktop_core::remind::Notice;
use gtk::gio;
use gtk::glib;
use gtk::glib::variant::ToVariant;
use tauri::AppHandle;

use crate::app::go_to;

/// Its name, and that of its interface.
const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// In milliseconds. The service may have to start first.
const PATIENCE: i32 = 10_000;

thread_local! {
    static LISTENS: Cell<bool> = const { Cell::new(false) };
    /// The number that the service gave to each notification of this app, and the bottle to open.
    static SHOWN: RefCell<Vec<(u32, String)>> = const { RefCell::new(Vec::new()) };
}

/// Nobody has to be asked here.
pub fn ask_to_notify(_app: &AppHandle, _tells: bool) {}

pub fn notify(app: &AppHandle, notice: &Notice) {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return;
    };
    if !LISTENS.replace(true) {
        listen(&bus, app);
    }
    let hints = HashMap::from([("desktop-entry", "buddy-desktop".to_variant())]);
    // The body may hold markup, and the title not. A click on the whole notification is the action `default`.
    let body = glib::markup_escape_text(&notice.body);
    let actions = ["default", "Go to session"];
    let what = (
        "Buddy",
        0_u32,
        "buddy-desktop",
        notice.title.as_str(),
        body.as_str(),
        actions.as_slice(),
        hints,
        -1_i32,
    );
    let bottle = notice.id.clone();
    bus.call(
        Some(SERVICE),
        PATH,
        SERVICE,
        "Notify",
        Some(&what.to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        PATIENCE,
        gio::Cancellable::NONE,
        move |answer| match answer.map(|answer| answer.get::<(u32,)>()) {
            Ok(Some((number,))) => SHOWN.with_borrow_mut(|shown| shown.push((number, bottle))),
            Ok(None) => {}
            Err(e) => eprintln!("buddy-desktop: no notification: {e}"),
        },
    );
}

/// Goes to the session after a click on a notification of this app. The service may tell of those of other apps too.
fn listen(bus: &gio::DBusConnection, app: &AppHandle) {
    let app = app.clone();
    #[allow(deprecated)]
    bus.signal_subscribe(
        Some(SERVICE),
        Some(SERVICE),
        Some("ActionInvoked"),
        Some(PATH),
        None,
        gio::DBusSignalFlags::NONE,
        move |_, _, _, _, _, what| {
            let number = what.get::<(u32, String)>().map(|(number, _)| number);
            let bottle = SHOWN.with_borrow_mut(|shown| {
                let at = shown.iter().position(|(own, _)| Some(*own) == number)?;
                Some(shown.swap_remove(at).1)
            });
            if let Some(bottle) = bottle {
                go_to(&app, bottle);
            }
        },
    );
}
