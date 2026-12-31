//! What the threads share, behind one lock. It uses no other module of the app.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

use buddy_desktop_core::aim::{self, Drag, Screens};
use buddy_desktop_core::hide::Hiding;
use buddy_desktop_core::hit::Layout;
use buddy_desktop_core::menu::{Asked, Contents};
use buddy_desktop_core::open::Opener;
use buddy_desktop_core::place::{Canvas, Point, Sides, Spot};
use buddy_desktop_core::remind::{Clicked, Reminders};
use buddy_desktop_core::resize::Resizing;
use buddy_desktop_core::settings::Settings;
use buddy_desktop_core::spot_file;
use buddy_desktop_core::start;
use buddy_desktop_core::status::{Answered, LastAsked};
use buddy_desktop_core::stream::Stream;
use buddy_desktop_core::switch::{Question, Switch};
use buddy_desktop_core::unlock::News;
use buddy_desktop_core::update::{Step, Version};

/// The label of the one window, as in `tauri.conf.json`.
pub const PET: &str = "pet";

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

/// The state itself, by feature.
pub struct Inner {
    pub stream: Stream,
    pub program: Program,
    pub settings: Kept,
    pub shortcut: Shortcut,
    pub page: Page,
    pub desk: Desk,
    pub pointer: Pointer,
    pub showing: Showing,
    pub remind: Remind,
    pub jump: Jump,
    pub update: Update,
    pub status: Status,
}

/// The `buddy` that the pet runs.
#[derive(Default)]
pub struct Program {
    pub buddy: Option<PathBuf>,
    pub env: Vec<(OsString, OsString)>,
    /// The `buddy frames` that runs, to end it from elsewhere.
    pub child: Option<Child>,
}

/// The settings, and what the level unlocks in them.
pub struct Kept {
    pub now: Settings,
    /// Why the settings file cannot be read. Until that is mended, changes last only as long as the app runs.
    pub error: Option<String>,
    /// What there was to tell when the level last rose.
    pub news: Option<News>,
}

/// The key for the next session.
#[derive(Default)]
pub struct Shortcut {
    /// Why it does not work, while it is turned on.
    pub error: Option<String>,
}

/// What the page has and what it drew, and what the menu and the title of the window show with it.
#[derive(Default)]
pub struct Page {
    /// Pictures of the stream that the page does not have yet.
    pub unsent: Vec<u64>,
    /// What the page drew. `None` before it drew anything.
    pub layout: Option<Layout>,
    /// Whether there is something to show: a first picture and state, or the reason why there is none.
    pub has_begun: bool,
    /// A window with a note is open.
    pub is_telling: bool,
    /// The name that the window has.
    pub shown_name: Option<String>,
    /// What the menu holds that follows the state.
    pub shown_menu: Contents,
}

/// Where the pet stands, and its window.
#[derive(Default)]
pub struct Desk {
    pub screens: Screens,
    /// Where the pet stands. Only a drag changes it. `None` before the first one.
    pub spot: Option<Spot>,
    /// Where the page puts the texts around the pet.
    pub sides: Sides,
    /// The window, if it has a size of its own and does not follow that of the page.
    pub canvas: Option<Canvas>,
    /// From `Any size` in the menu until the pet has another one. A drag then changes its size and not its place.
    pub resizing: Option<Resizing>,
    /// The spot of the pet meanwhile, if it had none.
    pub resizing_at: Option<Spot>,
}

/// The mouse on the pet.
#[derive(Default)]
pub struct Pointer {
    /// From a press on the pet until it is released. The window then takes the mouse.
    pub held: bool,
    /// The drag that runs.
    pub dragging: Option<Drag>,
    pub hovering: bool,
    /// What the window was last told about letting the mouse through.
    pub ignoring: Option<bool>,
}

