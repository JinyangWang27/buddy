//! Which form a Buddy has, and which evolutions are ready. The level makes one ready, and the user starts it. That is an
//! event in the logs, so nothing here is stored. This is the only place with the rule, and every view asks it.

use serde::Serialize;

use crate::events::Event;

use super::form::{FORMS, Form, Milestone};
use super::identity::{Buddy, new_form};

/// How far a Buddy has come on the way through the forms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Evolution {
    level: u64,
    /// The highest form that it has evolved to. `None` without a Buddy, and then nothing is ever ready.
    highest: Option<&'static Form>,
}

/// An evolution, for a person or a program.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Step {
    /// The key and the title of the form that it brings.
    pub key: &'static str,
    pub title: &'static str,
    /// The milestone that names it.
    pub milestone: &'static str,
}

impl Step {
    /// `None` for the first form, which everybody has.
    fn to(form: &Form) -> Option<Self> {
        Milestone::of(form).map(|milestone| Self {
            key: form.key,
            title: form.title,
            milestone: milestone.name,
        })
    }
}

impl Evolution {
    pub fn of(buddy: Option<&Buddy>, level: u64) -> Self {
        Self {
            level,
            highest: buddy.map(|buddy| buddy.evolved_to),
        }
    }

    /// The one that the Buddy has: that of its level, or the highest one that it has evolved to if that is lower.
    pub fn form(&self) -> &'static Form {
        let highest = self.highest.unwrap_or(&FORMS[0]);
        Form::at(self.level.min(highest.level))
    }

    /// Whether the level is there.
    pub fn has_reached(&self, form: &Form) -> bool {
        form.level <= self.level
    }

    /// Whether the Buddy has evolved to it or to a higher one, also while its level is not there. The first form needs
    /// no evolution.
    pub fn has_evolved_to(&self, form: &Form) -> bool {
        form.level <= self.highest.unwrap_or(&FORMS[0]).level
    }

    fn is_ready(&self, form: &Form) -> bool {
        self.highest.is_some() && self.has_reached(form) && !self.has_evolved_to(form)
    }

    /// The evolutions that are ready, in the order of the levels. The first one is the next.
    pub fn ready(&self) -> Vec<Step> {
        let ready = FORMS.iter().filter(|form| self.is_ready(form));
        ready.filter_map(Step::to).collect()
    }

    /// Whether the evolution of this milestone is ready. Growth has none.
    pub fn can_evolve(&self, milestone: &Milestone) -> bool {
        let mut forms = FORMS.iter();
        forms.any(|form| form.level == milestone.level && self.is_ready(form))
    }

    /// The milestone of the lowest form that the Buddy has neither reached nor evolved to.
    pub fn later(&self) -> Option<&'static Milestone> {
        let mut forms = FORMS.iter();
        let later = forms.find(|form| !self.has_reached(form) && !self.has_evolved_to(form));
        later.and_then(Milestone::of)
    }
}

/// The line with which commands say what is ready.
pub fn ready_line(ready: &[Step]) -> Option<String> {
    let (next, others) = ready.split_first()?;
    let more = match others.len() {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    Some(format!(
        "Ready: {}{more}, with buddy evolve",
        next.milestone
    ))
}

/// Tells a running view when the user has evolved the Buddy on this device, so that it can say so for a moment.
pub struct Moments {
    /// When the view began.
    began: u64,
    /// The ID of the Buddy that was there last, and the highest form that it has had since.
    seen: Option<(String, &'static Form)>,
}

impl Moments {
    pub fn since(began: u64) -> Self {
        Self { began, seen: None }
    }

    /// Takes who the Buddy is now and the log of this device. Tells of the last evolution, if one was written there
    /// since the view began and gives this Buddy a higher form than any that it had before. What a sync or a level
    /// brings is no moment, and neither is the first form of a Buddy.
    pub fn see(&mut self, buddy: Option<&Buddy>, level: u64, own: &[Event]) -> Option<Step> {
        let form = Evolution::of(buddy, level).form();
        let before = self.seen.take();
        let buddy = buddy?;
        let before = before
            .filter(|(id, _)| id == buddy.id)
            .map(|(_, form)| form);
        let highest = before.filter(|before| before.level > form.level);
        self.seen = Some((buddy.id.into(), highest.unwrap_or(form)));
        if before.is_none_or(|before| form.level <= before.level) {
            return None;
        }
        let mut news = own.iter().filter(|event| event.at >= self.began);
        let is_from_here = news.any(|event| {
            new_form(&event.kind, buddy.id).is_some_and(|evolved| evolved.level >= form.level)
        });
        Step::to(form).filter(|_| is_from_here)
    }
}
