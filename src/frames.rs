//! The Buddy alone and the state of the sessions as a stream, for a program that draws them itself.
//!
//! One JSON object per line. Everything is sent only when it differs from the last one of its type, and each
//! picture of a pet of the user's own is sent once.

mod figure;
mod message;

use std::io;
use std::io::ErrorKind::{BrokenPipe, ConnectionReset, NotConnected};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::thread;
use std::time::{Duration, Instant};

use signal_hook::flag;

use crate::agent::Agent;
use crate::appearance::art;
use crate::appearance::choice::{Choice, Drawn, Wish};
use crate::appearance::mood::Mood;
use crate::base::background::{self, STOPPING};
use crate::base::stdio::hung_up;
use crate::base::time;
use crate::beach;
use crate::companion::Facts;
use crate::companion::identity::Buddy;
use crate::companion::progression::{Progress, Rises};
use crate::companion::species::Species;
use crate::events::State;
use crate::store::Store;
use crate::sync::Receiving;

use figure::{Figure, Player};
use message::{Message, frame, level, news, send, sessions};

const TICK: Duration = Duration::from_millis(125);
/// Ticks between two looks at the event logs.
const POLL: u32 = 2;
/// The animation starts over after this many seconds, before `f32` gets too coarse for it.
const LOOP: f64 = 86_400.0;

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