/// Whether the pet shows.
pub struct Showing {
    /// Hidden for a while from the menu.
    pub hiding: Option<Hiding>,
    /// `buddy desktop on` and `off`. The pet shows only if it is not hidden either.
    pub switch: Switch,
    /// The user opened the app, and is told if the pet is off once a stream says so.
    pub asks_if_off: Question,
    /// The question about it is open.
    pub is_asking: bool,
}

/// The notifications.
#[derive(Default)]
pub struct Remind {
    pub reminders: Reminders,
    /// The last click on a notification. Only macOS needs it.
    pub clicked: Clicked,
    /// The bottle to open once the program is found, after a click on a notification that started the app.
    pub awaited: Option<String>,
}

/// The way to a session.
pub struct Jump {
    /// Taken while one runs.
    pub opener: Option<Opener>,
    pub last_click: Option<Instant>,
}

/// The updates.
pub struct Update {
    /// How far a look for updates is. Only `update` changes it.
    pub step: Step,
    /// Whether an update worked that has just started the app. Told once.
    pub is_updated: Option<bool>,
}

/// What `buddy status` says.
#[derive(Default)]
pub struct Status {
    /// What it said last, and the number of that question.
    pub last: Asked,
    pub answered: Answered,
    /// When it was last asked for the menu.
    pub asked_at: LastAsked,
    /// A line about the setup, such as an empty data directory.
    pub hint: Option<String>,
}

impl Inner {
    /// The user is done with the size of the pet, or it does not show any more. Whether that was going on.
    pub fn stop_resizing(&mut self) -> bool {
        self.desk.resizing_at = None;
        self.desk.resizing.take().is_some()
    }

    /// The size of the pet, for where it stands.
    pub fn pet_size(&self) -> Point {
        aim::pet_size(self.page.layout.as_ref(), self.settings.now.pet_height())
    }

    /// The spot of a pet that has none and stands where every pet does at first.
    pub fn first_spot(&self) -> Option<Spot> {
        aim::first_spot(self.pet_size(), &self.desk.screens.all)
    }
}

impl Shared {
    pub fn new(settings_file: PathBuf, spot_file: PathBuf) -> Self {
        let (settings, settings_error) = match Settings::read(&settings_file) {
            Ok(settings) => (settings, None),
            Err(e) => (Settings::default().adopted(), Some(settings_error(&e))),
        };
        let args: Vec<_> = env::args().collect();
        let is_updated = start::came_of(&args);
        Self {
            inner: Mutex::new(Inner {
                stream: Stream::new(0, Instant::now()),
                program: Program::default(),
                settings: Kept {
                    now: settings,
                    error: settings_error,
                    news: None,
                },
                shortcut: Shortcut::default(),
                page: Page::default(),
                desk: Desk {
                    spot: spot_file::load(&spot_file),
                    ..Desk::default()
                },
                pointer: Pointer::default(),
                showing: Showing {
                    hiding: None,
                    switch: Switch::default(),
                    asks_if_off: Question::at_start(start::is_by_user(&args)),
                    is_asking: false,
                },
                remind: Remind::default(),
                jump: Jump {
                    opener: Some(Opener::default()),
                    last_click: None,
                },
                update: Update {
                    step: match is_updated {
                        Some(true) => Step::Updated(Version::own()),
                        _ => Step::Idle,
                    },
                    is_updated,
                },
                status: Status::default(),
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
        if let Some(child) = self.lock().program.child.as_mut() {
            let _ = child.kill();
        }
    }

    pub fn request_restart(&self) {
        self.restart.store(true, Ordering::SeqCst);
        self.stop_child();
    }

    /// The pet stands there from now on, also after a restart. Nothing changes without a spot.
    pub fn keep_spot(&self, spot: Option<Spot>) {
        if let Some(spot) = spot {
            self.lock().desk.spot = Some(spot.clone());
            let _ = spot_file::save(&self.spot_file, &spot);
        }
    }
}

/// What to say about a settings file that cannot be read.
pub fn settings_error(e: &std::io::Error) -> String {
    format!(
        "settings.json cannot be read, so changes last only until you quit. Choose Edit settings, mend it, then Restart: {e}"
    )
}
