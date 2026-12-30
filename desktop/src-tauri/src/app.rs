//! The state the threads share, the commands of the page and the start of the app.

use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{self, Child};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use buddy_desktop_core::hide::Hiding;
use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::look::Look;
use buddy_desktop_core::menu::{self, Asked, Choice, Contents, Facts};
use buddy_desktop_core::open::{self, Opener, Outcome};
use buddy_desktop_core::place::{Canvas, Point, Sides, Spot};
use buddy_desktop_core::remind::{After, Clicked, Reminders};
use buddy_desktop_core::resize::{self, Resizing};
use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::stream::{Level, Phase, Shown, State, Stream};
use buddy_desktop_core::switch::{self, Switch};
use buddy_desktop_core::unlock::News;
use buddy_desktop_core::update::{Step, Version};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

use crate::desk::{Drag, Screens};
use crate::{desk, platform, pointer, shortcut, supervisor, tray, update};

/// The label of the one window, as in `tauri.conf.json`.
pub const PET: &str = "pet";
/// Two clicks closer than this are one, so that a double click opens one bottle, as in the mod.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// The argument of a start at login, which is none by the user.
const AT_LOGIN: &str = "--at-login";
/// Names another folder for `settings.json` and `position.json`.
const FOLDER: &str = "BUDDY_DESKTOP_HOME";

/// Everything the threads share, behind one lock.
///
/// **Nothing is called on the window, the menu or the page while the lock is held.** Such a call from another thread
/// waits for the main thread, which may itself wait for the lock, and then the app hangs for good. So the lock is
/// taken to read or change the state, and given back before anything is shown.
pub struct Shared {
    pub inner: Mutex<Inner>,
    /// Asks the supervisor to start `buddy frames` anew, with the settings read again.
    pub restart: AtomicBool,
    /// Counts the questions to `buddy status`, so that an older answer never takes the place of a newer one.
    pub asked: AtomicU64,
    pub settings_file: PathBuf,
    /// Where the pet stands, apart from the settings, which the user edits.
    pub spot_file: PathBuf,
    /// The view is about to be sent anyway.
    is_publishing: AtomicBool,
    /// The menu is open at the pointer.
    pub has_menu: AtomicBool,
}

pub struct Inner {
    pub settings: Settings,
    /// Why the settings file cannot be read. Until that is mended, changes last only as long as the app runs.
    pub settings_error: Option<String>,
    /// Why the key for the next session does not work, while it is turned on.
    pub shortcut_error: Option<String>,
    /// What the level unlocked when it last rose.
    news: Option<News>,
    pub stream: Stream,
    /// Pictures of the stream that the page does not have yet.
    pub unsent: Vec<u64>,
    /// What the page drew. `None` before it drew anything.
    pub layout: Option<Layout>,
    /// Whether there is something to show: a first picture and state, or the reason why there is none.
    pub has_begun: bool,
    pub screens: Screens,
    /// Where the pet stands. Only a drag changes it. `None` before the first one.
    pub spot: Option<Spot>,
    /// Where the page puts the texts around the pet.
    pub sides: Sides,
    /// The window, if it has a size of its own and does not follow that of the page.
    pub canvas: Option<Canvas>,
    /// From a press on the pet until it is released. The window then takes the mouse.
    pub held: bool,
    /// The drag that runs.
    pub dragging: Option<Drag>,
    /// From `Any size` in the menu until the pet has another one. A drag then changes its size and not its place.
    pub resizing: Option<Resizing>,
    /// The spot of the pet meanwhile, if it had none.
    pub resizing_at: Option<Spot>,
    pub hovering: bool,
    /// What the window was last told about letting the mouse through.
    pub ignoring: Option<bool>,
    /// Hidden for a while from the menu.
    pub hiding: Option<Hiding>,
    pub reminders: Reminders,
    /// The last click on a notification. Only macOS needs it.
    clicked: Clicked,
    /// `buddy desktop on` and `off`. The pet shows only if it is not hidden either.
    pub switch: Switch,
    /// The user opened the app, and is told if the pet is off once a stream says so.
    asks_if_off: bool,
    /// The question about it is open.
    is_asking: bool,
    /// A window with a note is open.
    is_telling: bool,
    /// How far a look for updates is. Only `update` changes it.
    pub update: Step,
    /// Whether an update worked that has just started the app. Told once.
    pub is_updated: Option<bool>,
    pub opener: Option<Opener>,
    /// The bottle to open once the program is found, after a click on a notification that started the app.
    awaited: Option<String>,
    pub last_click: Option<Instant>,
    /// The name that the window has.
    pub shown_name: Option<String>,
    /// What the menu holds that follows the state.
    pub shown_menu: Contents,
    /// What `buddy status` said last, and the number of that question.
    pub status: Asked,
    pub answered: u64,
    /// When `buddy status` was last asked for the menu.
    pub asked_at: Option<Instant>,
    /// A line about the setup, such as an empty data directory.
    pub hint: Option<String>,
    pub buddy: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
    /// The `buddy frames` that runs, to end it from elsewhere.
    pub child: Option<Child>,
}

