//! The live view: follows the event logs, draws the beach and opens bottles.

use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Write};
use std::mem;
use std::panic;
use std::process;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::crossterm::cursor::Show;
use ratatui::crossterm::event::{self, Event as Input, KeyCode, KeyEvent, KeyModifiers};
use ratatui::crossterm::terminal::{
    BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate,
};
use ratatui::crossterm::{execute, queue};
use ratatui::layout::Rect;

use crate::appearance::art;
use crate::appearance::choice::{Choice, Drawn, Wish, choose};
use crate::appearance::mood::Mood;
use crate::appearance::sprite::Sprite;
use crate::base::background::cancelled_by_signals;
use crate::base::stdio::{hung_up, print};
use crate::base::time;
use crate::beach::{self, Boats, Body, Bottle, LEVEL_STEPS, Level, Scene, Spot};
use crate::clock::TimeOfDay;
use crate::companion::Facts;
use crate::companion::identity::{Buddy, DEFAULT_NAME};
use crate::companion::progression::{Progress, Rises};
use crate::companion::species::Species;
use crate::events::{Event, State};
use crate::images::{self, Exhibit, Heard, Images};
use crate::journal::{Days, Journal};
use crate::kitty::Kitty;
use crate::open::{self, Place};
use crate::store::{self, Gap, Reader, Store, tell_gaps};
use crate::sync::Receiving;
use crate::terminal::Jumper;

/// Milliseconds between two pictures of the full beach, of a quiet pane, and of a quiet pane with a pet of
/// the user's own, whose frames are 250 ms apart. Looking just as rarely would now and then miss one.
const PAUSES: [u64; 3] = [100, 250, 125];
/// How often to look for new events.
const POLL: Duration = Duration::from_millis(250);
/// Seconds an opened bottle's text stays when no key is pressed.
const READING: f32 = 8.0;
/// Seconds a new level is announced.
const MOMENT: f32 = 10.0;
/// How long a pane keeps its size before images are sent for it. While somebody drags its edge, each step would
/// send another one.
const SETTLED: Duration = Duration::from_millis(250);
/// How long the rest of an answer of the terminal may take once its start is there.
const REST: Duration = Duration::from_millis(500);
/// A terminal that has not answered after this time is not going to.
const ANSWER: Duration = Duration::from_secs(2);
/// How long the view stays for an answer when it is left before that.
const LAST_WAIT: Duration = Duration::from_millis(150);
/// How often the guard looks at the terminal and the stop flag.
const TICK: Duration = Duration::from_millis(50);
/// How long the loop may take to leave after a signal. It wakes at least every 250 ms.
const GRACE: Duration = Duration::from_millis(400);
/// How long the guard may take to restore a terminal that might be frozen.
const RESTORE: Duration = Duration::from_millis(100);

