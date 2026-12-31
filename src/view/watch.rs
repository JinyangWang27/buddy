//! The live view: follows the event logs, draws the beach and opens bottles.

mod gallery;
mod guard;
mod places;

use std::io::{self, IsTerminal, Write};
use std::mem;
use std::process;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::appearance::art;
use crate::appearance::choice::{Choice, Drawn, Wish, choose};
use crate::appearance::form::drawn_with;
use crate::appearance::mood::Mood;
use crate::appearance::sprite::Sprite;
use crate::base::background::cancelled_by_signals;
use crate::base::stdio::{hung_up, print};
use crate::base::text::cut;
use crate::base::time;
use crate::companion::evolution::Step;
use crate::companion::form::{self, Effects, FORMS};
use crate::companion::identity::{Buddy, DEFAULT_NAME};
use crate::companion::journal::{Days, Journal};
use crate::companion::progression::Rise;
use crate::companion::species::Species;
use crate::events::{Event, Notes, State};
use crate::store::{Store, tell_gaps};

use super::animation;
use super::beach::{self, Body, LEVEL_STEPS, Level, News, Scene};
use super::clock::TimeOfDay;
use super::images;
use super::local_time;
use super::open::{self, Place};
use super::session::Session;

use gallery::{Gallery, next_key};
use guard::{Helpers, guard, lock, take_images_away_in_a_panic};
use places::{Berths, Moorings};

/// Milliseconds between two pictures of the full beach, of a quiet pane, and of a quiet pane with a pet of
/// the user's own, whose frames are 250 ms apart. Looking just as rarely would now and then miss one.
const PAUSES: [u64; 3] = [100, 250, 125];
/// How often to look for new events.
const POLL: Duration = Duration::from_millis(250);
/// How long an opened bottle's text stays when no key is pressed.
const READING: Duration = Duration::from_secs(8);
/// Fewer characters of a note than this say too little.
const LEAST_OF_NOTE: usize = 20;
/// How long a new level or an evolution is announced.
const MOMENT: Duration = Duration::from_secs(10);

