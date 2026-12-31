//! What the page draws, and by which way the user hears what came of something. The page gets both as JSON, which
//! `ui/types.d.ts` mirrors by hand.

use serde::Serialize;

use crate::marks::Inset;
use crate::open::Outcome;
use crate::place::{Canvas, Sides};
use crate::resize::Resizing;
use crate::size;
use crate::stream::{Evolved, Form, Image, Level, Phase, Shown, State, Stream};
use crate::unlock::News;

/// What the page draws. It keeps nothing itself but the pictures of the current stream.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct View {
    pub generation: u64,
    pub phase: &'static str,
    pub reason: Option<String>,
    pub image: Option<ImageView>,
    pub name: Option<String>,
    pub level: Option<Level>,
    /// The milestone of this level and what it unlocked, if it rose to it.
    pub news: Option<String>,
    /// What to draw around the pet.
    pub form: Option<Form>,
    /// An evolution is ready, which a star beside the pet says.
    pub ready: bool,
    /// How far the star and the number of sessions move in, beside a species that is smaller than usual.
    pub inset: Inset,
    /// The last evolution that the user did, while its form shows.
    pub evolved: Option<Evolved>,
    /// Another number once the pet looks different, whatever it does.
    pub look: u64,
    /// The pet does not show, by the menu or by `buddy desktop off`.
    pub hidden: bool,
    pub state: Option<State>,
    /// A line of text beside the pet.
    pub line: Option<String>,
    pub sides: Sides,
    /// Where in the window the pet stands. Without it, the page fills the window.
    pub canvas: Option<Canvas>,
    /// While the pet is dragged, only its picture changes, so that it does not slip in a window that is not placed.
    pub dragging: bool,
    /// The height the pet aims for, in CSS pixels.
    pub size: u32,
    /// While the user gives it another one, the height to keep room for.
    pub room: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageView {
    /// Pixels to draw once.
    Frame {
        width: u32,
        height: u32,
        pixels: String,
        /// Whether its pixels stay square, as those of a species.
        sharp: bool,
    },
    /// A picture that the page has.
    Picture { id: u64 },
}

impl ImageView {
    pub fn frame(image: &Image, sharp: bool) -> Self {
        Self::Frame {
            width: image.width,
            height: image.height,
            pixels: image.pixels.clone(),
            sharp,
        }
    }
}

/// A picture for the page to keep, before a view shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PictureView {
    pub generation: u64,
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub pixels: String,
}

impl PictureView {
    /// `None` if the stream has no such picture, as when a new one has begun.
    pub fn of(stream: &Stream, id: u64) -> Option<Self> {
        let image = stream.pictures.get(&id)?;
        Some(Self {
            generation: stream.generation,
            id,
            width: image.width,
            height: image.height,
            pixels: image.pixels.clone(),
        })
    }
}

/// All that a view goes by.
pub struct Facts<'a> {
    pub stream: &'a Stream,
    /// What there was to tell when the level last rose.
    pub news: Option<&'a News>,
    pub texts: Texts<'a>,
    pub sides: Sides,
    pub canvas: Option<Canvas>,
    pub is_dragged: bool,
    pub is_hidden: bool,
    /// While the user gives the pet another size.
    pub resizing: Option<Resizing>,
    /// The height by the settings.
    pub pet_height: u32,
}

/// The texts that want the one line beside the pet, besides the notice of the stream.
#[derive(Clone, Debug, Default)]
pub struct Texts<'a> {
    /// How far an update is.
    pub update: Option<String>,
    /// Why the settings file cannot be read.
    pub settings_error: Option<&'a String>,
    /// Why the key for the next session does not work.
    pub shortcut_error: Option<&'a String>,
    /// About the setup, such as an empty data directory.
    pub hint: Option<&'a String>,
}

impl Texts<'_> {
    /// The one that shows: what the user has just asked for, and then what they have to mend.
    fn first(&self, notice: Option<&String>) -> Option<String> {
        self.update.clone().or_else(|| {
            self.settings_error
                .or(self.shortcut_error)
                .or(notice)
                .or(self.hint)
                .cloned()
        })
    }
}

