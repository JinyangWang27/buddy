//! What the page draws, and what it tells the user in the bubble. While the pet does not show, a window tells it.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use buddy_desktop_core::menu::Facts;
use buddy_desktop_core::open::Outcome;
use buddy_desktop_core::place::{Canvas, Sides};
use buddy_desktop_core::stream::{Level, Phase, Shown, State};
use buddy_desktop_core::{menu, resize};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::DialogExt;

use crate::shared::{Inner, PET, Shared, on_main};
use crate::{desk, platform, supervisor, tray};

/// What the page draws. It keeps nothing itself but the pictures of the current stream.
#[derive(Clone, Serialize)]
struct View {
    generation: u64,
    phase: &'static str,
    reason: Option<String>,
    image: Option<ImageView>,
    name: Option<String>,
    level: Option<Level>,
    /// What this level unlocked, if it rose to it.
    news: Option<String>,
    state: Option<State>,
    /// A line of text beside the pet.
    line: Option<String>,
    sides: Sides,
    /// Where in the window the pet stands. Without it, the page fills the window.
    canvas: Option<Canvas>,
    /// While the pet is dragged, only its picture changes, so that it does not slip in a window that is not placed.
    dragging: bool,
    /// The height the pet aims for, in CSS pixels.
    size: u32,
    /// While the user gives it another one, the height to keep room for.
    room: Option<u32>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ImageView {
    /// Pixels to draw once.
    Frame {
        width: u32,
        height: u32,
        pixels: String,
        /// Whether its pixels stay square, as those of a species.
        sharp: bool,
    },
    /// A picture that the page has.
    Picture { id: u64 },
}

#[derive(Clone, Serialize)]
struct PictureView {
    generation: u64,
    id: u64,
    width: u32,
    height: u32,
    pixels: String,
}

fn view(inner: &Inner) -> View {
    let stream = &inner.stream;
    let (phase, reason) = match &stream.phase {
        Phase::Starting(_) => ("starting", None),
        Phase::Live => ("live", None),
        Phase::Stale(fault) => ("stale", Some(fault.to_string())),
    };
    let image = match stream.shown {
        Some(Shown::Picture(id)) => Some(ImageView::Picture { id }),
        // Also the last picture of the stream before this one, which the page no longer has by its number.
        _ => stream.image().map(|image| ImageView::Frame {
            width: image.width,
            height: image.height,
            pixels: image.pixels.clone(),
            sharp: stream.is_frame(),
        }),
    };
    View {
        generation: stream.generation,
        phase,
        reason,
        image,
        name: stream.name(),
        level: stream.level.clone(),
        news: inner
            .news
            .as_ref()
            .filter(|news| Some(news.level) == stream.level.as_ref().map(|level| level.level))
            .map(|news| news.text.clone()),
        state: stream.state.clone(),
        // What the user has just asked for, and then what they have to mend.
        line: inner.update.line().or_else(|| {
            let line = inner.settings_error.as_ref();
            line.or(inner.shortcut_error.as_ref())
                .or(stream.notice.as_ref())
                .or(inner.hint.as_ref())
                .cloned()
        }),
        sides: inner.sides,
        canvas: inner.canvas,
        dragging: inner.dragging.is_some(),
        size: match &inner.resizing {
            Some(resizing) => resizing.height(),
            None => inner.settings.pet_height(),
        },
        room: inner.resizing.map(|_| resize::MOST),
    }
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
            .filter_map(|id| {
                let image = inner.stream.pictures.get(&id)?;
                Some(PictureView {
                    generation: inner.stream.generation,
                    id,
                    width: image.width,
                    height: image.height,
                    pixels: image.pixels.clone(),
                })
            })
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

/// Shows it in the bubble for a while. While the pet is not there, as after a choice in the menu at the icon, a window
/// says it, but only what the user would not see by itself, and one at a time: a key is quickly pressed again.
pub fn show_outcome(app: &AppHandle, outcome: Outcome) {
    if is_visible(app) {
        let _ = app.emit_to(PET, "opened", outcome);
    } else if let Some(note) = outcome.note
        && !outcome.is_there
    {
        let mut lines = outcome.lines.into_iter().take(1).collect::<Vec<_>>();
        lines.push(note);
        let text = lines.join("\n");
        let shared = app.state::<Arc<Shared>>();
        if std::mem::replace(&mut shared.lock().is_telling, true) {
            return;
        }
        let handle = app.clone();
        app.dialog().message(text).title("Buddy").show(move |_| {
            handle.state::<Arc<Shared>>().lock().is_telling = false;
        });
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
