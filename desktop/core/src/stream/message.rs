//! The messages of the stream: what a line may hold, how it is read, and the texts that belong to a message.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::text;

/// The version of the stream this app reads.
pub const VERSION: u64 = 1;
/// Longest line, in bytes without its end. The largest picture takes about 213,000. `tests/contract/shared.json` holds it
/// for the mod too.
pub const LONGEST_LINE: usize = 512 * 1024;
/// Largest picture, by the protocol. A frame of a species is 20 by 16.
pub const WIDEST: u32 = 192;
pub const HIGHEST: u32 = 208;
/// Most bottles in a state, by the protocol.
pub const MOST_BOTTLES: usize = 200;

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
    /// Pictures took more than `super::CACHE`.
    TooMuch,
    /// `show` named a picture that this stream never sent.
    UnknownPicture(u64),
    /// No picture and state within `super::START`.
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
    /// The notes that show with it, the oldest first. The pet shows those in the answer of a click, so the page gets none
    /// of these.
    #[serde(skip)]
    pub notes: Vec<String>,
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
    /// The notes of the session that shows the stream. The pet belongs to none, so it gets none.
    #[serde(skip)]
    pub notes: Vec<String>,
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
    /// The name of the milestone that this rise crossed. The page gets it as part of the news.
    #[serde(skip)]
    pub milestone: Option<String>,
}

/// Red, green and blue.
pub type Color = [u8; 3];

/// How strong each effect around the pet can be, by the protocol.
const STRONGEST: u64 = 3;

/// An evolution that is ready.
#[derive(Clone, Debug, PartialEq)]
pub struct Evolution {
    /// That of its form, for `buddy evolve`.
    pub key: String,
    /// The name of the evolution, such as `First Ascension`.
    pub milestone: String,
}

/// Longest key of a form, by the event `evolved`.
const LONGEST_KEY: usize = 32;

/// What there is around the pet: how strong each effect is, from 0 to 3, and in which colors. Beside it, what is ready
/// and what the user has just evolved. All of it comes from the stream alone, and this app has no list of the forms.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Form {
    /// Only to tell one form from another.
    #[serde(skip)]
    pub key: String,
    pub glow: u64,
    pub aura: u64,
    pub particles: u64,
    /// The color of the glow right beside the pet, and that beyond.
    pub rim: Color,
    pub halo: Color,
    /// Those of the aura and the particles.
    pub colors: [Color; 2],
    /// The next one first. Empty also with a CLI that does not tell it yet.
    #[serde(skip)]
    pub ready: Vec<Evolution>,
    /// The name of the evolution that this message is about, if the user has just done it on this device.
    #[serde(skip)]
    pub milestone: Option<String>,
    /// The burst of that evolution is to play.
    #[serde(skip)]
    pub burst: bool,
}

impl Form {
    /// Whether the same is drawn with both, whatever is ready.
    pub fn looks_like(&self, other: &Self) -> bool {
        let drawn = |form: &Self| {
            let strengths = [form.glow, form.aura, form.particles];
            (strengths, form.rim, form.halo, form.colors)
        };
        self.key == other.key && drawn(self) == drawn(other)
    }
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
    Form(Form),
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
        "level" => Message::Level(level(&fields)?),
        "form" => Message::Form(form(&fields)?),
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