impl Inner {
    /// The user is done with the size of the pet, or it does not show any more. Whether that was going on.
    pub fn stop_resizing(&mut self) -> bool {
        self.resizing_at = None;
        self.resizing.take().is_some()
    }
}

impl Shared {
    pub fn new(settings_file: PathBuf, spot_file: PathBuf) -> Self {
        let (settings, settings_error) = match Settings::read(&settings_file) {
            Ok(settings) => (settings, None),
            Err(e) => (Settings::default().adopted(), Some(settings_error(&e))),
        };
        let args: Vec<_> = env::args().collect();
        let is_updated = update::came_of(&args);
        Self {
            inner: Mutex::new(Inner {
                settings,
                settings_error,
                shortcut_error: None,
                news: None,
                stream: Stream::new(0, Instant::now()),
                unsent: Vec::new(),
                layout: None,
                has_begun: false,
                screens: Screens::default(),
                spot: desk::load_spot(&spot_file),
                sides: Sides::default(),
                canvas: None,
                held: false,
                dragging: None,
                resizing: None,
                resizing_at: None,
                hovering: false,
                ignoring: None,
                hiding: None,
                reminders: Reminders::default(),
                clicked: Clicked::default(),
                switch: Switch::default(),
                asks_if_off: is_by_user(&args),
                is_asking: false,
                is_telling: false,
                update: match is_updated {
                    Some(true) => Step::Updated(Version::own()),
                    _ => Step::Idle,
                },
                is_updated,
                opener: Some(Opener::default()),
                awaited: None,
                last_click: None,
                shown_name: None,
                shown_menu: Contents::default(),
                status: Asked::default(),
                answered: 0,
                asked_at: None,
                hint: None,
                buddy: None,
                env: Vec::new(),
                child: None,
            }),
            restart: AtomicBool::new(false),
            asked: AtomicU64::new(0),
            settings_file,
            spot_file,
            is_publishing: AtomicBool::new(false),
            has_menu: AtomicBool::new(false),
        }
    }

    /// The lock, also after a thread panicked with it: the state is plain data and stays usable.
    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Ends the `buddy frames` that runs. The supervisor starts the next one.
    pub fn stop_child(&self) {
        if let Some(child) = self.lock().child.as_mut() {
            let _ = child.kill();
        }
    }

    pub fn request_restart(&self) {
        self.restart.store(true, Ordering::SeqCst);
        self.stop_child();
    }
}

/// Whether the user opened the app, and not the login or an update.
fn is_by_user(args: &[String]) -> bool {
    !args.iter().any(|arg| arg == AT_LOGIN) && update::came_of(args).is_none()
}

/// What to say about a settings file that cannot be read.
pub fn settings_error(e: &std::io::Error) -> String {
    format!(
        "settings.json cannot be read, so changes last only until you quit. Choose Edit settings, mend it, then Restart: {e}"
    )
}

/// Runs something on the main thread, soon, or at once if this is it. The caller must not hold the lock.
pub fn on_main(app: &AppHandle, run: impl FnOnce(&AppHandle) + Send + 'static) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || run(&handle));
}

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

/// The page has (re)loaded: it gets the whole state again, the pictures first.
#[tauri::command]
fn ready(app: AppHandle, shared: tauri::State<'_, Arc<Shared>>) {
    let hovering = {
        let mut inner = shared.lock();
        let mut ids: Vec<_> = inner.stream.pictures.keys().copied().collect();
        ids.sort_unstable();
        inner.unsent = ids;
        inner.hovering
    };
    publish(&app);
    let _ = app.emit_to(PET, "hover", hovering);
}

