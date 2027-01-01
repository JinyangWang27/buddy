//! What the menu holds that follows the state: the lines at its top, which only tell something, the actions, and the
//! submenus to choose from. All of it comes from the `Facts` alone, and is decided here. The app only puts it
//! into the menu, whatever it is. So a further line is one more entry in `LINES`, a further action one in `ACTIONS`, and a
//! further submenu one in `SUBMENUS`, with its own kind of `Choice` if it offers something new. The [sizes](crate::sizes)
//! stand further below, among the settings, and come from those alone. The items there that are always the same are the
//! `Fixed` ones. Above all of it is `begin` while an evolution is ready.

use crate::form::LATEST;
use crate::hide::{self, Hiding};
use crate::look::Look;
use crate::remind::{self, After, CAN_REMIND};
use crate::status::Status;
use crate::stream::{Level, State, Stream};

/// All that a line may tell about.
pub struct Facts<'a> {
    pub stream: &'a Stream,
    pub status: &'a Asked,
    /// While the pet is hidden for a while.
    pub hiding: Option<&'a Hiding>,
    /// Whether `buddy desktop` lets the pet show.
    pub is_on: bool,
    pub remind_after: After,
}

/// What `buddy status` has said.
#[derive(Debug, Default)]
pub enum Asked {
    #[default]
    NotYet,
    NoAnswer,
    Answer(Box<Status>),
}

impl From<Option<Status>> for Asked {
    fn from(answer: Option<Status>) -> Self {
        answer.map_or(Self::NoAnswer, |status| Self::Answer(status.into()))
    }
}

impl Asked {
    pub fn answer(&self) -> Option<&Status> {
        match self {
            Self::Answer(status) => Some(status),
            Self::NotYet | Self::NoAnswer => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    /// The next evolution, at the very top. `None` while there is none.
    pub begin: Option<Action>,
    pub lines: Vec<String>,
    /// Always as many, and in the same order.
    pub actions: Vec<Action>,
    /// Always as many, and in the same order.
    pub submenus: Vec<Submenu>,
    /// The mark at `Fixed::Effects`. `None` if nobody knows, and then there is nothing to change.
    pub effects: Option<bool>,
}

pub fn contents(facts: &Facts) -> Contents {
    Contents {
        begin: begin(facts),
        lines: LINES.iter().filter_map(|line| line(facts)).collect(),
        actions: ACTIONS.iter().map(|action| action(facts)).collect(),
        submenus: SUBMENUS.iter().map(|submenu| submenu(facts)).collect(),
        effects: facts.status.answer().and_then(|status| status.effects),
    }
}

/// An item that does something at once.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// Always the same one, but for `Contents::begin`.
    pub choice: Choice,
    pub text: String,
    /// Gray otherwise.
    pub is_enabled: bool,
}

/// Gray without entries.
#[derive(Clone, Debug, PartialEq)]
pub struct Submenu {
    /// Always the same one: in GTK, that of a submenu cannot be changed.
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Separator,
    /// Only tells something.
    Text(String),
    /// The same with a mark: what holds now, although it could not be chosen now.
    Held(String),
    Choice {
        choice: Choice,
        text: String,
        /// Whether it has a mark, in a submenu that marks what holds now.
        mark: Option<bool>,
    },
}

impl Entry {
    /// Whether one can become the other by another text or mark. Otherwise a click could mean something else than the
    /// user saw.
    pub fn is_same_item(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Separator, Self::Separator)
            | (Self::Text(_), Self::Text(_))
            | (Self::Held(_), Self::Held(_)) => true,
            (
                Self::Choice {
                    choice: a, mark: x, ..
                },
                Self::Choice {
                    choice: b, mark: y, ..
                },
            ) => a == b && x.is_some() == y.is_some(),
            _ => false,
        }
    }
}

