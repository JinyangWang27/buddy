//! The stream of `buddy frames`: its lines, the limits they must keep and whether the stream still counts.
//!
//! `buddy frames` writes a line only when something changes. A pet of the user's own that naps holds one picture,
//! and the state may stay the same for hours, so a quiet stream is a healthy one. A stream counts once a picture
//! and a state have arrived, and stops counting only when its process ends, its output closes, or a line breaks a
//! rule. Nothing here goes by how long the stream has been silent.

use std::collections::HashMap;
use std::fmt;
use std::io::{self, BufRead};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::switch::News;
use crate::text;

/// The version of the stream this app reads.
pub const VERSION: u64 = 1;
/// Longest line. The largest picture takes about 213,000 characters.
pub const LONGEST_LINE: usize = 512 * 1024;
/// Largest picture, by the protocol. A frame of a species is 20 by 16.
pub const WIDEST: u32 = 192;
pub const HIGHEST: u32 = 208;
/// Most bytes of decoded pictures kept at once: a sprite sheet of 17 rows and 8 columns and the nap, at about 160 KB
/// each.
pub const CACHE: usize = 48 * 1024 * 1024;
/// Most bottles in a state, by the protocol.
pub const MOST_BOTTLES: usize = 200;
/// How long a stream may take for its first picture and state, as in the mod.
pub const START: Duration = Duration::from_secs(10);
/// The first wait before a stream is started again, and the longest.
pub const FIRST_RETRY: Duration = Duration::from_secs(1);
pub const LAST_RETRY: Duration = Duration::from_secs(60);

/// Why a stream no longer counts.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// The line was longer than `LONGEST_LINE`.
    TooLong,
    /// The line was no JSON object.
    NotJson,
    /// Another version of the stream. The CLI is newer or older than this app.
    Version,
    /// A field is missing or has the wrong type or size. It names the type of the line.
    Malformed(&'static str),
    /// Pictures took more than `CACHE`.
    TooMuch,
    /// `show` named a picture that this stream never sent.
    UnknownPicture(u64),
    /// No picture and state within `START`.
    Slow,
    /// The process ended, or closed its output. With its exit code if it has one.
    Ended(Option<i32>),
    /// The process could not be started.
    Unstartable(String),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong => write!(f, "buddy frames sent a line that is too long"),
            Self::NotJson => write!(f, "buddy frames sent a line that is no JSON object"),
            Self::Version => write!(f, "this version of buddy does not fit the app. Update both"),
            Self::Malformed(kind) => write!(f, "buddy frames sent a {kind} this app cannot read"),
            Self::TooMuch => write!(f, "the pictures of the pet take too much memory"),
            Self::UnknownPicture(id) => {
                write!(f, "buddy frames showed picture {id} before sending it")
            }
            Self::Slow => write!(f, "buddy frames sent no picture within 10 seconds"),
            Self::Ended(Some(code)) => write!(f, "buddy frames ended with exit code {code}"),
            Self::Ended(None) => write!(f, "buddy frames ended"),
            Self::Unstartable(why) => write!(f, "buddy frames could not start: {why}"),
        }
    }
}

/// A picture as the stream sends it. `pixels` stays Base64 for the page, and the alpha channel is kept apart for hit
/// testing.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: String,
    pub alpha: Vec<u8>,
}