/// Where the page drew what, and how large the window should be. `ratio` is the page's own scale.
#[tauri::command]
fn layout(
    app: AppHandle,
    window: WebviewWindow,
    shared: tauri::State<'_, Arc<Shared>>,
    layout: Layout,
    ratio: f64,
) {
    let layout = layout.times(platform::page_unit(&window, ratio));
    shared.lock().layout = Some(layout);
    desk::settle(&app);
}

/// A press on the pet, or its release.
#[tauri::command]
fn hold(app: AppHandle, window: WebviewWindow, shared: tauri::State<'_, Arc<Shared>>, held: bool) {
    // Another button, or the window losing the focus, is no release.
    if !held && platform::is_button_held(&window) == Some(true) {
        return;
    }
    let drag = {
        let mut inner = shared.lock();
        inner.held = held;
        if held {
            inner.ignoring = Some(false);
        }
        inner.dragging.take()
    };
    if held {
        let _ = window.set_ignore_cursor_events(false);
    }
    if let Some(drag) = drag {
        desk::drop_pet(&app, drag);
    }
    end_pull(&app);
}

/// The mouse moved with the button held on the pet, since a press at `press` on the page. From now on `pointer` moves the window along, until the release.
#[tauri::command]
fn dragging(
    app: AppHandle,
    window: WebviewWindow,
    shared: tauri::State<'_, Arc<Shared>>,
    press: Point,
    ratio: f64,
) {
    let unit = platform::page_unit(&window, ratio);
    if shared.lock().resizing.is_some() {
        if let Some(cursor) = desk::cursor(&app, &window)
            && let Some(resizing) = &mut shared.lock().resizing
        {
            resizing.grab(cursor.1, unit);
        }
        return;
    }
    let drag = desk::grab(&app, &window, (press.0 * unit, press.1 * unit));
    shared.lock().dragging = drag;
    publish(&app);
}

#[tauri::command]
fn open(app: AppHandle) {
    click(&app);
}

/// A click: opens the most urgent bottle and jumps to its pane. While the pet waits for another size, it only ends that.
pub fn click(app: &AppHandle) {
    let was_resizing = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let was_resizing = inner.stop_resizing();
        if was_resizing {
            // The second click of a double one opens nothing either.
            inner.last_click = Some(Instant::now());
        }
        was_resizing
    };
    if was_resizing {
        publish(app);
        return desk::settle(app);
    }
    go_on(app, |opener, buddy, env| {
        opener.open(buddy, env).map(|answer| open::outcome(&answer))
    });
}

/// The key for the next session: the same as a click. But it is also pressed while the pet is hidden, and a window would
/// then take the keyboard from the terminal that has just come.
pub fn press_key(app: &AppHandle) {
    go_on(app, |opener, buddy, env| {
        opener.open(buddy, env).map(|answer| Outcome {
            is_there: answer.brought_the_terminal(),
            ..open::outcome(&answer)
        })
    });
}

fn go_on(
    app: &AppHandle,
    open: impl FnOnce(&mut Opener, &Path, &[(OsString, OsString)]) -> io::Result<Outcome>
    + Send
    + 'static,
) {
    let shared = app.state::<Arc<Shared>>();
    let now = Instant::now();
    let last = shared.lock().last_click.replace(now);
    if last.is_some_and(|last| now.duration_since(last) < DOUBLE_CLICK) {
        return;
    }
    // A click while the last jump still runs is one too many.
    let _ = jump(app, open);
}

/// Does what the user chose in the menu.
pub fn choose(app: &AppHandle, choice: Choice) {
    match choice {
        // Whoever chose it at the icon sees no bubble of a hidden pet, so a window says all there is to say.
        Choice::Session(id) => jump_by_choice(app, move |opener, buddy, env| {
            let outcome = opener.open_this(&id, buddy, env)?;
            Ok(Outcome {
                is_there: false,
                ..outcome
            })
        }),
        Choice::OpenFinished => jump_by_choice(app, Opener::open_finished),
        Choice::Look(look) => change_look(app, look),
        Choice::Size(size) => change_size(app, |settings| settings.choose(size)),
        Choice::Resize => begin_resizing(app),
        Choice::Grow => change_size(app, |settings| settings.grow_by_level(!settings.grows)),
        Choice::Hide(minutes) => hide(app, Some(minutes)),
        Choice::Show => opened(app),
        Choice::Remind(minutes) => {
            change_settings(app, |settings| settings.remind_after = After(minutes));
            if minutes > 0 {
                platform::ask_to_notify(app, true);
            }
        }
    }
}