/// `species` and `pet` are what the user asked for, see `choose`. `only_blocks` keeps the view from using images.
pub fn run(species: Option<Species>, pet: Option<&str>, only_blocks: bool) -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return print(&report(species, pet));
    }
    // Leave through the loop when killed, so the terminal is restored.
    let stop = cancelled_by_signals()?;

    let start = Instant::now();
    let session = Session::new(Store::from_env(), Wish::new(pet, species), None);
    let mut watch = Watch::new(session);
    let helpers = Arc::clone(&watch.helpers);
    let (guarded, asked) = (Arc::clone(&helpers), Arc::clone(&stop));
    thread::Builder::new().spawn(move || guard(&asked, &guarded))?;
    // Reading a pet can take a moment, so the terminal stays as it is until then.
    watch.look_at_clock();
    watch.look_out(Duration::ZERO);
    let has_images = !only_blocks && images::may_ask();
    let mut view = |terminal: &mut ratatui::DefaultTerminal| -> io::Result<()> {
        let mut gallery = match has_images {
            true => Some(Gallery::open(terminal.backend_mut())?),
            false => None,
        };
        while !stop.load(Ordering::Relaxed) {
            let elapsed = start.elapsed();
            watch.look_at_clock();
            watch.look_out(elapsed);
            // `draw` would do this only after the boats have their places, so the number of those
            // without a boat could be that of the size before.
            terminal.autoresize()?;
            let area = terminal.get_frame().area();
            watch.moor(beach::boat_room(area));
            let (t, scene) = watch.picture(elapsed);
            let figure = watch.choice.drawn(&watch.session.facts);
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
                        let (id, picture) = own.picture(scene.mood, elapsed, room);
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
                watch.press(Press::of(key), start.elapsed());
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
    tell_gaps("watch", watch.session.gaps());
    result
}

fn explain(why: Option<String>) {
    if let Some(why) = why {
        // Nothing helps if stderr is closed.
        let _ = writeln!(io::stderr(), "buddy watch: {why}");
    }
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
fn report(species: Option<Species>, pet: Option<&str>) -> String {
    let calm = |name: &str| format!("{name} is enjoying the sunshine on the beach.\n");
    // Nothing is drawn here, but a pet that is chosen in vain should not stay a secret.
    let Some(store) = Store::from_env() else {
        explain(choose(None, pet, species, &FORMS[0]).why);
        return calm(DEFAULT_NAME);
    };
    let mut reader = store.reader();
    reader.poll();
    let form = drawn_with(&store, reader.logs());
    explain(choose(Some(&store), pet, species, form).why);
    tell_gaps("watch", reader.gaps());
    let logs = reader.logs();
    let own = store.own_device();
    // Without an ID, no bottle is one of this device.
    let notes = own.as_ref().map_or_else(Notes::default, |own| {
        Notes::fold(store.session_notes(), logs, &own.id)
    });
    let now = time::now();
    let line = |bottle: &Event| {
        let mut line = bottle.lines(now, own.as_ref()).swap_remove(0);
        if let Some((note, more)) = notes.with_bottle(bottle, now).split_first() {
            line += &format!(" · note: {note}{}", and_more(more.len()));
        }
        line + "\n"
    };
    let state = State::fold(logs);
    let lines: String = state.bottles(now).into_iter().map(line).collect();
    if lines.is_empty() {
        return calm(&Buddy::find(logs).map_or(DEFAULT_NAME.into(), |buddy| buddy.shown_name()));
    }
    lines
}

/// What is told in the place of the level for a moment.
#[derive(Clone, Copy)]
enum Told {
    Rise(Rise),
    Evolution(Step),
}

struct Watch {
    session: Session,
    last_read: Option<Instant>,
    /// What to draw. The pictures of the pet in it have moved to `own`.
    choice: Choice,
    own: Option<Sprite>,
    /// `own` is another one than in the frame before.
    is_own_new: bool,
    /// The level or the evolution that came last, and when that stops being news.
    told: Option<(Told, Duration)>,
    berths: Berths,
    moorings: Moorings,
    /// The text on screen and when it goes away.
    message: Option<(Vec<String>, Duration)>,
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
    fn new(session: Session) -> Self {
        Self {
            session,
            last_read: None,
            choice: Choice::default(),
            own: None,
            is_own_new: false,
            told: None,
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

    fn look_at_clock(&mut self) {
        self.clock.look(time::now(), |now| {
            (local_time::time_of_day(now), local_time::days(now))
        });
    }

    /// Takes over what `buddy look` says, if that changed, or the sheet for another form.
    fn look_at_pet(&mut self) {
        if let Some(mut choice) = self.session.new_choice() {
            self.own = choice.pet.take().map(Sprite::new);
            self.is_own_new = true;
            self.choice = choice;
        }
    }

    fn look_out(&mut self, elapsed: Duration) {
        if self.last_read.is_some_and(|read| read.elapsed() < POLL) {
            return;
        }
        let is_first = self.last_read.replace(Instant::now()).is_none();
        self.session.look_at_form();
        let is_new = self.session.catch_up();
        self.look_at_pet();
        // The tide takes the castle at midnight, without any news.
        if let Some(logs) = self.session.logs()
            && (is_new || self.counted != self.clock.days)
        {
            self.journal = Journal::fold(logs, &self.clock.days);
            self.counted = self.clock.days;
        }
        // Both at once end with the level, as in the stream.
        let evolved = self.session.evolved.map(Told::Evolution);
        if let Some(told) = self.session.rise.map(Told::Rise).or(evolved) {
            self.told = Some((told, elapsed + MOMENT));
        }
        // Bottles from before the view opened already lie on the sand, also those that a gap held back then.
        let is_from_before = is_first || self.session.has_regained();
        let arrival = (!is_from_before).then_some(elapsed);
        self.berths
            .update(&self.session.state.bottles(time::now()), arrival);
    }

    /// Gives every session that works its boat, as far as there is `room`.
    fn moor(&mut self, room: usize) {
        self.moorings
            .update(self.session.state.at_work(time::now()), room);
    }

    /// What to draw, and how far the animation is, which is the only time that a picture knows.
    fn picture(&self, elapsed: Duration) -> (f32, Scene) {
        (animation::seconds(elapsed), self.scene(elapsed))
    }

    fn scene(&self, elapsed: Duration) -> Scene {
        let now = time::now();
        let Session {
            state, progress, ..
        } = &self.session;
        Scene {
            time: self.clock.time,
            mood: Mood::of(state, now),
            bottles: self.berths.bottles(&state.bottles(now), elapsed),
            message: match &self.message {
                Some((lines, until)) if elapsed < *until => lines.clone(),
                _ => Vec::new(),
            },
            level: Some(Level {
                number: progress.level,
                steps: progress.steps(LEVEL_STEPS),
                is_ready: !self.session.facts.evolution.ready().is_empty(),
                news: self.news(elapsed),
            }),
            is_incomplete: !self.session.gaps().is_empty(),
            boats: self.moorings.boats(),
            journal: self.journal,
            effects: self.effects(),
        }
    }

    /// What happened a moment ago, for as long as it is still so.
    fn news(&self, elapsed: Duration) -> Option<News> {
        let evolution = &self.session.facts.evolution;
        match self.told.filter(|(_, until)| elapsed < *until)?.0 {
            Told::Rise(rise) => {
                (rise.level == self.session.progress.level).then_some(News::Level {
                    milestone: rise.milestone.map(|milestone| milestone.name),
                    can_evolve: rise.milestone.is_some_and(|m| evolution.can_evolve(m)),
                })
            }
            Told::Evolution(step) => {
                (step.key == evolution.form().key).then_some(News::Evolution(step.milestone))
            }
        }
    }

    /// What the form that is drawn has around whoever stands there.
    fn effects(&self) -> Effects {
        if !self.session.shown.has_effects {
            return Effects::default();
        }
        let facts = &self.session.facts;
        let color = match (self.choice.drawn(facts), &self.own) {
            (Drawn::Species(species), _) => form::color(species),
            (Drawn::Own(_), Some(own)) => own.color,
            // Never, as in `run`.
            (Drawn::Own(_), None) => return Effects::default(),
        };
        self.session.drawn_form().effects(color)
    }

    fn press(&mut self, press: Press, elapsed: Duration) {
        let shown = self.message.take().filter(|(_, until)| elapsed < *until);
        match press {
            Press::Open => self.open(shown.is_some(), elapsed),
            Press::OpenFinished => self.open_finished(shown, elapsed),
            Press::Other => {}
        }
    }

    fn open(&mut self, reading: bool, elapsed: Duration) {
        let now = time::now();
        let previous = self.shown.as_deref().filter(|_| reading);
        let opened = match self.session.store().zip(self.session.logs()) {
            Some((store, logs)) => {
                open::open(store, logs, self.session.state.next(now, previous), now)
            }
            None => Ok(None),
        };
        let lines = match &opened {
            Ok(Some(opened)) => {
                let lines = match opened.place {
                    Place::Pane { inferred: true, .. } => with_guess(&opened.lines),
                    _ => opened.lines.clone(),
                };
                with_notes(lines, &opened.notes)
            }
            Err(e) => vec![format!("could not open the bottle: {e}")],
            Ok(None) if reading => return,
            // The bottle may be in what is missing.
            Ok(None) if !self.session.gaps().is_empty() => but_unread("nothing waiting"),
            Ok(None) => {
                let calm = "nothing waiting".to_string();
                match self.session.state.working(now) {
                    0 => vec![calm],
                    n => vec![format!("{calm} · {n} working"), calm],
                }
            }
        };
        self.tell(lines, elapsed);
        if let Ok(Some(opened)) = opened {
            if let Place::Pane { pane, .. } = opened.place {
                lock(&self.helpers).jumper.jump(pane);
            }
            self.shown = Some(opened.event.id);
        }
    }

    /// `shown` is the text on screen.
    fn open_finished(&mut self, shown: Option<(Vec<String>, Duration)>, elapsed: Duration) {
        let now = time::now();
        let opened = match self.session.store() {
            Some(store) => {
                open::open_finished(store, &self.session.state, now).map(|opened| opened.len())
            }
            None => Ok(0),
        };
        let lines = match opened {
            Err(e) => vec![format!("could not open the bottles: {e}")],
            // It may say how many this key has just opened.
            Ok(0) if shown.is_some() => {
                self.message = shown;
                return;
            }
            Ok(0) if !self.session.gaps().is_empty() => but_unread("nothing finished"),
            Ok(0) => vec!["nothing finished".into()],
            Ok(count) => {
                let bottles = if count == 1 { "bottle" } else { "bottles" };
                let short = format!("opened {count} {bottles}");
                match self.session.state.waiting(now).len() {
                    0 => vec![short],
                    waiting => vec![format!("{short} · {waiting} still waiting"), short],
                }
            }
        };
        self.tell(lines, elapsed);
    }

    /// Shows this in place of the last text, and forgets which event that was about.
    fn tell(&mut self, lines: Vec<String>, elapsed: Duration) {
        // An earlier jump must not pull the user away from this text, wherever it leads.
        lock(&self.helpers).jumper.cancel();
        self.shown = None;
        self.message = Some((lines, elapsed + READING));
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

/// Says after each version of a bottle's text what the first of its notes says, and how many more there are. Where the
/// shortest version has no room for all of that, the note is cut, and where too little of it would be left, it is left
/// out: then the versions follow as they were.
fn with_notes(lines: Vec<String>, notes: &[String]) -> Vec<String> {
    let shortest = lines.iter().min_by_key(|line| line.chars().count());
    let (Some((note, more)), Some(shortest)) = (notes.split_first(), shortest) else {
        return lines;
    };
    let more = and_more(more.len());
    let whole = lines.iter().map(|line| format!("{line} · {note}{more}"));
    // One character more, for the mark at the end.
    let parts = (LEAST_OF_NOTE + 1..note.chars().count()).rev();
    let parts = parts.map(|longest| format!("{shortest} · {}{more}", cut(note, longest)));
    let all = whole.chain(parts).chain(lines.iter().cloned());
    all.collect()
}

/// What follows the first of several notes.
fn and_more(count: usize) -> String {
    match count {
        0 => String::new(),
        _ => format!(" · +{count} more"),
    }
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

#[cfg(test)]
mod memory;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::appearance::sheet::tests::one_frame;
    use crate::base::names::new_id;
    use crate::companion::form::Form;
    use crate::companion::journal::Shell;
    use crate::events::{Event, Kind, SCHEMA};
    use tempfile::tempdir;

    /// A view that was asked for nothing.
    fn watch_of(store: Option<Store>) -> Watch {
        Watch::new(Session::new(store, Wish::default(), None))
    }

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
        watch.session.store().unwrap().append(&event).unwrap();
    }

    /// Looks at the logs at `t`, however soon after the last time.
    fn look(watch: &mut Watch, t: f64) -> Scene {
        watch.last_read = watch.last_read.and_then(|read| read.checked_sub(POLL));
        watch.look_out(after(t));
        watch.scene(after(t))
    }

    /// This many seconds after the view began.
    fn after(t: f64) -> Duration {
        Duration::from_secs_f64(t)
    }

    fn level(scene: &Scene) -> (u64, u64, bool) {
        let level = scene.level.as_ref().unwrap();
        let is_new = matches!(level.news, Some(News::Level { .. }));
        (level.number, level.steps, is_new)
    }

    /// The session of each boat, by its slot.
    fn boats(watch: &mut Watch, room: usize) -> (BTreeMap<usize, String>, usize) {
        look(watch, 1.0);
        watch.moor(room);
        let boats = watch.scene(after(1.0)).boats;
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
        let mut watch = watch_of(Some(Store::at(dir.path().join("home"))));
        record(&watch, 0, Kind::NeedsYou);
        watch.look_out(after(0.0));
        assert_eq!(watch.scene(after(0.0)).bottles.len(), 1);
        record(&watch, 1, Kind::NeedsYou);
        // However slow this machine is, the pause is not over.
        watch.last_read = Instant::now().checked_add(Duration::from_secs(60));
        watch.look_out(after(0.1));
        assert_eq!(watch.scene(after(0.1)).bottles.len(), 1);
        watch.last_read = Instant::now().checked_sub(Duration::from_millis(250));
        watch.look_out(after(0.3));
        assert_eq!(watch.scene(after(0.3)).bottles.len(), 2);
    }

    #[test]
    fn a_second_press_leaves_the_text_about_the_first() {
        let dir = tempdir().unwrap();
        let mut watch = watch_of(Some(Store::at(dir.path().join("home"))));
        for session in 0..3 {
            record(&watch, session, Kind::Finished);
        }
        look(&mut watch, 0.0);
        watch.press(Press::OpenFinished, after(1.0));
        assert_eq!(look(&mut watch, 1.1).message, ["opened 3 bottles"]);
        watch.press(Press::OpenFinished, after(1.2));
        assert_eq!(look(&mut watch, 1.3).message, ["opened 3 bottles"]);
        // Once it is gone, the key says that there is nothing.
        watch.press(Press::OpenFinished, after(1.0) + READING);
        assert_eq!(look(&mut watch, 9.1).message, ["nothing finished"]);
    }

    #[test]
    fn every_working_session_has_a_boat_that_stays_in_its_place() {
        let dir = tempdir().unwrap();
        let store = || Some(Store::at(dir.path().join("home")));
        let mut watch = watch_of(store());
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
        assert_eq!(boats(&mut watch_of(store()), 5), one);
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
        let mut watch = watch_of(Some(Store::at(dir.path().join("home"))));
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
        let mut watch = watch_of(Some(Store::at(dir.path().join("home"))));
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

    #[test]
    fn a_milestone_is_named_for_ten_seconds_and_only_when_it_is_crossed() {
        let dir = tempdir().unwrap();
        let mut watch = watch_of(Some(Store::at(dir.path().join("home"))));
        let rise = |watch: &mut Watch, turns: std::ops::Range<usize>, t| {
            turns.for_each(|session| turn(watch, session));
            let level = look(watch, t).level.unwrap();
            let news = level.news.map(|news| match news {
                News::Level { milestone, .. } => milestone,
                News::Evolution(_) => panic!("nobody evolved"),
            });
            (level.number, news.is_some(), news.flatten())
        };
        assert_eq!(rise(&mut watch, 0..60, 0.0), (4, false, None));
        // Level 5 starts at 1000 XP, and level 10 at 4500.
        let growth = Some("Growth");
        assert_eq!(rise(&mut watch, 60..100, 1.0), (5, true, growth));
        // More XP in the same level does not end it.
        assert_eq!(rise(&mut watch, 100..101, 10.9), (5, true, growth));
        assert_eq!(rise(&mut watch, 0..0, 11.0), (5, false, None));
        // Another level has a moment without a name.
        assert_eq!(rise(&mut watch, 101..150, 20.0), (6, true, None));
        // For a view that opens now, all of it is where it starts.
        let mut later = watch_of(Some(Store::at(dir.path().join("home"))));
        assert_eq!(rise(&mut later, 0..0, 0.0), (6, false, None));
    }

    /// Everything that a gap held back when the view began was there before the view, whatever kept it from being read.
    #[test]
    fn what_a_gap_held_back_at_the_start_is_no_news() {
        use std::fs;
        type Change = fn(&std::path::Path);
        // The folder is no folder, the log is no file, and one line is damaged.
        let gaps: [(Change, Change); 3] = [
            (
                |events| {
                    fs::rename(events, events.with_extension("away")).unwrap();
                    fs::write(events, "").unwrap();
                },
                |events| {
                    fs::remove_file(events).unwrap();
                    fs::rename(events.with_extension("away"), events).unwrap();
                },
            ),
            (
                |events| {
                    fs::rename(events.join("a.jsonl"), events.join("away")).unwrap();
                    fs::create_dir(events.join("a.jsonl")).unwrap();
                },
                |events| {
                    fs::remove_dir(events.join("a.jsonl")).unwrap();
                    fs::rename(events.join("away"), events.join("a.jsonl")).unwrap();
                },
            ),
            (
                // Without a bracket, and so of another length: a file system can give two changes the same time.
                |events| {
                    let log = fs::read_to_string(events.join("a.jsonl")).unwrap();
                    fs::write(events.join("a.jsonl"), log.replace('{', "")).unwrap();
                },
                |events| {
                    let log = fs::read_to_string(events.join("a.jsonl")).unwrap();
                    fs::write(events.join("a.jsonl"), log.replace("\"v\":", "{\"v\":")).unwrap();
                },
            ),
        ];
        for (nth, (hide, show)) in gaps.into_iter().enumerate() {
            let dir = tempdir().unwrap();
            let store = || Some(Store::at(dir.path().join("home")));
            let events = dir.path().join("home/events");
            let mut watch = watch_of(store());
            for session in 0..10 {
                turn(&watch, session);
            }
            hide(&events);
            let scene = look(&mut watch, 0.0);
            assert_eq!(
                (level(&scene), scene.is_incomplete),
                ((1, 0, false), true),
                "{nth}"
            );
            assert!(look(&mut watch, 1.0).is_incomplete, "{nth}");
            show(&events);
            let scene = look(&mut watch, 2.0);
            assert_eq!(level(&scene), (2, 0, false), "{nth}: told as a new level");
            let is_there = scene.bottles.iter().all(|bottle| bottle.arrival.is_none());
            assert!(is_there && scene.bottles.len() == 10, "{nth}: drifts in");
            // From there on, there is news as always, also after a gap in what was known.
            hide(&events);
            assert_eq!(level(&look(&mut watch, 3.0)).0, 2 - u64::from(nth == 2));
            show(&events);
            for session in 10..30 {
                turn(&watch, session);
            }
            let scene = look(&mut watch, 4.0);
            let is_repaired = nth == 2;
            assert_eq!(level(&scene), (3, 0, !is_repaired), "{nth}");
            for session in 30..60 {
                turn(&watch, session);
            }
            assert_eq!(level(&look(&mut watch, 5.0)), (4, 0, true), "{nth}");
        }
    }

    /// The animation starts over after a day. Nothing that waits for its end may wait for another day then, or be over
    /// at once.
    #[test]
    fn what_lasts_a_moment_does_so_too_when_the_animation_starts_over() {
        const DAY: f64 = 86_400.0;
        for days in [1.0, 12.0, 400.0] {
            let start = days * DAY;
            let dir = tempdir().unwrap();
            let mut watch = watch_of(Some(Store::at(dir.path().join("home"))));
            look(&mut watch, 0.0);
            // 100 XP, which is level 2, and a bottle that arrives.
            for session in 0..10 {
                turn(&watch, session);
            }
            let scene = look(&mut watch, start - 2.0);
            assert_eq!(level(&scene), (2, 0, true));
            assert_eq!(scene.bottles[0].arrival, Some(DAY as f32 - 2.0));
            watch.press(Press::OpenFinished, after(start - 2.0));
            assert_eq!(look(&mut watch, start - 1.0).message.len(), 1);
            record(&watch, 10, Kind::NeedsYou);
            look(&mut watch, start - 1.0);

            // The picture begins again, so what came before lies there already.
            look(&mut watch, start);
            let (t, scene) = watch.picture(after(start));
            assert_eq!((t, scene.bottles[0].arrival), (0.0, None));
            record(&watch, 11, Kind::NeedsYou);
            let scene = look(&mut watch, start + 1.0);
            let arrivals: Vec<_> = scene.bottles.iter().filter_map(|b| b.arrival).collect();
            assert_eq!((scene.bottles.len(), arrivals), (2, vec![1.0]));
            // The texts stay as long as ever.
            let scene = look(&mut watch, start + 5.9);
            assert_eq!((scene.message.len(), level(&scene).2), (1, true));
            let scene = look(&mut watch, start + 6.0);
            assert_eq!((scene.message.len(), level(&scene).2), (0, true));
            assert!(!level(&look(&mut watch, start + 8.0)).2);
        }
    }

    const BUDDY: &str = "00000000-0000-4000-8000-00000000000b";

    /// Adds what happened to the Buddy to the log of this device, or of another one.
    fn happens(store: &Store, is_here: bool, kind: Kind) {
        let event = Event {
            schema: SCHEMA,
            id: new_id(),
            device: match is_here {
                true => store.device().unwrap(),
                false => "elsewhere".into(),
            },
            device_label: "test".into(),
            at: time::now(),
            host: String::new(),
            session: String::new(),
            project: String::new(),
            kind,
        };
        store.append(&event).unwrap();
    }

    fn hatches(store: &Store) {
        let kind = Kind::Hatched {
            buddy: BUDDY.into(),
            name: "Momo".into(),
            species: "ember".into(),
        };
        happens(store, true, kind);
    }

    fn evolves(store: &Store, is_here: bool, form: &str) {
        let kind = Kind::Evolved {
            buddy: BUDDY.into(),
            form: form.into(),
        };
        happens(store, is_here, kind);
    }

    /// Turns of 10 XP each in the days before. A device has a limit for each day.
    fn worked(watch: &Watch, turns: std::ops::Range<usize>) {
        for session in turns {
            let ago = (2 + session as u64 / 230) * 24 * 60 * 60_000;
            let at = time::now() - ago;
            record_at(watch, session, Kind::Working, at - 20_000);
            record_at(watch, session, Kind::Finished, at);
        }
    }

    #[test]
    fn an_evolution_is_marked_while_it_is_ready_and_named_for_ten_seconds() {
        let dir = tempdir().unwrap();
        let store = Store::at(dir.path().join("home"));
        hatches(&store);
        store.set_form(br#"{"effects":false}"#).unwrap();
        let mut watch = watch_of(Some(Store::at(dir.path().join("home"))));
        let told = |watch: &mut Watch, t| {
            let level = look(watch, t).level.unwrap();
            (level.is_ready, level.news)
        };
        let rise = |name, can_evolve| {
            Some(News::Level {
                milestone: Some(name),
                can_evolve,
            })
        };
        // Level 9, then 10, which starts at 4500 XP.
        worked(&watch, 0..440);
        assert_eq!(told(&mut watch, 0.0), (false, None));
        worked(&watch, 440..460);
        assert_eq!(told(&mut watch, 1.0), (true, rise("Evolution", true)));
        // The newer text wins, also with the effects off.
        evolves(&store, true, "evolved");
        let done = Some(News::Evolution("Evolution"));
        assert_eq!(told(&mut watch, 2.0), (false, done));
        // The name goes with the form, here because the level falls, and is there again with it.
        let log = dir.path().join("home/events/a.jsonl");
        let whole = std::fs::read_to_string(&log).unwrap();
        let work: Vec<_> = whole.split_inclusive('\n').collect();
        std::fs::write(&log, work[40..].concat()).unwrap();
        assert_eq!(told(&mut watch, 3.0), (false, None));
        // Replaced as a whole, as by a sync.
        let draft = dir.path().join("draft");
        std::fs::write(&draft, whole).unwrap();
        std::fs::rename(draft, &log).unwrap();
        assert_eq!(told(&mut watch, 4.0), (false, done));
        assert_eq!(told(&mut watch, 11.9), (false, done));
        assert_eq!(told(&mut watch, 12.0), (false, None));

        // Level 20 starts at 19000 XP. Another device evolves the Buddy, which is no moment here.
        worked(&watch, 460..1910);
        assert_eq!(told(&mut watch, 20.0), (true, rise("Awakening", true)));
        evolves(&store, false, "awakened");
        assert_eq!(told(&mut watch, 21.0), (false, rise("Awakening", false)));
        assert_eq!(told(&mut watch, 30.0), (false, None));
        // For a view that opens now, all of it is where it starts.
        let mut later = watch_of(Some(Store::at(dir.path().join("home"))));
        assert_eq!(told(&mut later, 0.0), (false, None));

        // The name shows around a chosen form too.
        store.set_form(br#"{"form":"evolved"}"#).unwrap();
        // Level 30 starts at 43500 XP.
        worked(&watch, 1910..4360);
        look(&mut watch, 40.0);
        evolves(&store, true, "ascended");
        let ascended = Some(News::Evolution("First Ascension"));
        assert_eq!(told(&mut watch, 41.0), (false, ascended));
        assert_eq!(watch.session.drawn_form().key, "evolved");
    }

    #[test]
    fn the_effects_are_those_of_the_form_and_the_pet_until_they_are_turned_off() {
        // An open view shows a change after one look at the files and one picture.
        const { assert!(POLL.as_millis() as u64 + PAUSES[0] < 500) };
        let dir = tempdir().unwrap();
        let store = || Store::at(dir.path().join("home"));
        // Level 10 starts at 4500 XP. It alone brings no effects.
        let mut first = watch_of(Some(store()));
        hatches(&store());
        worked(&first, 0..460);
        assert_eq!(look(&mut first, 0.0).effects.glow, 0);
        evolves(&store(), true, "evolved");
        let blue = [[40, 90, 220, 255]; 192 * 208];
        let sheet = one_frame(&blue);
        let mut file = Vec::new();
        let mut encoder = png::Encoder::new(&mut file, 8 * 192, 9 * 208);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&sheet).unwrap();
        writer.finish().unwrap();
        let manifest = br#"{"spritesheetPath":"sheet.png"}"#.to_vec();
        let files = [("sheet.png", file), ("pet.json", manifest)];
        store().put_pet("mine", &files).unwrap();
        let own = [56, 109, 246];
        for (wish, color) in [
            (
                Wish::new(None, Some(Species::Sprout)),
                form::color(Species::Sprout),
            ),
            (
                Wish::new(None, Some(Species::Ember)),
                form::color(Species::Ember),
            ),
            (Wish::new(Some("mine"), None), own),
            // The only pet is the look without a choice.
            (Wish::default(), own),
        ] {
            let mut watch = Watch::new(Session::new(Some(store()), wish, None));
            // Before the first look, nothing is known of the form.
            assert_eq!(watch.scene(after(0.0)).effects.glow, 0);
            let evolved = Form::at(10).effects(color);
            assert_eq!(look(&mut watch, 0.0).effects, evolved);
            store().set_form(br#"{"effects":false}"#).unwrap();
            assert_eq!(look(&mut watch, 1.0).effects, Effects::default());
            store().forget_form().unwrap();
            assert_eq!(look(&mut watch, 2.0).effects, evolved);
            // A chosen form takes the place of the one that the Buddy has.
            store().set_form(br#"{"form":"legendary"}"#).unwrap();
            let legendary = Form::at(100).effects(color);
            assert_eq!(look(&mut watch, 3.0).effects, legendary);
            store().forget_form().unwrap();
            assert_eq!(look(&mut watch, 4.0).effects, evolved);
        }
    }
}
