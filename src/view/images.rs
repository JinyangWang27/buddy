//! Images over a view of characters, where the terminal can show them.
//!
//! What a terminal has to be told is behind `Protocol`, one file for each way of showing images. Here is what they
//! share: ask first, send each picture once, and then only say where it stands.

pub mod kitty;

use std::collections::BTreeSet;
use std::env;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;

use crate::appearance::sprite::Picture;

/// The longest answer to a question that is waited for. Longer ones are keys again.
const LONGEST: usize = 256;

/// One way to show images. It only makes the text to write, so that everything about a frame can be written at once.
pub trait Protocol {
    /// Asks the terminal whether it can show images. It answers as if somebody typed, or not at all.
    fn question(&self) -> String;
    /// What an answer says about images, or `None` if it answers something else. An error counts as a no.
    fn is_ready(&self, answer: &str) -> Option<bool>;
    /// Gives a picture a name. Nothing is shown yet.
    fn send(&self, name: u8, picture: &Picture) -> String;
    /// Shows a part of a picture. It replaces what the same picture had at this place before.
    fn place(&self, name: u8, place: u16, part: &Part) -> String;
    /// Takes that away and keeps the picture.
    fn remove(&self, name: u8, place: u16) -> String;
    /// Takes away the picture and all of its parts.
    fn forget(&self, name: u8) -> String;
}

/// A rectangle of a picture, and the cells it fills.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub cells: Rect,
    /// The left and upper edge, the width and the height.
    pub pixels: [usize; 4],
}

/// A picture that a frame shows.
pub struct Exhibit<'a> {
    /// The same name means the same picture, until `clear`.
    pub name: u8,
    /// Called once for each name.
    pub picture: &'a dyn Fn() -> Picture,
    pub parts: Vec<Part>,
}

/// The parts of a picture that has this size and fills `cells`, without those that are `hidden`. Neighbors that
/// end at the same pixel leave no gap.
pub fn parts(cells: Rect, size: (usize, usize), hidden: impl Fn(u16, u16) -> bool) -> Vec<Part> {
    let mut runs: Vec<Rect> = Vec::new();
    for y in cells.top()..cells.bottom() {
        let mut row: Vec<Rect> = Vec::new();
        for x in (cells.left()..cells.right()).filter(|&x| !hidden(x, y)) {
            match row.last_mut() {
                Some(run) if run.right() == x => run.width += 1,
                _ => row.push(Rect::new(x, y, 1, 1)),
            }
        }
        for run in row {
            let above = |other: &&mut Rect| {
                (other.x, other.width, other.bottom()) == (run.x, run.width, run.y)
            };
            match runs.iter_mut().find(above) {
                Some(above) => above.height += 1,
                None => runs.push(run),
            }
        }
    }
    let part = |run: Rect| {
        let across = |x| usize::from(x - cells.x) * size.0 / usize::from(cells.width);
        let down = |y| usize::from(y - cells.y) * size.1 / usize::from(cells.height);
        let (left, top) = (across(run.left()), down(run.top()));
        let (width, height) = (across(run.right()) - left, down(run.bottom()) - top);
        // An empty part would mean the whole picture.
        (width > 0 && height > 0).then_some(Part {
            cells: run,
            pixels: [left, top, width, height],
        })
    };
    runs.into_iter().filter_map(part).collect()
}

/// What the terminal said so far.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// Nothing. Most that cannot show images stay silent.
    Asked,
    Ready,
    Off,
}

/// The images of one view.
pub struct Images {
    protocol: Box<dyn Protocol>,
    state: State,
    /// An answer that is not complete yet.
    answer: Option<String>,
    sent: BTreeSet<u8>,
    /// The name, the place and the part of each that is shown.
    shown: Vec<(u8, u16, Part)>,
}

/// What a key was.
#[derive(Debug, PartialEq)]
pub enum Heard {
    /// The user pressed it.
    Key,
    /// A piece of an answer. The rest follows at once.
    Piece,
    /// The end of one.
    End,
}

impl Images {
    /// Returns the question to write, too.
    pub fn ask(protocol: impl Protocol + 'static) -> (Self, String) {
        let question = protocol.question();
        let images = Self {
            protocol: Box::new(protocol),
            state: State::Asked,
            answer: None,
            sent: BTreeSet::new(),
            shown: Vec::new(),
        };
        (images, question)
    }

    /// Whether there is no answer yet.
    pub fn is_waiting(&self) -> bool {
        self.state == State::Asked
    }

    pub fn is_ready(&self) -> bool {
        self.state == State::Ready
    }