/// Goes to the session with this event after a click on a notification. While the app starts, that waits until the
/// supervisor has looked for the program.
pub fn go_to(app: &AppHandle, id: String) {
    {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        if inner.buddy.is_none() && matches!(inner.stream.phase, Phase::Starting(_)) {
            inner.awaited = Some(id);
            return;
        }
    }
    jump_by_choice(app, move |opener, buddy, env| {
        opener.open_this(&id, buddy, env)
    });
}

/// A click on a notification of macOS, which may open the app a second time for it.
#[cfg(target_os = "macos")]
pub fn clicked_notice(app: &AppHandle, id: String) {
    let shared = app.state::<Arc<Shared>>();
    shared.lock().clicked.note(Instant::now());
    go_to(app, id);
}

/// Goes where a click wanted to before the supervisor had looked for the program. Without one, the pet says so.
pub fn go_to_awaited(app: &AppHandle) {
    let awaited = app.state::<Arc<Shared>>().lock().awaited.take();
    if let Some(id) = awaited {
        on_main(app, move |app| go_to(app, id));
    }
}

/// Like `jump`, and says so if the last one still runs. A choice in the menu is never one click too many.
fn jump_by_choice(
    app: &AppHandle,
    open: impl FnOnce(&mut Opener, &Path, &[(OsString, OsString)]) -> io::Result<Outcome>
    + Send
    + 'static,
) {
    if !jump(app, open) {
        tell(app, "Buddy is still busy with the last one");
    }
}

/// Runs `buddy open`, once at a time, and shows what came of it. `false` if the last one still runs.
fn jump(
    app: &AppHandle,
    open: impl FnOnce(&mut Opener, &Path, &[(OsString, OsString)]) -> io::Result<Outcome>
    + Send
    + 'static,
) -> bool {
    let shared = app.state::<Arc<Shared>>();
    let (mut opener, buddy, env) = {
        let mut inner = shared.lock();
        let Some(buddy) = inner.buddy.clone() else {
            let reason = match &inner.stream.phase {
                Phase::Stale(fault) => fault.to_string(),
                _ => "Starting…".into(),
            };
            drop(inner);
            tell(app, &reason);
            return true;
        };
        // Taken while it runs.
        let Some(opener) = inner.opener.take() else {
            return false;
        };
        (opener, buddy, inner.env.clone())
    };
    let (app, shared) = (app.clone(), Arc::clone(&shared));
    thread::spawn(move || {
        let outcome = open(&mut opener, &buddy, &env)
            .unwrap_or_else(|e| Outcome::note(&format!("That failed: {e}")));
        shared.lock().opener = Some(opener);
        on_main(&app, move |app| show_outcome(app, outcome));
    });
    true
}

/// Shows it in the bubble for a while. While the pet is not there, as after a choice in the menu at the icon, a window
/// says it, but only what the user would not see by itself, and one at a time: a key is quickly pressed again.
fn show_outcome(app: &AppHandle, outcome: Outcome) {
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

/// Runs a command of `buddy` that changes something, only because the user asked for it, with the program and the
/// environment of the stream. What came of it goes to the main thread.
fn run_buddy(
    app: &AppHandle,
    run: impl FnOnce(&Path, &[(OsString, OsString)]) -> Result<(), String> + Send + 'static,
    then: impl FnOnce(&AppHandle, Result<(), String>) + Send + 'static,
) {
    let app = app.clone();
    thread::spawn(move || {
        let (buddy, env) = {
            let shared = app.state::<Arc<Shared>>();
            let inner = shared.lock();
            (inner.buddy.clone(), inner.env.clone())
        };
        let result = match buddy {
            Some(buddy) => run(&buddy, &env),
            None => Err("buddy is not installed, or cannot run.".into()),
        };
        on_main(&app, move |app| then(app, result));
    });
}

/// Runs `buddy desktop on` or `off`. If it worked, it counts at once, also while no stream runs that would say so.
pub fn turn(app: &AppHandle, on: bool) {
    let run = move |buddy: &Path, env: &[_]| switch::turn(on, buddy, env);
    run_buddy(app, run, move |app, turned| match turned {
        Ok(()) => {
            let is_turned_on = app.state::<Arc<Shared>>().lock().switch.set(on);
            follow_switch(app, is_turned_on);
        }
        Err(why) => tell(app, &why),
    });
}

/// Runs `buddy look`. The stream then brings the new pet, as to every view.
fn change_look(app: &AppHandle, look: Look) {
    let run = move |buddy: &Path, env: &[_]| look.choose(buddy, env);
    run_buddy(app, run, |app, chosen| {
        if let Err(why) = chosen {
            tell(app, &why);
        }
        supervisor::ask_status(app);
    });
}

/// Changes the size in the settings. Whoever was about to give the pet another one is done with that.
fn change_size(app: &AppHandle, change: impl Fn(&mut Settings)) {
    app.state::<Arc<Shared>>().lock().stop_resizing();
    change_settings(app, change);
    tray::show_sizes(app);
    desk::settle(app);
}

/// Has the pet wait for the user to pull it to another size. The page says how.
fn begin_resizing(app: &AppHandle) {
    let is_visible = is_visible(app);
    let is_there = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let is_drawn = inner
            .layout
            .as_ref()
            .is_some_and(|layout| layout.pet.is_some());
        if is_visible && is_drawn {
            if inner.spot.is_none() && inner.resizing_at.is_none() {
                inner.resizing_at = desk::first_spot(&inner);
            }
            inner.resizing = Some(Resizing::new(inner.settings.pet_height()));
        }
        is_visible && is_drawn
    };
    if !is_there {
        return tell(
            app,
            "The pet has to show for that. Show it, then choose this again",
        );
    }
    publish(app);
    desk::settle(app);
}

