//! What the threads share, behind one lock, and what they all need to use it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;
use std::{env, thread};

use buddy_desktop_core::hide::Hiding;
use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::menu::{Asked, Contents};
use buddy_desktop_core::open::Opener;
use buddy_desktop_core::place::{Canvas, Sides, Spot};
use buddy_desktop_core::remind::{Clicked, Reminders};
use buddy_desktop_core::resize::Resizing;
use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::stream::Stream;
use buddy_desktop_core::switch::Switch;
use buddy_desktop_core::unlock::News;
use buddy_desktop_core::update::{Step, Version};
use tauri::{AppHandle, Manager};

use crate::desk::{Drag, Screens};
use crate::{desk, update};

/// The label of the one window, as in `tauri.conf.json`.
pub const PET: &str = "pet";
/// The argument of a start at login, which is none by the user.
pub const AT_LOGIN: &str = "--at-login";

/// Everything the threads share, behind one lock.
///
/// **Nothing is called on the window, the menu or the page while the lock is held.** Such a call from another thread
/// waits for the main thread, which may itself wait for the lock, and then the app hangs for good. So the lock is
/// taken to read or change the state, and given back before anything is shown.
pub struct Shared {
    inner: Mutex<Inner>,
    /// Asks the supervisor to start `buddy frames` anew, with the settings read again.
    pub restart: AtomicBool,
    /// Counts the questions to `buddy status`, so that an older answer never takes the place of a newer one.
    pub asked: AtomicU64,
    pub settings_file: PathBuf,
    /// Where the pet stands, apart from the settings, which the user edits.
    pub spot_file: PathBuf,
    /// The view is about to be sent anyway.
    pub is_publishing: AtomicBool,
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
    pub news: Option<News>,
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
    pub clicked: Clicked,
    /// `buddy desktop on` and `off`. The pet shows only if it is not hidden either.
    pub switch: Switch,
    /// The user opened the app, and is told if the pet is off once a stream says so.
    pub asks_if_off: bool,
    /// The question about it is open.
    pub is_asking: bool,
    /// A window with a note is open.
    pub is_telling: bool,
    /// How far a look for updates is. Only `update` changes it.
    pub update: Step,
    /// Whether an update worked that has just started the app. Told once.
    pub is_updated: Option<bool>,
    pub opener: Option<Opener>,
    /// The bottle to open once the program is found, after a click on a notification that started the app.
    pub awaited: Option<String>,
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
pub fn is_by_user(args: &[String]) -> bool {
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

/// Runs a command of `buddy` that changes something, only because the user asked for it, with the program and the
/// environment of the stream. What came of it goes to the main thread.
pub fn run_buddy(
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
