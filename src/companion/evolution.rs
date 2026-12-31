//! Which form a Buddy has, and which evolutions are ready. The level makes one ready, and the user starts it. That is
//! an event in the logs, so nothing here is stored. This is the only place with the rule, and every view asks it.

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
    /// For `Facts`, which everybody else asks.
    pub(super) fn of(buddy: Option<&Buddy>, level: u64) -> Self {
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

    /// Takes who the Buddy is now, how far it has come, and the log of this device. Tells of the last evolution, if one
    /// was written there since the view began and gives this Buddy a higher form than any that it had before. What a
    /// sync or a level brings is no moment, and neither is the first form of a Buddy.
    pub fn see(
        &mut self,
        buddy: Option<&Buddy>,
        evolution: &Evolution,
        own: &[Event],
    ) -> Option<Step> {
        let form = evolution.form();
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Kind, Logs, SCHEMA};

    const BUDDY: &str = "00000000-0000-4000-8000-00000000000b";
    const OTHER: &str = "00000000-0000-4000-8000-00000000000c";

    fn event(device: &str, id: &str, at: u64, kind: Kind) -> Event {
        Event {
            schema: SCHEMA,
            id: id.into(),
            device: device.into(),
            device_label: "desk".into(),
            at,
            host: String::new(),
            session: String::new(),
            project: String::new(),
            kind,
        }
    }

    fn hatched(id: &str, at: u64, buddy: &str) -> Event {
        let kind = Kind::Hatched {
            buddy: buddy.into(),
            name: "Momo".into(),
            species: "ember".into(),
        };
        event("a", id, at, kind)
    }

    fn evolved(device: &str, id: &str, at: u64, buddy: &str, form: &str) -> Event {
        let (buddy, form) = (buddy.into(), form.into());
        event(device, id, at, Kind::Evolved { buddy, form })
    }

    fn keys(ready: &[Step]) -> Vec<&'static str> {
        ready.iter().map(|step| step.key).collect()
    }

    /// The table of cases in docs/evolution.md, row by row.
    #[test]
    fn the_form_is_the_lower_of_that_of_the_level_and_the_highest_evolution() {
        let three = ["evolved", "awakened", "ascended"];
        let one = |form| evolved("b", "e", 9, BUDDY, form);
        let ascended = || vec![one("ascended")];
        for (level, events, form, ready) in [
            (9, vec![], "hatchling", &[][..]),
            (30, vec![], "hatchling", &three),
            (30, vec![one("evolved")], "evolved", &three[1..]),
            // The same event in two logs, and two that say the same.
            (30, vec![one("evolved"); 2], "evolved", &three[1..]),
            (
                30,
                vec![one("evolved"), evolved("c", "f", 2, BUDDY, "evolved")],
                "evolved",
                &three[1..],
            ),
            (30, ascended(), "ascended", &[]),
            (25, ascended(), "awakened", &[]),
            (12, ascended(), "evolved", &[]),
            (9, ascended(), "hatchling", &[]),
            (50, ascended(), "ascended", &["ascended-2"]),
            (
                30,
                vec![evolved("b", "e", 9, OTHER, "ascended")],
                "hatchling",
                &three,
            ),
            (30, vec![one("latest")], "hatchling", &three),
            (30, vec![one("")], "hatchling", &three),
            (30, vec![one("hatchling")], "hatchling", &three),
            // The highest counts, whichever comes later.
            (
                30,
                vec![one("ascended"), evolved("c", "f", 99, BUDDY, "evolved")],
                "ascended",
                &[],
            ),
        ] {
            // Logs are read by name, and events of one in its order.
            for names in [["a", "b", "c"], ["c", "b", "a"], ["b", "c", "a"]] {
                let mut logs = Logs::from([(names[0].into(), vec![hatched("h", 5, BUDDY)])]);
                for (name, event) in names[1..].iter().zip(&events) {
                    logs.insert((*name).into(), vec![event.clone()]);
                }
                let buddy = Buddy::find(&logs);
                let evolution = Evolution::of(buddy.as_ref(), level);
                let found = (evolution.form().key, keys(&evolution.ready()));
                assert_eq!(found, (form, ready.to_vec()), "{level} {events:?}");
            }
            let mut one_log = [vec![hatched("h", 5, BUDDY)], events].concat();
            for _ in 0..2 {
                one_log.reverse();
                let logs = Logs::from([("a".into(), one_log.clone())]);
                let evolution = Evolution::of(Buddy::find(&logs).as_ref(), level);
                assert_eq!(evolution.form().key, form, "{level} {one_log:?}");
            }
        }
    }

    #[test]
    fn an_older_hatch_has_its_own_evolutions() {
        let log = vec![
            hatched("1", 5, BUDDY),
            evolved("a", "2", 6, BUDDY, "awakened"),
        ];
        let mut logs = Logs::from([("a".into(), log)]);
        let form = |logs: &Logs| {
            let evolution = Evolution::of(Buddy::find(logs).as_ref(), 20);
            (evolution.form().key, keys(&evolution.ready()))
        };
        assert_eq!(form(&logs), ("awakened", vec![]));
        logs.insert("z".into(), vec![hatched("3", 1, OTHER)]);
        assert_eq!(form(&logs), ("hatchling", vec!["evolved", "awakened"]));
    }

    #[test]
    fn without_a_buddy_nothing_is_ready() {
        let evolution = Evolution::of(None, 30);
        assert_eq!(evolution.form().key, "hatchling");
        assert_eq!(evolution.ready(), []);
        assert!(!evolution.can_evolve(Milestone::crossed(29, 30).unwrap()));
    }

    #[test]
    fn the_line_names_the_next_one_and_how_many_more() {
        let hatchling = |level| Evolution {
            level,
            highest: Some(&FORMS[0]),
        };
        let line = |level| ready_line(&hatchling(level).ready());
        assert_eq!(line(9), None);
        let one = "Ready: Evolution, with buddy evolve";
        assert_eq!(line(10).as_deref(), Some(one));
        let three = "Ready: Evolution and 2 more, with buddy evolve";
        assert_eq!(line(30).as_deref(), Some(three));
        let can = |from, to| hatchling(to).can_evolve(Milestone::crossed(from, to).unwrap());
        assert_eq!([can(4, 5), can(9, 10)], [false, true]);
    }

    #[test]
    fn only_a_higher_form_that_was_evolved_here_since_the_view_began_is_a_moment() {
        const BEGAN: u64 = 100;
        let see = |moments: &mut Moments, level, own: &[Event], others: &[Event]| {
            let logs = Logs::from([("a".into(), own.to_vec()), ("b".into(), others.to_vec())]);
            let buddy = Buddy::find(&logs);
            let evolution = Evolution::of(buddy.as_ref(), level);
            let step = moments.see(buddy.as_ref(), &evolution, own);
            step.map(|step| step.milestone)
        };
        let old = vec![
            hatched("1", 5, BUDDY),
            evolved("a", "2", 6, BUDDY, "evolved"),
        ];
        let mut own = old.clone();
        let mut moments = Moments::since(BEGAN);
        // Where the view starts, also right after an evolution.
        assert_eq!(see(&mut moments, 40, &old, &[]), None);
        own.push(evolved("a", "3", BEGAN, BUDDY, "awakened"));
        assert_eq!(see(&mut Moments::since(BEGAN), 40, &own, &[]), None);
        assert_eq!(see(&mut moments, 40, &own, &[]), Some("Awakening"));
        assert_eq!(see(&mut moments, 40, &own, &[]), None);
        // What another device brings, also right after one from here.
        let theirs = [evolved("b", "4", BEGAN + 1, BUDDY, "ascended")];
        assert_eq!(see(&mut moments, 40, &own, &theirs), None);
        // A form that falls and comes back with the level.
        assert_eq!(see(&mut moments, 12, &own, &theirs), None);
        assert_eq!(see(&mut moments, 40, &own, &theirs), None);
        // Several at once are the last of them.
        own.push(evolved("a", "5", BEGAN + 2, BUDDY, "ascended-2"));
        own.push(evolved("a", "6", BEGAN + 3, BUDDY, "ascended-3"));
        let last = Some("Third Ascension");
        assert_eq!(see(&mut moments, 80, &own, &theirs), last);

        // An older hatch arrives. Its first form is none, and then its own ones are compared.
        let older = [hatched("0", 1, OTHER)];
        assert_eq!(see(&mut moments, 80, &own, &older), None);
        own.push(evolved("a", "7", BEGAN + 4, OTHER, "evolved"));
        assert_eq!(see(&mut moments, 80, &own, &older), Some("Evolution"));

        // An old event that comes back with a restored log.
        let mut moments = Moments::since(BEGAN);
        assert_eq!(see(&mut moments, 40, &old[..1], &[]), None);
        assert_eq!(see(&mut moments, 40, &old, &[]), None);
    }
}
