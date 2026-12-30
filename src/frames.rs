//! The Buddy alone and the state of the sessions as a stream, for a program that draws them itself.
//!
//! One JSON object per line. Everything is sent only when it differs from the last one of its type, and each
//! picture of a pet of the user's own is sent once.

use std::io::ErrorKind::{BrokenPipe, ConnectionReset, NotConnected};
use std::io::{self, Write};
use std::ops::Not;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use signal_hook::flag;

use crate::agent::Agent;
use crate::appearance::art;
use crate::appearance::choice::{Choice, Drawn, Wish};
use crate::appearance::mood::Mood;
use crate::appearance::pet::{Pet, Play};
use crate::base::background::{self, STOPPING};
use crate::base::names::is_id;
use crate::base::stdio::hung_up;
use crate::base::time;
use crate::beach;
use crate::companion::Facts;
use crate::companion::identity::Buddy;
use crate::companion::progression::{Progress, Rises};
use crate::companion::species::Species;
use crate::events::{Event, OwnDevice, State};
use crate::store::Store;
use crate::sync::Receiving;

/// Version of the messages. A reader refuses one it does not know.
const VERSION: u32 = 1;
const TICK: Duration = Duration::from_millis(125);
/// Ticks between two looks at the event logs.
const POLL: u32 = 2;
/// A state carries at most this many bottles, the most urgent ones, so that its line stays far below
/// what a reader accepts.
const MOST_BOTTLES: usize = 200;
/// A list to choose from is of no use if it is longer.
const MOST_SESSIONS: usize = 20;
/// The animation starts over after this many seconds, before `f32` gets too coarse for it.
const LOOP: f64 = 86_400.0;

#[derive(Serialize)]
struct Line<'a> {
    v: u32,
    #[serde(flatten)]
    message: &'a Message,
}

#[derive(PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Message {
    Frame {
        width: usize,
        height: usize,
        /// Base64 of four bytes per pixel, red, green, blue and alpha, row by row from the top.
        /// Alpha is 255, or 0 where nothing is drawn.
        pixels: String,
    },
    /// A picture to keep, in place of an earlier one with this ID, which was of another pet. It is shown when a
    /// `Show` names it.
    Picture {
        id: usize,
        width: usize,
        height: usize,
        /// Like those of a frame, with any alpha.
        pixels: String,
    },
    /// Stands for a frame with the pixels of a picture that was sent before.
    Show { picture: usize },
    /// The pet at rest, whatever it does now, as an icon shows it. Sent at the start and when another pet is
    /// drawn or chosen again. Other readers skip it.
    Still {
        width: usize,
        height: usize,
        /// Like those of a picture.
        pixels: String,
    },
    /// Something the user should know, in one line. An empty one takes back the last.
    Notice { text: String },
    /// Whether the user wants the desktop pet on this device. `None` only at the start, if nobody can know yet.
    /// Other readers skip it.
    Desktop { on: Option<bool> },
    /// Who the Buddy is, `None` if it is gone from the logs. Not sent before one has hatched.
    Buddy { name: Option<String> },
    State {
        /// Sessions that wait for the user, also after their bottles were opened.
        waiting: usize,
        /// Sessions with an unopened finished bottle, also those that `bottles` has no room for.
        finished: usize,
        working: usize,
        /// Unopened, most urgent first, and no more than `MOST_BOTTLES`.
        bottles: Vec<Bottle>,
        /// Part of the event logs cannot be read, so something may be missing. Left out otherwise.
        #[serde(skip_serializing_if = "Not::not")]
        incomplete: bool,
        /// The Buddy naps. Left out otherwise.
        #[serde(skip_serializing_if = "Not::not")]
        napping: bool,
    },
    /// Every session to go to, for a list to choose from. Other readers skip it.
    Sessions {
        /// The most urgent first, and no more than `MOST_SESSIONS`.
        sessions: Vec<Visit>,
        /// How many there are besides.
        rest: usize,
    },
    /// How far the Buddy has come. The names are those of `buddy level --json`.
    Level {
        level: u64,
        xp: u64,
        /// The total at which this level started.
        level_xp: u64,
        /// The total at which the next one starts.
        next_level_xp: u64,
        /// This message brings a higher level than any before it. Never the first one of a stream.
        rose: bool,
    },
}

/// What a bottle's text shows, and nothing else about the session.
#[derive(PartialEq, Serialize)]
struct Bottle {
    urgent: bool,
    /// As that of a `Visit`.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    /// Its session runs on this device.
    here: bool,
    /// Milliseconds since the Unix epoch.
    at: u64,
    /// The text from complete to shortest.
    lines: Vec<String>,
}

/// A session that waits, or one with a finished bottle.
#[derive(PartialEq, Serialize)]
struct Visit {
    /// For `buddy open --id`. Left out if it has another shape than the IDs Buddy makes.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    /// The complete text, as of a bottle. A list has room for it.
    line: String,
}

/// What moves, and what the reader has of it.
enum Figure {
    Species {
        /// The pixels that were sent last.
        pixels: Option<Vec<Option<[u8; 3]>>>,
        /// The species that was sent at rest.
        still: Option<Species>,
    },
    Pet(Box<Player>),
}

