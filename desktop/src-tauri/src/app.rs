//! The state the threads share, the commands of the page and the start of the app.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::open::{self, Opener, Outcome};
use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::status::Status;
use buddy_desktop_core::stream::{Fault, Level, Phase, Shown, State, Stream};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, RunEvent, WebviewWindow,
    WindowEvent,
};
use tauri_plugin_window_state::StateFlags;

use crate::{pointer, supervisor, tray};

/// The label of the one window, as in `tauri.conf.json`.
pub const PET: &str = "pet";
/// Two clicks closer than this are one, so that a double click opens one bottle, as in the mod.
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// How long "Hide for an hour" hides.
const HIDDEN: Duration = Duration::from_secs(3600);
/// Space between the pet and the edges of the screen when it is put back on one.
const MARGIN: f64 = 24.0;

/// Everything the threads share, behind one lock that is never held while a command runs.
pub struct Shared {
    pub inner: Mutex<Inner>,
    /// Asks the supervisor to start `buddy frames` anew, with the settings read again.
    pub restart: AtomicBool,
    /// Counts hides, so that an hour that ends shows the pet only if nothing changed since.
    pub hides: AtomicU64,
    pub settings_file: PathBuf,
}

pub struct Inner {
    pub settings: Settings,
    pub stream: Stream,
    pub layout: Layout,
    /// From a press on the pet until it is released. The window then takes the mouse.
    pub held: bool,
    /// A drag runs, and the time the window last moved.
    pub dragging: Option<Instant>,
    pub hovering: bool,
    /// What the window was last told about letting the mouse through.
    pub ignoring: Option<bool>,
    pub opener: Option<Opener>,
    pub last_click: Option<Instant>,
    pub status: Option<Status>,
    /// A line about the setup, such as an empty data directory.
    pub hint: Option<String>,
    pub buddy: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
    /// The `buddy frames` that runs, to end it from elsewhere.
    pub child: Option<Child>,
    pub has_shown: bool,
    /// No position was saved yet, as on the first start.
    pub is_new: bool,
}

impl Shared {
    pub fn new(settings_file: PathBuf, is_new: bool) -> Self {
        let settings = Settings::load(&settings_file).unwrap_or_default();
        Self {
            inner: Mutex::new(Inner {
                settings,
                stream: Stream::new(0, Instant::now()),
                layout: Layout::default(),
                held: false,
                dragging: None,
                hovering: false,
                ignoring: None,
                opener: Some(Opener::default()),
                last_click: None,
                status: None,
                hint: None,
                buddy: None,
                env: Vec::new(),
                child: None,
                has_shown: false,
                is_new,
            }),
            restart: AtomicBool::new(false),
            hides: AtomicU64::new(0),
            settings_file,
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
        self.restart.store(true, Ordering::Relaxed);
        self.stop_child();
    }
}

/// What the page draws. It keeps nothing itself but the pictures of the current stream.
#[derive(Clone, Serialize)]
struct View<'a> {
    generation: u64,
    phase: &'static str,
    reason: Option<String>,
    image: Option<ImageView<'a>>,
    name: Option<String>,
    level: Option<&'a Level>,
    state: Option<&'a State>,
    notice: Option<&'a str>,
    hint: Option<&'a str>,
    /// The height the pet aims for, in CSS pixels.
    size: u32,
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ImageView<'a> {
    Frame {
        width: u32,
        height: u32,
        pixels: &'a str,
    },
    Picture {
        id: u64,
    },
}

#[derive(Clone, Serialize)]
struct PictureView<'a> {
    generation: u64,
    id: u64,
    width: u32,
    height: u32,
    pixels: &'a str,
}

/// Sends the view as it is now.
pub fn emit_view(app: &AppHandle, inner: &Inner) {
    let stream = &inner.stream;
    let (phase, reason) = match &stream.phase {
        Phase::Starting(_) => ("starting", None),
        Phase::Live => ("live", None),
        Phase::Stale(fault) => ("stale", Some(fault.to_string())),
    };
    let image = stream.shown.as_ref().map(|shown| match shown {
        Shown::Frame(image) => ImageView::Frame {
            width: image.width,
            height: image.height,
            pixels: &image.pixels,
        },
        Shown::Picture(id) => ImageView::Picture { id: *id },
    });
    let view = View {
        generation: stream.generation,
        phase,
        reason,
        image,
        name: stream.name(),
        level: stream.level.as_ref(),
        state: stream.state.as_ref(),
        notice: stream.notice.as_deref(),
        hint: inner.hint.as_deref(),
        size: inner.settings.size.height(),
    };
    let _ = app.emit_to(PET, "view", view);
}

