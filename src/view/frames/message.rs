//! The messages of the stream: their form, what goes into each, and how one is sent.

use std::io::{self, Write};
use std::ops::Not;

use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;

use crate::base::names::is_id;
use crate::companion::evolution::{Evolution, Step};
use crate::companion::form::{Color, Effects, Form};
use crate::companion::progression::{Progress, Rise};
use crate::events::{Event, OwnDevice, State};
use crate::view::beach;
use crate::view::session::Session;

/// Version of the messages. A reader refuses one it does not know.
const VERSION: u32 = 1;
/// A state carries at most this many bottles, the most urgent ones, so that its line stays far below
/// what a reader accepts.
const MOST_BOTTLES: usize = 200;
/// A list to choose from is of no use if it is longer.
const MOST_SESSIONS: usize = 20;

#[derive(Serialize)]
struct Line<'a> {
    v: u32,
    #[serde(flatten)]
    message: &'a Message,
}

#[derive(PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Message {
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
        /// The notes that would show with the finished bottle of the session that shows the stream. Its bottle is left
        /// out, also after it was opened or has expired. Left out if there is none.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        notes: Vec<String>,
    },
    /// Every session to go to, for a list to choose from. Other readers skip it.
    Sessions {
        /// The most urgent first, and no more than `MOST_SESSIONS`.
        sessions: Vec<Visit>,
        /// How many there are besides.
        rest: usize,
    },
    /// The form that is drawn, and what there is around the pet. The reader draws what moves of it.
    Form {
        key: &'static str,
        title: &'static str,
        /// From 0 to 3, and 0 while the effects are off.
        glow: u8,
        aura: u8,
        particles: u8,
        /// The color of the glow right beside the pet, as `#` and six hexadecimal digits.
        rim: String,
        /// That of the glow beyond.
        halo: String,
        /// Those of the aura and the particles.
        colors: [String; 2],
        /// The evolutions that are ready, the next one first.
        #[serde(skip_serializing_if = "Vec::is_empty")]
        ready: Vec<Step>,
        /// The name of the evolution that the user has just done on this device. Left out otherwise.
        #[serde(skip_serializing_if = "Option::is_none")]
        milestone: Option<&'static str>,
        /// The burst is to play. Left out otherwise.
        #[serde(skip_serializing_if = "Not::not")]
        burst: bool,
    },
    /// How far the Buddy has come. The names of the numbers are those of `buddy level --json`.
    Level {
        level: u64,
        xp: u64,
        /// The total at which this level started.
        level_xp: u64,
        /// The total at which the next one starts.
        next_level_xp: u64,
        /// This message brings a higher level than any before it. Never the first one of a stream.
        rose: bool,
        /// The name of the newest milestone that this rise crossed. Left out otherwise.
        #[serde(skip_serializing_if = "Option::is_none")]
        milestone: Option<&'static str>,
        /// The evolution of that milestone is ready. Left out otherwise.
        #[serde(skip_serializing_if = "Not::not")]
        can_evolve: bool,
    },
}

/// What a bottle's text shows, and nothing else about the session.
#[derive(PartialEq, Serialize)]
pub(super) struct Bottle {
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
    /// The notes of the session that show with it, the oldest first. Left out if there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
}

/// A session that waits, or one with a finished bottle.
#[derive(PartialEq, Serialize)]
pub(super) struct Visit {
    /// For `buddy open --id`. Left out if it has another shape than the IDs Buddy makes.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    /// The complete text, as of a bottle. A list has room for it.
    line: String,
}

pub(super) fn send(message: &Message) -> io::Result<()> {
    let v = VERSION;
    let mut line = serde_json::to_vec(&Line { v, message })?;
    line.push(b'\n');
    let mut stdout = io::stdout().lock();
    stdout.write_all(&line)?;
    stdout.flush()
}

pub(super) fn frame(pixels: &[Option<[u8; 3]>]) -> Message {
    let (width, height) = beach::PORTRAIT;
    Message::Frame {
        width,
        height,
        pixels: STANDARD.encode(rgba(pixels)),
    }
}

/// Four bytes per pixel of a species, as a frame has them.
pub(super) fn rgba(pixels: &[Option<[u8; 3]>]) -> Vec<u8> {
    let rgba = |pixel: &Option<[u8; 3]>| pixel.map_or([0; 4], |[r, g, b]| [r, g, b, 255]);
    pixels.iter().flat_map(rgba).collect()
}

pub(super) fn news(session: &Session, now: u64, own: Option<&OwnDevice>) -> Message {
    let Session { state, notes, .. } = session;
    let bottles = state.bottles(now);
    let bottles = bottles.iter().take(MOST_BOTTLES).map(|bottle| Bottle {
        urgent: bottle.needs_you(),
        id: shown_id(bottle),
        here: own.is_some_and(|own| own.id == bottle.device),
        at: bottle.at,
        lines: bottle.lines(now, own),
        notes: notes.with_bottle(bottle, now),
    });
    let hidden = state.hidden();
    Message::State {
        waiting: state.waiting(now).len(),
        finished: state.finished(now),
        working: state.working(now),
        bottles: bottles.collect(),
        incomplete: !session.gaps().is_empty(),
        napping: state.is_napping(now),
        notes: hidden.map_or_else(Vec::new, |bottle| notes.with_bottle(bottle, now)),
    }
}

fn shown_id(event: &Event) -> Option<String> {
    Some(event.id.clone()).filter(|id| is_id(id))
}

pub(super) fn sessions(state: &State, now: u64, own: Option<&OwnDevice>) -> Message {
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

/// The moment in which the user evolved the Buddy.
#[derive(Clone, Copy)]
pub(super) struct Moment {
    pub(super) milestone: &'static str,
    pub(super) bursts: bool,
}

/// What is ready follows from the form that the Buddy has, not from the one that is drawn.
pub(super) fn form(
    drawn_form: &Form,
    evolution: &Evolution,
    effects: &Effects,
    moment: Option<Moment>,
) -> Message {
    let hex = |[r, g, b]: Color| format!("#{r:02x}{g:02x}{b:02x}");
    Message::Form {
        key: drawn_form.key,
        title: drawn_form.title,
        glow: effects.glow,
        aura: effects.aura,
        particles: effects.particles,
        rim: hex(effects.rim),
        halo: hex(effects.halo),
        colors: effects.colors.map(hex),
        ready: evolution.ready(),
        milestone: moment.map(|moment| moment.milestone),
        burst: moment.is_some_and(|moment| moment.bursts),
    }
}

pub(super) fn level(progress: &Progress, rise: Option<&Rise>, evolution: &Evolution) -> Message {
    let milestone = rise.and_then(|rise| rise.milestone);
    Message::Level {
        level: progress.level,
        xp: progress.xp,
        level_xp: progress.level_xp,
        next_level_xp: progress.next_level_xp,
        rose: rise.is_some(),
        milestone: milestone.map(|milestone| milestone.name),
        can_evolve: milestone.is_some_and(|milestone| evolution.can_evolve(milestone)),
    }
}