pub fn view(facts: &Facts) -> View {
    let stream = facts.stream;
    let (phase, reason) = match &stream.phase {
        Phase::Starting(_) => ("starting", None),
        Phase::Live => ("live", None),
        Phase::Stale(fault) => ("stale", Some(fault.to_string())),
    };
    let image = match stream.shown {
        Some(Shown::Picture(id)) => Some(ImageView::Picture { id }),
        // Also the last picture of the stream before this one, which the page no longer has by its number.
        _ => (stream.image()).map(|image| ImageView::frame(image, stream.is_frame())),
    };
    let ready = stream.form().map_or(&[][..], |form| &form.ready);
    View {
        generation: stream.generation,
        phase,
        reason,
        image,
        name: stream.name(),
        level: stream.level.clone(),
        news: facts
            .news
            .filter(|news| Some(news.level) == stream.level.as_ref().map(|level| level.level))
            .map(|news| news.text(ready)),
        form: stream.form().cloned(),
        ready: !ready.is_empty(),
        inset: stream.inset(),
        evolved: stream.evolved().cloned(),
        look: stream.look,
        hidden: facts.is_hidden,
        state: stream.state.clone(),
        line: facts.texts.first(stream.notice.as_ref()),
        sides: facts.sides,
        canvas: facts.canvas,
        dragging: facts.is_dragged,
        size: facts
            .resizing
            .map_or(facts.pet_height, |resizing| resizing.height()),
        room: facts.resizing.map(|_| size::MOST),
    }
}

/// How the user hears what came of something.
#[derive(Clone, Debug, PartialEq)]
pub enum Telling {
    /// The page shows it in the bubble.
    Bubble(Outcome),
    /// A window says this text.
    Window(String),
    /// Not at all: the user sees it by itself.
    Nothing,
}