/// An enum with a name for each variant, both written once. So a variant cannot be left out where names are read, which
/// would make an item that can be clicked and does nothing. Two with the same name do not build either.
macro_rules! named {
    ($(#[$about:meta])* $vis:vis enum $enum:ident { $($(#[$doc:meta])* $variant:ident = $name:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq)]
        $vis enum $enum {
            $($(#[$doc])* $variant,)*
        }

        impl $enum {
            fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            #[deny(unreachable_patterns)]
            fn named(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

/// What a click on an entry asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// The session with this event.
    Session(String),
    /// Every finished bottle.
    OpenFinished,
    /// The window for a note.
    Note,
    /// The evolution to the form with this key, if it still is the next one.
    Evolve(String),
    /// The evolution to the form with this key once more, only to look at.
    Again(String),
    Look(Look),
    /// The form with this key, or `LATEST`.
    Form(String),
    Size(crate::size::Size),
    /// Any size, with the mouse.
    Resize,
    /// Whether the pet takes each size as it is unlocked, the other way than now.
    Grow,
    /// For that many minutes.
    Hide(u64),
    /// The end of it.
    Show,
    /// After that many minutes, or never with 0.
    Remind(u64),
}

named! {
    /// What a `Choice` begins with in the ID of its item. A new `Choice` does not build without one, and a new one here not
    /// without a `Choice` that is read from it.
    enum Kind {
        Session = "session",
        OpenFinished = "open-finished",
        Note = "note",
        Evolve = "evolve",
        Again = "again",
        Pet = "pet",
        Species = "species",
        Form = "form",
        Size = "size",
        Resize = "resize",
        Grow = "grow",
        Hide = "hide",
        Show = "show",
        Remind = "remind",
    }
}

impl Choice {
    /// The ID of the item in the menu. A click brings back nothing else, also after the menu has changed.
    pub fn id(&self) -> String {
        let (kind, what) = match self {
            Self::Session(id) => (Kind::Session, id.clone()),
            Self::OpenFinished => (Kind::OpenFinished, String::new()),
            Self::Note => (Kind::Note, String::new()),
            Self::Evolve(key) => (Kind::Evolve, key.clone()),
            Self::Again(key) => (Kind::Again, key.clone()),
            Self::Look(Look::Pet { id }) => (Kind::Pet, id.clone()),
            Self::Look(Look::Species { species }) => (Kind::Species, species.clone()),
            Self::Form(key) => (Kind::Form, key.clone()),
            Self::Size(size) => (Kind::Size, size.title().into()),
            Self::Resize => (Kind::Resize, String::new()),
            Self::Grow => (Kind::Grow, String::new()),
            Self::Hide(minutes) => (Kind::Hide, minutes.to_string()),
            Self::Show => (Kind::Show, String::new()),
            Self::Remind(minutes) => (Kind::Remind, minutes.to_string()),
        };
        let id = format!("{}:{what}", kind.name());
        // Otherwise a click would ask for something else, as with the `Kind` of another one.
        debug_assert_eq!(Self::of(&id).as_ref(), Some(self), "{id}");
        id
    }

    /// `None` for an item that is no choice.
    pub fn of(id: &str) -> Option<Self> {
        let (kind, what) = id.split_once(':')?;
        let what = what.to_string();
        Some(match Kind::named(kind)? {
            Kind::Session => Self::Session(what),
            Kind::OpenFinished => Self::OpenFinished,
            Kind::Note => Self::Note,
            Kind::Evolve => Self::Evolve(what),
            Kind::Again => Self::Again(what),
            Kind::Pet => Self::Look(Look::Pet { id: what }),
            Kind::Species => Self::Look(Look::Species { species: what }),
            Kind::Form => Self::Form(what),
            Kind::Size => {
                let mut sizes = crate::size::Size::ALL.into_iter();
                Self::Size(sizes.find(|size| size.title() == what)?)
            }
            Kind::Resize => Self::Resize,
            Kind::Grow => Self::Grow,
            Kind::Hide => Self::Hide(what.parse().ok()?),
            Kind::Show => Self::Show,
            Kind::Remind => Self::Remind(what.parse().ok()?),
        })
    }
}

named! {
    /// An item that is always there, and what a click on it asks for. Its name is its ID in the menu. None has a colon,
    /// which every `Choice` has.
    pub enum Fixed {
        /// `buddy desktop on` or `off`, the other way than now.
        Switch = "switch",
        /// `buddy look --effects on` or `off`, the other way than now.
        Effects = "effects",
        /// Whether the app opens at login, the other way than now.
        Autostart = "autostart",
        /// Whether the key for the next session is on, the other way than now.
        Shortcut = "shortcut",
        /// To read `BUDDY_HOME` from the user's shell.
        ShellHome = "shell-home",
        /// To edit the file of the settings.
        Settings = "settings",
        /// To look for updates.
        Update = "update",
        /// To start `buddy frames` anew, with the settings read again.
        Restart = "restart",
        /// To end the app.
        Quit = "quit",
    }
}

impl Fixed {
    /// The ID of the item in the menu.
    pub fn id(self) -> &'static str {
        self.name()
    }
}

/// What a click in the menu asks for, whatever the item is.
#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    Fixed(Fixed),
    Choice(Choice),
}

impl Chosen {
    /// By the ID of the item. `None` for one that only tells something.
    pub fn of(id: &str) -> Option<Self> {
        Fixed::named(id)
            .map(Self::Fixed)
            .or_else(|| Choice::of(id).map(Self::Choice))
    }
}

/// `None` if there is nothing to tell. The menu then has no such line.
type Line = fn(&Facts) -> Option<String>;

/// From the top.
const LINES: &[Line] = &[name, level, counts, usage, drawn, why_not, data_directory];

/// From the top, below the lines.
const ACTIONS: &[fn(&Facts) -> Action] = &[open_finished, take_note];

/// From the top, below the actions.
const SUBMENUS: &[fn(&Facts) -> Submenu] = if CAN_REMIND {
    &[to_visit, looks, forms, again, hide, remind]
} else {
    &[to_visit, looks, forms, again, hide]
};

/// Most sessions in the menu.
const MOST_SESSIONS: usize = 5;

/// The name of the Buddy, also before the stream has sent it.
pub fn known_name(facts: &Facts) -> Option<String> {
    let of_status = || facts.status.answer()?.name.clone();
    facts.stream.name().or_else(of_status)
}

/// What becomes of the item at the very top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Turn {
    /// It stands for the same evolution, or there is none as before. Only its text and whether it is gray may differ.
    Keep,
    /// It goes, and one for what is wanted comes, if anything is.
    Replace,
    /// The menu is open, so it stays as it is until that closes.
    Wait,
}

/// An item stands for one evolution for good, so that a click never asks for another one than it named.
pub fn turn(shown: Option<&Choice>, wanted: Option<&Action>, may_change: bool) -> Turn {
    if shown == wanted.map(|wanted| &wanted.choice) {
        Turn::Keep
    } else if may_change {
        Turn::Replace
    } else {
        Turn::Wait
    }
}

/// Whether the user would see the moment of an evolution: the pet shows, and a stream runs that would tell of it.
fn can_show_moment(facts: &Facts) -> bool {
    live(facts).is_some() && facts.hiding.is_none() && facts.is_on
}

/// Gray while nobody would see the moment.
fn begin(facts: &Facts) -> Option<Action> {
    let next = facts.stream.form()?.ready.first()?;
    Some(Action {
        choice: Choice::Evolve(next.key.clone()),
        text: format!("Begin {}", next.milestone),
        is_enabled: can_show_moment(facts),
    })
}

fn name(facts: &Facts) -> Option<String> {
    known_name(facts).or_else(|| Some("Buddy".into()))
}

fn level(facts: &Facts) -> Option<String> {
    let level = facts.stream.level.as_ref();
    Some(level.map_or_else(|| "Level: not known yet".into(), Level::text))
}

/// What a stream that ended has said about the sessions counts no more.
fn live<'a>(facts: &'a Facts) -> Option<&'a Stream> {
    Some(facts.stream).filter(|stream| stream.is_live())
}

fn counts(facts: &Facts) -> Option<String> {
    let state = live(facts).and_then(|stream| stream.state.as_ref());
    Some(state.map_or_else(|| "Sessions: not known now".into(), State::counts))
}

/// How much of its limits Claude Code has used, with the age of that. Most users never set it up, so nothing tells that it
/// is missing.
fn usage(facts: &Facts) -> Option<String> {
    facts.status.answer()?.usage.clone()
}

fn drawn(facts: &Facts) -> Option<String> {
    Some(match facts.status {
        Asked::NotYet => "Starting…".into(),
        Asked::NoAnswer => "buddy status gave no answer".into(),
        Asked::Answer(status) => status.drawn_text(),
    })
}

/// With several pets of the user's own and none chosen, `buddy status` tells how to choose.
fn why_not(facts: &Facts) -> Option<String> {
    facts.status.answer()?.why_not.clone()
}

fn data_directory(facts: &Facts) -> Option<String> {
    let status = facts.status.answer();
    Some(match status.map(|status| &status.data_directory) {
        Some(Some(directory)) => format!("Data directory: {}", directory.display()),
        Some(None) => "Data directory: update buddy to see it".into(),
        None => "Data directory: not known yet".into(),
    })
}

/// Opens every finished bottle. How many there are is also known from an older `buddy`, which cannot do it. The pet then
/// says so.
fn open_finished(facts: &Facts) -> Action {
    let state = live(facts).and_then(|stream| stream.state.as_ref());
    let count = state.map_or(0, |state| state.finished);
    Action {
        choice: Choice::OpenFinished,
        text: match count {
            0 | 1 => "Open all finished".into(),
            _ => format!("Open all {count} finished"),
        },
        is_enabled: count > 0,
    }
}

/// Always there, also while the pet is hidden and no stream runs. Only `buddy note` can tell whether this `buddy` has it.
fn take_note(_facts: &Facts) -> Action {
    Action {
        choice: Choice::Note,
        text: "Take a note…".into(),
        is_enabled: true,
    }
}

/// The sessions that wait and those that have finished. None from an older `buddy`, which only counts them.
fn to_visit(facts: &Facts) -> Submenu {
    let mut entries = Vec::new();
    if let Some(list) = live(facts).and_then(|stream| stream.sessions.as_ref()) {
        let shown = list.sessions.iter().take(MOST_SESSIONS);
        entries.extend(shown.map(|session| {
            let text = session.line.clone();
            match &session.id {
                Some(id) => Entry::Choice {
                    choice: Choice::Session(id.clone()),
                    text,
                    mark: None,
                },
                None => Entry::Text(text),
            }
        }));
        let rest = list.rest + (list.sessions.len() - entries.len()) as u64;
        if rest > 0 {
            entries.push(Entry::Text(format!("+{rest} more")));
        }
    }
    Submenu {
        title: "Go to session",
        entries,
    }
}

/// The species and then the user's own pets, with a mark at what is drawn. None from an older `buddy`, which does not say
/// what there is.
fn looks(facts: &Facts) -> Submenu {
    let mut entries = Vec::new();
    if let Some(looks) = facts.status.answer().and_then(|s| s.looks.as_ref()) {
        for look in looks.all() {
            let is_pet = matches!(look, Look::Pet { .. });
            let follows_species = matches!(
                entries.last(),
                Some(Entry::Choice {
                    choice: Choice::Look(Look::Species { .. }),
                    ..
                })
            );
            if is_pet && follows_species {
                entries.push(Entry::Separator);
            }
            entries.push(Entry::Choice {
                text: look.title(),
                mark: Some(look == looks.drawn),
                choice: Choice::Look(look),
            });
        }
    }
    Submenu {
        title: "Change pet",
        entries,
    }
}

/// The form that the Buddy has, and then every form there is, with a mark at what was chosen. One that cannot be chosen
/// is gray and says why. None from an older `buddy`, which lets nobody choose.
fn forms(facts: &Facts) -> Submenu {
    let mut entries = Vec::new();
    if let Some(forms) = facts.status.answer().and_then(|s| s.forms.as_ref()) {
        entries.push(Entry::Choice {
            choice: Choice::Form(LATEST.into()),
            text: "Latest".into(),
            mark: Some(forms.chosen.is_none()),
        });
        entries.push(Entry::Separator);
        entries.extend(forms.all.iter().map(|form| {
            let is_it = forms.chosen.as_ref() == Some(&form.key);
            let text = match form.title.clone() {
                title if !form.reached => format!("{title} (from level {})", form.level),
                title if forms.is_ready(form) => format!("{title} (ready)"),
                title => title,
            };
            match form.reached && form.evolved {
                true => Entry::Choice {
                    choice: Choice::Form(form.key.clone()),
                    text,
                    mark: Some(is_it),
                },
                false if is_it => Entry::Held(text),
                false => Entry::Text(text),
            }
        }));
    }
    Submenu {
        title: "Form",
        entries,
    }
}

/// The evolutions that the Buddy has had, the highest first, to play one once more. None while nobody would see it, and
/// from an older `buddy`, which cannot do it.
fn again(facts: &Facts) -> Submenu {
    let status = facts.status.answer().filter(|_| can_show_moment(facts));
    let forms = status.and_then(|status| status.forms.as_ref());
    let entries = forms.into_iter().flat_map(|forms| forms.had());
    let entries = entries.map(|(key, milestone)| Entry::Choice {
        choice: Choice::Again(key.into()),
        text: milestone.into(),
        mark: None,
    });
    Submenu {
        title: "Play again",
        entries: entries.collect(),
    }
}

/// How long to hide the pet, with a mark at the time that runs, and the way back before it is over.
fn hide(facts: &Facts) -> Submenu {
    let mut entries = Vec::new();
    if facts.hiding.is_some() {
        entries.push(Entry::Choice {
            choice: Choice::Show,
            text: "Show now".into(),
            mark: None,
        });
        entries.push(Entry::Separator);
    }
    entries.extend(hide::TIMES.map(|(minutes, text)| Entry::Choice {
        choice: Choice::Hide(minutes),
        text: text.into(),
        mark: facts.hiding.map(|hiding| hiding.minutes == minutes),
    }));
    Submenu {
        title: "Hide",
        entries,
    }
}

/// How long a session waits before a notification, with a mark at what holds. None has it if the settings name another
/// time.
fn remind(facts: &Facts) -> Submenu {
    let entries = remind::TIMES.map(|(minutes, text)| Entry::Choice {
        choice: Choice::Remind(minutes),
        text: text.into(),
        mark: Some(facts.remind_after == After(minutes)),
    });
    Submenu {
        title: "Remind me",
        entries: entries.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Instant, SystemTime};

    use super::*;
    use crate::status;
    use crate::stream::{Fault, form_line};

    fn told(stream: &Stream, status: &Asked) -> Vec<String> {
        contents(&Facts {
            stream,
            status,
            hiding: None,
            is_on: true,
            remind_after: After::default(),
        })
        .lines
    }

    fn submenus(stream: &Stream, status: &Asked) -> Vec<Submenu> {
        contents(&Facts {
            stream,
            status,
            hiding: None,
            is_on: true,
            remind_after: After::default(),
        })
        .submenus
    }

    const FRAME: &str = r#"{"v":1,"type":"frame","width":1,"height":1,"pixels":"AAAAAA=="}"#;
    const STATE: &str = r#"{"v":1,"type":"state","waiting":1,"working":0,"bottles":[]}"#;

    #[test]
    fn the_lines_follow_the_stream_and_the_status() {
        let mut stream = Stream::new(1, Instant::now());
        assert_eq!(
            told(&stream, &Asked::NotYet),
            [
                "Buddy",
                "Level: not known yet",
                "Sessions: not known now",
                "Starting…",
                "Data directory: not known yet",
            ]
        );
        let answer = r#"{"v":1,"buddy":{"name":"Levey","species":"sprout"},"own_pet":{"drawn":null,"why_not":"choose one"},"usage":"Claude usage: week 41% · 3h ago","data_directory":"/data"}"#;
        let status = Asked::Answer(status::parse(answer.as_bytes()).unwrap().into());
        assert_eq!(told(&stream, &status)[0], "Levey");
        for line in [
            FRAME,
            r#"{"v":1,"type":"buddy","name":"Momo"}"#,
            r#"{"v":1,"type":"level","level":1,"xp":15,"level_xp":0,"next_level_xp":100,"rose":false}"#,
            STATE,
        ] {
            stream.take(line.as_bytes());
        }
        let level = "Lv 1 ▰▱▱▱▱▱▱▱ · 15 XP, 85 more for level 2";
        assert_eq!(
            told(&stream, &status),
            [
                "Momo",
                level,
                "1 waiting",
                "Claude usage: week 41% · 3h ago",
                "Drawn as the sprout",
                "choose one",
                "Data directory: /data",
            ]
        );
        // What the stream said about the level holds until the next one starts, but who waits does not.
        stream.end(Fault::Ended(None));
        let lines = told(&stream, &Asked::NoAnswer);
        assert_eq!(lines[1..3], [level, "Sessions: not known now"]);
        assert_eq!(lines[3], "buddy status gave no answer");
    }

    #[test]
    fn all_finished_bottles_can_be_opened_while_there_are_any() {
        let action = |stream: &Stream| {
            let facts = Facts {
                stream,
                status: &Asked::NotYet,
                hiding: None,
                is_on: true,
                remind_after: After::default(),
            };
            let [action, note] = contents(&facts).actions.try_into().unwrap();
            // Whatever else there is.
            assert_eq!((note.choice, note.is_enabled), (Choice::Note, true));
            assert_eq!(action.choice, Choice::OpenFinished);
            (action.text, action.is_enabled)
        };
        let mut stream = Stream::new(1, Instant::now());
        assert_eq!(action(&stream), ("Open all finished".into(), false));
        stream.take(FRAME.as_bytes());
        for (finished, text) in [
            (0, "Open all finished"),
            (1, "Open all finished"),
            (7, "Open all 7 finished"),
        ] {
            let state = STATE.replace(
                "\"working\"",
                &format!("\"finished\":{finished},\"working\""),
            );
            stream.take(state.as_bytes());
            // One that waits is none of them.
            assert_eq!(action(&stream), (text.into(), finished > 0));
        }
        stream.end(Fault::Ended(None));
        assert_eq!(action(&stream), ("Open all finished".into(), false));
    }

    #[test]
    fn the_next_evolution_can_begin_only_while_it_is_ready_and_the_pet_shows() {
        let begin = |stream: &Stream, hiding: Option<&Hiding>, is_on| {
            let facts = Facts {
                stream,
                status: &Asked::NotYet,
                hiding,
                is_on,
                remind_after: After::default(),
            };
            contents(&facts).begin
        };
        // Names that no form has, so that nothing can come from a list.
        let form = |key: &str, ready: &[(&str, &str)]| {
            let entry = |(key, name): &(&str, &str)| {
                format!(r#"{{"key":"{key}","title":"","milestone":"{name}"}}"#)
            };
            let ready: Vec<_> = ready.iter().map(entry).collect();
            let ready = match ready.as_slice() {
                [] => String::new(),
                ready => format!(r#","ready":[{}]"#, ready.join(",")),
            };
            form_line(key, &ready)
        };
        let item = |key: &str, text: &str, is_enabled| {
            Some(Action {
                choice: Choice::Evolve(key.into()),
                text: text.into(),
                is_enabled,
            })
        };
        let mut stream = Stream::new(1, Instant::now());
        stream.take(FRAME.as_bytes());
        stream.take(STATE.as_bytes());
        // An older `buddy` sends no form, or none that says what is ready.
        assert_eq!(begin(&stream, None, true), None);
        stream.take(form("egg", &[]).as_bytes());
        assert_eq!(begin(&stream, None, true), None);

        stream.take(form("egg", &[("moth", "First Flight"), ("owl", "Nightfall")]).as_bytes());
        let first = |is_enabled| item("moth", "Begin First Flight", is_enabled);
        assert_eq!(begin(&stream, None, true), first(true));
        // Hidden for a while, or off.
        let hiding = Hiding::new(30, (Instant::now(), SystemTime::now()));
        assert_eq!(begin(&stream, Some(&hiding), true), first(false));
        assert_eq!(begin(&stream, None, false), first(false));
        // One step on, the next one. After the last, none.
        stream.take(form("moth", &[("owl", "Nightfall")]).as_bytes());
        let second = |is_enabled| item("owl", "Begin Nightfall", is_enabled);
        assert_eq!(begin(&stream, None, true), second(true));
        // The pet is gray, and so is the item.
        let mut ended = stream.next(2, Instant::now());
        ended.end(Fault::Ended(None));
        assert_eq!(begin(&ended, None, true), second(false));
        stream.take(form("owl", &[]).as_bytes());
        assert_eq!(begin(&stream, None, true), None);
    }

    #[test]
    fn the_item_at_the_top_never_becomes_another_evolution_nor_moves_in_an_open_menu() {
        let action = |key: &str, is_enabled| Action {
            choice: Choice::Evolve(key.into()),
            text: format!("Begin {key}"),
            is_enabled,
        };
        let moth = action("moth", true);
        let shown = Some(&moth.choice);
        for may_change in [true, false] {
            // Gray or not, it is the same one.
            assert_eq!(turn(shown, Some(&moth), may_change), Turn::Keep);
            let gray = action("moth", false);
            assert_eq!(turn(shown, Some(&gray), may_change), Turn::Keep);
            assert_eq!(turn(None, None, may_change), Turn::Keep);
            // The next one, the end of them and the first.
            let owl = action("owl", true);
            for (shown, wanted) in [(shown, Some(&owl)), (shown, None), (None, Some(&owl))] {
                let expected = if may_change {
                    Turn::Replace
                } else {
                    Turn::Wait
                };
                assert_eq!(turn(shown, wanted, may_change), expected);
            }
        }
    }

    #[test]
    fn the_first_five_sessions_can_be_chosen() {
        let mut stream = Stream::new(1, Instant::now());
        stream.take(FRAME.as_bytes());
        stream.take(STATE.as_bytes());
        // An older `buddy` only counts them.
        assert!(submenus(&stream, &Asked::NotYet)[0].entries.is_empty());

        let one = |n: usize| format!(r#"{{"id":"e{n}","line":"session {n}"}}"#);
        let list = |all: Vec<String>, rest: usize| {
            let all = all.join(",");
            format!(r#"{{"v":1,"type":"sessions","sessions":[{all}],"rest":{rest}}}"#)
        };
        stream.take(list((1..=7).map(one).collect(), 3).as_bytes());
        let entries = submenus(&stream, &Asked::NotYet)[0].entries.clone();
        assert_eq!(entries.len(), 6);
        let second = Entry::Choice {
            choice: Choice::Session("e2".into()),
            text: "session 2".into(),
            mark: None,
        };
        assert_eq!(entries[1], second);
        assert_eq!(entries[5], Entry::Text("+5 more".into()));
        // Without an ID, it can only be read.
        stream.take(list(vec![r#"{"line":"far"}"#.into()], 0).as_bytes());
        let entries = submenus(&stream, &Asked::NotYet)[0].entries.clone();
        assert_eq!(entries, [Entry::Text("far".into())]);

        stream.end(Fault::Ended(None));
        assert!(submenus(&stream, &Asked::NotYet)[0].entries.is_empty());
    }

    #[test]
    fn the_looks_have_a_mark_at_what_is_drawn_and_a_line_before_the_users_own() {
        let stream = Stream::new(1, Instant::now());
        let answer = |looks: &str| {
            let answer = format!(r#"{{"v":1,"buddy":null{looks}}}"#);
            Asked::Answer(status::parse(answer.as_bytes()).unwrap().into())
        };
        let looks = answer(
            r#","looks":{"drawn":{"kind":"pet","id":"dragon"},"species":["sprout","dragon"],"pets":["dragon"]}"#,
        );
        let entries = submenus(&stream, &looks)[1].entries.clone();
        let told: Vec<_> = entries
            .iter()
            .map(|entry| match entry {
                Entry::Choice { text, mark, .. } => (text.as_str(), *mark),
                Entry::Text(text) | Entry::Held(text) => (text.as_str(), None),
                Entry::Separator => ("-", None),
            })
            .collect();
        let expected = [
            ("Sprout", Some(false)),
            ("Dragon", Some(false)),
            ("-", None),
            ("dragon", Some(true)),
        ];
        assert_eq!(told, expected);
        assert!(submenus(&stream, &answer(""))[1].entries.is_empty());
    }

    #[test]
    fn the_forms_that_the_buddy_has_evolved_to_can_be_chosen_and_the_others_say_why_not() {
        let stream = Stream::new(1, Instant::now());
        let entries = |forms: &str| {
            let answer = format!(r#"{{"v":1,"buddy":null,"forms":{forms}}}"#);
            let status = Asked::Answer(status::parse(answer.as_bytes()).unwrap().into());
            let submenu = submenus(&stream, &status)[2].clone();
            assert_eq!(submenu.title, "Form");
            submenu.entries
        };
        // Names that no form has, so that nothing can come from a list.
        let form = |key: &str, level: u64, reached: bool, evolved: bool| {
            format!(
                r#"{{"key":"{key}","title":"The {key}","level":{level},"reached":{reached},"evolved":{evolved}}}"#
            )
        };
        let all = [
            form("egg", 1, true, true),
            form("moth", 7, true, true),
            form("owl", 13, true, false),
            form("fox", 21, false, false),
            form("elk", 34, false, true),
            form("a\\nb", 1, true, true),
        ];
        let all = all.join(",");
        let forms = |chosen: &str| {
            format!(
                r#"{{"all":[{all}],"ready":[{{"key":"owl"}}],"chosen":{chosen},"effects":true}}"#
            )
        };
        let choice = |key: &str, text: &str, is_it| Entry::Choice {
            choice: Choice::Form(key.into()),
            text: text.into(),
            mark: Some(is_it),
        };
        let gray = |text: &str| Entry::Text(text.into());
        let expected = |marked: &str| {
            vec![
                choice("latest", "Latest", marked == "latest"),
                Entry::Separator,
                choice("egg", "The egg", marked == "egg"),
                choice("moth", "The moth", marked == "moth"),
                gray("The owl (ready)"),
                gray("The fox (from level 21)"),
                gray("The elk (from level 34)"),
            ]
        };
        assert_eq!(entries(&forms("null")), expected("latest"));
        assert_eq!(entries(&forms(r#""moth""#)), expected("moth"));
        // It was chosen before the level fell, and has the mark although a click could not bring it.
        let mut fallen = expected("elk");
        fallen[6] = Entry::Held("The elk (from level 34)".into());
        assert_eq!(entries(&forms(r#""elk""#)), fallen);
        // Without a Buddy, a level is there and nothing is ready.
        let nobody = forms("null").replace(r#"{"key":"owl"}"#, "");
        assert_eq!(entries(&nobody)[4], gray("The owl"));
        // An older `buddy` lets nobody choose.
        let older = forms("null").replace(r#""chosen":null,"#, "");
        assert_eq!(entries(&older), []);
        assert_eq!(entries("[]"), []);
        assert!(submenus(&stream, &Asked::NoAnswer)[2].entries.is_empty());
    }

    #[test]
    fn the_evolutions_that_the_buddy_has_had_can_be_played_again_while_somebody_would_see_it() {
        let mut stream = Stream::new(1, Instant::now());
        stream.take(FRAME.as_bytes());
        stream.take(STATE.as_bytes());
        // Names that no evolution has, so that nothing can come from a list.
        let form = |key: &str, milestone: &str, reached: bool, evolved: bool| {
            format!(
                r#"{{"key":"{key}","title":"The {key}","milestone":{milestone},"level":1,"reached":{reached},"evolved":{evolved}}}"#
            )
        };
        let all = [
            form("egg", "null", true, true),
            form("moth", r#""Wings""#, true, true),
            form("crow", r#""Tom & Jerry""#, true, true),
            form("bat", r#""a\nb""#, true, true),
            // Only ready, and one whose level is gone.
            form("owl", r#""Night""#, true, false),
            form("elk", r#""Antlers""#, false, true),
        ];
        let forms = |all: &str| {
            let answer = format!(
                r#"{{"v":1,"buddy":null,"forms":{{"all":[{all}],"ready":[],"chosen":"egg"}}}}"#
            );
            Asked::Answer(status::parse(answer.as_bytes()).unwrap().into())
        };
        let entries = |stream: &Stream, status: &Asked, hiding: Option<&Hiding>, is_on| {
            let facts = Facts {
                stream,
                status,
                hiding,
                is_on,
                remind_after: After::default(),
            };
            let submenu = contents(&facts).submenus[3].clone();
            assert_eq!(submenu.title, "Play again");
            submenu.entries
        };
        let status = forms(&all.join(","));
        let choice = |key: &str, text: &str| Entry::Choice {
            choice: Choice::Again(key.into()),
            text: text.into(),
            mark: None,
        };
        let expected = [choice("crow", "Tom & Jerry"), choice("moth", "Wings")];
        assert_eq!(entries(&stream, &status, None, true), expected);
        // Gray without any, and with an older `buddy`, whose other submenus stay.
        assert_eq!(entries(&stream, &forms(&all[0]), None, true), []);
        let older = forms(&all[1].replace(r#""milestone":"Wings","#, ""));
        assert_eq!(entries(&stream, &older, None, true), []);
        assert!(!submenus(&stream, &older)[2].entries.is_empty());
        assert_eq!(entries(&stream, &Asked::NotYet, None, true), []);
        // Nobody would see it.
        let hiding = Hiding::new(60, (Instant::now(), SystemTime::now()));
        assert_eq!(entries(&stream, &status, Some(&hiding), true), []);
        assert_eq!(entries(&stream, &status, None, false), []);
        stream.end(Fault::Ended(None));
        assert_eq!(entries(&stream, &status, None, true), []);
    }

    #[test]
    fn the_effects_have_a_mark_by_the_switch_of_the_cli_and_none_without_one() {
        let stream = Stream::new(1, Instant::now());
        let effects = |status: &Asked| {
            contents(&Facts {
                stream: &stream,
                status,
                hiding: None,
                is_on: true,
                remind_after: After::default(),
            })
            .effects
        };
        let answer = |more: &str| {
            let answer = format!(r#"{{"v":1,"buddy":null{more}}}"#);
            Asked::Answer(status::parse(answer.as_bytes()).unwrap().into())
        };
        for on in [true, false] {
            let forms = format!(r#","forms":{{"effects":{on}}}"#);
            assert_eq!(effects(&answer(&forms)), Some(on));
        }
        assert_eq!(effects(&answer("")), None);
        assert_eq!(effects(&Asked::NotYet), None);
        assert_eq!(effects(&Asked::NoAnswer), None);
    }

    #[test]
    fn a_hidden_pet_can_be_shown_and_the_time_that_runs_has_a_mark() {
        let stream = Stream::new(1, Instant::now());
        let entries = |hiding: Option<&Hiding>| {
            let facts = Facts {
                stream: &stream,
                status: &Asked::NotYet,
                hiding,
                is_on: true,
                remind_after: After::default(),
            };
            contents(&facts).submenus[4].entries.clone()
        };
        let time = |minutes, text: &str, mark| Entry::Choice {
            choice: Choice::Hide(minutes),
            text: text.into(),
            mark,
        };
        assert_eq!(
            entries(None),
            [
                time(30, "For 30 minutes", None),
                time(60, "For 1 hour", None),
                time(120, "For 2 hours", None),
            ]
        );
        let hiding = Hiding::new(60, (Instant::now(), SystemTime::now()));
        assert_eq!(
            entries(Some(&hiding)),
            [
                Entry::Choice {
                    choice: Choice::Show,
                    text: "Show now".into(),
                    mark: None,
                },
                Entry::Separator,
                time(30, "For 30 minutes", Some(false)),
                time(60, "For 1 hour", Some(true)),
                time(120, "For 2 hours", Some(false)),
            ]
        );
    }

    #[test]
    fn the_time_before_a_reminder_has_a_mark() {
        let stream = Stream::new(1, Instant::now());
        let marked = |after: u64| {
            let facts = Facts {
                stream: &stream,
                status: &Asked::NotYet,
                hiding: None,
                is_on: true,
                remind_after: After(after),
            };
            let entries = remind(&facts).entries;
            let marked = entries.into_iter().filter_map(|entry| match entry {
                Entry::Choice {
                    choice,
                    mark: Some(true),
                    ..
                } => Some(choice),
                _ => None,
            });
            marked.collect::<Vec<_>>()
        };
        assert_eq!(marked(0), [Choice::Remind(0)]);
        assert_eq!(marked(5), [Choice::Remind(5)]);
        assert_eq!(marked(7), []);
    }

    #[test]
    fn an_item_gives_back_what_was_chosen_and_only_becomes_the_same_choice() {
        let choices = [
            Choice::Session("e1".into()),
            Choice::OpenFinished,
            Choice::Evolve("ascended-2".into()),
            Choice::Again("ascended-2".into()),
            Choice::Look(Look::Pet {
                id: "dragon".into(),
            }),
            Choice::Look(Look::Species {
                species: "dragon".into(),
            }),
            Choice::Form("ascended-2".into()),
            Choice::Size(crate::size::Size::Medium),
            Choice::Resize,
            Choice::Grow,
            Choice::Hide(30),
            Choice::Show,
            Choice::Remind(0),
        ];
        for choice in &choices {
            assert_eq!(Choice::of(&choice.id()).as_ref(), Some(choice));
        }
        for other in ["quit", "size:huge", "later:x", "hide:long"] {
            assert_eq!(Choice::of(other), None);
        }
        let entry = |choice: &Choice, text: &str| Entry::Choice {
            choice: choice.clone(),
            text: text.into(),
            mark: None,
        };
        let now = entry(&choices[0], "web — waiting · 1m ago");
        assert!(now.is_same_item(&entry(&choices[0], "web — waiting · 2m ago")));
        assert!(!now.is_same_item(&entry(&choices[1], "web — waiting · 1m ago")));
        assert!(!now.is_same_item(&Entry::Text("web — waiting · 1m ago".into())));
        let held = Entry::Held("Ascended".into());
        assert!(held.is_same_item(&Entry::Held("Awakened".into())));
        assert!(!held.is_same_item(&Entry::Text("Ascended".into())));
    }
    #[test]
    fn each_id_asks_for_one_thing() {
        // Written out, because the app does what these say.
        for (id, fixed) in [
            ("switch", Fixed::Switch),
            ("effects", Fixed::Effects),
            ("autostart", Fixed::Autostart),
            ("shortcut", Fixed::Shortcut),
            ("shell-home", Fixed::ShellHome),
            ("settings", Fixed::Settings),
            ("update", Fixed::Update),
            ("restart", Fixed::Restart),
            ("quit", Fixed::Quit),
        ] {
            assert_eq!(fixed.id(), id);
            assert_eq!(Chosen::of(id), Some(Chosen::Fixed(fixed)));
            // With a colon it would be a choice, and there is none of that name.
            assert_eq!(Chosen::of(&format!("{id}:")), None);
        }
        for (id, choice) in [
            ("session:e1", Choice::Session("e1".into())),
            // Whatever the ID of a session holds, it stays one.
            ("session:quit", Choice::Session("quit".into())),
            ("session:hide:30", Choice::Session("hide:30".into())),
            ("open-finished:", Choice::OpenFinished),
            ("evolve:ascended-2", Choice::Evolve("ascended-2".into())),
            ("again:ascended-2", Choice::Again("ascended-2".into())),
            ("pet:quit", Choice::Look(Look::Pet { id: "quit".into() })),
            (
                "species:dragon",
                Choice::Look(Look::Species {
                    species: "dragon".into(),
                }),
            ),
            ("form:latest", Choice::Form("latest".into())),
            ("form:ascended-2", Choice::Form("ascended-2".into())),
            ("size:Small", Choice::Size(crate::size::Size::Small)),
            ("size:Medium", Choice::Size(crate::size::Size::Medium)),
            ("size:Large", Choice::Size(crate::size::Size::Large)),
            ("resize:", Choice::Resize),
            ("grow:", Choice::Grow),
            ("hide:30", Choice::Hide(30)),
            ("show:", Choice::Show),
            ("remind:0", Choice::Remind(0)),
        ] {
            assert_eq!(choice.id(), id);
            assert_eq!(Chosen::of(id), Some(Chosen::Choice(choice)));
        }
        for unknown in ["", "Quit", "quit ", "open-finished", "resize", "later:x"] {
            assert_eq!(Chosen::of(unknown), None);
        }
    }
}