impl Figure {
    /// A species of which the reader has nothing yet.
    const NEW: Self = Self::Species {
        pixels: None,
        still: None,
    };

    /// The pet at rest, unless the reader has it.
    fn still(&mut self, drawn: Drawn) -> Option<Message> {
        let (size, pixels) = match (self, drawn) {
            (Self::Species { still, .. }, Drawn::Species(species)) => {
                if still.replace(species) == Some(species) {
                    return None;
                }
                (beach::PORTRAIT, rgba(&beach::still(art::of(species))))
            }
            // Never: the figure and the choice change together.
            (Self::Species { .. }, Drawn::Own(_)) => return None,
            (Self::Pet(player), _) => {
                let size = (player.pet.width, player.pet.height);
                (size, player.still.take()?)
            }
        };
        Some(Message::Still {
            width: size.0,
            height: size.1,
            pixels: STANDARD.encode(pixels),
        })
    }
}

/// Plays the pictures of a pet and remembers what the reader has.
struct Player {
    pet: Pet,
    play: Play,
    shown: Option<usize>,
    sent: Vec<bool>,
    /// The pet at rest, until it is sent.
    still: Option<Vec<u8>>,
}

impl Player {
    fn new(mut pet: Pet) -> Self {
        pet.add_naps();
        Self {
            play: Play::default(),
            shown: None,
            sent: vec![false; pet.pictures.len()],
            still: Some(pet.at_rest().to_vec()),
            pet,
        }
    }

    /// What to send now.
    fn messages(&mut self, mood: Mood, now: Duration) -> Vec<Message> {
        let picture = self.play.picture(&self.pet, mood, now);
        if self.shown == Some(picture) {
            return Vec::new();
        }
        self.shown = Some(picture);
        let mut messages = Vec::new();
        if !self.sent[picture] {
            self.sent[picture] = true;
            // The reader keeps it from now on.
            let pixels = std::mem::take(&mut self.pet.pictures[picture]);
            messages.push(Message::Picture {
                id: picture,
                width: self.pet.width,
                height: self.pet.height,
                pixels: STANDARD.encode(pixels),
            });
        }
        messages.push(Message::Show { picture });
        messages
    }
}

/// `species` and `pet` are what the user asked for, see `choose`. `from` is the Claude Code session that shows
/// the stream. Its own finished bottle is left out.
pub fn run(species: Option<Species>, pet: Option<&str>, from: Option<&str>) -> io::Result<()> {
    // Nothing needs cleaning up, so end right in the handler. That also works while a write
    // blocks because the reader has stopped reading.
    let always = Arc::new(AtomicBool::new(true));
    for &signal in STOPPING {
        flag::register_conditional_shutdown(signal, 0, Arc::clone(&always))?;
    }
    match stream(species, pet, from) {
        // The reader is gone, which is how a stream ends.
        // A socket whose other end was closed may also say that it is not connected.
        Err(e) if matches!(e.kind(), BrokenPipe | ConnectionReset | NotConnected) => Ok(()),
        result => result,
    }
}

