//! What the page draws, and what it tells the user in the bubble. What that is, `view` of the core decides.

use std::sync::Arc;

use buddy_desktop_core::again::Again;
use buddy_desktop_core::menu::{self, Facts};
use buddy_desktop_core::open::Outcome;
use buddy_desktop_core::view::{self, PictureView, Texts, View};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::{Inner, PET, Shared};

fn view(inner: &Inner) -> View {
    view::view(&view::Facts {
        stream: &inner.stream,
        news: inner.settings.news.as_ref(),
        texts: Texts {
            update: inner.update.step.line(),
            settings_error: inner.settings.error.as_ref(),
            shortcut_error: inner.shortcut.error.as_ref(),
            hint: inner.status.hint.as_ref(),
        },
        sides: inner.desk.sides,
        canvas: inner.desk.canvas,
        is_hidden: inner.showing.hiding.is_some() || !inner.showing.switch.is_on(),
        is_dragged: inner.pointer.dragging.is_some(),
        resizing: inner.desk.resizing,
        pet_height: inner.settings.now.pet_height(),
    })
}

/// What has to follow a view that was sent.
pub struct Sent {
    /// The menu holds something else now, in `shown_menu`.
    pub is_new_menu: bool,
    /// It is the first view with something to show.
    pub begins: bool,
}

/// Sends the page the view as it is, with the pictures it lacks before it. Only `present::publish` calls it.
pub fn send(app: &AppHandle) -> Sent {
    let shared = app.state::<Arc<Shared>>();
    let (pictures, view, name, is_new_menu, begins) = {
        let mut inner = shared.lock();
        let unsent = std::mem::take(&mut inner.page.unsent);
        let pictures: Vec<_> = unsent
            .into_iter()
            .filter_map(|id| PictureView::of(&inner.stream, id))
            .collect();
        let facts = Facts {
            stream: &inner.stream,
            status: &inner.status.last,
            hiding: inner.showing.hiding.as_ref(),
            is_on: inner.showing.switch.is_on(),
            remind_after: inner.settings.now.remind_after,
        };
        let (name, contents) = (menu::known_name(&facts), menu::contents(&facts));
        let is_new_name = name.is_some() && name != inner.page.shown_name;
        if is_new_name {
            inner.page.shown_name.clone_from(&name);
        }
        let is_new_menu = contents != inner.page.shown_menu;
        if is_new_menu {
            inner.page.shown_menu = contents;
        }
        let has_something = inner.stream.is_live() || inner.stream.is_stale();
        let begins = has_something && !inner.page.has_begun;
        inner.page.has_begun |= has_something;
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
    Sent {
        is_new_menu,
        begins,
    }
}

/// Shows what came of a click in the bubble, for a while.
pub fn show_opened(app: &AppHandle, outcome: Outcome) {
    let _ = app.emit_to(PET, "opened", outcome);
}

/// Has the page play an evolution once more. It does so only while the pet shows.
pub fn show_again(app: &AppHandle, again: Again) {
    let _ = app.emit_to(PET, "again", again);
}

/// Tells the page that the cursor came onto the pet or left it.
pub fn show_hover(app: &AppHandle, is_over: bool) {
    let _ = app.emit_to(PET, "hover", is_over);
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Instant, SystemTime};

    use buddy_desktop_core::hide::Hiding;

    use super::*;

    #[test]
    fn the_page_hears_that_the_pet_is_hidden_by_the_menu_or_the_switch() {
        // Files that are not there.
        let shared = Shared::new(PathBuf::new(), PathBuf::new());
        let mut inner = shared.lock();
        assert!(!view(&inner).hidden);
        inner.showing.hiding = Some(Hiding::new(30, (Instant::now(), SystemTime::now())));
        assert!(view(&inner).hidden);
        inner.showing.hiding = None;
        inner.showing.switch.set(false);
        assert!(view(&inner).hidden);
    }
}