/// `species` and `pet` are what the user asked for, see `choose`. `only_blocks` keeps the view from using images.
pub fn run(species: Option<Species>, pet: Option<&str>, only_blocks: bool) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        // Nothing is drawn here, but a pet that is chosen in vain should not stay a secret.
        explain(choose(Store::from_env().as_ref(), pet, species).why);
        return print(&report());
    }
    // Leave through the loop when killed, so the terminal is restored.
    let stop = cancelled_by_signals()?;

    let start = Instant::now();
    let mut watch = Watch::new(Store::from_env());
    watch.wish = Wish::new(pet, species);
    let helpers = Arc::clone(&watch.helpers);
    let (guarded, asked) = (Arc::clone(&helpers), Arc::clone(&stop));
    thread::Builder::new().spawn(move || guard(&asked, &guarded))?;
    watch.look_at_pet();
    let has_images = !only_blocks && images::may_ask();
    let mut view = |terminal: &mut ratatui::DefaultTerminal| -> io::Result<()> {
        let mut gallery = match has_images {
            true => Some(Gallery::open(terminal.backend_mut())?),
            false => None,
        };
        while !stop.load(Ordering::Relaxed) {
            let t = start.elapsed().as_secs_f32();
            watch.clock.look(time::now(), |now| {
                (store::time_of_day(now), store::days(now))
            });
            watch.look_out(t);
            // `draw` would do this only after the boats have their places, so the number of those
            // without a boat could be that of the size before.
            terminal.autoresize()?;
            let area = terminal.get_frame().area();
            watch.moor(beach::boat_room(area));
            let scene = watch.scene(t);
            let figure = watch.choice.drawn(&watch.facts);
            let is_new = mem::take(&mut watch.is_own_new);
            let is_image = match &mut gallery {
                Some(gallery) => gallery.prepare(terminal.backend_mut(), area, is_new)?,
                None => false,
            };
            let mut spot = None;
            let drawn = terminal.draw(|frame| {
                // It may have changed again since `prepare`. The next frame then starts over.
                let is_image = is_image && frame.area() == area;
                let area = frame.area();
                let (body, id) = match (figure, &mut watch.own) {
                    (Drawn::Species(species), _) => (Body::Species(art::of(species)), 0),
                    (Drawn::Own(_), Some(own)) => {
                        let room = beach::room(area);
                        let (id, picture) = own.picture(scene.mood, start.elapsed(), room);
                        let body = match is_image {
                            true => Body::Image(picture),
                            false => Body::Own(picture),
                        };
                        (body, id)
                    }
                    // Never: `look_at_pet` takes over the choice and its pet together.
                    (Drawn::Own(_), None) => return,
                };
                spot = beach::render(area, frame.buffer_mut(), t, body, &scene).map(|s| (id, s));
            })?;
            let area = drawn.area;
            if let Some(gallery) = &mut gallery {
                let shown = watch.own.as_ref().zip(spot);
                gallery.show(terminal.backend_mut(), area, shown, &helpers)?;
            }
            let pause = match (beach::is_quiet(area), figure) {
                (false, _) => PAUSES[0],
                (true, Drawn::Species(_)) => PAUSES[1],
                (true, Drawn::Own(_)) => PAUSES[2],
            };
            let images = gallery.as_mut().map(|gallery| &mut gallery.images);
            if let Some(key) = next_key(Duration::from_millis(pause), images)? {
                if is_quit(key) {
                    break;
                }
                let t = start.elapsed().as_secs_f32();
                watch.press(Press::of(key), t);
            }
        }
        gallery.map_or(Ok(()), Gallery::close)
    };
    let mut terminal = ratatui::try_init();
    if has_images {
        take_images_away_in_a_panic(Arc::clone(&helpers));
    }
    let result = match &mut terminal {
        Ok(terminal) => view(terminal),
        Err(e) => Err(io::Error::other(e.to_string())),
    };
    if hung_up(&io::stdin()) {
        // The guard has not noticed yet. Restoring would fail and panic, as stderr is gone too.
        lock(&helpers).stop();
        process::exit(0);
    }
    // First, because some terminals have images of their own for the full-screen view.
    lock(&helpers).take_images_away();
    ratatui::restore();
    // On the view itself it would leave a mess.
    explain(watch.choice.why.take());
    tell_gaps("watch", watch.gaps());
    result
}

fn explain(why: Option<String>) {
    if let Some(why) = why {
        // Nothing helps if stderr is closed.
        let _ = writeln!(io::stderr(), "buddy watch: {why}");
    }
}

/// Ends the process when the loop cannot. Crossterm reads a closed terminal forever, waits for the
/// rest of an incomplete key without a limit, and a frozen pane blocks drawing.
fn guard(stop: &AtomicBool, helpers: &Mutex<Helpers>) {
    let mut asked = None;
    let gone = loop {
        // Waiting in `poll` instead would miss a hangup on macOS once a key was pressed.
        thread::sleep(TICK);
        if hung_up(&io::stdin()) {
            break true;
        }
        if stop.load(Ordering::Relaxed) && asked.get_or_insert_with(Instant::now).elapsed() > GRACE
        {
            break false;
        }
    };
    // Kept locked until the end, so no other jump starts.
    let mut helpers = lock(helpers);
    helpers.stop();
    if !gone {
        let (done, restored) = channel();
        // The blocked loop may hold stdout, so this may never finish.
        let farewell = mem::take(&mut helpers.farewell);
        thread::spawn(move || {
            take_away(&farewell);
            let _ = ratatui::try_restore();
            let _ = execute!(io::stdout(), Show);
            let _ = done.send(());
        });
        let _ = restored.recv_timeout(RESTORE);
    }
    process::exit(0);
}

/// What runs commands of the terminal beside the loop.
#[derive(Default)]
struct Helpers {
    jumper: Jumper,
    /// What to write so that no image stays behind. Some terminals would show it over the shell.
    farewell: String,
}

impl Helpers {
    /// Returns once none of their commands is left.
    fn stop(&mut self) {
        self.jumper.stop();
    }

    fn take_images_away(&mut self) {
        take_away(&mem::take(&mut self.farewell));
    }
}