impl Image {
    /// Bytes it takes once decoded, as a page holds it.
    pub fn size(&self) -> usize {
        self.alpha.len() * 4
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bottle {
    pub urgent: bool,
    /// For `buddy open --id`. `None` if the CLI gave none.
    pub id: Option<String>,
    /// Whether its session runs on this device. `false` also with a CLI that does not tell it yet.
    pub here: bool,
    pub at: u64,
    /// From complete to shortest, each at most `text::LONGEST_LINE` characters.
    pub lines: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct State {
    pub waiting: u64,
    /// Also those that `bottles` has no room for.
    pub finished: u64,
    pub working: u64,
    pub bottles: Vec<Bottle>,
    pub incomplete: bool,
    /// `false` also with a CLI that does not tell it yet.
    pub napping: bool,
}

impl State {
    /// How many sessions wait, have finished and work, worded as by `buddy line`.
    pub fn counts(&self) -> String {
        let counts = [
            (self.waiting, "waiting"),
            (self.finished, "finished"),
            (self.working, "working"),
        ];
        let mut parts: Vec<_> = counts
            .iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, what)| format!("{count} {what}"))
            .collect();
        if parts.is_empty() {
            parts.push("nothing waiting".into());
        }
        if self.incomplete {
            parts.push("some logs unread".into());
        }
        parts.join(" · ")
    }
}

/// The sessions to go to, the most urgent first.
#[derive(Clone, Debug, PartialEq)]
pub struct Sessions {
    pub sessions: Vec<Visit>,
    /// How many there are besides.
    pub rest: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    /// For `buddy open --id`. `None` if the CLI gave none.
    pub id: Option<String>,
    /// The complete text.
    pub line: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Level {
    pub level: u64,
    pub xp: u64,
    pub level_xp: u64,
    pub next_level_xp: u64,
    pub rose: bool,
}

/// Steps of the bar beside the level, as in `buddy watch` and the mod.
const STEPS: u64 = 8;

impl Level {
    /// One line for the menu: the level with the bar of the way to the next one, and the XP, worded as in the mod.
    /// A step is filled once it is complete.
    pub fn text(&self) -> String {
        let way = self.next_level_xp.saturating_sub(self.level_xp).max(1);
        let done = self.xp.saturating_sub(self.level_xp);
        let steps = (done.saturating_mul(STEPS) / way).min(STEPS) as usize;
        format!(
            "Lv {} {}{} · {} XP, {} more for level {}",
            self.level,
            "▰".repeat(steps),
            "▱".repeat(STEPS as usize - steps),
            self.xp,
            self.next_level_xp.saturating_sub(self.xp),
            self.level.saturating_add(1),
        )
    }
}

/// One line of the stream.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Frame(Image),
    Picture(u64, Image),
    Show(u64),
    /// The pet at rest, for an icon. A CLI from before it sends none.
    Still(Image),
    Notice(String),
    /// `None` if the Buddy is gone from the logs.
    Buddy(Option<String>),
    State(State),
    Level(Level),
    Sessions(Sessions),
    /// Whether the pet may show on this device. `None` if the CLI cannot know.
    Desktop(Option<bool>),
    /// A type this app does not know. A newer CLI may send it, and it is skipped.
    Other,
}

/// Reads one line, the stream's own rules included. Fields that are not known are left alone.
pub fn parse(line: &[u8]) -> Result<Message, Fault> {
    if line.len() > LONGEST_LINE {
        return Err(Fault::TooLong);
    }
    let Ok(Value::Object(object)) = serde_json::from_slice::<Value>(line) else {
        return Err(Fault::NotJson);
    };
    if object.get("v").and_then(Value::as_u64) != Some(VERSION) {
        return Err(Fault::Version);
    }
    let fields = Fields(&object);
    let kind = fields.text("type", "line")?;
    Ok(match kind {
        "frame" => Message::Frame(image(&fields, "frame")?),
        "picture" => Message::Picture(fields.number("id", "picture")?, image(&fields, "picture")?),
        "show" => Message::Show(fields.number("picture", "show")?),
        "still" => Message::Still(image(&fields, "still")?),
        "notice" => Message::Notice(text::clean(
            fields.text("text", "notice")?,
            text::LONGEST_LINE,
        )),
        "buddy" => Message::Buddy(match object.get("name") {
            Some(Value::Null) => None,
            Some(Value::String(name)) => Some(name.clone()),
            _ => return Err(Fault::Malformed("buddy")),
        }),
        "state" => Message::State(state(&fields)?),
        "level" => Message::Level(Level {
            level: fields.number("level", "level")?,
            xp: fields.number("xp", "level")?,
            level_xp: fields.number("level_xp", "level")?,
            next_level_xp: fields.number("next_level_xp", "level")?,
            rose: fields.flag("rose", "level")?,
        }),
        "sessions" => Message::Sessions(sessions(&fields)?),
        "desktop" => Message::Desktop(match object.get("on") {
            Some(Value::Null) => None,
            Some(Value::Bool(on)) => Some(*on),
            _ => return Err(Fault::Malformed("desktop")),
        }),
        _ => Message::Other,
    })
}

struct Fields<'a>(&'a Map<String, Value>);

impl Fields<'_> {
    fn text(&self, name: &str, kind: &'static str) -> Result<&str, Fault> {
        self.0
            .get(name)
            .and_then(Value::as_str)
            .ok_or(Fault::Malformed(kind))
    }

    fn number(&self, name: &str, kind: &'static str) -> Result<u64, Fault> {
        self.0
            .get(name)
            .and_then(Value::as_u64)
            .ok_or(Fault::Malformed(kind))
    }

    fn flag(&self, name: &str, kind: &'static str) -> Result<bool, Fault> {
        self.0
            .get(name)
            .and_then(Value::as_bool)
            .ok_or(Fault::Malformed(kind))
    }

    /// Left out means `false`.
    fn optional_flag(&self, name: &str, kind: &'static str) -> Result<bool, Fault> {
        match self.0.get(name) {
            None => Ok(false),
            Some(value) => value.as_bool().ok_or(Fault::Malformed(kind)),
        }
    }
}

