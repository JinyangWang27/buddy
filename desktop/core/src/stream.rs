//! The stream of `buddy frames`: its lines, the limits they must keep and whether the stream still counts.
//!
//! `buddy frames` writes a line only when something changes. A pet of the user's own that naps holds one picture,
//! and the state may stay the same for hours, so a quiet stream is a healthy one. A stream counts once a picture
//! and a state have arrived, and stops counting only when its process ends, its output closes, or a line breaks a
//! rule. Nothing here goes by how long the stream has been silent.
//!
//! `lines` reads the lines and `message` what they say. What the messages come to is here.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::marks::{self, Inset};
use crate::switch::News;
use crate::text;

mod lines;
mod message;

pub use lines::{Read, read_line};
pub use message::{
    Bottle, Color, Evolution, Fault, Form, HIGHEST, Image, LONGEST_LINE, Level, MOST_BOTTLES,
    Message, Sessions, State, VERSION, Visit, WIDEST, parse,
};

/// Most bytes of decoded pictures kept at once: a sprite sheet of 17 rows and 8 columns and the nap, at about 160 KB
/// each.
pub const CACHE: usize = 48 * 1024 * 1024;
/// How long a stream may take for its first picture and state, as in the mod.
pub const START: Duration = Duration::from_secs(10);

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

/// The last picture of a stream that ended, and what was around it.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
    image: Image,
    is_frame: bool,
    form: Option<Form>,
    inset: Inset,
}