/// Ends a command that may have been cut off, writes this one, and ends the frame. There is nobody left to tell if
/// that fails.
fn take_away(farewell: &str) {
    if !farewell.is_empty() {
        let mut out = io::stdout();
        let _ = write!(out, "\x1b\\{farewell}");
        let _ = execute!(out, EndSynchronizedUpdate);
    }
}

fn lock(helpers: &Mutex<Helpers>) -> MutexGuard<'_, Helpers> {
    helpers.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The hook of ratatui leaves the full-screen view, so this has to come before it.
fn take_images_away_in_a_panic(helpers: Arc<Mutex<Helpers>>) {
    let next = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        // The thread that panics may hold it already.
        if let Ok(mut helpers) = helpers.try_lock() {
            helpers.take_images_away();
        }
        next(info);
    }));
}

/// The images over the beach, if the terminal can show them. Until it says so, the pet is drawn in blocks.
struct Gallery {
    images: Images,
    asked: Instant,
    /// The size they were made for.
    area: Option<Rect>,
    /// When that changed last.
    resized: Option<Instant>,
}

impl Gallery {
    /// Asks the terminal. One that does not understand may print the question, so the view is cleared after it.
    fn open(out: &mut impl Write) -> io::Result<Self> {
        let (images, question) = Images::ask(Kitty);
        write!(out, "{question}")?;
        execute!(out, Clear(ClearType::All))?;
        Ok(Self {
            images,
            asked: Instant::now(),
            area: None,
            resized: None,
        })
    }

    /// Starts a frame of this size, and tells whether the pet is an image in it. `is_new` tells that it is not the
    /// pet of the frame before.
    fn prepare(&mut self, out: &mut impl Write, area: Rect, is_new: bool) -> io::Result<bool> {
        let is_resized = self.area.is_some_and(|before| before != area);
        self.area = Some(area);
        if is_resized {
            self.resized = Some(Instant::now());
        }
        let is_ready = self.images.is_ready();
        if is_ready {
            // What changes together is then seen together.
            queue!(out, BeginSynchronizedUpdate)?;
        }
        // A new size has cleared the terminal, and it differs whether that took the images along.
        if is_resized || is_new || !is_ready {
            write!(out, "{}", self.images.clear())?;
        }
        let is_settled = self
            .resized
            .is_none_or(|resized| resized.elapsed() >= SETTLED);
        Ok(is_ready && is_settled)
    }

    /// Ends the frame, which was drawn in this size, with the picture of the pet that has this number, or without one.
    fn show(
        &mut self,
        out: &mut impl Write,
        area: Rect,
        pet: Option<(&Sprite, (usize, Spot))>,
        helpers: &Mutex<Helpers>,
    ) -> io::Result<()> {
        if self.area != Some(area) {
            // Drawing cleared the terminal once more, so the next frame starts over, whatever its size.
            self.area = Some(Rect::ZERO);
        }
        let is_quiet = beach::is_quiet(area);
        let text = match &pet {
            Some((sprite, (id, spot))) => {
                let picture = || sprite.image(*id, spot.frame, |c| beach::tint(c, is_quiet));
                let is_hidden = |x, y| spot.hidden.contains(&(x, y).into());
                self.images.show(&[Exhibit {
                    // At most eight for each mood.
                    name: *id as u8,
                    picture: &picture,
                    parts: images::parts(spot.cells, sprite.image_size(spot.frame), is_hidden),
                }])
            }
            None => self.images.show(&[]),
        };
        // Before anything is written, because the guard may have to clean up in the middle of it.
        lock(helpers).farewell = self.images.farewell();
        write!(out, "{text}")?;
        if self.images.is_ready() {
            queue!(out, EndSynchronizedUpdate)?;
        }
        out.flush()
    }

    /// Waits a moment for an answer that is on its way, or the shell would get it.
    fn close(mut self) -> io::Result<()> {
        if !self.images.is_waiting() || self.asked.elapsed() > ANSWER {
            return Ok(());
        }
        let deadline = Instant::now() + LAST_WAIT;
        while self.images.is_waiting()
            && event::poll(deadline.saturating_duration_since(Instant::now()))?
        {
            if let Input::Key(key) = event::read()? {
                self.images.hear(key);
            }
        }
        Ok(())
    }
}