    /// `None` if it is left out or `null`.
    fn optional_name(&self, name: &str, kind: &'static str) -> Result<Option<String>, Fault> {
        match self.0.get(name) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => {
                let name = value.as_str().ok_or(Fault::Malformed(kind))?;
                Ok(Some(text::clean(name, text::LONGEST_LINE)))
            }
        }
    }

    /// Left out means `false`.
    fn optional_flag(&self, name: &str, kind: &'static str) -> Result<bool, Fault> {
        match self.0.get(name) {
            None => Ok(false),
            Some(value) => value.as_bool().ok_or(Fault::Malformed(kind)),
        }
    }

    /// Lines of text. `None` if it is left out.
    fn texts(&self, name: &str, kind: &'static str) -> Result<Option<Vec<String>>, Fault> {
        let Some(value) = self.0.get(name) else {
            return Ok(None);
        };
        let read = |line: &Value| Some(text::clean(line.as_str()?, text::LONGEST_LINE));
        let texts: Option<_> = (value.as_array()).and_then(|list| list.iter().map(read).collect());
        texts.map(Some).ok_or(Fault::Malformed(kind))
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

/// The XP has to be in the level that the line names, as the mod wants it too.
fn level(fields: &Fields) -> Result<Level, Fault> {
    let level = Level {
        level: fields.number("level", "level")?,
        xp: fields.number("xp", "level")?,
        level_xp: fields.number("level_xp", "level")?,
        next_level_xp: fields.number("next_level_xp", "level")?,
        rose: fields.flag("rose", "level")?,
        milestone: fields.optional_name("milestone", "level")?,
    };
    if (level.level_xp..level.next_level_xp).contains(&level.xp) {
        Ok(level)
    } else {
        Err(Fault::Malformed("level"))
    }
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
            Ok(Bottle {
                urgent: bottle.flag("urgent", "state")?,
                id: bottle.0.get("id").and_then(Value::as_str).map(Into::into),
                here: bottle.optional_flag("here", "state")?,
                at: bottle.number("at", "state")?,
                lines: bottle.texts("lines", "state")?.ok_or_else(bad)?,
                notes: bottle.texts("notes", "state")?.unwrap_or_default(),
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
        notes: fields.texts("notes", "state")?.unwrap_or_default(),
    })
}

/// A strength that only a newer CLI knows counts as the strongest.
fn form(fields: &Fields) -> Result<Form, Fault> {
    let bad = || Fault::Malformed("form");
    let strength = |name| Ok(fields.number(name, "form")?.min(STRONGEST));
    let colors = fields.0.get("colors").and_then(Value::as_array);
    let colors: Option<Vec<Color>> = colors
        .ok_or_else(bad)?
        .iter()
        .map(|text| color(text.as_str()?))
        .collect();
    // A later CLI may say it in another way. The pet goes on without the star and the item of the menu then. What comes
    // after an entry that cannot be read is not the next evolution, so it does not count either.
    let ready = fields.0.get("ready").and_then(Value::as_array);
    let ready = ready.into_iter().flatten().map_while(evolution).collect();
    Ok(Form {
        key: fields.text("key", "form")?.into(),
        glow: strength("glow")?,
        aura: strength("aura")?,
        particles: strength("particles")?,
        rim: color(fields.text("rim", "form")?).ok_or_else(bad)?,
        halo: color(fields.text("halo", "form")?).ok_or_else(bad)?,
        colors: colors
            .and_then(|colors| colors.try_into().ok())
            .ok_or_else(bad)?,
        ready,
        milestone: fields.optional_name("milestone", "form")?,
        burst: fields.optional_flag("burst", "form")?,
    })
}

/// `None` if it cannot be offered.
fn evolution(entry: &Value) -> Option<Evolution> {
    let key = entry.get("key")?.as_str()?;
    if !(1..=LONGEST_KEY).contains(&key.chars().count()) {
        return None;
    }
    // The item of the menu needs a name.
    let milestone = text::clean(entry.get("milestone")?.as_str()?, text::LONGEST_LINE);
    (!milestone.is_empty()).then(|| Evolution {
        key: key.into(),
        milestone,
    })
}

/// A color as `#` and six hexadecimal digits.
fn color(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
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

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn pixels(width: u32, height: u32, alpha: u8) -> String {
        let pixel = [10, 20, 30, alpha];
        STANDARD.encode(pixel.repeat((width * height) as usize))
    }

    pub(in crate::stream) fn frame() -> String {
        format!(
            r#"{{"v":1,"type":"frame","width":20,"height":16,"pixels":"{}"}}"#,
            pixels(20, 16, 255)
        )
    }

    pub(in crate::stream) fn picture(id: u64, width: u32, height: u32) -> String {
        format!(
            r#"{{"v":1,"type":"picture","id":{id},"width":{width},"height":{height},"pixels":"{}"}}"#,
            pixels(width, height, 0)
        )
    }

    pub(in crate::stream) fn still(width: u32, height: u32) -> String {
        picture(0, width, height).replace(r#""picture""#, r#""still""#)
    }

    pub(in crate::stream) const FORM: &str = concat!(
        r#"{"v":1,"type":"form","key":"ascended","title":"Ascended","glow":2,"aura":1,"particles":0,"#,
        r##""rim":"#daf0e7","halo":"#DAF0E7","colors":["#46b084","#0001ff"]}"##
    );

    /// The same right after the user has evolved the Buddy to it, with two more to come.
    pub(in crate::stream) const EVOLVED: &str = concat!(
        r#"{"v":1,"type":"form","key":"ascended","title":"Ascended","glow":2,"aura":1,"particles":0,"#,
        r##""rim":"#daf0e7","halo":"#DAF0E7","colors":["#46b084","#0001ff"],"##,
        r#""ready":[{"key":"ascended-2","title":"Ascended II","milestone":"Second Ascension\u001b"},"#,
        r#"{"key":"ascended-3","title":"Ascended III","milestone":"Third Ascension"}],"#,
        r#""milestone":"First Ascension\u001b","burst":true}"#
    );

    pub(in crate::stream) const STATE: &str = r#"{"v":1,"type":"state","waiting":1,"working":2,"bottles":[{"urgent":true,"at":5,"lines":["a · b — waiting for you","b — waiting"]}]}"#;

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
        // Notes are left out if there are none, and by an older CLI. The page does not get them.
        assert!(state.notes.is_empty() && state.bottles[0].notes.is_empty());
        let page = serde_json::to_string(&state).unwrap();
        let noted = own
            .replace("\"at\"", "\"notes\":[\"a\\u001b\"],\"at\"")
            .replace("\"waiting\"", "\"notes\":[\"b\",\"c\"],\"waiting\"");
        let Message::State(state) = parse(noted.as_bytes()).unwrap() else {
            panic!()
        };
        assert_eq!(state.bottles[0].notes, ["a"]);
        assert_eq!(state.notes, ["b", "c"]);
        assert_eq!(serde_json::to_string(&state).unwrap(), page);
        let level = r#"{"v":1,"type":"level","level":3,"xp":40,"level_xp":30,"next_level_xp":60,"rose":true}"#;
        assert!(matches!(
            parse(level.as_bytes()),
            Ok(Message::Level(Level {
                level: 3,
                rose: true,
                ..
            }))
        ));
        // One from before the milestones has none, and what a newer one adds is left alone.
        let milestone = |more: &str| match parse(level.replace("true}", more).as_bytes()) {
            Ok(Message::Level(level)) => level.milestone,
            other => panic!("{other:?}"),
        };
        assert_eq!(milestone("true}"), None);
        assert_eq!(milestone(r#"true,"milestone":null}"#), None);
        let named = r#"true,"milestone":"First Ascension\u001b","can_evolve":true,"sound":"gong"}"#;
        assert_eq!(milestone(named).as_deref(), Some("First Ascension"));
        let form = Form {
            key: "ascended".into(),
            glow: 2,
            aura: 1,
            particles: 0,
            rim: [218, 240, 231],
            halo: [218, 240, 231],
            colors: [[70, 176, 132], [0, 1, 255]],
            // What the message of an older CLI does not have.
            ready: vec![],
            milestone: None,
            burst: false,
        };
        assert_eq!(parse(FORM.as_bytes()), Ok(Message::Form(form.clone())));
        // One stronger than this app can draw.
        let stronger = FORM.replace(r#""glow":2"#, r#""glow":7"#);
        assert_eq!(
            parse(stronger.as_bytes()),
            Ok(Message::Form(Form {
                glow: 3,
                ..form.clone()
            }))
        );
        let evolution = |key: &str, milestone: &str| Evolution {
            key: key.into(),
            milestone: milestone.into(),
        };
        assert_eq!(
            parse(EVOLVED.as_bytes()),
            Ok(Message::Form(Form {
                ready: vec![
                    evolution("ascended-2", "Second Ascension"),
                    evolution("ascended-3", "Third Ascension"),
                ],
                milestone: Some("First Ascension".into()),
                burst: true,
                ..form
            }))
        );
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
    fn what_is_ready_ends_before_the_first_entry_that_cannot_be_read() {
        let keys = |line: &str| match parse(line.as_bytes()) {
            Ok(Message::Form(form)) => {
                assert_eq!((form.glow, form.burst), (2, true), "{line}");
                let ready = form.ready.into_iter().map(|next| next.key);
                ready.collect::<Vec<_>>()
            }
            other => panic!("{other:?}"),
        };
        let [second, third] = ["ascended-2", "ascended-3"];
        assert_eq!(keys(EVOLVED), [second, third]);
        // A later CLI may have other keys, up to the length that an event has.
        for key in ["--json", "Äther 2", &"x".repeat(32)] {
            assert_eq!(keys(&EVOLVED.replace(second, key)), [key, third]);
        }
        for bad in ["", &"x".repeat(33)] {
            assert!(keys(&EVOLVED.replace(second, bad)).is_empty());
            assert_eq!(keys(&EVOLVED.replace(third, bad)), [second]);
        }
        let entry = r#"{"key":"ascended-3","title":"Ascended III","milestone":"Third Ascension"}"#;
        for bad in [
            "null",
            "7",
            r#"{"key":7,"milestone":"Third Ascension"}"#,
            r#"{"milestone":"Third Ascension"}"#,
            r#"{"key":"ascended-3"}"#,
            // Nothing is left of the name, which the item of the menu needs.
            r#"{"key":"ascended-3","milestone":""}"#,
            r#"{"key":"ascended-3","milestone":" "}"#,
            r#"{"key":"ascended-3","milestone":"\u001b"}"#,
        ] {
            assert_eq!(keys(&EVOLVED.replace(entry, bad)), [second], "{bad}");
        }
        // It is none at all.
        let start = EVOLVED.find(r#""ready":["#).unwrap();
        let end = EVOLVED.find(r#","milestone":"First"#).unwrap();
        for other in ["null", "{}", "true", r#""ascended-2""#, "[]"] {
            let line = EVOLVED.replace(&EVOLVED[start..end], &format!(r#""ready":{other}"#));
            assert!(keys(&line).is_empty(), "{line}");
        }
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
                milestone: None,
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
        let level_with = |more: &str| {
            let numbers = r#""level":5,"xp":1000,"level_xp":1000,"next_level_xp":1500"#;
            format!(r#"{{"v":1,"type":"level",{numbers},"rose":true,{more}}}"#)
        };
        assert!(parse(level_with(r#""milestone":"Growth""#).as_bytes()).is_ok());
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
            (STATE.replace(r#""at""#, r#""notes":"a","at""#), "state"),
            (
                STATE.replace(r#""waiting":1"#, r#""waiting":1,"notes":[1]"#),
                "state",
            ),
            (r#"{"v":1,"type":"show","picture":-1}"#.into(), "show"),
            (r#"{"v":1,"type":"buddy","name":7}"#.into(), "buddy"),
            (r#"{"v":1,"type":"level","level":1}"#.into(), "level"),
            (level_with(r#""milestone":5"#), "level"),
            (level_with(r#""milestone":{"name":"Growth"}"#), "level"),
            (EVOLVED.replace(r#""burst":true"#, r#""burst":1"#), "form"),
            (
                EVOLVED.replace(r#""key":"ascended","#, r#""key":1,"#),
                "form",
            ),
            (FORM.replace(r#""glow":2"#, r#""glow":-1"#), "form"),
            (FORM.replace(r#""aura":1,"#, ""), "form"),
            (FORM.replace("#daf0e7", "daf0e7"), "form"),
            (FORM.replace("#daf0e7", "#daf0é"), "form"),
            (FORM.replace("#0001ff", "#+001ff"), "form"),
            (FORM.replace(r##","#0001ff""##, ""), "form"),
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
}
