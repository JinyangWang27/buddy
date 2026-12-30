//! What the page draws, and what it tells the user in the bubble. While the pet does not show, a window tells it.
//! What that is, `view` of the core decides.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use buddy_desktop_core::menu::{self, Facts};
use buddy_desktop_core::open::Outcome;
use buddy_desktop_core::view::{self, PictureView, Telling, Texts, View};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::state::{Inner, PET, Shared};
use crate::threads::on_main;
use crate::{desk, platform, supervisor, tray};

fn view(inner: &Inner) -> View {
    view::view(&view::Facts {
        stream: &inner.stream,
        news: inner.news.as_ref(),
        texts: Texts {
            update: inner.update.line(),
            settings_error: inner.settings_error.as_ref(),
            shortcut_error: inner.shortcut_error.as_ref(),
            hint: inner.hint.as_ref(),
        },
        sides: inner.sides,
        canvas: inner.canvas,
        is_dragged: inner.dragging.is_some(),
        resizing: inner.resizing,
        pet_height: inner.settings.pet_height(),
    })
}

/// Sends the page the view as it is once the main thread gets to it, with the pictures it lacks before it. All views
/// go this way, so none can overtake a newer one. The caller must not hold the lock.
pub fn publish(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    if !shared.is_publishing.swap(true, Ordering::AcqRel) {
        on_main(app, publish_now);
    }
}

fn publish_now(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    // First, so that a change from now on is sent again.
    shared.is_publishing.store(false, Ordering::Release);
    let (pictures, view, name, is_new_menu, begins) = {
        let mut inner = shared.lock();
        let unsent = std::mem::take(&mut inner.unsent);
        let pictures: Vec<_> = unsent
            .into_iter()
            .filter_map(|id| PictureView::of(&inner.stream, id))
            .collect();
        let facts = Facts {
            stream: &inner.stream,
            status: &inner.status,
            hiding: inner.hiding.as_ref(),
            remind_after: inner.settings.remind_after,
        };
        let (name, contents) = (menu::known_name(&facts), menu::contents(&facts));
        let is_new_name = name.is_some() && name != inner.shown_name;
        if is_new_name {
            inner.shown_name.clone_from(&name);
        }
        let is_new_menu = contents != inner.shown_menu;
        if is_new_menu {
            inner.shown_menu = contents;
        }
        let has_something = inner.stream.is_live() || inner.stream.is_stale();
        let begins = has_something && !inner.has_begun;
        inner.has_begun |= has_something;
        let name = name.filter(|_| is_new_name);
        (pictures, view(&inner), name, is_new_menu, begins)
    };
    for picture in pictures {
        let _ = app.emit_to(PET, "picture", picture);
    }
    let _ = app.emit_to(PET, "view", view);
    if let Some(name) = name
        && let Some(window) = app.get_webview_window(PET)
    {
        let _ = window.set_title(&name);
    }
    if is_new_menu {
        tray::follow(app);
    }
    if begins {
        desk::settle(app);
    }
    platform::follow_view();
}

/// Shows it in the bubble for a while, or in a window while the pet is not there. That is one at a time: a key is
/// quickly pressed again.
pub fn show_outcome(app: &AppHandle, outcome: Outcome) {
    match Telling::of(outcome, is_visible(app)) {
        Telling::Bubble(outcome) => {
            let _ = app.emit_to(PET, "opened", outcome);
        }
        Telling::Window(text) => {
            let shared = app.state::<Arc<Shared>>();
            if std::mem::replace(&mut shared.lock().is_telling, true) {
                return;
            }
            let handle = app.clone();
            app.dialog().message(text).title("Buddy").show(move |_| {
                handle.state::<Arc<Shared>>().lock().is_telling = false;
            });
        }
        Telling::Nothing => {}
    }
}

pub fn is_visible(app: &AppHandle) -> bool {
    app.get_webview_window(PET)
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

/// Tells the user something as the answer to what they did.
pub fn tell(app: &AppHandle, text: &str) {
    show_outcome(app, Outcome::note(text));
}

/// The cursor came onto the pet or left it.
pub fn hover(app: &AppHandle, is_over: bool) {
    let _ = app.emit_to(PET, "hover", is_over);
    if is_over {
        // A right click may follow.
        supervisor::ask_status_soon(app);
    }
}