/// The next key that the user presses, if one comes in this time. What the terminal answers about images is none.
fn next_key(mut pause: Duration, mut images: Option<&mut Images>) -> io::Result<Option<KeyEvent>> {
    while event::poll(pause)? {
        let Input::Key(key) = event::read()? else {
            return Ok(None);
        };
        if !key.is_press() {
            return Ok(None);
        }
        match images
            .as_mut()
            .map_or(Heard::Key, |images| images.hear(key))
        {
            Heard::Key => return Ok(Some(key)),
            Heard::Piece => pause = REST,
            Heard::End => return Ok(None),
        }
    }
    if let Some(images) = images {
        images.stop_listening();
    }
    Ok(None)
}

/// What a key asks for that does not leave.
enum Press {
    /// The most urgent bottle, and its session.
    Open,
    /// Every finished bottle.
    OpenFinished,
    /// Only takes the text away, as every key does.
    Other,
}

impl Press {
    /// A capital letter, because opening all has no way back and text may be typed into the wrong pane.
    fn of(key: KeyEvent) -> Self {
        let is_plain = (key.modifiers - KeyModifiers::SHIFT).is_empty();
        match key.code {
            KeyCode::Enter => Self::Open,
            KeyCode::Char('A') if is_plain => Self::OpenFinished,
            _ => Self::Other,
        }
    }
}

fn is_quit(key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('q') | KeyCode::Esc => true,
        KeyCode::Char('c') => key.modifiers.contains(KeyModifiers::CONTROL),
        _ => false,
    }
}

/// Plain text for scripts and terminals without a live view. It opens nothing.
fn report() -> String {
    let (mut state, mut own) = (State::default(), None);
    let mut name = DEFAULT_NAME.to_string();
    if let Some(store) = Store::from_env() {
        let mut reader = store.reader();
        reader.poll();
        tell_gaps("watch", reader.gaps());
        state = State::fold(reader.logs());
        own = store.own_device();
        if let Some(buddy) = Buddy::find(reader.logs()) {
            name = buddy.shown_name();
        }
    }
    let now = time::now();
    let lines: String = state
        .bottles(now)
        .iter()
        .map(|bottle| bottle.lines(now, own.as_ref())[0].clone() + "\n")
        .collect();
    if lines.is_empty() {
        return format!("{name} is enjoying the sunshine on the beach.\n");
    }
    lines
}

struct Watch {
    store: Option<Store>,
    reader: Option<Reader>,
    last_read: Option<Instant>,
    receiving: Receiving,
    wish: Wish,
    /// What to draw. The pictures of the pet in it have moved to `own`.
    choice: Choice,
    own: Option<Sprite>,
    /// `own` is another one than in the frame before.
    is_own_new: bool,
    /// What the logs say about the Buddy. It can arrive or change with a sync.
    facts: Facts,
    state: State,
    progress: Progress,
    rises: Rises,
    /// The level that was reached last and when that stops being news.
    risen: Option<(u64, f32)>,
    berths: Berths,
    moorings: Moorings,
    /// The text on screen and when it goes away.
    message: Option<(Vec<String>, f32)>,
    clock: Clock,
    journal: Journal,
    /// The days for which `journal` was counted.
    counted: Days,
    /// The event whose text was shown last.
    shown: Option<String>,
    /// Shared with the guard, which has to stop them when the loop cannot.
    helpers: Arc<Mutex<Helpers>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        lock(&self.helpers).stop();
    }
}

impl Watch {
    fn new(store: Option<Store>) -> Self {
        Self {
            reader: store.as_ref().map(Store::reader),
            store,
            last_read: None,
            receiving: Receiving::default(),
            wish: Wish::default(),
            choice: Choice::default(),
            own: None,
            is_own_new: false,
            facts: Facts::default(),
            state: State::default(),
            progress: Progress::default(),
            rises: Rises::default(),
            risen: None,
            berths: Berths::default(),
            moorings: Moorings::default(),
            message: None,
            clock: Clock::default(),
            journal: Journal::default(),
            counted: Days::default(),
            shown: None,
            helpers: Arc::default(),
        }
    }

    /// Takes over what `buddy look` says, if that changed.
    fn look_at_pet(&mut self) {
        if let Some(mut choice) = self.wish.look(self.store.as_ref()) {
            self.own = choice.pet.take().map(Sprite::new);
            self.is_own_new = true;
            self.choice = choice;
        }
    }

