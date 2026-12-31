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

use crate::appearance::art;
use crate::appearance::choice::{Choice, Drawn, Wish};
use crate::appearance::mood::Mood;
use crate::base::background::{self, STOPPING};
use crate::base::stdio::hung_up;
use crate::base::time::{self, Pace};
use crate::companion::progression::Rises;
use crate::companion::species::Species;
use crate::store::Store;

use super::beach;
use super::session::Session;

use figure::{Figure, Player};
use message::{Message, Moment, form, frame, level, news, send, sessions};

/// Between two turns of the stream, at each of which it draws the pet.
const TICK: Duration = Duration::from_millis(125);
/// How often to look at the event logs, and at all else that is a file.
const POLL: Duration = Duration::from_millis(250);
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

/// The time as the stream sees it. A test has one of its own, on which nothing waits.
trait Clock {
    fn now(&self) -> Instant;
    fn sleep(&mut self, pause: Duration);
}

/// That of this computer.
struct Real;

impl Clock for Real {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&mut self, pause: Duration) {
        thread::sleep(pause);
    }
}

/// When the stream goes on, and what it does then. Nothing else gives it its pace.
struct Turns<C> {
    clock: C,
    start: Instant,
    looks: Pace,
}

/// One time that the stream goes on.
#[derive(Clone, Copy)]
struct Turn {
    /// How long the stream has run.
    elapsed: Duration,
    /// Whether it looks at the logs too, and not only draws.
    looks: bool,
}

impl<C: Clock> Turns<C> {
    fn new(clock: C) -> Self {
        Self {
            start: clock.now(),
            clock,
            looks: Pace::every(POLL),
        }
    }

    fn turn(&mut self) -> Turn {
        let now = self.clock.now();
        Turn {
            elapsed: now.duration_since(self.start),
            looks: self.looks.is_due(now),
        }
    }

    /// The next one, after a pause however long this one took.
    fn next(&mut self) -> Turn {
        self.clock.sleep(TICK);
        self.turn()
    }
}

fn stream(species: Option<Species>, pet: Option<&str>, from: Option<&str>) -> io::Result<()> {
    let parent = background::parent();
    let mut session = Session::new(Store::from_env(), Wish::new(pet, species), from);
    let (mut choice, mut figure) = (Choice::default(), Figure::NEW);
    let (mut notice, mut last_name) = (String::new(), None);
    let (mut rises, mut last_xp) = (Rises::default(), None);
    let mut tell_level = |session: &Session| -> io::Result<()> {
        let progress = &session.progress;
        if last_xp == Some(progress.xp) {
            return Ok(());
        }
        last_xp = Some(progress.xp);
        let rise = rises.see(progress.level);
        send(&level(progress, rise.as_ref(), &session.facts.evolution))
    };
    let (mut mood, mut last_news) = (Mood::Idle, None);
    let (mut last_desktop, mut last_sessions, mut last_form) = (None, None, None);
    let mut turns = Turns::new(Real);
    let mut turn = turns.turn();
    loop {
        let now = time::now();
        if turn.looks {
            session.look_at_form();
            let are_logs_new = session.catch_up();
            session.look_at_notes(are_logs_new);
            mood = Mood::of(&session.state, now);
        }
        // Only now it is known which form is drawn, so the first picture is of the right sheet.
        if turn.looks
            && let Some(new) = session.new_choice()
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
        let elapsed = turn.elapsed;
        let drawn = choice.drawn(&session.facts);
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
        // This, the form, the level and the switch come before the first state, after which a reader draws.
        if session.name != last_name {
            let name = session.name.clone();
            send(&Message::Buddy { name })?;
            last_name.clone_from(&session.name);
        }
        if turn.looks {
            // Before the level of the same moment.
            let (evolution, is_on) = (&session.facts.evolution, session.shown.has_effects);
            let drawn_form = session.drawn_form();
            let effects = drawn_form.effects(figure.color(drawn));
            let effects = if is_on { effects } else { effects.off() };
            // Without the moment, because nothing takes that back.
            let current = Some(form(drawn_form, evolution, &effects, None));
            if let Some(step) = session.evolved {
                let moment = Moment {
                    milestone: step.milestone,
                    bursts: is_on,
                };
                send(&form(drawn_form, evolution, &effects, Some(moment)))?;
            } else if current != last_form {
                current.iter().try_for_each(send)?;
            }
            last_form = current;
        }
        let is_start = last_news.is_none();
        if is_start {
            tell_level(&session)?;
        }
        if turn.looks {
            // A desktop pet that is off never shows, not even for a moment. What was said holds until something
            // else is known.
            let known = session.store().and_then(Store::known_desktop_choice);
            let on = known.or(last_desktop.flatten());
            if last_desktop != Some(on) {
                send(&Message::Desktop { on })?;
                last_desktop = Some(on);
            }
        }
        // Before the state too, so that an icon does not show another pet at first.
        let still = figure.still(drawn);
        still.iter().try_for_each(send)?;
        if turn.looks {
            // The user may rename the device at any time.
            let own = session.store().and_then(Store::own_device);
            // Before the state, after which a reader draws.
            let sessions = Some(sessions(&session.state, now, own.as_ref()));
            if sessions != last_sessions {
                sessions.iter().try_for_each(send)?;
                last_sessions = sessions;
            }
            let news = Some(news(&session, now, own.as_ref()));
            if news != last_news {
                news.iter().try_for_each(send)?;
                last_news = news;
            }
            // From then on after it.
            if !is_start {
                tell_level(&session)?;
            }
        }
        // Always sleep and only then look, so nothing about stdout can make this loop spin.
        turn = turns.next();
        if hung_up(&io::stdout()) || background::parent() != parent {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clock on which each turn takes this long, beside the pause after it.
    struct Test {
        now: Instant,
        work: Duration,
    }

    impl Clock for Test {
        fn now(&self) -> Instant {
            self.now
        }

        fn sleep(&mut self, pause: Duration) {
            self.now += self.work + pause;
        }
    }

    /// When the stream turns and when it looks at the logs, in milliseconds, if each turn takes as long as `work`.
    fn paces(work: u64) -> (Vec<u128>, Vec<u128>) {
        let mut turns = Turns::new(Test {
            now: Instant::now(),
            work: Duration::from_millis(work),
        });
        let mut all = vec![turns.turn()];
        all.extend((0..8).map(|_| turns.next()));
        let at = |turn: &Turn| turn.elapsed.as_millis();
        let looks = all.iter().filter(|turn| turn.looks).map(at).collect();
        (all.iter().map(at).collect(), looks)
    }

    /// `docs/architecture.md` names both paces.
    #[test]
    fn the_stream_draws_every_125_ms_and_looks_at_the_logs_every_250() {
        let (turns, looks) = paces(0);
        assert_eq!(turns, [0, 125, 250, 375, 500, 625, 750, 875, 1000]);
        assert_eq!(looks, [0, 250, 500, 750, 1000]);
        // Where a turn takes long, each one looks, and the logs are never two turns old.
        let (turns, looks) = paces(175);
        assert_eq!(turns[..4], [0, 300, 600, 900]);
        assert_eq!(looks, turns);
    }
}