/// Sends one picture of the stream.
pub fn emit_picture(app: &AppHandle, stream: &Stream, id: u64) {
    if let Some(image) = stream.pictures.get(&id) {
        let picture = PictureView {
            generation: stream.generation,
            id,
            width: image.width,
            height: image.height,
            pixels: &image.pixels,
        };
        let _ = app.emit_to(PET, "picture", picture);
    }
}

/// The page has (re)loaded: it gets the whole state again, the pictures first.
#[tauri::command]
fn ready(app: AppHandle, shared: tauri::State<'_, Arc<Shared>>) {
    let inner = shared.lock();
    let mut ids: Vec<_> = inner.stream.pictures.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        emit_picture(&app, &inner.stream, id);
    }
    emit_view(&app, &inner);
    let _ = app.emit_to(PET, "hover", inner.hovering);
}

/// Where the page drew what, and how large the window should be. The window grows and shrinks around the bottom
/// middle, where the pet stands.
#[tauri::command]
fn layout(window: WebviewWindow, shared: tauri::State<'_, Arc<Shared>>, layout: Layout) {
    let (first, is_new) = {
        let mut inner = shared.lock();
        let changed = (inner.layout.width, inner.layout.height) != (layout.width, layout.height);
        inner.layout = layout.clone();
        if !changed && inner.has_shown {
            return;
        }
        (!std::mem::replace(&mut inner.has_shown, true), inner.is_new)
    };
    let (width, height) = (
        layout.width.clamp(1.0, 2000.0),
        layout.height.clamp(1.0, 2000.0),
    );
    let scale = window.scale_factor().unwrap_or(1.0);
    if let (Ok(position), Ok(size)) = (window.inner_position(), window.inner_size()) {
        let (new_width, new_height) = (width * scale, height * scale);
        let x = f64::from(position.x) + (f64::from(size.width) - new_width) / 2.0;
        let y = f64::from(position.y) + f64::from(size.height) - new_height;
        let _ = window.set_size(LogicalSize::new(width, height));
        if !first {
            let (x, y) = on_its_screen(&window, (x, y), (new_width, new_height));
            let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
        }
    }
    if first {
        // The new size, since the window may not report it yet.
        put_on_a_screen(&window, is_new, (width * scale, height * scale));
        let _ = window.show();
    }
}

/// Keeps a window that grew within the screen it is on, so that a bubble does not reach beyond its edge.
fn on_its_screen(
    window: &WebviewWindow,
    (x, y): (f64, f64),
    (width, height): (f64, f64),
) -> (f64, f64) {
    let Ok(Some(monitor)) = window.monitor_from_point(x + width / 2.0, y + height / 2.0) else {
        return (x, y);
    };
    let area = monitor.work_area();
    let (left, top) = (f64::from(area.position.x), f64::from(area.position.y));
    let (right, bottom) = (
        left + f64::from(area.size.width),
        top + f64::from(area.size.height),
    );
    (
        x.min(right - width).max(left),
        y.min(bottom - height).max(top),
    )
}

/// On the first start, and when a screen no longer shows the saved position, as after unplugging one, the pet goes
/// to the bottom right of the main screen.
fn put_on_a_screen(window: &WebviewWindow, is_new: bool, size: (f64, f64)) {
    let Ok(position) = window.outer_position() else {
        return;
    };
    let middle = (
        f64::from(position.x) + size.0 / 2.0,
        f64::from(position.y) + size.1 / 2.0,
    );
    if !is_new && let Ok(Some(_)) = window.monitor_from_point(middle.0, middle.1) {
        return;
    }
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return;
    };
    let area = monitor.work_area();
    let margin = MARGIN * monitor.scale_factor();
    let x = f64::from(area.position.x) + f64::from(area.size.width) - size.0 - margin;
    let y = f64::from(area.position.y) + f64::from(area.size.height) - size.1 - margin;
    let _ = window.set_position(PhysicalPosition::new(x as i32, y as i32));
}

/// A press on the pet, or its release.
#[tauri::command]
fn hold(window: WebviewWindow, shared: tauri::State<'_, Arc<Shared>>, held: bool) {
    let mut inner = shared.lock();
    inner.held = held;
    if held {
        inner.ignoring = Some(false);
        let _ = window.set_ignore_cursor_events(false);
    } else {
        inner.dragging = None;
    }
}

/// The page has started a drag. It ends once the window stops moving, because the page may not hear the release.
#[tauri::command]
fn dragging(shared: tauri::State<'_, Arc<Shared>>) {
    shared.lock().dragging = Some(Instant::now());
}