    fn look_out(&mut self, t: f32) {
        if self.last_read.is_some_and(|read| read.elapsed() < POLL) {
            return;
        }
        // Bottles from before the view opened already lie on the sand.
        let arrival = self.last_read.map(|_| t);
        self.last_read = Some(Instant::now());
        self.look_at_pet();
        if let Some(store) = &self.store {
            self.receiving.keep_up(store);
        }
        if let Some(reader) = &mut self.reader {
            let is_new = reader.poll();
            if is_new {
                self.state = State::fold(reader.logs());
                self.progress = Progress::fold(reader.logs());
                self.facts = Facts::of(Buddy::find(reader.logs()).as_ref(), &self.progress);
            }
            // The tide takes the castle at midnight, without any news.
            if is_new || self.counted != self.clock.days {
                self.journal = Journal::fold(reader.logs(), &self.clock.days);
                self.counted = self.clock.days;
            }
        }
        if self.rises.see(self.progress.level) {
            self.risen = Some((self.progress.level, t + MOMENT));
        }
        self.berths
            .update(&self.state.bottles(time::now()), arrival);
    }

    fn gaps(&self) -> &[Gap] {
        self.reader.as_ref().map_or(&[], Reader::gaps)
    }

    /// Gives every session that works its boat, as far as there is `room`.
    fn moor(&mut self, room: usize) {
        self.moorings.update(self.state.at_work(time::now()), room);
    }

    fn scene(&self, t: f32) -> Scene {
        let now = time::now();
        Scene {
            time: self.clock.time,
            mood: Mood::of(&self.state, now),
            bottles: self.berths.bottles(&self.state.bottles(now)),
            message: match &self.message {
                Some((lines, until)) if t < *until => lines.clone(),
                _ => Vec::new(),
            },
            level: Some(Level {
                number: self.progress.level,
                steps: self.progress.steps(LEVEL_STEPS),
                is_new: self
                    .risen
                    .is_some_and(|(level, until)| level == self.progress.level && t < until),
            }),
            is_incomplete: !self.gaps().is_empty(),
            boats: self.moorings.boats(),
            journal: self.journal,
        }
    }

    fn press(&mut self, press: Press, t: f32) {
        let shown = self.message.take().filter(|(_, until)| t < *until);
        match press {
            Press::Open => self.open(shown.is_some(), t),
            Press::OpenFinished => self.open_finished(shown, t),
            Press::Other => {}
        }
    }

    fn open(&mut self, reading: bool, t: f32) {
        let now = time::now();
        let previous = self.shown.as_deref().filter(|_| reading);
        let opened = match &self.store {
            Some(store) => open::open(store, self.state.next(now, previous), now),
            None => Ok(None),
        };
        let lines = match &opened {
            Ok(Some(opened)) => match opened.place {
                Place::Pane { inferred: true, .. } => with_guess(&opened.lines),
                _ => opened.lines.clone(),
            },
            Err(e) => vec![format!("could not open the bottle: {e}")],
            Ok(None) if reading => return,
            // The bottle may be in what is missing.
            Ok(None) if !self.gaps().is_empty() => but_unread("nothing waiting"),
            Ok(None) => {
                let calm = "nothing waiting".to_string();
                match self.state.working(now) {
                    0 => vec![calm],
                    n => vec![format!("{calm} · {n} working"), calm],
                }
            }
        };
        self.tell(lines, t);
        if let Ok(Some(opened)) = opened {
            if let Place::Pane { pane, .. } = opened.place {
                lock(&self.helpers).jumper.jump(pane);
            }
            self.shown = Some(opened.event.id);
        }
    }

    /// `shown` is the text on screen.
    fn open_finished(&mut self, shown: Option<(Vec<String>, f32)>, t: f32) {
        let now = time::now();
        let opened = match &self.store {
            Some(store) => open::open_finished(store, &self.state, now).map(|opened| opened.len()),
            None => Ok(0),
        };
        let lines = match opened {
            Err(e) => vec![format!("could not open the bottles: {e}")],
            // It may say how many this key has just opened.
            Ok(0) if shown.is_some() => {
                self.message = shown;
                return;
            }
            Ok(0) if !self.gaps().is_empty() => but_unread("nothing finished"),
            Ok(0) => vec!["nothing finished".into()],
            Ok(count) => {
                let bottles = if count == 1 { "bottle" } else { "bottles" };
                let short = format!("opened {count} {bottles}");
                match self.state.waiting(now).len() {
                    0 => vec![short],
                    waiting => vec![format!("{short} · {waiting} still waiting"), short],
                }
            }
        };
        self.tell(lines, t);
    }

    /// Shows this in place of the last text, and forgets which event that was about.
    fn tell(&mut self, lines: Vec<String>, t: f32) {
        // An earlier jump must not pull the user away from this text, wherever it leads.
        lock(&self.helpers).jumper.cancel();
        self.shown = None;
        self.message = Some((lines, t + READING));
        // Read the new event back before the next frame.
        self.last_read = self.last_read.and_then(|read| read.checked_sub(POLL));
    }
}