/// The hand that pulls the pet is at this height.
pub fn pull(app: &AppHandle, y: f64) {
    let shared = app.state::<Arc<Shared>>();
    let has_changed = shared
        .lock()
        .resizing
        .as_mut()
        .is_some_and(|resizing| resizing.pull(y));
    if has_changed {
        publish(app);
    }
}

/// The hand let go of the pet, which keeps the size it has now. Nothing if none pulled it.
pub fn end_pull(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let (pulled, at) = {
        let mut inner = shared.lock();
        let pulled = inner.resizing.filter(Resizing::is_pulled);
        (pulled, pulled.and_then(|_| inner.resizing_at.take()))
    };
    if let Some(resizing) = pulled {
        // So that it stays there with its new size.
        desk::keep_spot(&shared, at);
        change_size(app, |settings| settings.resize(resizing.height()));
    }
}

/// The cursor came onto the pet or left it.
pub fn hover(app: &AppHandle, is_over: bool) {
    let _ = app.emit_to(PET, "hover", is_over);
    if is_over {
        // A right click may follow.
        supervisor::ask_status_soon(app);
    }
}

/// Shows or hides the pet after the switch was heard of or changed. `is_turned_on` says that it was off before.
pub fn follow_switch(app: &AppHandle, is_turned_on: bool) {
    if is_turned_on {
        // The user just asked for the pet, so it does not stay hidden for a while either.
        hide(app, None);
    } else {
        desk::settle(app);
    }
    let (switch, asks) = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let is_known = inner.switch.is_known();
        let asks = is_known
            && std::mem::take(&mut inner.asks_if_off)
            && !inner.switch.is_on()
            && !inner.clicked.explains_start(Instant::now());
        (inner.switch, asks)
    };
    tray::show_switch(app, switch);
    if asks {
        ask_to_turn_on(app);
    }
}

/// The app was opened while it runs, by the user or, on macOS, for a click on a notification. That one goes to a
/// session, and leaves a pet that is hidden or off as it is.
fn opened_again(app: &AppHandle) {
    let app = app.clone();
    // Never on the thread that tells this: tao may still hold its own lock.
    thread::spawn(move || {
        if cfg!(target_os = "macos") {
            thread::sleep(Clicked::LAG);
        }
        let shared = app.state::<Arc<Shared>>();
        let is_for_click = shared.lock().clicked.explains_start(Instant::now());
        if !is_for_click {
            on_main(&app, opened);
        }
    });
}

/// The user wants to see the pet, or opened the app while it runs: shows it, or says why it does not show.
fn opened(app: &AppHandle) {
    let is_on = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        // Nothing has said so yet. If the pet turns out to be off, the question comes then.
        inner.asks_if_off |= !inner.switch.is_known();
        inner.switch.is_on()
    };
    if is_on {
        hide(app, None);
    } else {
        ask_to_turn_on(app);
    }
}