fn image(fields: &Fields, kind: &'static str) -> Result<Image, Fault> {
    let bad = Fault::Malformed(kind);
    let width = u32::try_from(fields.number("width", kind)?).map_err(|_| bad.clone())?;
    let height = u32::try_from(fields.number("height", kind)?).map_err(|_| bad.clone())?;
    if !(1..=WIDEST).contains(&width) || !(1..=HIGHEST).contains(&height) {
        return Err(bad);
    }
    let pixels = fields.text("pixels", kind)?;
    let decoded = STANDARD.decode(pixels).map_err(|_| bad.clone())?;
    if decoded.len() != width as usize * height as usize * 4 {
        return Err(bad);
    }
    let alpha = decoded
        .as_chunks::<4>()
        .0
        .iter()
        .map(|pixel| pixel[3])
        .collect();
    Ok(Image {
        width,
        height,
        pixels: pixels.to_string(),
        alpha,
    })
}

fn state(fields: &Fields) -> Result<State, Fault> {
    let bad = || Fault::Malformed("state");
    let bottles = fields
        .0
        .get("bottles")
        .and_then(Value::as_array)
        .ok_or_else(bad)?;
    if bottles.len() > MOST_BOTTLES {
        return Err(bad());
    }
    let bottles = bottles
        .iter()
        .map(|bottle| {
            let bottle = Fields(bottle.as_object().ok_or_else(bad)?);
            let lines = bottle
                .0
                .get("lines")
                .and_then(Value::as_array)
                .ok_or_else(bad)?;
            let lines = lines
                .iter()
                .map(|line| {
                    line.as_str()
                        .map(|line| text::clean(line, text::LONGEST_LINE))
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(bad)?;
            Ok(Bottle {
                urgent: bottle.flag("urgent", "state")?,
                id: bottle.0.get("id").and_then(Value::as_str).map(Into::into),
                here: bottle.optional_flag("here", "state")?,
                at: bottle.number("at", "state")?,
                lines,
            })
        })
        .collect::<Result<Vec<_>, Fault>>()?;
    // An older CLI does not count them.
    let finished = match fields.0.get("finished") {
        None => bottles.iter().filter(|bottle| !bottle.urgent).count() as u64,
        Some(_) => fields.number("finished", "state")?,
    };
    Ok(State {
        waiting: fields.number("waiting", "state")?,
        finished,
        working: fields.number("working", "state")?,
        bottles,
        incomplete: fields.optional_flag("incomplete", "state")?,
        napping: fields.optional_flag("napping", "state")?,
    })
}

fn sessions(fields: &Fields) -> Result<Sessions, Fault> {
    let bad = || Fault::Malformed("sessions");
    let sessions = fields.0.get("sessions").and_then(Value::as_array);
    let sessions = sessions.filter(|sessions| sessions.len() <= MOST_BOTTLES);
    let read = |session: &Value| {
        let line = session.get("line")?.as_str()?;
        Some(Visit {
            id: session.get("id").and_then(Value::as_str).map(Into::into),
            line: text::clean(line, text::LONGEST_LINE),
        })
    };
    let sessions: Option<Vec<Visit>> = sessions.ok_or_else(bad)?.iter().map(read).collect();
    Ok(Sessions {
        sessions: sessions.ok_or_else(bad)?,
        rest: fields.number("rest", "sessions")?,
    })
}

/// Where a stream stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    /// Started at that moment, and no picture or state yet.
    Starting(Instant),
    /// Everything has arrived. It stays so, however quiet, until something ends it.
    Live,
    /// It ended. What it showed is out of date.
    Stale(Fault),
}

/// What is shown: a frame of a species, or a picture of the user's own pet by its number.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Frame(Image),
    Picture(u64),
}

/// The last picture of a stream that ended.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
    image: Image,
    is_frame: bool,
}

/// What changed with a line.
#[derive(Debug, Default, PartialEq)]
pub struct Change {
    /// A picture to send to the page before the view.
    pub picture: Option<u64>,
    pub view: bool,
    /// How the pet looks at rest, at the start and when another one is drawn.
    pub still: Option<Image>,
    /// Something about the switch of the desktop pet.
    pub switch: Option<News>,
}

/// All that one run of `buddy frames` has sent. A new run starts with a new one: the numbers of pictures only count
/// within one stream.
#[derive(Debug)]
pub struct Stream {
    pub generation: u64,
    pub phase: Phase,
    pub pictures: HashMap<u64, Image>,
    cached: usize,
    pub shown: Option<Shown>,
    /// What the stream before this one showed last. Drawn gray until this one shows something.
    kept: Option<Kept>,
    pub notice: Option<String>,
    /// `None` before the first `buddy` line, which does not come before a Buddy has hatched.
    pub name: Option<Option<String>>,
    pub level: Option<Level>,
    pub state: Option<State>,
    /// `None` from a CLI that does not list them yet.
    pub sessions: Option<Sessions>,
    /// Whether a `desktop` line has come.
    knows_switch: bool,
}