    /// Tells what the terminal answers from what the user types. An answer starts like Alt with `_`, goes on with
    /// plain characters and ends like Alt with `\`. It may come as late as it likes.
    pub fn hear(&mut self, key: KeyEvent) -> Heard {
        let has_alt = key.modifiers.contains(KeyModifiers::ALT);
        // Also after a start that somebody typed.
        if key.code == KeyCode::Char('_') && has_alt {
            self.answer = Some(String::new());
            return Heard::Piece;
        }
        let Some(answer) = &mut self.answer else {
            return Heard::Key;
        };
        match key.code {
            KeyCode::Char('\\') => {
                let said = self.protocol.is_ready(answer);
                self.answer = None;
                // Once something went wrong, an earlier yes that arrives late changes nothing.
                self.state = match said {
                    Some(true) if self.state == State::Asked => State::Ready,
                    Some(false) => State::Off,
                    _ => self.state,
                };
                Heard::End
            }
            // The end was cut in two.
            KeyCode::Esc => Heard::Piece,
            KeyCode::Char(c)
                if !has_alt
                    && !key.modifiers.contains(KeyModifiers::CONTROL)
                    && answer.len() < LONGEST =>
            {
                answer.push(c);
                Heard::Piece
            }
            _ => {
                self.answer = None;
                Heard::Key
            }
        }
    }

    /// Gives up on an answer whose rest did not follow.
    pub fn stop_listening(&mut self) {
        self.answer = None;
    }

    /// What to write so that exactly these are shown. Nothing, if they are already.
    pub fn show(&mut self, exhibits: &[Exhibit]) -> String {
        let mut text = String::new();
        let mut wanted = Vec::new();
        for exhibit in exhibits {
            if !exhibit.parts.is_empty() && self.sent.insert(exhibit.name) {
                text += &self.protocol.send(exhibit.name, &(exhibit.picture)());
            }
            for part in &exhibit.parts {
                // Unique among all, because not every terminal tells the places of two pictures apart.
                wanted.push((exhibit.name, wanted.len() as u16 + 1, part.clone()));
            }
        }
        for shown in wanted.iter().filter(|shown| !self.shown.contains(shown)) {
            text += &self.protocol.place(shown.0, shown.1, &shown.2);
        }
        // Only now, so that there is always something to see.
        for (name, place, _) in &self.shown {
            if !wanted.iter().any(|w| (w.0, w.1) == (*name, *place)) {
                text += &self.protocol.remove(*name, *place);
            }
        }
        self.shown = wanted;
        text
    }

    /// What to write so that nothing is left of any picture. They have to be sent again after that.
    pub fn clear(&mut self) -> String {
        let text = self.farewell();
        self.sent.clear();
        self.shown.clear();
        text
    }

    /// The same without changing anything, for whoever has to clean up in place of the view.
    pub fn farewell(&self) -> String {
        let forget = |name: &u8| self.protocol.forget(*name);
        self.sent.iter().map(forget).collect()
    }
}