fn ask_to_turn_on(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    if std::mem::replace(&mut shared.lock().is_asking, true) {
        return;
    }
    let handle = app.clone();
    app.dialog()
        .message(
            "The desktop pet is turned off on this device, with buddy desktop off. Turn it on?",
        )
        .title("Buddy")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Turn on".into(),
            "Leave it off".into(),
        ))
        .show(move |is_yes| {
            handle.state::<Arc<Shared>>().lock().is_asking = false;
            if is_yes {
                turn(&handle, true);
            }
        });
}

/// The menu at the pointer, the same as that of the menu bar.
#[tauri::command]
fn menu(app: AppHandle, window: WebviewWindow, menus: tauri::State<'_, tray::Menus>) {
    with_menu(&app, || {
        platform::with_menu(&window, || {
            let _ = window.popup_menu(&menus.menu);
        });
    });
}

/// Opens the menu at the pointer, unless it is open. Opening it returns once it is closed. A second one meanwhile
/// would end the app: `muda` borrows the menu for as long as it is open.
pub fn with_menu(app: &AppHandle, open: impl FnOnce()) {
    let shared = app.state::<Arc<Shared>>();
    if !shared.has_menu.swap(true, Ordering::AcqRel) {
        open();
        shared.has_menu.store(false, Ordering::Release);
        // What came meanwhile.
        tray::follow(app);
    }
}

/// Hides the pet for that many minutes, or shows it again. `buddy frames` keeps running, so that the state is fresh when
/// it comes back.
fn hide(app: &AppHandle, minutes: Option<u64>) {
    let now = (Instant::now(), SystemTime::now());
    app.state::<Arc<Shared>>().lock().hiding = minutes.map(|minutes| Hiding::new(minutes, now));
    desk::settle(app);
    publish(app);
}

/// Shows the pet again once its time is up. The supervisor asks, several times a second.
pub fn end_hiding(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let now = (Instant::now(), SystemTime::now());
    let ended = shared.lock().hiding.take_if(|hiding| hiding.is_over(now));
    if ended.is_some() {
        on_main(app, desk::settle);
        publish(app);
    }
}

/// Shows a notification once a session of this device has waited for long and nobody opened its bottle. The supervisor
/// asks, several times a second.
pub fn remind(app: &AppHandle) {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    let now = now.map_or(0, |now| now.as_millis() as u64);
    let notice = {
        let shared = app.state::<Arc<Shared>>();
        let mut inner = shared.lock();
        let inner = &mut *inner;
        // What a stream that ended has said about the sessions counts no more.
        let Some(state) = inner
            .stream
            .state
            .as_ref()
            .filter(|_| inner.stream.is_live())
        else {
            return;
        };
        let is_quiet = inner.hiding.is_some() || !inner.switch.is_on();
        let after = inner.settings.remind_after;
        inner.reminders.due(state, after, now, is_quiet)
    };
    if let Some(notice) = notice {
        on_main(app, move |app| platform::notify(app, &notice));
    }
}

/// Changes the settings, in the file too if it can be read, and lets the views follow.
pub fn change_settings(app: &AppHandle, change: impl Fn(&mut Settings)) {
    let shared = app.state::<Arc<Shared>>();
    let changed = Settings::change(&shared.settings_file, &change);
    let was_mended = {
        let mut inner = shared.lock();
        match changed {
            Ok(settings) => {
                inner.settings = settings;
                inner.settings_error.take().is_some()
            }
            Err(e) => {
                change(&mut inner.settings);
                inner.settings_error = Some(settings_error(&e));
                false
            }
        }
    };
    publish(app);
    if was_mended {
        // The rest of the file counts from now on too.
        shared.request_restart();
    }
}

/// Unlocks what the level of the stream has, and does nothing if that is nothing new. A file that cannot be written has
/// its own message once the user changes something.
pub fn reach_level(app: &AppHandle) {
    let shared = app.state::<Arc<Shared>>();
    let reached = {
        let mut inner = shared.lock();
        let Some(level) = inner.stream.level.clone() else {
            return;
        };
        let new = inner.settings.reach(level.level);
        if new.is_empty() {
            return;
        }
        // What a view finds at its start is no news.
        if level.rose {
            inner.news = News::new(level.level, &new);
        }
        level.level
    };
    let _ = Settings::change(&shared.settings_file, |settings| {
        settings.reach(reached);
    });
    tray::show_sizes(app);
    publish(app);
}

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
            ready, layout, hold, dragging, open, menu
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
