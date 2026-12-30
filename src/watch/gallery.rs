//! The pet as an image over the beach, and the keys, among which the terminal answers about images.

use std::io::{self, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event as Input, KeyEvent};
use ratatui::crossterm::terminal::{
    BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate,
};
use ratatui::crossterm::{execute, queue};
use ratatui::layout::Rect;

use crate::appearance::sprite::Sprite;
use crate::view::beach::{self, Spot};
use crate::view::images::kitty::Kitty;
use crate::view::images::{self, Exhibit, Heard, Images};

use super::guard::{Helpers, lock};

/// How long a pane keeps its size before images are sent for it. While somebody drags its edge, each step would
/// send another one.
const SETTLED: Duration = Duration::from_millis(250);
/// How long the rest of an answer of the terminal may take once its start is there.
const REST: Duration = Duration::from_millis(500);
/// A terminal that has not answered after this time is not going to.
const ANSWER: Duration = Duration::from_secs(2);
/// How long the view stays for an answer when it is left before that.
const LAST_WAIT: Duration = Duration::from_millis(150);

/// The images over the beach, if the terminal can show them. Until it says so, the pet is drawn in blocks.
pub(super) struct Gallery {
    pub(super) images: Images,
    asked: Instant,
    /// The size they were made for.
    area: Option<Rect>,
    /// When that changed last.
    resized: Option<Instant>,
}

impl Gallery {
    /// Asks the terminal. One that does not understand may print the question, so the view is cleared after it.
    pub(super) fn open(out: &mut impl Write) -> io::Result<Self> {
        let (images, question) = Images::ask(Kitty);
        write!(out, "{question}")?;
        execute!(out, Clear(ClearType::All))?;
        Ok(Self {
            images,
            asked: Instant::now(),
            area: None,
            resized: None,
        })
    }

    /// Starts a frame of this size, and tells whether the pet is an image in it. `is_new` tells that it is not the
    /// pet of the frame before.
    pub(super) fn prepare(
        &mut self,
        out: &mut impl Write,
        area: Rect,
        is_new: bool,
    ) -> io::Result<bool> {
        let is_resized = self.area.is_some_and(|before| before != area);
        self.area = Some(area);
        if is_resized {
            self.resized = Some(Instant::now());
        }
        let is_ready = self.images.is_ready();
        if is_ready {
            // What changes together is then seen together.
            queue!(out, BeginSynchronizedUpdate)?;
        }
        // A new size has cleared the terminal, and it differs whether that took the images along.
        if is_resized || is_new || !is_ready {
            write!(out, "{}", self.images.clear())?;
        }
        let is_settled = self
            .resized
            .is_none_or(|resized| resized.elapsed() >= SETTLED);
        Ok(is_ready && is_settled)
    }

    /// Ends the frame, which was drawn in this size, with the picture of the pet that has this number, or without one.
    pub(super) fn show(
        &mut self,
        out: &mut impl Write,
        area: Rect,
        pet: Option<(&Sprite, (usize, Spot))>,
        helpers: &Mutex<Helpers>,
    ) -> io::Result<()> {
        if self.area != Some(area) {
            // Drawing cleared the terminal once more, so the next frame starts over, whatever its size.
            self.area = Some(Rect::ZERO);
        }
        let is_quiet = beach::is_quiet(area);
        let text = match &pet {
            Some((sprite, (id, spot))) => {
                let picture = || sprite.image(*id, spot.frame, |c| beach::tint(c, is_quiet));
                let is_hidden = |x, y| spot.hidden.contains(&(x, y).into());
                self.images.show(&[Exhibit {
                    // At most eight for each mood.
                    name: *id as u8,
                    picture: &picture,
                    parts: images::parts(spot.cells, sprite.image_size(spot.frame), is_hidden),
                }])
            }
            None => self.images.show(&[]),
        };
        // Before anything is written, because the guard may have to clean up in the middle of it.
        lock(helpers).farewell = self.images.farewell();
        write!(out, "{text}")?;
        if self.images.is_ready() {
            queue!(out, EndSynchronizedUpdate)?;
        }
        out.flush()
    }

    /// Waits a moment for an answer that is on its way, or the shell would get it.
    pub(super) fn close(mut self) -> io::Result<()> {
        if !self.images.is_waiting() || self.asked.elapsed() > ANSWER {
            return Ok(());
        }
        let deadline = Instant::now() + LAST_WAIT;
        while self.images.is_waiting()
            && event::poll(deadline.saturating_duration_since(Instant::now()))?
        {
            if let Input::Key(key) = event::read()? {
                self.images.hear(key);
            }
        }
        Ok(())
    }
}

/// The next key that the user presses, if one comes in this time. What the terminal answers about images is none.
pub(super) fn next_key(
    mut pause: Duration,
    mut images: Option<&mut Images>,
) -> io::Result<Option<KeyEvent>> {
    while event::poll(pause)? {
        let Input::Key(key) = event::read()? else {
            return Ok(None);
        };
        if !key.is_press() {
            return Ok(None);
        }
        match images
            .as_mut()
            .map_or(Heard::Key, |images| images.hear(key))
        {
            Heard::Key => return Ok(Some(key)),
            Heard::Piece => pause = REST,
            Heard::End => return Ok(None),
        }
    }
    if let Some(images) = images {
        images.stop_listening();
    }
    Ok(None)
}