/// Whether the terminal may be asked. In tmux and screen it would be no question: tmux takes it for the title of the
/// pane. Neither passes images on.
pub fn may_ask() -> bool {
    let is_set = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    let term = env::var("TERM").unwrap_or_default();
    // The answer comes as keys only where these are read from a terminal of Unix.
    cfg!(unix)
        && !is_set("TMUX")
        && !is_set("STY")
        && !["tmux", "screen"].iter().any(|name| term.starts_with(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes down what it is told, one word for each command.
    struct Notes;

    impl Protocol for Notes {
        fn question(&self) -> String {
            "?".into()
        }
        fn is_ready(&self, answer: &str) -> Option<bool> {
            match answer {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            }
        }
        fn send(&self, name: u8, picture: &Picture) -> String {
            format!("send:{name}:{} ", picture.width)
        }
        fn place(&self, name: u8, place: u16, part: &Part) -> String {
            format!("place:{name}:{place}:{} ", part.cells.x)
        }
        fn remove(&self, name: u8, place: u16) -> String {
            format!("remove:{name}:{place} ")
        }
        fn forget(&self, name: u8) -> String {
            format!("forget:{name} ")
        }
    }

    fn part(x: u16) -> Part {
        Part {
            cells: Rect::new(x, 0, 1, 1),
            pixels: [0, 0, 1, 1],
        }
    }

    fn show(images: &mut Images, name: u8, at: &[u16]) -> String {
        let picture = || Picture {
            width: usize::from(name) * 10,
            height: 1,
            pixels: Vec::new(),
        };
        images.show(&[Exhibit {
            name,
            picture: &picture,
            parts: at.iter().map(|&x| part(x)).collect(),
        }])
    }

    #[test]
    fn a_picture_is_sent_once_and_then_only_placed() {
        let (mut images, _) = Images::ask(Notes);
        assert_eq!(show(&mut images, 1, &[5]), "send:1:10 place:1:1:5 ");
        assert_eq!(show(&mut images, 1, &[5]), "");
        // The new one is there before the old one goes.
        let next = "send:2:20 place:2:1:5 remove:1:1 ";
        assert_eq!(show(&mut images, 2, &[5]), next);
        assert_eq!(show(&mut images, 1, &[5]), "place:1:1:5 remove:2:1 ");
        // Moved, split and whole again.
        assert_eq!(show(&mut images, 1, &[6]), "place:1:1:6 ");
        assert_eq!(show(&mut images, 1, &[6, 8]), "place:1:2:8 ");
        assert_eq!(show(&mut images, 1, &[6]), "remove:1:2 ");
        assert_eq!(images.show(&[]), "remove:1:1 ");
        // One that is hidden as a whole is not worth sending.
        assert_eq!(show(&mut images, 3, &[]), "");
        assert_eq!(images.farewell(), "forget:1 forget:2 ");
        assert_eq!(images.clear(), "forget:1 forget:2 ");
        assert_eq!(images.clear(), "");
        assert_eq!(show(&mut images, 1, &[5]), "send:1:10 place:1:1:5 ");
    }

    #[test]
    fn places_are_unique_among_all_pictures() {
        let (mut images, _) = Images::ask(Notes);
        let picture = || Picture {
            width: 1,
            height: 1,
            pixels: Vec::new(),
        };
        let exhibit = |name, x| Exhibit {
            name,
            picture: &picture,
            parts: vec![part(x)],
        };
        assert_eq!(
            images.show(&[exhibit(1, 5), exhibit(2, 9)]),
            "send:1:1 send:2:1 place:1:1:5 place:2:2:9 "
        );
    }

    fn type_in(images: &mut Images, text: &str) -> Vec<Heard> {
        let mut heard = Vec::new();
        let mut modifiers = KeyModifiers::NONE;
        for c in text.chars() {
            if c == '\x1b' {
                modifiers = KeyModifiers::ALT;
                continue;
            }
            heard.push(images.hear(KeyEvent::new(KeyCode::Char(c), modifiers)));
            modifiers = KeyModifiers::NONE;
        }
        heard
    }

    #[test]
    fn answers_are_no_keys_and_keys_are_no_answers() {
        use Heard::{End, Key, Piece};
        let (mut images, question) = Images::ask(Notes);
        assert_eq!(question, "?");
        assert_eq!(type_in(&mut images, "q\\y"), [Key, Key, Key]);
        assert!(!images.is_ready());
        let heard = type_in(&mut images, "\x1b_yes\x1b\\q");
        assert_eq!(heard, [Piece, Piece, Piece, Piece, End, Key]);
        assert!(images.is_ready());
        // Some other answer, whose end was cut in two.
        type_in(&mut images, "\x1b_what");
        assert_eq!(images.hear(KeyCode::Esc.into()), Piece);
        assert_eq!(type_in(&mut images, "\\"), [End]);
        assert!(images.is_ready());
        // After an error there are none any more.
        type_in(&mut images, "\x1b_no\x1b\\");
        assert!(!images.is_ready());
        type_in(&mut images, "\x1b_yes\x1b\\");
        assert!(!images.is_ready());
    }

    #[test]
    fn somebody_who_types_the_start_of_an_answer_can_still_leave() {
        let (mut images, _) = Images::ask(Notes);
        type_in(&mut images, "\x1b_");
        let leave = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(images.hear(leave), Heard::Key);
        type_in(&mut images, "\x1b_");
        images.stop_listening();
        assert_eq!(type_in(&mut images, "q"), [Heard::Key]);
        let endless = "x".repeat(LONGEST + 1);
        let heard = type_in(&mut images, &format!("\x1b_{endless}q"));
        assert_eq!(heard.last(), Some(&Heard::Key));
        // The answer still counts.
        type_in(&mut images, "\x1b_\x1b_yes\x1b\\");
        assert!(images.is_ready());
    }

    #[test]
    fn the_parts_cover_every_cell_that_is_not_hidden_once() {
        let cells = Rect::new(3, 2, 24, 13);
        let size = (178, 187);
        let whole = parts(cells, size, |_, _| false);
        let expected = Part {
            cells,
            pixels: [0, 0, 178, 187],
        };
        assert_eq!(whole, [expected]);
        // A text over the whole first row leaves one part, and a bottle in the middle four.
        assert_eq!(parts(cells, size, |_, y| y == 2).len(), 1);
        let bottle = |x: u16, y: u16| (10..14).contains(&x) && (6..8).contains(&y);
        let around = parts(cells, size, bottle);
        assert_eq!(around.len(), 4);
        let mut pixels = vec![0; size.0 * size.1];
        for y in cells.top()..cells.bottom() {
            for x in cells.left()..cells.right() {
                let over = around.iter().filter(|p| p.cells.contains((x, y).into()));
                assert_eq!(over.count(), usize::from(!bottle(x, y)), "{x} {y}");
            }
        }
        for part in &around {
            let [left, top, width, height] = part.pixels;
            for y in top..top + height {
                for pixel in &mut pixels[y * size.0 + left..][..width] {
                    *pixel += 1;
                }
            }
        }
        assert!(pixels.iter().all(|&times| times <= 1), "two parts overlap");
        let left_out = pixels.iter().filter(|&&times| times == 0).count();
        assert!(
            left_out.abs_diff(4 * 178 / 24 * (2 * 187 / 13)) < 60,
            "{left_out}"
        );
        assert!(parts(cells, size, |_, _| true).is_empty());
    }

    #[test]
    fn a_picture_smaller_than_its_cells_has_no_empty_parts() {
        let cells = Rect::new(0, 0, 8, 4);
        for part in parts(cells, (3, 2), |x, y| (x + y) % 2 == 0) {
            assert!(part.pixels[2] > 0 && part.pixels[3] > 0);
        }
    }
}
