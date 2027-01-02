//! The pet as two surfaces above all windows, at the same place and of the same size.
//!
//! - **The page** is Tauri's window. It draws and never takes the mouse.
//! - **The glove** lies over it, draws nothing and takes the mouse, only where the page has drawn something. For the
//!   rest of it, the compositor sends the mouse to the window below, so nobody has to ask where the cursor is. While
//!   the button is held, it takes the mouse everywhere, see `shape`.
//!
//! **During a drag, the page moves and the glove stays.** Wayland reports the mouse relative to the surface that was
//! pressed. If that one moved along, each report would be relative to a place that may have changed since, and the
//! pet would jump. The other way out, one surface as large as the monitor, is drawn whole for each frame of the pet.
//!
//! Both have room for all texts, so that nothing moves when a bubble opens. All of this runs on the main thread. The
//! stage is never borrowed while GTK is told to show, hide or move something, since that can call back at once.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use buddy_desktop_core::aim::Drag;
use buddy_desktop_core::hit;
use buddy_desktop_core::place::{self, Canvas, Point, Screen};
use gtk::cairo::{RectangleInt, Region};
use gtk::prelude::*;
use gtk::{gdk, glib};
use tauri::{AppHandle, LogicalPosition, Manager, WindowEvent};

use super::shell;
use crate::platform::{Calls, calls};
use crate::state::{PET, Shared};

/// How far a press may move before it is a drag, as in `main.js`.
const DRAG: f64 = 4.0;
/// How often to look whether the menu is still there while it is open.
const MENU: Duration = Duration::from_millis(100);
/// One change of the monitors comes in several steps.
const MONITORS_SETTLE: Duration = Duration::from_millis(300);

thread_local! {
    static STAGE: RefCell<Option<Rc<Stage>>> = const { RefCell::new(None) };
}

struct Stage {
    app: AppHandle,
    calls: Calls,
    page: gtk::Window,
    glove: gtk::Window,
    state: RefCell<State>,
}

#[derive(Default)]
struct State {
    canvas: Option<Canvas>,
    /// Where the glove is among all monitors.
    glove_at: Point,
    /// The monitors the two are on.
    page_on: Option<gdk::Monitor>,
    glove_on: Option<gdk::Monitor>,
    /// Where the left button went down on the glove.
    press: Option<Point>,
    /// The areas that take the mouse now.
    region: Vec<[i32; 4]>,
    /// The compositor closed one of the surfaces, as it does when its monitor goes away.
    is_closed: bool,
    /// The monitors are changing, and a look at them is due.
    is_changing: bool,
}

fn stage() -> Option<Rc<Stage>> {
    STAGE.with_borrow(Clone::clone)
}

pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(PET) else {
        return Err(tauri::Error::WindowNotFound);
    };
    let page: gtk::Window = window.gtk_window()?.upcast();
    shell::init(&page);
    let glove = gtk::Window::new(gtk::WindowType::Toplevel);
    glove.set_decorated(false);
    glove.set_app_paintable(true);
    // Without an alpha channel, it would hide the page.
    let visual = WidgetExt::screen(&glove).and_then(|screen| screen.rgba_visual());
    glove.set_visual(visual.as_ref());
    shell::init(&glove);
    // On the widgets and not on their surfaces, where GTK would replace it with a region of its own.
    for window in [&page, &glove] {
        window.input_shape_combine_region(Some(&Region::create()));
    }
    let stage = Rc::new(Stage {
        app: app.clone(),
        calls: calls(app),
        page,
        glove,
        state: RefCell::default(),
    });
    stage.listen();
    STAGE.set(Some(stage));
    Ok(())
}

/// The compositor closed the page, because its monitor went away. The window stays, to show on another one.
pub fn on_window_event(event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event
        && let Some(stage) = stage()
    {
        api.prevent_close();
        stage.closed();
    }
}

/// Puts the pet where it stands, and shows or hides it. Returns false if the pet is an ordinary window.
pub fn settle(app: &AppHandle) -> bool {
    let Some(stage) = stage() else {
        return false;
    };
    let Some(window) = app.get_webview_window(PET) else {
        return true;
    };
    let spot = app.state::<Arc<Shared>>().lock().desk.spot.clone();
    let calls = stage.calls;
    let aim = (calls.aim)(app, (calls.read_screens)(&window, spot.as_ref()));
    let (canvas, has_new_canvas) = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let canvas = Canvas::new(inner.pet_size());
        (canvas, inner.desk.canvas.replace(canvas) != Some(canvas))
    };
    let is_wanted = aim.is_wanted && aim.stand.is_some();
    if !is_wanted {
        // The surface that would hear the release of the button goes.
        stage.let_go();
    }
    // While the pet is dragged, it is where the user has it.
    if !(aim.is_dragged && is_wanted)
        && let Some(stand) = aim.stand
    {
        stage.put(stand, canvas, &aim.screens.all);
    }
    stage.show(is_wanted);
    stage.shape();
    if aim.has_new_sides || has_new_canvas {
        (calls.publish)(app);
    }
    true
}