/// The last evolution that the user did on this device while the stream ran.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Evolved {
    /// Another one for each, also after the stream has started anew, so that the page plays each once.
    pub number: u64,
    /// Its form.
    #[serde(skip)]
    key: String,
    pub milestone: String,
    /// Whether its burst is to play when the page hears of it. The page holds one back during a drag, and the effects
    /// may be turned off meanwhile. `buddy` does not say that, but then what was around the pet is gone.
    pub burst: bool,
    /// Whether it came with a burst.
    #[serde(skip)]
    asked_for_burst: bool,
    /// Whether it came with anything around the pet. The first form has nothing there, and one that the user chose
    /// may be that.
    #[serde(skip)]
    had_effects: bool,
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
    /// `None` from a CLI that knows no effects around the pet yet.
    form: Option<Form>,
    /// For the last pet at rest. `None` before the first one, which an older CLI never sends.
    inset: Option<Inset>,
    evolved: Option<Evolved>,
    /// How many there were, those of the streams before this one included.
    evolutions: u64,
    /// Grows with each change of how the pet looks: another pet, form or color, the effects, or an evolution. Not with
    /// what the pet does. An evolution that is played again ends with it.
    pub look: u64,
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
            form: None,
            inset: None,
            evolved: None,
            evolutions: 0,
            look: 0,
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
            form: self.form().cloned(),
            inset: self.inset(),
        });
        next.evolutions = self.evolutions;
        next
    }

    pub fn is_live(&self) -> bool {
        self.phase == Phase::Live
    }

    pub fn is_stale(&self) -> bool {
        matches!(self.phase, Phase::Stale(_))
    }

    /// The state, as long as the stream is live. What a stream that ended has said about the sessions counts no more.
    pub fn live_state(&self) -> Option<&State> {
        self.state.as_ref().filter(|_| self.is_live())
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
                self.look += 1;
                let before = self.inset();
                self.inset = Some(if self.is_frame() {
                    marks::inset(&image)
                } else {
                    Inset::default()
                });
                return Ok(Change {
                    view: self.inset() != before,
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
            Message::Form(form) => {
                let has_effects = form.glow + form.aura + form.particles > 0;
                // One without a milestone takes nothing back.
                if let Some(milestone) = form.milestone.clone() {
                    self.evolutions += 1;
                    self.evolved = Some(Evolved {
                        number: self.evolutions,
                        key: form.key.clone(),
                        milestone,
                        burst: form.burst,
                        asked_for_burst: form.burst,
                        had_effects: has_effects,
                    });
                } else if let Some(last) = &mut self.evolved
                    && last.key == form.key
                {
                    last.burst = last.asked_for_burst && (has_effects || !last.had_effects);
                }
                let is_same = (self.form.as_ref()).is_some_and(|last| last.looks_like(&form));
                if !is_same || form.milestone.is_some() {
                    self.look += 1;
                }
                self.form = Some(form);
            }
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

    /// What there is around that image.
    pub fn form(&self) -> Option<&Form> {
        match &self.shown {
            Some(_) => self.form.as_ref(),
            None => self.kept.as_ref()?.form.as_ref(),
        }
    }

    /// How far the marks move in for that image. After another look, that of the last one stays until the pet at rest
    /// has come, which is in the same moment. So they move once, and never to a place between. It also stays over a new
    /// stream, until that has the pet at rest or has begun without it.
    pub fn inset(&self) -> Inset {
        if !self.is_frame() {
            return Inset::default();
        }
        let has_begun = self.shown.is_some() && self.state.is_some();
        let kept = self.kept.as_ref().filter(|_| !has_begun);
        self.inset
            .or(kept.map(|kept| kept.inset))
            .unwrap_or_default()
    }

    /// The last evolution, for as long as its form is the one that shows.
    pub fn evolved(&self) -> Option<&Evolved> {
        let form = self.form.as_ref()?;
        self.evolved.as_ref().filter(|last| last.key == form.key)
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

/// A `form` line without effects, with this after the colors, such as what is ready.
#[cfg(test)]
pub(crate) fn form_line(key: &str, more: &str) -> String {
    let start = format!(r#"{{"v":1,"type":"form","key":"{key}","title":"","glow":0,"aura":0"#);
    let colors = r##""rim":"#ffffff","halo":"#ffffff","colors":["#ffffff","#ffffff"]"##;
    format!(r#"{start},"particles":0,{colors}{more}}}"#)
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    use super::message::tests::{EVOLVED, FORM, STATE, frame, picture, still};
    use super::*;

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
    fn a_state_counts_only_while_its_stream_is_live() {
        let mut stream = Stream::new(1, Instant::now());
        stream.take(STATE.as_bytes());
        // No picture yet.
        assert!(stream.state.is_some() && stream.live_state().is_none());
        stream.take(frame().as_bytes());
        assert_eq!(stream.live_state(), stream.state.as_ref());
        assert!(stream.live_state().is_some());
        stream.end(Fault::Ended(None));
        assert!(stream.state.is_some() && stream.live_state().is_none());
    }

    #[test]
    fn the_next_stream_keeps_the_last_picture_until_it_has_its_own() {
        let mut first = Stream::new(1, Instant::now());
        first.take(picture(0, 40, 50).as_bytes());
        first.take(br#"{"v":1,"type":"show","picture":0}"#);
        first.take(FORM.as_bytes());
        first.take(STATE.as_bytes());
        first.end(Fault::Ended(None));
        // Also over starts that fail.
        let mut second = first.next(2, Instant::now());
        second.end(Fault::Unstartable("gone".into()));
        let mut third = second.next(3, Instant::now());
        assert_eq!(third.image().unwrap().height, 50);
        assert!(!third.is_frame());
        // With what was around it.
        assert_eq!(third.form(), first.form());
        assert!(third.form().is_some());
        // Nothing else is kept, and the picture does not count as one of its own.
        assert_eq!(
            (&third.state, &third.name, third.pictures.len()),
            (&None, &None, 0)
        );
        third.take(STATE.as_bytes());
        assert!(!third.is_live());
        third.take(frame().as_bytes());
        assert!(third.is_live() && third.is_frame());
        // This one comes from an older CLI.
        assert_eq!(third.form(), None);
        assert_eq!(third.image().unwrap().height, 16);
        assert!(
            Stream::new(1, Instant::now())
                .next(2, Instant::now())
                .image()
                .is_none()
        );
    }

    #[test]
    fn each_evolution_is_a_new_one_and_counts_while_its_form_shows() {
        let mut stream = Stream::new(1, Instant::now());
        stream.take(FORM.as_bytes());
        assert_eq!(stream.evolved(), None);
        let of = |stream: &Stream| {
            let evolved = stream.evolved()?;
            Some((evolved.number, evolved.milestone.clone(), evolved.burst))
        };
        let first = Some((1, "First Ascension".to_string(), true));
        assert!(stream.take(EVOLVED.as_bytes()).view);
        assert_eq!(of(&stream), first);
        // The effects are turned off, or another level makes something ready: it stays the same one.
        let off = |line: &str| {
            let line = line.replace(r#""glow":2"#, r#""glow":0"#);
            line.replace(r#""aura":1"#, r#""aura":0"#)
        };
        stream.take(off(FORM).as_bytes());
        assert_eq!(of(&stream), Some((1, "First Ascension".to_string(), false)));
        stream.take(FORM.as_bytes());
        assert_eq!(of(&stream), first);
        // The form falls with a log that is gone, and comes back.
        let fallen = FORM.replace(r#""key":"ascended""#, r#""key":"awakened""#);
        stream.take(fallen.as_bytes());
        assert_eq!(of(&stream), None);
        stream.take(FORM.as_bytes());
        assert_eq!(of(&stream), first);
        // With the effects off, there is a name and no burst.
        let next = EVOLVED
            .replace(r#""key":"ascended","#, r#""key":"ascended-2","#)
            .replace(r#","burst":true"#, "");
        stream.take(next.as_bytes());
        assert_eq!(of(&stream), Some((2, "First Ascension".into(), false)));
        // Around a chosen form that has no effects, the burst plays all the same, also after something else is ready.
        let mut bare = Stream::new(1, Instant::now());
        for line in [off(FORM), off(EVOLVED), off(FORM)] {
            bare.take(line.as_bytes());
        }
        assert_eq!(of(&bare), first);
        // A stream that starts anew has none, and its first one is not taken for one that was there.
        let mut third = stream.next(2, Instant::now()).next(3, Instant::now());
        assert_eq!(of(&third), None);
        third.take(EVOLVED.as_bytes());
        assert_eq!(of(&third).unwrap().0, 3);
    }

    #[test]
    fn another_look_has_another_number_and_what_the_pet_does_has_not() {
        let mut stream = Stream::new(1, Instant::now());
        for line in [&frame(), FORM, &still(20, 16), STATE] {
            stream.take(line.as_bytes());
        }
        let mut changes = |line: &str| {
            let before = stream.look;
            stream.take(line.as_bytes());
            stream.look != before
        };
        let ready =
            r#","ready":[{"key":"legendary","title":"","milestone":"Legendary Ascension"}]}"#;
        let ready = FORM.trim_end_matches('}').to_owned() + ready;
        for same in [&frame(), STATE, FORM, &ready] {
            assert!(!changes(same), "{same}");
        }
        for other in [
            &still(20, 16),
            &FORM.replace(r#""glow":2"#, r#""glow":0"#),
            FORM,
            &FORM.replace("ascended", "awakened"),
            EVOLVED,
            // The same evolution comes back with a log and is done once more.
            EVOLVED,
        ] {
            assert!(changes(other), "{other}");
        }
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

    /// The pet at rest as a species that leaves this much room to the left, above and to the right of a usual one.
    fn species([left, top, right]: [u32; 3]) -> String {
        let is_in = |i: u32| (left..16 - right).contains(&(i % 20)) && i / 20 >= top;
        let pixels: Vec<u8> = (0..320)
            .flat_map(|i| [1, 2, 3, if is_in(i) { 255 } else { 0 }])
            .collect();
        let pixels = STANDARD.encode(pixels);
        format!(r#"{{"v":1,"type":"still","width":20,"height":16,"pixels":"{pixels}"}}"#)
    }

    #[test]
    fn the_marks_move_once_a_new_look_is_known_at_rest_and_stay_over_a_new_stream() {
        let of = |stream: &Stream| {
            let Inset { left, top, right } = stream.inset();
            [left, top, right]
        };
        let (infant, evolved) = ([3, 6, 3], [0, 0, 0]);
        let mut stream = Stream::new(1, Instant::now());
        for line in [&frame(), FORM, &species(infant), STATE] {
            stream.take(line.as_bytes());
        }
        assert_eq!(of(&stream), infant);
        // An evolution: the new frame, its form and then the pet at rest, which the page hears of.
        stream.take(frame().as_bytes());
        stream.take(EVOLVED.as_bytes());
        assert_eq!(of(&stream), infant);
        assert!(stream.take(species(evolved).as_bytes()).view);
        assert_eq!(of(&stream), evolved);
        // The same place is no news.
        assert!(!stream.take(species(evolved).as_bytes()).view);
        stream.take(species(infant).as_bytes());

        // They stay beside the gray pet, also over a start that fails, and until the next one is known at rest.
        stream.end(Fault::Ended(None));
        assert_eq!(of(&stream), infant);
        let mut second = stream.next(2, Instant::now());
        second.end(Fault::Slow);
        let mut third = second.next(3, Instant::now());
        assert_eq!(of(&third), infant);
        third.take(frame().as_bytes());
        third.take(FORM.as_bytes());
        assert_eq!(of(&third), infant);
        // An older `buddy` begins without it, and then they are at their usual places.
        let mut older = third.next(4, Instant::now());
        older.take(frame().as_bytes());
        older.take(STATE.as_bytes());
        assert_eq!(of(&older), [0; 3]);
        third.take(species(evolved).as_bytes());
        assert_eq!(of(&third), evolved);
    }

    #[test]
    fn the_marks_keep_their_usual_places_beside_a_pet_of_the_users_own() {
        let mut stream = Stream::new(1, Instant::now());
        for line in [&frame(), &species([3, 6, 3]), STATE] {
            stream.take(line.as_bytes());
        }
        // At once with its picture, and also once it is known at rest, or has another sheet.
        stream.take(picture(0, 192, 208).as_bytes());
        stream.take(br#"{"v":1,"type":"show","picture":0}"#);
        assert_eq!(stream.inset(), Inset::default());
        // It is small in its picture, so the measure of a species would move them.
        let pixels: Vec<u8> = (0..192 * 208)
            .flat_map(|i| {
                [
                    1,
                    2,
                    3,
                    if i % 192 / 64 == 1 && i / 192 >= 104 {
                        255
                    } else {
                        0
                    },
                ]
            })
            .collect();
        let pixels = STANDARD.encode(pixels);
        let small =
            format!(r#"{{"v":1,"type":"still","width":192,"height":208,"pixels":"{pixels}"}}"#);
        assert!(stream.take(small.as_bytes()).still.is_some());
        assert_eq!(stream.inset(), Inset::default());
        // Its own shape says nothing about a species that comes after it.
        stream.take(frame().as_bytes());
        assert_eq!(stream.inset(), Inset::default());
        stream.take(species([3, 6, 3]).as_bytes());
        assert_eq!(stream.inset().top, 6);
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
}