/// Says that there is nothing, and that it could be in what is missing.
fn but_unread(nothing: &str) -> Vec<String> {
    vec![
        format!("{nothing}, but some logs cannot be read, see `buddy status`"),
        format!("{nothing}, but some logs unread"),
        "some logs unread".into(),
    ]
}

/// Says after each version of a bottle's text that the pane it leads to was guessed. Without room for that, the
/// same version follows as it was, so that this never costs anything of the bottle.
fn with_guess(lines: &[String]) -> Vec<String> {
    let both = |line: &String| [format!("{line} · guessed pane"), line.clone()];
    lines.iter().flat_map(both).collect()
}

/// The time of day and the days, looked up once a minute.
#[derive(Default)]
struct Clock {
    minute: Option<u64>,
    /// Noon where the time zone cannot be found.
    time: TimeOfDay,
    /// Those of UTC where the time zone cannot be found.
    days: Days,
}

impl Clock {
    fn look(&mut self, now: u64, local: impl Fn(u64) -> (Option<TimeOfDay>, Option<Days>)) {
        let minute = now / 60_000;
        if self.minute.replace(minute) != Some(minute) {
            let (time, days) = local(now);
            self.time = time.unwrap_or_default();
            self.days = days.unwrap_or_else(|| Days::utc(now));
        }
    }
}

/// Where each bottle lies and when it drifted in, so the others stay put as they come and go.
#[derive(Default)]
struct Berths(BTreeMap<String, (usize, Option<f32>)>);

impl Berths {
    fn update(&mut self, bottles: &[&Event], arrival: Option<f32>) {
        self.0.retain(|id, _| bottles.iter().any(|b| b.id == *id));
        for bottle in bottles {
            if !self.0.contains_key(&bottle.id) {
                let taken = |slot: &usize| self.0.values().any(|(other, _)| other == slot);
                let slot = (0..).find(|slot| !taken(slot)).unwrap_or_default();
                self.0.insert(bottle.id.clone(), (slot, arrival));
            }
        }
    }

    fn bottles(&self, bottles: &[&Event]) -> Vec<Bottle> {
        bottles
            .iter()
            .filter_map(|bottle| {
                let &(slot, arrival) = self.0.get(&bottle.id)?;
                Some(Bottle {
                    urgent: bottle.needs_you(),
                    slot,
                    arrival,
                })
            })
            .collect()
    }
}

/// Device, host and ID of a session.
type Session = (String, String, String);

/// Which boat belongs to which session, so the others stay put as they come and go.
#[derive(Default)]
struct Moorings {
    slots: BTreeMap<Session, usize>,
    more: usize,
}

impl Moorings {
    fn update<'a>(&mut self, working: impl Iterator<Item = &'a Event>, room: usize) {
        let working: Vec<Session> = working
            .map(|event| {
                (
                    event.device.clone(),
                    event.host.clone(),
                    event.session.clone(),
                )
            })
            .collect();
        self.slots
            .retain(|session, slot| *slot < room && working.contains(session));
        for session in &working {
            if self.slots.len() == room {
                break;
            }
            if !self.slots.contains_key(session) {
                // Its own place if that is free, else the next one.
                let wanted = hash(session) as usize % room;
                let taken = |slot: &usize| self.slots.values().any(|other| other == slot);
                let mut slots = (0..room).map(|i| (wanted + i) % room);
                if let Some(slot) = slots.find(|slot| !taken(slot)) {
                    self.slots.insert(session.clone(), slot);
                }
            }
        }
        self.more = working.len() - self.slots.len();
    }

    fn boats(&self) -> Boats {
        Boats {
            slots: self.slots.values().copied().collect(),
            more: self.more,
        }
    }
}