/// Both go, or the glove would still take the clicks on what then covers the page.
pub fn keep_on_top(app: &AppHandle, is_on_top: bool) {
    if let Some(stage) = stage() {
        for window in [&stage.page, &stage.glove] {
            shell::keep_on_top(window, is_on_top);
        }
    } else if let Some(pet) = app.get_webview_window(PET) {
        let _ = pet.set_always_on_top(is_on_top);
    }
}

/// The page is about to draw something else, so other pixels take the mouse.
pub fn follow_view() {
    if let Some(stage) = stage() {
        stage.shape();
    }
}

impl Stage {
    fn listen(self: &Rc<Self>) {
        self.glove.add_events(
            gdk::EventMask::BUTTON_PRESS_MASK
                | gdk::EventMask::BUTTON_RELEASE_MASK
                | gdk::EventMask::POINTER_MOTION_MASK
                | gdk::EventMask::ENTER_NOTIFY_MASK
                | gdk::EventMask::LEAVE_NOTIFY_MASK,
        );
        // Else GTK keeps the second movement of a drag until the next event.
        self.glove.connect_realize(|glove| {
            if let Some(surface) = glove.window() {
                surface.set_event_compression(false);
            }
        });
        let stage = Rc::clone(self);
        self.glove.connect_button_press_event(move |_, event| {
            // The second press of a double click comes a second time, as a double one.
            if event.event_type() == gdk::EventType::ButtonPress {
                match event.button() {
                    1 => stage.press(event.position()),
                    3 => stage.menu(event.position()),
                    _ => {}
                }
            }
            glib::Propagation::Stop
        });
        let stage = Rc::clone(self);
        self.glove.connect_motion_notify_event(move |_, event| {
            if event.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                stage.motion(event.position());
            } else {
                stage.lost();
                stage.hover(true);
            }
            glib::Propagation::Stop
        });
        let stage = Rc::clone(self);
        self.glove.connect_button_release_event(move |_, event| {
            if event.button() == 1 {
                stage.release(event.position());
            }
            glib::Propagation::Stop
        });
        let stage = Rc::clone(self);
        self.glove.connect_enter_notify_event(move |_, event| {
            if !event.state().contains(gdk::ModifierType::BUTTON1_MASK) {
                stage.lost();
            }
            stage.hover(true);
            glib::Propagation::Stop
        });
        let stage = Rc::clone(self);
        self.glove.connect_leave_notify_event(move |_, _| {
            stage.hover(false);
            glib::Propagation::Stop
        });
        let stage = Rc::clone(self);
        self.glove.connect_delete_event(move |_, _| {
            stage.closed();
            glib::Propagation::Stop
        });
        if let Some(screen) = WidgetExt::screen(&self.glove) {
            let stage = Rc::clone(self);
            screen.connect_monitors_changed(move |_| stage.monitors_changed());
            let stage = Rc::clone(self);
            screen.connect_size_changed(move |_| stage.monitors_changed());
        }
    }

    fn closed(self: &Rc<Self>) {
        self.state.borrow_mut().is_closed = true;
        self.monitors_changed();
    }

    /// Looks where the pet belongs once the monitors have settled.
    fn monitors_changed(self: &Rc<Self>) {
        if std::mem::replace(&mut self.state.borrow_mut().is_changing, true) {
            return;
        }
        let stage = Rc::clone(self);
        glib::timeout_add_local_once(MONITORS_SETTLE, move || {
            let is_closed = {
                let mut state = stage.state.borrow_mut();
                state.is_changing = false;
                // The numbers of the monitors may be the same while the monitors are not.
                state.page_on = None;
                state.glove_on = None;
                std::mem::take(&mut state.is_closed)
            };
            // The surface that was pressed may be gone, and its release with it.
            stage.let_go();
            // Nor does a surface that is gone say that the cursor has left it.
            stage.hover(false);
            if is_closed {
                stage.show(false);
            }
            (stage.calls.settle)(&stage.app);
            (stage.calls.publish)(&stage.app);
        });
    }

    /// Puts both surfaces so that the pet stands at `stand`.
    fn put(&self, stand: Point, canvas: Canvas, screens: &[Screen]) {
        let at = canvas.at(stand);
        let is_resized = {
            let mut state = self.state.borrow_mut();
            state.glove_at = at;
            let before = state.canvas.replace(canvas);
            before.map(|canvas| (canvas.width, canvas.height))
                != Some((canvas.width, canvas.height))
        };
        if is_resized {
            for window in [&self.page, &self.glove] {
                window.set_size_request(canvas.width as i32, canvas.height as i32);
                window.resize(canvas.width as i32, canvas.height as i32);
            }
        }
        let Some(screen) = place::screen_under(stand, canvas.pet, screens) else {
            return;
        };
        self.move_page(at, screen);
        let is_new = self.goes_to(screen, |state| &mut state.glove_on);
        if let Some(monitor) = is_new {
            shell::set_monitor(&self.glove, &monitor);
        }
        shell::place(
            &self.glove,
            margin(at.0, screen.bounds.x),
            margin(at.1, screen.bounds.y),
        );
    }

    /// Moves what is seen of the pet.
    fn move_page(&self, at: Point, screen: &Screen) {
        if let Some(monitor) = self.goes_to(screen, |state| &mut state.page_on) {
            shell::set_monitor(&self.page, &monitor);
        }
        shell::place(
            &self.page,
            margin(at.0, screen.bounds.x),
            margin(at.1, screen.bounds.y),
        );
    }

    /// The monitor of this screen, if the surface is not on it yet. It counts as being there from now on.
    fn goes_to(
        &self,
        screen: &Screen,
        on: impl Fn(&mut State) -> &mut Option<gdk::Monitor>,
    ) -> Option<gdk::Monitor> {
        let monitor = monitor(screen)?;
        let mut state = self.state.borrow_mut();
        let on = on(&mut state);
        (on.as_ref() != Some(&monitor)).then(|| {
            *on = Some(monitor.clone());
            monitor
        })
    }

    fn show(&self, is_wanted: bool) {
        if self.page.is_visible() == is_wanted && self.glove.is_visible() == is_wanted {
            return;
        }
        if is_wanted {
            self.page.show_all();
            self.glove.show_all();
        } else {
            self.page.hide();
            self.glove.hide();
            self.hover(false);
        }
    }

    /// Has the mouse go to the pet and its texts only. While the button is held, it goes to the whole surface: with no
    /// window on the workspace, Hyprland ends a press as soon as the cursor leaves what takes the mouse.
    fn shape(&self) {
        let held = {
            let state = self.state.borrow();
            state.press.and(state.canvas)
        };
        let region = if let Some(canvas) = held {
            vec![[0, 0, canvas.width as i32, canvas.height as i32]]
        } else {
            let shared = self.app.state::<Arc<Shared>>();
            let inner = shared.lock();
            let layout = inner.page.layout.as_ref();
            layout.map_or_else(Vec::new, |layout| hit::region(layout, inner.stream.image()))
        };
        if self.state.borrow().region != region {
            self.cut(&region);
            self.state.borrow_mut().region = region;
        }
    }

    fn cut(&self, areas: &[[i32; 4]]) {
        let areas: Vec<_> = areas
            .iter()
            .map(|[x, y, width, height]| RectangleInt::new(*x, *y, *width, *height))
            .collect();
        let region = Region::create_rectangles(&areas);
        self.glove.input_shape_combine_region(Some(&region));
        // It goes out with the next frame.
        self.glove.queue_draw_area(0, 0, 1, 1);
    }

    fn hover(&self, is_over: bool) {
        // Held, the pet stays under the cursor whatever the compositor says about it.
        if self.state.borrow().press.is_some() {
            return;
        }
        let has_changed = {
            let shared = self.app.state::<Arc<Shared>>();
            std::mem::replace(&mut shared.lock().pointer.hovering, is_over) != is_over
        };
        if has_changed {
            (self.calls.hover)(&self.app, is_over);
        }
    }

    /// Forgets a press and a drag, without a click, a new place or a new size.
    fn let_go(&self) {
        self.state.borrow_mut().press = None;
        let shared = self.app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        inner.pointer.dragging = None;
        if let Some(resizing) = &mut inner.desk.resizing {
            resizing.let_go();
        }
    }

    /// The mouse is here and the button is not held, so its release went elsewhere, as to a lock screen. The pet
    /// goes back to where it stood.
    fn lost(&self) {
        if self.state.borrow().press.is_some() {
            self.let_go();
            (self.calls.settle)(&self.app);
            (self.calls.publish)(&self.app);
        }
    }

    fn press(&self, at: Point) {
        self.let_go();
        self.hover(true);
        self.state.borrow_mut().press = Some(at);
        self.shape();
    }

    fn motion(&self, at: Point) {
        let (press, glove_at, canvas) = {
            let state = self.state.borrow();
            let (Some(press), Some(canvas)) = (state.press, state.canvas) else {
                return;
            };
            (press, state.glove_at, canvas)
        };
        let shared = self.app.state::<Arc<Shared>>();
        let (page_at, screens, begins) = {
            let mut inner = shared.lock();
            let is_held = inner.pointer.dragging.is_some()
                || inner
                    .desk
                    .resizing
                    .is_some_and(|resizing| resizing.is_pulled());
            if !is_held && (at.0 - press.0).hypot(at.1 - press.1) <= DRAG {
                return;
            }
            if let Some(resizing) = &mut inner.desk.resizing {
                if !is_held {
                    resizing.grab(press.1, 1.0);
                }
                drop(inner);
                return (self.calls.pull)(&self.app, at.1);
            }
            let begins = !is_held;
            let drag = *inner
                .pointer
                .dragging
                .get_or_insert(Drag::new(glove_at, press));
            let cursor = (glove_at.0 + at.0, glove_at.1 + at.1);
            (drag.window(cursor), inner.desk.screens.all.clone(), begins)
        };
        if begins {
            (self.calls.publish)(&self.app);
        }
        let stand = (page_at.0 + canvas.foot.0, page_at.1 + canvas.foot.1);
        if let Some(screen) = place::screen_under(stand, canvas.pet, &screens) {
            self.move_page(page_at, screen);
        }
    }

    fn release(&self, at: Point) {
        self.motion(at);
        if self.state.borrow_mut().press.take().is_none() {
            return;
        }
        let is_pulled = {
            let shared = self.app.state::<Arc<Shared>>();
            shared
                .lock()
                .desk
                .resizing
                .is_some_and(|resizing| resizing.is_pulled())
        };
        if is_pulled {
            return (self.calls.end_pull)(&self.app);
        }
        let glove_at = self.state.borrow().glove_at;
        let drag = self
            .app
            .state::<Arc<Shared>>()
            .lock()
            .pointer
            .dragging
            .take();
        if let Some(drag) = drag {
            let cursor = (glove_at.0 + at.0, glove_at.1 + at.1);
            let page_at = drag.window(cursor);
            let canvas = self.state.borrow().canvas;
            // Back where it began is no drag, and keeps the spot of a monitor that is gone.
            if let Some(canvas) = canvas
                && !drag.is_back(cursor)
            {
                let stand = (page_at.0 + canvas.foot.0, page_at.1 + canvas.foot.1);
                self.stand_at(stand, canvas.pet);
            }
            (self.calls.settle)(&self.app);
            (self.calls.publish)(&self.app);
        } else {
            self.shape();
            (self.calls.click)(&self.app);
        }
    }

    /// The pet stands with its feet at this place from now on, where a drag left them.
    fn stand_at(&self, at: Point, pet: Point) {
        let shared = self.app.state::<Arc<Shared>>();
        let screens = shared.lock().desk.screens.all.clone();
        shared.keep_spot(place::dropped_at(at, pet, &screens));
    }

    /// The same menu as in the tray, which Hyprland itself does not show. Not from within the event, because it only
    /// returns once the menu is closed.
    ///
    /// While it is open, `muda` runs a loop of its own, in which the pet stands still. The loop waits for GTK to say
    /// that an item was chosen or the menu was cancelled. GTK says neither if the compositor closes the menu, as after
    /// a click elsewhere, so that is looked for here.
    fn menu(&self, at: Point) {
        // It would take the release of the other button.
        if self.state.borrow().press.is_some() {
            return;
        }
        let (app, calls, page) = (self.app.clone(), self.calls, self.page.clone());
        glib::idle_add_local_once(move || {
            let Some(window) = app.get_webview_window(PET) else {
                return;
            };
            let Some(menu) = (calls.begin_menu)(&app) else {
                return;
            };
            let watch = glib::timeout_add_local(MENU, move || {
                for menu in gtk::Menu::for_attach_widget(&page) {
                    if let Some(menu) = menu.downcast_ref::<gtk::Menu>()
                        && !menu.is_visible()
                    {
                        menu.cancel();
                    }
                }
                glib::ControlFlow::Continue
            });
            let _ = window.popup_menu_at(&menu, LogicalPosition::new(at.0, at.1));
            watch.remove();
            // The menu took the news that the cursor left. If it did not, its next movement says so.
            if let Some(stage) = stage() {
                stage.hover(false);
            }
            (calls.end_menu)(&app);
        });
    }
}

fn margin(at: f64, start: f64) -> i32 {
    (at - start).round() as i32
}

/// GTK's monitor for a screen, which is the one at the same place.
fn monitor(screen: &Screen) -> Option<gdk::Monitor> {
    let display = gdk::Display::default()?;
    (0..display.n_monitors())
        .filter_map(|n| display.monitor(n))
        .min_by_key(|monitor| {
            let area = monitor.geometry();
            let far = |a: i32, b: f64| (f64::from(a) - b).abs().round() as i64;
            far(area.x(), screen.bounds.x) + far(area.y(), screen.bounds.y)
        })
}
