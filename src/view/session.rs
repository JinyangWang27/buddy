//! What a view knows of the logs, and how a running one keeps up with them.

use crate::agent::Agent;
use crate::appearance::choice::{Choice, Wish};
use crate::appearance::form::Shown;
use crate::base::time;
use crate::companion::Facts;
use crate::companion::evolution::{Moments, Step};
use crate::companion::form::Form;
use crate::companion::identity::Buddy;
use crate::companion::progression::{Progress, Rise, Rises};
use crate::events::{Logs, Notes, SessionNote, State};
use crate::store::{Gap, Reader, Store};
use crate::sync::Receiving;

/// What a running view knows. When it looks is up to the view, and so is what it does between the steps: first
/// `look_at_form` and `catch_up`, which say which form is drawn, and then `new_choice`.
pub struct Session {
    /// `None` without a place for the data directory. Then there is nothing to know.
    store: Option<Store>,
    reader: Option<Reader>,
    receiving: Receiving,
    wish: Wish,
    /// The Claude Code session that shows the view.
    from: Option<String>,
    /// Without the finished bottle of `from`.
    pub state: State,
    pub progress: Progress,
    rises: Rises,
    /// The new level, if the last `catch_up` found one that this view has not seen before.
    pub rise: Option<Rise>,
    /// What the logs say about the Buddy. It can arrive or change with a sync.
    pub facts: Facts,
    moments: Moments,
    /// The evolution with which the user has just changed the form on this device, if the last `catch_up` found one.
    pub evolved: Option<Step>,
    /// Which form was chosen and whether to draw effects, as `look_at_form` found it last.
    pub shown: Shown,
    /// The name of the Buddy, `None` if there is none.
    pub name: Option<String>,
    /// What `session-notes.json` held at the last look.
    kept: Vec<SessionNote>,
    /// Those of them that have not ended.
    pub notes: Notes,
}

impl Session {
    /// Reads nothing yet.
    pub fn new(store: Option<Store>, wish: Wish, from: Option<&str>) -> Self {
        Self {
            reader: store.as_ref().map(Store::reader),
            store,
            receiving: Receiving::default(),
            wish,
            from: from.map(Into::into),
            state: State::default(),
            progress: Progress::default(),
            rises: Rises::default(),
            rise: None,
            facts: Facts::default(),
            moments: Moments::since(time::now()),
            evolved: None,
            shown: Shown::default(),
            name: None,
            kept: Vec::new(),
            notes: Notes::default(),
        }
    }

    /// What to draw from now on, if `buddy look` changed that or the form has another sheet. The first time there is
    /// always something.
    pub fn new_choice(&mut self) -> Option<Choice> {
        let form = self.drawn_form();
        self.wish.look(self.store.as_ref(), form)
    }

    /// Takes over which form `buddy look` chose and whether it wants effects, also for a view that was asked for a pet
    /// or a species of its own. It reads one small file.
    pub fn look_at_form(&mut self) {
        if let Some(store) = &self.store {
            self.shown.follow(store);
        }
    }

    /// The form to draw, which may be another one than the Buddy has.
    pub fn drawn_form(&self) -> &'static Form {
        self.shown.drawn(&self.facts.evolution)
    }

    /// Starts a sync if one is due, looks at the logs, and folds them again if they changed. Returns whether they did.
    /// What cannot be read any more stays as it was, and only `gaps` tells of it. A level that comes from what
    /// `has_regained` is where the view goes on from, and no rise.
    pub fn catch_up(&mut self) -> bool {
        let Some((store, reader)) = self.store.as_ref().zip(self.reader.as_mut()) else {
            return false;
        };
        self.evolved = None;
        self.receiving.keep_up(store);
        let is_new = reader.poll();
        if is_new {
            let logs = reader.logs();
            let buddy = Buddy::find(logs);
            self.state = state_for(store, logs, self.from.as_deref());
            self.progress = Progress::fold(logs);
            self.facts = Facts::of(buddy.as_ref(), &self.progress);
            let own = store.known_device().and_then(|device| logs.get(&device));
            let own = own.map_or(&[][..], Vec::as_slice);
            self.evolved = (self.moments).see(buddy.as_ref(), &self.facts.evolution, own);
            self.name = buddy.as_ref().map(Buddy::shown_name);
        }
        // Also without any logs, because the level of the first look is where a view starts.
        let rise = self.rises.see(self.progress.level);
        self.rise = rise.filter(|_| !reader.has_regained());
        is_new
    }

    /// Reads the notes of the sessions, and works out which have ended if they or the logs have changed. `are_logs_new`
    /// is what `catch_up` said right before.
    pub fn look_at_notes(&mut self, are_logs_new: bool) {
        let Some((store, reader)) = self.store.as_ref().zip(self.reader.as_ref()) else {
            return;
        };
        let kept = store.session_notes();
        if !are_logs_new && kept == self.kept {
            return;
        }
        let device = store.known_device().unwrap_or_default();
        self.notes = Notes::fold(kept.clone(), reader.logs(), &device);
        self.kept = kept;
    }

    pub fn store(&self) -> Option<&Store> {
        self.store.as_ref()
    }

    pub fn logs(&self) -> Option<&Logs> {
        self.reader.as_ref().map(Reader::logs)
    }

    /// Whether the last `catch_up` read for the first time what a gap had held back. What that brings has been there
    /// before, so no view may show it as something that happens now.
    pub fn has_regained(&self) -> bool {
        self.reader.as_ref().is_some_and(Reader::has_regained)
    }

    /// What the last `catch_up` could not read.
    pub fn gaps(&self) -> &[Gap] {
        self.reader.as_ref().map_or(&[], Reader::gaps)
    }
}

/// The state for the user of this Claude Code session, or for nobody in particular. The user has just read the reply
/// of the session they call from. Its finished bottle would often be the latest news, and lead nowhere.
pub fn state_for(store: &Store, logs: &Logs, from: Option<&str>) -> State {
    let mut state = State::fold(logs);
    // Without an ID, this device has not written any event yet. The first hook creates it.
    if let Some(session) = from
        && let Some(device) = store.known_device()
    {
        state.hide_finished(&device, Agent::WITH_MOD.name(), session);
    }
    state
}