/// The same number for the same session in every run, by FNV-1a.
fn hash((device, host, session): &Session) -> u32 {
    let bytes = [device, host, session]
        .into_iter()
        .flat_map(|part| part.bytes().chain([0]));
    bytes.fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::names::new_id;
    use crate::events::{Kind, SCHEMA};
    use crate::journal::Shell;
    use tempfile::tempdir;

    fn record(watch: &Watch, session: usize, kind: Kind) {
        record_at(watch, session, kind, time::now());
    }

    fn record_at(watch: &Watch, session: usize, kind: Kind, at: u64) {
        let event = Event {
            schema: SCHEMA,
            id: new_id(),
            device: "a".into(),
            device_label: "test".into(),
            at,
            host: "claude".into(),
            session: session.to_string(),
            project: "buddy".into(),
            kind,
        };
        watch.store.as_ref().unwrap().append(&event).unwrap();
    }

    /// Looks at the logs at `t`, however soon after the last time.
    fn look(watch: &mut Watch, t: f32) -> Scene {
        watch.last_read = watch.last_read.and_then(|read| read.checked_sub(POLL));
        watch.look_out(t);
        watch.scene(t)
    }

    fn level(scene: &Scene) -> (u64, u64, bool) {
        let level = scene.level.as_ref().unwrap();
        (level.number, level.steps, level.is_new)
    }

    /// The session of each boat, by its slot.
    fn boats(watch: &mut Watch, room: usize) -> (BTreeMap<usize, String>, usize) {
        look(watch, 1.0);
        watch.moor(room);
        let boats = watch.scene(1.0).boats;
        let named = watch.moorings.slots.iter();
        let slots: BTreeMap<_, _> = named.map(|((.., id), slot)| (*slot, id.clone())).collect();
        assert_eq!(boats.slots.len(), slots.len(), "two boats in one place");
        assert!(boats.slots.iter().all(|slot| *slot < room));
        (slots, boats.more)
    }

    #[test]
    fn only_a_capital_a_opens_all() {
        let opens_all = |code, modifiers| {
            let press = Press::of(KeyEvent::new(code, modifiers));
            matches!(press, Press::OpenFinished)
        };
        // Some terminals tell of the key that makes it a capital one.
        for modifiers in [KeyModifiers::NONE, KeyModifiers::SHIFT] {
            assert!(opens_all(KeyCode::Char('A'), modifiers));
            assert!(!opens_all(KeyCode::Char('a'), modifiers));
        }
        for modifiers in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
            assert!(!opens_all(KeyCode::Char('A'), modifiers));
        }
    }

    #[test]
    fn the_logs_are_looked_at_at_once_and_then_only_after_a_pause() {
        let dir = tempdir().unwrap();
        let mut watch = Watch::new(Some(Store::at(dir.path().join("home"))));
        record(&watch, 0, Kind::NeedsYou);
        watch.look_out(0.0);
        assert_eq!(watch.scene(0.0).bottles.len(), 1);
        record(&watch, 1, Kind::NeedsYou);
        // However slow this machine is, the pause is not over.
        watch.last_read = Instant::now().checked_add(Duration::from_secs(60));
        watch.look_out(0.1);
        assert_eq!(watch.scene(0.1).bottles.len(), 1);
        watch.last_read = Instant::now().checked_sub(Duration::from_millis(250));
        watch.look_out(0.3);
        assert_eq!(watch.scene(0.3).bottles.len(), 2);
    }

    #[test]
    fn a_second_press_leaves_the_text_about_the_first() {
        let dir = tempdir().unwrap();
        let mut watch = Watch::new(Some(Store::at(dir.path().join("home"))));
        for session in 0..3 {
            record(&watch, session, Kind::Finished);
        }
        look(&mut watch, 0.0);
        watch.press(Press::OpenFinished, 1.0);
        assert_eq!(look(&mut watch, 1.1).message, ["opened 3 bottles"]);
        watch.press(Press::OpenFinished, 1.2);
        assert_eq!(look(&mut watch, 1.3).message, ["opened 3 bottles"]);
        // Once it is gone, the key says that there is nothing.
        watch.press(Press::OpenFinished, 1.0 + READING);
        assert_eq!(look(&mut watch, 9.1).message, ["nothing finished"]);
    }

    #[test]
    fn every_working_session_has_a_boat_that_stays_in_its_place() {
        let dir = tempdir().unwrap();
        let store = || Some(Store::at(dir.path().join("home")));
        let mut watch = Watch::new(store());
        assert_eq!(boats(&mut watch, 5), (BTreeMap::new(), 0));
        let mut before = BTreeMap::new();
        for count in 1..=5 {
            record(&watch, count, Kind::Working);
            let (now, more) = boats(&mut watch, 5);
            assert_eq!((now.len(), more), (count, 0));
            assert!(before.iter().all(|(slot, id)| now.get(slot) == Some(id)));
            before = now;
        }
        // Too many for the sea. Nobody gives up a place for them.
        for session in 6..9 {
            record(&watch, session, Kind::Working);
        }
        assert_eq!(boats(&mut watch, 5), (before.clone(), 3));

        // Each of these takes a boat away, and one that had none gets the place.
        for (session, kind) in [(1, Kind::Finished), (2, Kind::Ended), (3, Kind::NeedsYou)] {
            record(&watch, session, kind);
            let (now, more) = boats(&mut watch, 5);
            assert_eq!((now.len(), more), (5, 3 - session));
            assert!(!now.values().any(|id| *id == session.to_string()));
            let left = before.iter().filter(|(_, id)| **id != session.to_string());
            assert!(left.into_iter().all(|(slot, id)| now.get(slot) == Some(id)));
            before = now;
        }
        record(&watch, 4, Kind::Finished);
        let (now, more) = boats(&mut watch, 5);
        assert_eq!((now.len(), more), (4, 0));

        // A smaller pane has fewer places, or none.
        assert_eq!(boats(&mut watch, 2).1, 2);
        assert_eq!(boats(&mut watch, 0), (BTreeMap::new(), 4));

        // A single session has the same place in every view.
        for session in 5..8 {
            record(&watch, session, Kind::Ended);
        }
        let one = boats(&mut watch, 5);
        assert_eq!((one.0.len(), one.1), (1, 0));
        assert_eq!(boats(&mut Watch::new(store()), 5), one);
    }

    #[test]
    fn the_time_of_day_is_looked_up_once_a_minute_and_is_noon_without_a_zone() {
        let looks = std::cell::Cell::new(0);
        let mut clock = Clock::default();
        let evening = TimeOfDay::parse("19:00");
        let local = Days::starting(std::array::from_fn(|i| i as u64));
        for (now, zone, looked, time) in [
            (60_000, evening, 1, evening),
            (60_100, None, 1, evening),
            (119_999, None, 1, evening),
            (120_000, None, 2, Some(TimeOfDay::NOON)),
            (180_000, evening, 3, evening),
        ] {
            clock.look(now, |_| {
                looks.set(looks.get() + 1);
                (zone, zone.map(|_| local))
            });
            assert_eq!((looks.get(), Some(clock.time)), (looked, time), "at {now}");
            let has_zone = time == evening;
            let days = if has_zone { local } else { Days::utc(now) };
            assert_eq!(clock.days, days, "at {now}");
        }
    }

    #[test]
    fn the_castle_is_gone_at_midnight_without_any_news() {
        let dir = tempdir().unwrap();
        let mut watch = Watch::new(Some(Store::at(dir.path().join("home"))));
        // Whenever this runs, the last moment of one day.
        const DAY: u64 = 24 * 60 * 60_000;
        let now = 20_000 * DAY - 1;
        for session in 0..10 {
            record_at(&watch, session, Kind::Finished, now);
        }
        watch.clock.days = Days::utc(now);
        let today = look(&mut watch, 0.0).journal;
        assert_eq!((today.castle(), today.shells()), (3, [None; 7]));
        watch.clock.days = Days::utc(now + 1);
        let next = look(&mut watch, 1.0).journal;
        assert_eq!(next.castle(), 0);
        assert_eq!(next.shells()[6], Some(Shell::Scallop));
    }

    /// A turn that was long enough to earn something.
    fn turn(watch: &Watch, session: usize) {
        let now = time::now();
        record_at(watch, session, Kind::Working, now - 20_000);
        record_at(watch, session, Kind::Finished, now);
    }

    #[test]
    fn a_new_level_is_announced_for_a_moment_beside_a_session_that_waits() {
        let dir = tempdir().unwrap();
        let mut watch = Watch::new(Some(Store::at(dir.path().join("home"))));
        for session in 0..10 {
            turn(&watch, session);
        }
        // What was there before the view is no news.
        assert_eq!(level(&look(&mut watch, 0.0)), (2, 0, false));
        // Many at once, as from another device, are one moment.
        for session in 10..60 {
            turn(&watch, session);
        }
        assert_eq!(level(&look(&mut watch, 1.0)), (4, 0, true));
        record(&watch, 99, Kind::NeedsYou);
        let scene = look(&mut watch, 2.0);
        assert_eq!(level(&scene), (4, 0, true));
        assert_eq!(scene.mood, Mood::Waiting);
        assert!(scene.bottles[0].urgent);
        assert_eq!(scene.bottles[0].arrival, Some(2.0));
        // More XP in the same level neither ends the moment nor makes it longer.
        for session in 60..65 {
            turn(&watch, session);
        }
        assert_eq!(level(&look(&mut watch, 10.9)), (4, 1, true));
        assert_eq!(level(&look(&mut watch, 11.0)), (4, 1, false));
    }
}