/// A click: opens the most urgent bottle and jumps to its pane, once at a time.
#[tauri::command]
fn open(app: AppHandle, shared: tauri::State<'_, Arc<Shared>>) {
    let now = Instant::now();
    let (opener, buddy, env) = {
        let mut inner = shared.lock();
        let is_double = inner
            .last_click
            .is_some_and(|last| now.duration_since(last) < DOUBLE_CLICK);
        inner.last_click = Some(now);
        if is_double {
            return;
        }
        let Some(buddy) = inner.buddy.clone() else {
            let note = inner
                .hint
                .clone()
                .unwrap_or_else(|| "buddy is not installed".into());
            emit_outcome(
                &app,
                Outcome {
                    lines: Vec::new(),
                    note: Some(note),
                },
            );
            return;
        };
        // Taken while it runs, so that a second click does nothing.
        let Some(opener) = inner.opener.take() else {
            return;
        };
        (opener, buddy, inner.env.clone())
    };
    let shared = Arc::clone(&shared);
    thread::spawn(move || {
        let mut opener = opener;
        let outcome = match opener.open(&buddy, &env) {
            Ok(answer) => open::outcome(&answer),
            Err(e) => Outcome {
                lines: Vec::new(),
                note: Some(format!("The jump failed: {e}")),
            },
        };
        shared.lock().opener = Some(opener);
        emit_outcome(&app, outcome);
    });
}

fn emit_outcome(app: &AppHandle, outcome: Outcome) {
    let _ = app.emit_to(PET, "opened", outcome);
}

/// The menu at the pointer, the same as that of the menu bar.
#[tauri::command]
fn menu(window: WebviewWindow, menus: tauri::State<'_, tray::Menus>) {
    let _ = window.popup_menu(&menus.menu);
}

/// Hides the pet for an hour. `buddy frames` keeps running, so that the state is fresh when it comes back.
pub fn hide_for_an_hour(app: &AppHandle) {
    let Some(window) = app.get_webview_window(PET) else {
        return;
    };
    let shared = app.state::<Arc<Shared>>();
    let hide = shared.hides.fetch_add(1, Ordering::Relaxed) + 1;
    let _ = window.hide();
    tray::set_hidden(app, true);
    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(HIDDEN);
        let shared = app.state::<Arc<Shared>>();
        if shared.hides.load(Ordering::Relaxed) == hide {
            show(&app);
        }
    });
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PET) {
        app.state::<Arc<Shared>>()
            .hides
            .fetch_add(1, Ordering::Relaxed);
        let _ = window.show();
        tray::set_hidden(app, false);
    }
}

/// Saves the settings and lets the views follow.
pub fn change_settings(app: &AppHandle, change: impl FnOnce(&mut Settings)) -> std::io::Result<()> {
    let shared = app.state::<Arc<Shared>>();
    let mut inner = shared.lock();
    let mut settings = inner.settings.clone();
    change(&mut settings);
    settings.save(&shared.settings_file)?;
    inner.settings = settings;
    emit_view(app, &inner);
    Ok(())
}

pub fn run() {
    let app = tauri::Builder::default()
        // A second start shows the pet that runs instead of a second one.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show(app)
        }))
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::POSITION)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(tauri::generate_handler![
            ready, layout, hold, dragging, open, menu
        ])
        .on_window_event(|window, event| {
            if let WindowEvent::Moved(_) = event {
                let shared = window.state::<Arc<Shared>>();
                let mut inner = shared.lock();
                if inner.dragging.is_some() {
                    inner.dragging = Some(Instant::now());
                }
            }
        })
        .setup(|app| {
            // No icon in the Dock and no menu bar of its own: the menu is in the menu bar's tray.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let folder = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| env::temp_dir().join("buddy-desktop"));
            let is_new = !folder
                .join(tauri_plugin_window_state::DEFAULT_FILENAME)
                .exists();
            let shared = Arc::new(Shared::new(folder.join("settings.json"), is_new));
            app.manage(Arc::clone(&shared));
            tray::build(app.handle())?;
            supervisor::start(app.handle().clone(), Arc::clone(&shared));
            pointer::start(app.handle().clone(), shared);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app could not be built");
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            // `buddy frames` ends by itself when its parent is gone, but not on every system.
            let shared = app.state::<Arc<Shared>>();
            shared.stop_child();
        }
    });
}

/// Ends the stream with a fault that the page shows.
pub fn fail(app: &AppHandle, shared: &Shared, generation: u64, fault: Fault) {
    let mut inner = shared.lock();
    inner.stream = Stream::failed(generation, fault);
    emit_view(app, &inner);
}