impl Stream {
    pub fn new(generation: u64, now: Instant) -> Self {
        Self {
            generation,
            phase: Phase::Starting(now),
            pictures: HashMap::new(),
            cached: 0,
            shown: None,
            kept: None,
            notice: None,
            name: None,
            level: None,
            state: None,
            sessions: None,
            knows_switch: false,
        }
    }

    /// The stream that follows this one. It starts empty, and keeps only the last picture, so that the pet does not
    /// vanish in between.
    pub fn next(&self, generation: u64, now: Instant) -> Self {
        let mut next = Self::new(generation, now);
        next.kept = self.image().map(|image| Kept {
            image: image.clone(),
            is_frame: self.is_frame(),
        });
        next
    }

    pub fn is_live(&self) -> bool {
        self.phase == Phase::Live
    }

    pub fn is_stale(&self) -> bool {
        matches!(self.phase, Phase::Stale(_))
    }

    /// Takes one line. A line that breaks a rule ends the stream, and what came after it does not count.
    pub fn take(&mut self, line: &[u8]) -> Change {
        if self.is_stale() {
            return Change::default();
        }
        match parse(line).and_then(|message| self.apply(message)) {
            Ok(mut change) => {
                if matches!(self.phase, Phase::Starting(_))
                    && self.shown.is_some()
                    && self.state.is_some()
                {
                    self.phase = Phase::Live;
                    change.view = true;
                }
                change
            }
            Err(fault) => {
                self.end(fault);
                Change {
                    view: true,
                    ..Change::default()
                }
            }
        }
    }

    fn apply(&mut self, message: Message) -> Result<Change, Fault> {
        let mut view = Change {
            view: true,
            ..Change::default()
        };
        match message {
            Message::Frame(image) => self.shown = Some(Shown::Frame(image)),
            Message::Picture(id, image) => {
                let earlier = self.pictures.get(&id).map_or(0, Image::size);
                let cached = self.cached - earlier + image.size();
                if cached > CACHE {
                    return Err(Fault::TooMuch);
                }
                self.cached = cached;
                self.pictures.insert(id, image);
                return Ok(Change {
                    picture: Some(id),
                    ..Change::default()
                });
            }
            Message::Show(id) => {
                if !self.pictures.contains_key(&id) {
                    return Err(Fault::UnknownPicture(id));
                }
                self.shown = Some(Shown::Picture(id));
            }
            Message::Still(image) => {
                return Ok(Change {
                    still: Some(image),
                    ..Change::default()
                });
            }
            // An empty one takes back the last.
            Message::Notice(text) => self.notice = Some(text).filter(|text| !text.is_empty()),
            Message::Buddy(name) => self.name = Some(name),
            Message::State(state) => {
                if self.state.is_none() && !self.knows_switch {
                    view.switch = Some(News::Missing);
                }
                self.state = Some(state);
            }
            Message::Desktop(on) => {
                self.knows_switch = true;
                return Ok(Change {
                    switch: Some(on.map_or(News::Unknown, News::Set)),
                    ..Change::default()
                });
            }
            Message::Level(level) => self.level = Some(level),
            Message::Sessions(sessions) => self.sessions = Some(sessions),
            Message::Other => return Ok(Change::default()),
        }
        Ok(view)
    }

    /// Ends the stream once a start takes too long. Whether it ended now.
    pub fn check(&mut self, now: Instant) -> bool {
        match self.phase {
            Phase::Starting(since) if now.duration_since(since) >= START => {
                self.end(Fault::Slow);
                true
            }
            _ => false,
        }
    }

    /// The first fault counts. What the stream sent stays, to be drawn gray.
    pub fn end(&mut self, fault: Fault) {
        if !self.is_stale() {
            self.phase = Phase::Stale(fault);
        }
    }

    /// The image that is shown now, with its alpha channel: that of this stream, or the last one of the stream before
    /// it.
    pub fn image(&self) -> Option<&Image> {
        match &self.shown {
            Some(Shown::Frame(image)) => Some(image),
            Some(Shown::Picture(id)) => self.pictures.get(id),
            None => self.kept.as_ref().map(|kept| &kept.image),
        }
    }

    /// Whether the image is a frame of a species, whose pixels stay square, and no picture of the user's own pet.
    pub fn is_frame(&self) -> bool {
        match &self.shown {
            Some(shown) => matches!(shown, Shown::Frame(_)),
            None => self.kept.as_ref().is_some_and(|kept| kept.is_frame),
        }
    }

    /// The name for titles and menus, cleaned.
    pub fn name(&self) -> Option<String> {
        self.name.clone().flatten().as_deref().and_then(text::name)
    }
}