fn stream(species: Option<Species>, pet: Option<&str>, from: Option<&str>) -> io::Result<()> {
    let parent = background::parent();
    let store = Store::from_env();
    let mut wish = Wish::new(pet, species);
    let (mut choice, mut figure) = (Choice::default(), Figure::NEW);
    let (mut notice, mut facts) = (String::new(), Facts::default());
    let start = Instant::now();
    let mut reader = store.as_ref().map(Store::reader);
    let mut receiving = Receiving::default();
    let mut state = State::default();
    let (mut name, mut last_name) = (None, None);
    let (mut progress, mut rises, mut last_xp) = (Progress::default(), Rises::default(), None);
    let (mut mood, mut last_news) = (Mood::Idle, None);
    let (mut last_desktop, mut last_sessions) = (None, None);
    for tick in 0_u32.. {
        let now = time::now();
        if tick % POLL == 0
            && let Some(new) = wish.look(store.as_ref())
        {
            choice = new;
            // Whoever asked for no pet gets no line about one. `buddy status` tells it.
            let why = choice.why.take().filter(|_| choice.is_asked);
            let text = why.unwrap_or_default();
            if text != notice {
                notice.clone_from(&text);
                send(&Message::Notice { text })?;
            }
            if let Some(pet) = choice.pet.take() {
                figure = Figure::Pet(Box::new(Player::new(pet)));
            } else if let Figure::Pet(_) = figure {
                figure = Figure::NEW;
            }
        }
        if tick % POLL == 0
            && let Some(store) = &store
        {
            receiving.keep_up(store);
        }
        if tick % POLL == 0
            && let Some(reader) = &mut reader
            && reader.poll()
        {
            state = State::fold(reader.logs());
            progress = Progress::fold(reader.logs());
            let buddy = Buddy::find(reader.logs());
            name = buddy.as_ref().map(Buddy::shown_name);
            facts = Facts::of(buddy.as_ref(), &progress);
            // Without an ID, this device has not written any event yet. The first hook creates it.
            if let Some(session) = from
                && let Some(device) = store.as_ref().and_then(Store::known_device)
            {
                state.hide_finished(&device, Agent::WITH_MOD.name(), session);
            }
        }
        if tick % POLL == 0 {
            mood = Mood::of(&state, now);
        }
        let elapsed = start.elapsed();
        let drawn = choice.drawn(&facts);
        match (&mut figure, drawn) {
            (Figure::Species { pixels: last, .. }, Drawn::Species(species)) => {
                let t = (elapsed.as_secs_f64() % LOOP) as f32;
                let art = art::of(species);
                let pixels = beach::portrait(t, art, mood);
                if last.as_ref() != Some(&pixels) {
                    send(&frame(&pixels))?;
                    *last = Some(pixels);
                }
            }
            // Never, as in `Figure::still`.
            (Figure::Species { .. }, Drawn::Own(_)) => {}
            (Figure::Pet(player), _) => {
                player.messages(mood, elapsed).iter().try_for_each(send)?;
            }
        }
        // This, the level and the switch come before the first state, after which a reader draws.
        if name != last_name {
            send(&Message::Buddy { name: name.clone() })?;
            last_name.clone_from(&name);
        }
        if tick % POLL == 0 && last_xp != Some(progress.xp) {
            send(&level(&progress, rises.see(progress.level)))?;
            last_xp = Some(progress.xp);
        }
        if tick % POLL == 0 {
            // A desktop pet that is off never shows, not even for a moment. What was said holds until something
            // else is known.
            let known = store.as_ref().and_then(Store::known_desktop_choice);
            let on = known.or(last_desktop.flatten());
            if last_desktop != Some(on) {
                send(&Message::Desktop { on })?;
                last_desktop = Some(on);
            }
        }
        // Before the state too, so that an icon does not show another pet at first.
        let still = figure.still(drawn);
        still.iter().try_for_each(send)?;
        if tick % POLL == 0 {
            // The user may rename the device at any time.
            let own = store.as_ref().and_then(Store::own_device);
            let incomplete = reader.as_ref().is_some_and(|r| !r.gaps().is_empty());
            // Before the state, after which a reader draws.
            let sessions = Some(sessions(&state, now, own.as_ref()));
            if sessions != last_sessions {
                sessions.iter().try_for_each(send)?;
                last_sessions = sessions;
            }
            let news = Some(news(&state, now, own.as_ref(), incomplete));
            if news != last_news {
                news.iter().try_for_each(send)?;
                last_news = news;
            }
        }
        // Always sleep and only then look, so nothing about stdout can make this loop spin.
        thread::sleep(TICK);
        if hung_up(&io::stdout()) || background::parent() != parent {
            break;
        }
    }
    Ok(())
}

fn send(message: &Message) -> io::Result<()> {
    let v = VERSION;
    let mut line = serde_json::to_vec(&Line { v, message })?;
    line.push(b'\n');
    let mut stdout = io::stdout().lock();
    stdout.write_all(&line)?;
    stdout.flush()
}

fn frame(pixels: &[Option<[u8; 3]>]) -> Message {
    let (width, height) = beach::PORTRAIT;
    Message::Frame {
        width,
        height,
        pixels: STANDARD.encode(rgba(pixels)),
    }
}

/// Four bytes per pixel of a species, as a frame has them.
fn rgba(pixels: &[Option<[u8; 3]>]) -> Vec<u8> {
    let rgba = |pixel: &Option<[u8; 3]>| pixel.map_or([0; 4], |[r, g, b]| [r, g, b, 255]);
    pixels.iter().flat_map(rgba).collect()
}

fn news(state: &State, now: u64, own: Option<&OwnDevice>, incomplete: bool) -> Message {
    let bottles = state.bottles(now);
    let bottles = bottles.iter().take(MOST_BOTTLES).map(|bottle| Bottle {
        urgent: bottle.needs_you(),
        id: shown_id(bottle),
        here: own.is_some_and(|own| own.id == bottle.device),
        at: bottle.at,
        lines: bottle.lines(now, own),
    });
    Message::State {
        waiting: state.waiting(now).len(),
        finished: state.finished(now),
        working: state.working(now),
        bottles: bottles.collect(),
        incomplete,
        napping: state.is_napping(now),
    }
}

fn shown_id(event: &Event) -> Option<String> {
    Some(event.id.clone()).filter(|id| is_id(id))
}

fn sessions(state: &State, now: u64, own: Option<&OwnDevice>) -> Message {
    let events = state.to_visit(now);
    let sessions = events.iter().take(MOST_SESSIONS).map(|event| Visit {
        id: shown_id(event),
        line: event.lines(now, own).swap_remove(0),
    });
    Message::Sessions {
        sessions: sessions.collect(),
        rest: events.len().saturating_sub(MOST_SESSIONS),
    }
}

fn level(progress: &Progress, rose: bool) -> Message {
    Message::Level {
        level: progress.level,
        xp: progress.xp,
        level_xp: progress.level_xp,
        next_level_xp: progress.next_level_xp,
        rose,
    }
}