impl Telling {
    /// While the pet is not there, as after a choice in the menu at the icon, a window says it, but only what the user
    /// would not see by itself: a note about the jump, with the most complete line above it. What the user noted for the
    /// session is not in it.
    pub fn of(outcome: Outcome, is_visible: bool) -> Self {
        if is_visible {
            return Self::Bubble(outcome);
        }
        match outcome.note {
            Some(note) if !outcome.is_there => {
                let mut lines: Vec<_> = outcome.lines.into_iter().take(1).collect();
                lines.push(note);
                Self::Window(lines.join("\n"))
            }
            _ => Self::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::place::{Across, Upright};
    use crate::stream::{Bottle, Fault, form_line};

    fn image() -> Image {
        Image {
            width: 2,
            height: 1,
            pixels: "AAAAAAAAAAA=".into(),
            alpha: vec![0, 0],
        }
    }

    fn facts(stream: &Stream) -> Facts<'_> {
        Facts {
            stream,
            news: None,
            texts: Texts::default(),
            sides: Sides::default(),
            canvas: None,
            is_dragged: false,
            is_hidden: false,
            resizing: None,
            pet_height: 96,
        }
    }

    fn level(level: u64) -> Level {
        Level {
            level,
            xp: 510,
            level_xp: 500,
            next_level_xp: 600,
            rose: true,
            milestone: None,
        }
    }

    #[test]
    fn what_the_user_asked_for_comes_first_and_then_what_to_mend() {
        let [settings, shortcut, notice, hint] =
            ["settings", "shortcut", "notice", "hint"].map(String::from);
        let mut stream = Stream::new(1, Instant::now());
        stream.notice = Some(notice);
        let mut texts = Texts {
            update: Some("update".into()),
            settings_error: Some(&settings),
            shortcut_error: Some(&shortcut),
            hint: Some(&hint),
        };
        // Each shows once those before it are gone.
        let line = |stream: &Stream, texts: &Texts| {
            view(&Facts {
                texts: texts.clone(),
                ..facts(stream)
            })
            .line
        };
        assert_eq!(line(&stream, &texts).as_deref(), Some("update"));
        texts.update = None;
        assert_eq!(line(&stream, &texts).as_deref(), Some("settings"));
        texts.settings_error = None;
        assert_eq!(line(&stream, &texts).as_deref(), Some("shortcut"));
        texts.shortcut_error = None;
        assert_eq!(line(&stream, &texts).as_deref(), Some("notice"));
        stream.notice = None;
        assert_eq!(line(&stream, &texts).as_deref(), Some("hint"));
        texts.hint = None;
        assert_eq!(line(&stream, &texts), None);
    }

    #[test]
    fn the_phase_has_a_word_and_only_the_end_a_reason() {
        let mut stream = Stream::new(1, Instant::now());
        let phase = |stream: &Stream| {
            let view = view(&facts(stream));
            (view.phase, view.reason)
        };
        assert_eq!(phase(&stream), ("starting", None));
        stream.phase = Phase::Live;
        assert_eq!(phase(&stream), ("live", None));
        stream.end(Fault::Unstartable("no such file".into()));
        let reason = Fault::Unstartable("no such file".into()).to_string();
        assert_eq!(phase(&stream), ("stale", Some(reason)));
    }

    #[test]
    fn news_show_only_beside_the_level_they_are_about() {
        let mut stream = Stream::new(1, Instant::now());
        let news = News {
            level: 5,
            milestone: None,
            unlocked: Some("medium size unlocked".into()),
        };
        let shown = |stream: &Stream| {
            view(&Facts {
                news: Some(&news),
                ..facts(stream)
            })
            .news
        };
        // A stream that starts anew does not know the level yet.
        assert_eq!(shown(&stream), None);
        stream.level = Some(level(5));
        assert_eq!(shown(&stream).as_deref(), Some("medium size unlocked"));
        for other in [4, 6] {
            stream.level = Some(level(other));
            assert_eq!(shown(&stream), None);
        }
    }

    #[test]
    fn the_star_is_there_while_an_evolution_is_ready_also_beside_a_gray_pet() {
        let form = |more: &str| form_line("hatchling", more);
        let mut stream = Stream::new(1, Instant::now());
        stream.shown = Some(Shown::Frame(image()));
        let ready = |stream: &Stream| view(&facts(stream)).ready;
        // An older `buddy` sends no form, or one that does not say it.
        assert!(!ready(&stream));
        stream.take(form("").as_bytes());
        assert!(!ready(&stream));
        // Its strengths are 0, as with the effects off.
        let entry = r#","ready":[{"key":"evolved","title":"Evolved","milestone":"Evolution"}]"#;
        stream.take(form(entry).as_bytes());
        assert!(ready(&stream));
        // Until the next stream has a picture of its own, the last one stays with its star.
        stream.end(Fault::Ended(None));
        assert!(ready(&stream));
        assert!(ready(&stream.next(2, Instant::now())));
        let mut done = Stream::new(3, Instant::now());
        done.shown = Some(Shown::Frame(image()));
        done.take(form(entry).as_bytes());
        done.take(form("").as_bytes());
        assert!(!ready(&done));
    }

    #[test]
    fn a_picture_goes_by_its_number_only_within_its_stream() {
        let mut stream = Stream::new(3, Instant::now());
        assert_eq!(view(&facts(&stream)).image, None);
        stream.pictures.insert(7, image());
        stream.shown = Some(Shown::Picture(7));
        assert_eq!(
            view(&facts(&stream)).image,
            Some(ImageView::Picture { id: 7 })
        );
        assert!(PictureView::of(&stream, 7).is_some());
        assert_eq!(PictureView::of(&stream, 8), None);
        let frame = |sharp| {
            Some(ImageView::Frame {
                width: 2,
                height: 1,
                pixels: image().pixels,
                sharp,
            })
        };
        // The next stream has no such number, so the page gets the pixels.
        let next = stream.next(4, Instant::now());
        assert_eq!(PictureView::of(&next, 7), None);
        assert_eq!(view(&facts(&next)).image, frame(false));
        stream.shown = Some(Shown::Frame(image()));
        assert_eq!(view(&facts(&stream)).image, frame(true));
    }

    #[test]
    fn another_size_shows_at_once_with_room_for_the_largest() {
        let stream = Stream::new(1, Instant::now());
        let size = |resizing| {
            let view = view(&Facts {
                resizing,
                ..facts(&stream)
            });
            (view.size, view.room)
        };
        assert_eq!(size(None), (96, None));
        assert_eq!(size(Some(Resizing::new(70))), (70, Some(128)));
    }

    #[test]
    fn the_texts_go_to_the_sides_that_are_known_whatever_else_there_is() {
        let mut stream = Stream::new(1, Instant::now());
        let sides = Sides {
            across: Across::Right,
            bubble: Upright::Below,
            line: Upright::Above,
        };
        let shown = |stream: &Stream, is_dragged| {
            view(&Facts {
                sides,
                is_dragged,
                ..facts(stream)
            })
            .sides
        };
        assert_eq!(shown(&stream, false), sides);
        assert_eq!(shown(&stream, true), sides);
        stream.end(Fault::Ended(None));
        assert_eq!(shown(&stream, false), sides);
        assert_eq!(
            serde_json::to_string(&shown(&stream, false)).unwrap(),
            r#"{"across":"right","bubble":"below","line":"above"}"#
        );
    }

    /// `ui/types.d.ts` mirrors this text by hand.
    #[test]
    fn the_page_gets_this_json() {
        let mut stream = Stream::new(3, Instant::now());
        let empty = view(&facts(&stream));
        assert_eq!(
            serde_json::to_string(&empty).unwrap(),
            concat!(
                r#"{"generation":3,"phase":"starting","reason":null,"image":null,"name":null,"level":null,"#,
                r#""news":null,"form":null,"ready":false,"inset":{"left":0,"top":0,"right":0},"evolved":null,"#,
                r#""look":0,"hidden":false,"state":null,"line":null,"#,
                r#""sides":{"across":"middle","bubble":"above","line":"below"},"canvas":null,"#,
                r#""dragging":false,"size":96,"room":null}"#
            )
        );

        stream.pictures.insert(7, image());
        stream.shown = Some(Shown::Picture(7));
        stream.name = Some(Some("Levey".into()));
        stream.level = Some(level(5));
        stream.state = Some(State {
            waiting: 1,
            finished: 2,
            working: 3,
            bottles: vec![Bottle {
                urgent: true,
                id: None,
                here: true,
                at: 1_000,
                lines: vec!["web — waiting".into()],
                notes: vec!["not yet".into()],
            }],
            incomplete: true,
            napping: false,
            notes: vec![],
        });
        let form = concat!(
            r#"{"v":1,"type":"form","key":"ascended","title":"Ascended","glow":2,"aura":1,"particles":0,"#,
            r##""rim":"#010203","halo":"#040506","colors":["#070809","#0a0b0c"],"##,
            r#""ready":[{"key":"ascended-2","title":"Ascended II","milestone":"Second Ascension"}],"#,
            r#""milestone":"First Ascension","burst":true}"#
        );
        assert!(stream.take(form.as_bytes()).view);
        stream.end(Fault::Version);
        let news = News {
            level: 5,
            milestone: None,
            unlocked: Some("medium size unlocked".into()),
        };
        let hint = "a \"hint\"".to_string();
        let full = view(&Facts {
            news: Some(&news),
            texts: Texts {
                hint: Some(&hint),
                ..Texts::default()
            },
            canvas: Some(Canvas {
                width: 320.0,
                height: 480.5,
                foot: (160.0, 352.0),
                pet: (120.0, 96.0),
            }),
            is_dragged: true,
            is_hidden: true,
            resizing: Some(Resizing::new(70)),
            ..facts(&stream)
        });
        assert_eq!(
            serde_json::to_string(&full).unwrap(),
            concat!(
                r#"{"generation":3,"phase":"stale","#,
                r#""reason":"this version of buddy does not fit the app. Update both","#,
                r#""image":{"kind":"picture","id":7},"name":"Levey","#,
                r#""level":{"level":5,"xp":510,"level_xp":500,"next_level_xp":600,"rose":true},"#,
                r#""news":"medium size unlocked","#,
                r#""form":{"glow":2,"aura":1,"particles":0,"rim":[1,2,3],"halo":[4,5,6],"#,
                r#""colors":[[7,8,9],[10,11,12]]},"ready":true,"#,
                r#""inset":{"left":0,"top":0,"right":0},"#,
                r#""evolved":{"number":1,"milestone":"First Ascension","burst":true},"#,
                r#""look":1,"hidden":true,"state":{"waiting":1,"finished":2,"working":3,"bottles":[{"urgent":true,"id":null,"#,
                r#""here":true,"at":1000,"lines":["web — waiting"]}],"incomplete":true,"napping":false},"#,
                r#""line":"a \"hint\"","sides":{"across":"middle","bubble":"above","line":"below"},"#,
                r#""canvas":{"width":320.0,"height":480.5,"foot":[160.0,352.0],"pet":[120.0,96.0]},"#,
                r#""dragging":true,"size":70,"room":128}"#
            )
        );

        assert_eq!(
            serde_json::to_string(&PictureView::of(&stream, 7)).unwrap(),
            r#"{"generation":3,"id":7,"width":2,"height":1,"pixels":"AAAAAAAAAAA="}"#
        );
        stream.shown = Some(Shown::Frame(image()));
        assert_eq!(
            serde_json::to_string(&view(&facts(&stream)).image).unwrap(),
            r#"{"kind":"frame","width":2,"height":1,"pixels":"AAAAAAAAAAA=","sharp":true}"#
        );
    }

    #[test]
    fn a_hidden_pet_tells_by_a_window_only_what_the_user_would_not_see() {
        let outcome = |lines: &[&str], note: Option<&str>, is_there| Outcome {
            lines: lines.iter().map(|line| (*line).into()).collect(),
            notes: vec!["only in the bubble".into()],
            note: note.map(Into::into),
            xp: 5,
            is_there,
        };
        let window = |text: &str| Telling::Window(text.into());
        let note = Some("The jump failed");
        for (told, expected) in [
            (outcome(&[], note, false), window("The jump failed")),
            // Of the text of a bottle, only the complete line.
            (
                outcome(&["claude · web", "web"], note, false),
                window("claude · web\nThe jump failed"),
            ),
            // The terminal is in front already.
            (outcome(&["web"], note, true), Telling::Nothing),
            // Without a note, the bottle and its XP are not told.
            (outcome(&["web"], None, false), Telling::Nothing),
            (outcome(&[], None, true), Telling::Nothing),
            // An empty note is still one.
            (outcome(&["web"], Some(""), false), window("web\n")),
        ] {
            assert_eq!(Telling::of(told.clone(), false), expected, "{told:?}");
            // A pet that shows tells everything itself, with all there is.
            assert_eq!(Telling::of(told.clone(), true), Telling::Bubble(told));
        }
    }
}