/// The wait before the next start: one second, then twice as long each time, up to a minute. A stream that became
/// live starts it over.
#[derive(Debug)]
pub struct Backoff {
    next: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Self { next: FIRST_RETRY }
    }
}

impl Backoff {
    pub fn wait(&mut self) -> Duration {
        let wait = self.next;
        self.next = (self.next * 2).min(LAST_RETRY);
        wait
    }

    pub fn reset(&mut self) {
        self.next = FIRST_RETRY;
    }
}

/// What reading a line gave.
#[derive(Debug, PartialEq)]
pub enum Read {
    /// A line without its end, in the buffer.
    Line,
    /// Longer than the limit. The rest of it is not read.
    TooLong,
    /// The output is closed.
    End,
}

/// Reads up to the next newline, but never more than `limit` bytes, so that a line without end cannot take all
/// memory. A last line without a newline still counts.
pub fn read_line(
    reader: &mut impl BufRead,
    buffer: &mut Vec<u8>,
    limit: usize,
) -> io::Result<Read> {
    buffer.clear();
    loop {
        let available = match reader.fill_buf() {
            Ok(available) => available,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if available.is_empty() {
            return Ok(if buffer.is_empty() {
                Read::End
            } else {
                Read::Line
            });
        }
        let (taken, done) = match available.iter().position(|&b| b == b'\n') {
            Some(at) => (at + 1, true),
            None => (available.len(), false),
        };
        let line_part = &available[..if done { taken - 1 } else { taken }];
        if buffer.len() + line_part.len() > limit {
            reader.consume(taken);
            return Ok(Read::TooLong);
        }
        buffer.extend_from_slice(line_part);
        reader.consume(taken);
        if done {
            return Ok(Read::Line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(width: u32, height: u32, alpha: u8) -> String {
        let pixel = [10, 20, 30, alpha];
        STANDARD.encode(pixel.repeat((width * height) as usize))
    }

    fn frame() -> String {
        format!(
            r#"{{"v":1,"type":"frame","width":20,"height":16,"pixels":"{}"}}"#,
            pixels(20, 16, 255)
        )
    }

    fn picture(id: u64, width: u32, height: u32) -> String {
        format!(
            r#"{{"v":1,"type":"picture","id":{id},"width":{width},"height":{height},"pixels":"{}"}}"#,
            pixels(width, height, 0)
        )
    }

    fn still(width: u32, height: u32) -> String {
        picture(0, width, height).replace(r#""picture""#, r#""still""#)
    }

    const STATE: &str = r#"{"v":1,"type":"state","waiting":1,"working":2,"bottles":[{"urgent":true,"at":5,"lines":["a · b — waiting for you","b — waiting"]}]}"#;

    #[test]
    fn every_type_is_read_and_an_unknown_one_is_skipped() {
        let Message::Frame(image) = parse(frame().as_bytes()).unwrap() else {
            panic!()
        };
        assert_eq!(
            (image.width, image.height, image.alpha.len()),
            (20, 16, 320)
        );
        assert_eq!(image.size(), 1280);
        let Message::State(state) = parse(STATE.as_bytes()).unwrap() else {
            panic!()
        };
        assert_eq!(
            (state.waiting, state.working, state.incomplete),
            (1, 2, false)
        );
        assert!(!state.napping);
        let naps = r#"{"v":1,"type":"state","waiting":0,"working":0,"bottles":[],"napping":true}"#;
        let naps = parse(naps.as_bytes());
        assert!(matches!(naps, Ok(Message::State(state)) if state.napping));
        assert_eq!(state.bottles[0].lines[1], "b — waiting");
        // An older CLI says neither.
        assert_eq!(
            (&state.bottles[0].id, state.bottles[0].here),
            (&None, false)
        );
        let own = STATE.replace("\"at\"", "\"id\":\"e1\",\"here\":true,\"at\"");
        let Message::State(state) = parse(own.as_bytes()).unwrap() else {
            panic!()
        };
        assert_eq!(state.bottles[0].id.as_deref(), Some("e1"));
        assert!(state.bottles[0].here);
        let level = r#"{"v":1,"type":"level","level":3,"xp":40,"level_xp":30,"next_level_xp":60,"rose":true}"#;
        assert!(matches!(
            parse(level.as_bytes()),
            Ok(Message::Level(Level {
                level: 3,
                rose: true,
                ..
            }))
        ));
        let sessions = r#"{"v":1,"type":"sessions","sessions":[{"id":"x","line":"a — waiting"},{"line":"b"}],"rest":2}"#;
        let visit = |id: Option<&str>, line: &str| Visit {
            id: id.map(Into::into),
            line: line.into(),
        };
        assert_eq!(
            parse(sessions.as_bytes()),
            Ok(Message::Sessions(Sessions {
                sessions: vec![visit(Some("x"), "a — waiting"), visit(None, "b")],
                rest: 2,
            }))
        );
        let gone = r#"{"v":1,"type":"buddy","name":null}"#;
        assert_eq!(parse(gone.as_bytes()), Ok(Message::Buddy(None)));
        let notice = r#"{"v":1,"type":"notice","text":"pet x not shown\u001b"}"#;
        assert_eq!(
            parse(notice.as_bytes()),
            Ok(Message::Notice("pet x not shown".into()))
        );
        let newer = r#"{"v":1,"type":"journal","entries":[]}"#;
        assert_eq!(parse(newer.as_bytes()), Ok(Message::Other));
        // A field this app does not know is left alone.
        let more = r#"{"v":1,"type":"show","picture":4,"mood":"calm"}"#;
        assert_eq!(parse(more.as_bytes()), Ok(Message::Show(4)));
    }

    #[test]
    fn the_sessions_are_counted_as_by_buddy_line() {
        let mut state = State::default();
        assert_eq!(state.counts(), "nothing waiting");
        state.incomplete = true;
        assert_eq!(state.counts(), "nothing waiting · some logs unread");
        (state.waiting, state.finished, state.working) = (2, 1, 3);
        state.incomplete = false;
        assert_eq!(state.counts(), "2 waiting · 1 finished · 3 working");
    }

    #[test]
    fn the_finished_sessions_are_not_only_those_with_a_bottle_in_the_line() {
        let state = |finished: &str| {
            let line = format!(
                r#"{{"v":1,"type":"state","waiting":1,{finished}"working":0,"bottles":[{{"urgent":true,"at":5,"lines":["a"]}},{{"urgent":false,"at":4,"lines":["b"]}}]}}"#
            );
            parse(line.as_bytes())
        };
        let counts = |finished: &str| match state(finished) {
            Ok(Message::State(state)) => state.counts(),
            other => panic!("{other:?}"),
        };
        assert_eq!(counts(r#""finished":201,"#), "1 waiting · 201 finished");
        // An older CLI does not say it, so the bottles are counted.
        assert_eq!(counts(""), "1 waiting · 1 finished");
        assert_eq!(state(r#""finished":"9","#), Err(Fault::Malformed("state")));
    }

    #[test]
    fn a_level_is_told_as_in_the_other_views() {
        let text = |level, xp, level_xp, next_level_xp| {
            Level {
                level,
                xp,
                level_xp,
                next_level_xp,
                rose: false,
            }
            .text()
        };
        // Without any event yet.
        assert_eq!(
            text(1, 0, 0, 100),
            "Lv 1 ▱▱▱▱▱▱▱▱ · 0 XP, 100 more for level 2"
        );
        // The example of docs/progression.md.
        assert_eq!(
            text(6, 1610, 1500, 2100),
            "Lv 6 ▰▱▱▱▱▱▱▱ · 1610 XP, 490 more for level 7"
        );
        // One XP before the next level, the last step is still open.
        assert_eq!(
            text(6, 2099, 1500, 2100),
            "Lv 6 ▰▰▰▰▰▰▰▱ · 2099 XP, 1 more for level 7"
        );
        // Numbers that make no sense still give a line.
        assert_eq!(
            text(3, 5, 300, 300),
            "Lv 3 ▱▱▱▱▱▱▱▱ · 5 XP, 295 more for level 4"
        );
        assert!(text(u64::MAX, u64::MAX, 0, 1).starts_with(&format!("Lv {} ▰▰▰▰▰▰▰▰ ·", u64::MAX)));
    }

    #[test]
    fn lines_that_break_a_rule_are_refused_and_say_why() {
        assert_eq!(parse(b"not json"), Err(Fault::NotJson));
        assert_eq!(parse(b"[1]"), Err(Fault::NotJson));
        assert_eq!(parse(br#"{"v":2,"type":"frame"}"#), Err(Fault::Version));
        assert_eq!(parse(br#"{"type":"frame"}"#), Err(Fault::Version));
        assert_eq!(parse(br#"{"v":1}"#), Err(Fault::Malformed("line")));
        let long = vec![b' '; LONGEST_LINE + 1];
        assert_eq!(parse(&long), Err(Fault::TooLong));
        for (bad, kind) in [
            // The pixels do not fit the size.
            (frame().replace(r#""width":20"#, r#""width":21"#), "frame"),
            (frame().replace(r#""pixels":""#, r#""pixels":"!"#), "frame"),
            (picture(1, 193, 1), "picture"),
            (picture(1, 1, 209), "picture"),
            (picture(1, 0, 1), "picture"),
            (still(193, 1), "still"),
            (STATE.replace(r#""waiting":1"#, r#""waiting":"1""#), "state"),
            (STATE.replace(r#""lines":["#, r#""lines":[1,"#), "state"),
            (r#"{"v":1,"type":"show","picture":-1}"#.into(), "show"),
            (r#"{"v":1,"type":"buddy","name":7}"#.into(), "buddy"),
            (r#"{"v":1,"type":"level","level":1}"#.into(), "level"),
            (
                r#"{"v":1,"type":"sessions","sessions":[{"line":1}],"rest":0}"#.into(),
                "sessions",
            ),
        ] {
            assert_eq!(
                parse(bad.as_bytes()),
                Err(Fault::Malformed(kind)),
                "{bad:.80}"
            );
        }
        let bottle = r#"{"urgent":false,"at":1,"lines":[]}"#;
        let many = vec![bottle; MOST_BOTTLES + 1].join(",");
        let too_many =
            format!(r#"{{"v":1,"type":"state","waiting":0,"working":0,"bottles":[{many}]}}"#);
        assert_eq!(parse(too_many.as_bytes()), Err(Fault::Malformed("state")));
    }

    #[test]
    fn a_stream_counts_once_a_picture_and_a_state_have_come_and_stays_so_however_quiet() {
        let start = Instant::now();
        let mut stream = Stream::new(1, start);
        assert!(stream.take(STATE.as_bytes()).view);
        assert!(!stream.is_live());
        stream.take(frame().as_bytes());
        assert!(stream.is_live());
        // Hours without a line change nothing.
        assert!(!stream.check(start + Duration::from_secs(4 * 3600)));
        assert!(stream.is_live());
        stream.end(Fault::Ended(Some(1)));
        assert_eq!(stream.phase, Phase::Stale(Fault::Ended(Some(1))));
        // The first reason stays, and nothing counts after it.
        stream.end(Fault::Ended(None));
        assert_eq!(stream.phase, Phase::Stale(Fault::Ended(Some(1))));
        assert_eq!(stream.take(STATE.as_bytes()), Change::default());
        // What it showed is kept, to be drawn gray.
        assert!(stream.image().is_some());
    }

    #[test]
    fn the_next_stream_keeps_the_last_picture_until_it_has_its_own() {
        let mut first = Stream::new(1, Instant::now());
        first.take(picture(0, 40, 50).as_bytes());
        first.take(br#"{"v":1,"type":"show","picture":0}"#);
        first.take(STATE.as_bytes());
        first.end(Fault::Ended(None));
        // Also over starts that fail.
        let mut second = first.next(2, Instant::now());
        second.end(Fault::Unstartable("gone".into()));
        let mut third = second.next(3, Instant::now());
        assert_eq!(third.image().unwrap().height, 50);
        assert!(!third.is_frame());
        // Nothing else is kept, and the picture does not count as one of its own.
        assert_eq!(
            (&third.state, &third.name, third.pictures.len()),
            (&None, &None, 0)
        );
        third.take(STATE.as_bytes());
        assert!(!third.is_live());
        third.take(frame().as_bytes());
        assert!(third.is_live() && third.is_frame());
        assert_eq!(third.image().unwrap().height, 16);
        assert!(
            Stream::new(1, Instant::now())
                .next(2, Instant::now())
                .image()
                .is_none()
        );
    }

    #[test]
    fn the_switch_is_heard_before_the_first_state_or_is_missing() {
        let desktop = |on: &str| format!(r#"{{"v":1,"type":"desktop","on":{on}}}"#);
        let mut stream = Stream::new(1, Instant::now());
        stream.take(frame().as_bytes());
        let off = stream.take(desktop("false").as_bytes());
        assert_eq!(off.switch, Some(News::Set(false)));
        // It is not the end of the stream, which goes on as ever.
        assert_eq!(stream.take(STATE.as_bytes()).switch, None);
        assert!(stream.is_live());
        let on = stream.take(desktop("true").as_bytes());
        assert_eq!(on.switch, Some(News::Set(true)));

        let mut stream = Stream::new(2, Instant::now());
        let unknown = stream.take(desktop("null").as_bytes());
        assert_eq!(unknown.switch, Some(News::Unknown));
        assert_eq!(stream.take(STATE.as_bytes()).switch, None);

        // An older buddy: only its first state tells.
        let mut stream = Stream::new(3, Instant::now());
        assert_eq!(stream.take(frame().as_bytes()).switch, None);
        assert_eq!(stream.take(STATE.as_bytes()).switch, Some(News::Missing));
        assert_eq!(stream.take(STATE.as_bytes()).switch, None);

        for bad in [&desktop("1"), r#"{"v":1,"type":"desktop"}"#] {
            assert_eq!(parse(bad.as_bytes()), Err(Fault::Malformed("desktop")));
        }
    }

    #[test]
    fn an_empty_notice_takes_back_the_last() {
        let mut stream = Stream::new(1, Instant::now());
        stream.take(br#"{"v":1,"type":"notice","text":"pet x not shown"}"#);
        assert_eq!(stream.notice.as_deref(), Some("pet x not shown"));
        assert!(stream.take(br#"{"v":1,"type":"notice","text":""}"#).view);
        assert_eq!(stream.notice, None);
    }

    #[test]
    fn a_notice_alone_is_no_start_and_a_slow_start_ends_the_stream() {
        let start = Instant::now();
        let mut stream = Stream::new(1, start);
        stream.take(br#"{"v":1,"type":"notice","text":"pet x not shown"}"#);
        stream.take(STATE.as_bytes());
        assert!(!stream.check(start + Duration::from_secs(9)));
        assert!(stream.check(start + START));
        assert_eq!(stream.phase, Phase::Stale(Fault::Slow));
        assert_eq!(stream.notice.as_deref(), Some("pet x not shown"));
    }

    #[test]
    fn the_pet_at_rest_is_told_and_changes_nothing_in_the_view() {
        let mut stream = Stream::new(1, Instant::now());
        let change = stream.take(still(192, 208).as_bytes());
        let image = change.still.unwrap();
        assert_eq!((image.width, image.height), (192, 208));
        assert!(!change.view && change.picture.is_none());
        // It is no picture to show, so the stream has not begun.
        stream.take(STATE.as_bytes());
        assert!(!stream.is_live() && stream.image().is_none());
        assert_eq!(stream.take(frame().as_bytes()).still, None);
    }

    #[test]
    fn pictures_are_kept_by_number_within_their_stream_and_have_a_limit() {
        let mut stream = Stream::new(1, Instant::now());
        let change = stream.take(picture(0, 192, 208).as_bytes());
        assert_eq!(
            change,
            Change {
                picture: Some(0),
                ..Change::default()
            }
        );
        assert!(stream.take(br#"{"v":1,"type":"show","picture":0}"#).view);
        assert_eq!(stream.image().unwrap().width, 192);
        // A number that was never sent ends the stream.
        stream.take(br#"{"v":1,"type":"show","picture":1}"#);
        assert_eq!(stream.phase, Phase::Stale(Fault::UnknownPicture(1)));

        // About 300 pictures of the largest size are more than the limit.
        let mut stream = Stream::new(2, Instant::now());
        let line = picture(0, 192, 208);
        let mut fault = None;
        for id in 0..400 {
            stream.take(
                line.replace(r#""id":0"#, &format!(r#""id":{id}"#))
                    .as_bytes(),
            );
            if let Phase::Stale(why) = &stream.phase {
                fault = Some((id, why.clone()));
                break;
            }
        }
        let (id, why) = fault.unwrap();
        assert_eq!(why, Fault::TooMuch);
        assert_eq!(id, CACHE / (192 * 208 * 4));
        // The same number again replaces the picture and takes no more room.
        let mut stream = Stream::new(3, Instant::now());
        for _ in 0..400 {
            stream.take(line.as_bytes());
        }
        assert!(!stream.is_stale());
    }

    #[test]
    fn a_bad_line_ends_the_stream_with_its_reason() {
        let mut stream = Stream::new(1, Instant::now());
        stream.take(frame().as_bytes());
        stream.take(STATE.as_bytes());
        assert!(stream.take(br#"{"v":2,"type":"state"}"#).view);
        assert_eq!(stream.phase, Phase::Stale(Fault::Version));
        assert_eq!(
            Fault::Version.to_string(),
            "this version of buddy does not fit the app. Update both"
        );
    }

    #[test]
    fn the_wait_before_a_restart_doubles_up_to_a_minute() {
        let mut backoff = Backoff::default();
        let waits: Vec<u64> = (0..9).map(|_| backoff.wait().as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60, 60]);
        backoff.reset();
        assert_eq!(backoff.wait(), FIRST_RETRY);
    }

    #[test]
    fn lines_are_read_up_to_a_limit() {
        let input = b"short\nmuch too long for it\nlast".to_vec();
        let mut reader = io::BufReader::with_capacity(4, &input[..]);
        let mut buffer = Vec::new();
        assert_eq!(read_line(&mut reader, &mut buffer, 10).unwrap(), Read::Line);
        assert_eq!(buffer, b"short");
        assert_eq!(
            read_line(&mut reader, &mut buffer, 10).unwrap(),
            Read::TooLong
        );
        // The app ends the stream there. Read on, the rest of that line would come next.
        assert_eq!(read_line(&mut reader, &mut buffer, 10).unwrap(), Read::Line);
        assert!(b"much too long for it".ends_with(&buffer));
        assert_eq!(read_line(&mut reader, &mut buffer, 10).unwrap(), Read::Line);
        assert_eq!(buffer, b"last");
        assert_eq!(read_line(&mut reader, &mut buffer, 10).unwrap(), Read::End);
    }
}
