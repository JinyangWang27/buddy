//! Which Buddy the event logs hold.
//!
//! Nothing here is stored. The same logs name the same Buddy on every device, whatever its clock says.

use crate::base::names::{is_canonical_id, parse_name};
use crate::base::text::clean;
use crate::events::{Event, Kind, Logs, in_order};

use super::form::{FORMS, Form};
use super::species::Species;

/// The name of a Buddy that was given none.
pub const DEFAULT_NAME: &str = "Levey";

/// The Buddy, the event it hatched with, those that gave it its name and its species since, and how far it has evolved.
#[derive(Debug, PartialEq)]
pub struct Buddy<'a> {
    pub id: &'a str,
    /// As the event has it, for comparing. `shown_name` is the one to show.
    pub name: &'a str,
    /// As the event has it. It can be one that only a newer version knows, see `drawn_as`.
    pub species: &'a str,
    pub hatched: &'a Event,
    /// `None` if it still has the name it hatched with.
    pub renamed: Option<&'a Event>,
    /// `None` if it still is the species it hatched as.
    pub transformed: Option<&'a Event>,
    /// The highest form that it has evolved to. Its level may be too low to show it, see `evolution`.
    pub evolved_to: &'static Form,
}

impl<'a> Buddy<'a> {
    /// The earliest valid hatch in all logs. The event ID decides between equal times, so that the order in
    /// which logs are read never does. Later ones count for nothing. Its name is that of its latest valid
    /// rename. Its species can change only once, so the earliest valid event that does it counts.
    pub fn find(logs: &'a Logs) -> Option<Self> {
        let mut buddy = in_order(logs)
            .filter_map(Self::from_event)
            .min_by_key(|buddy| time(buddy.hatched))?;
        let names = changes(logs, |kind| new_name(kind, buddy.id));
        if let Some((event, name)) = names.max_by_key(|(event, _)| time(event)) {
            (buddy.name, buddy.renamed) = (name, Some(event));
        }
        let species = changes(logs, |kind| new_species(kind, buddy.id));
        if let Some((event, species)) = species.min_by_key(|(event, _)| time(event)) {
            (buddy.species, buddy.transformed) = (species, Some(event));
        }
        // Neither the time nor the order plays a part, and one that is there twice changes nothing.
        let forms = in_order(logs).filter_map(|event| new_form(&event.kind, buddy.id));
        if let Some(form) = forms.max_by_key(|form| form.level) {
            buddy.evolved_to = form;
        }
        Some(buddy)
    }

    pub fn shown_name(&self) -> String {
        clean(self.name)
    }

    /// A species that this version does not know is drawn as a sprout. The Buddy is still the same one.
    pub fn drawn_as(&self) -> Species {
        Species::from_key(self.species).unwrap_or_default()
    }

    /// Checks everything, because the event may come from another device.
    fn from_event(event: &'a Event) -> Option<Self> {
        let Kind::Hatched {
            buddy,
            name,
            species,
        } = &event.kind
        else {
            return None;
        };
        let is_valid = is_canonical_id(buddy) && is_name(name) && is_species_key(species);
        is_valid.then_some(Self {
            id: buddy,
            name,
            species,
            hatched: event,
            renamed: None,
            transformed: None,
            evolved_to: &FORMS[0],
        })
    }
}

/// The events that change something about the Buddy, each with what it changes it to. `change` picks out the valid
/// ones.
fn changes<'a>(
    logs: &'a Logs,
    change: impl Fn(&'a Kind) -> Option<&'a str>,
) -> impl Iterator<Item = (&'a Event, &'a str)> {
    in_order(logs).filter_map(move |event| Some((event, change(&event.kind)?)))
}

/// The event ID decides between equal times.
fn time(event: &Event) -> (u64, &str) {
    (event.at, &event.id)
}

/// The name an event gives to this Buddy, if it is a valid rename. It may come from another device too.
fn new_name<'a>(kind: &'a Kind, id: &str) -> Option<&'a str> {
    match kind {
        Kind::Renamed { buddy, name } if buddy == id && is_name(name) => Some(name),
        _ => None,
    }
}

/// The species an event turns this Buddy into, by the same rules. It can be one that only a newer version knows.
fn new_species<'a>(kind: &'a Kind, id: &str) -> Option<&'a str> {
    match kind {
        Kind::Transformed { buddy, species } if buddy == id && is_species_key(species) => {
            Some(species)
        }
        _ => None,
    }
}

/// The form that this Buddy has evolved to with an event. One that only a newer version knows is none.
pub(super) fn new_form(kind: &Kind, id: &str) -> Option<&'static Form> {
    match kind {
        Kind::Evolved { buddy, form } if buddy == id => Form::from_key(form),
        _ => None,
    }
}

/// Whether this can be the key of a species, of this version or a newer one. All keys have only these letters, so
/// one can be shown as it is.
fn is_species_key(key: &str) -> bool {
    (1..=32).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_lowercase())
}

/// Whether a name is as `parse_name` returns it.
fn is_name(name: &String) -> bool {
    parse_name(name).as_ref() == Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::SCHEMA;
    use clap::ValueEnum;

    const BUDDY: &str = "00000000-0000-4000-8000-00000000000a";

    fn hatch(device: &str, id: &str, at: u64, name: &str) -> Event {
        Event {
            schema: SCHEMA,
            id: id.into(),
            device: device.into(),
            device_label: "laptop".into(),
            at,
            host: String::new(),
            session: String::new(),
            project: String::new(),
            kind: Kind::Hatched {
                buddy: BUDDY.into(),
                name: name.into(),
                species: "ember".into(),
            },
        }
    }

    fn name(logs: &[(&str, Vec<Event>)]) -> Option<String> {
        let logs = logs.iter().map(|(name, log)| ((*name).into(), log.clone()));
        Buddy::find(&logs.collect()).map(|buddy| buddy.name.into())
    }

    #[test]
    fn the_earliest_hatch_counts_wherever_its_log_sorts() {
        assert_eq!(name(&[]), None);
        for (one, other) in [("a", "b"), ("b", "a")] {
            let early = hatch(one, "9", 5, "Early");
            let late = hatch(other, "1", 6, "Late");
            assert_eq!(
                name(&[(one, vec![early]), (other, vec![late])]).as_deref(),
                Some("Early")
            );
        }
        // Also within one log, after a clock was set back.
        let log = vec![hatch("a", "1", 6, "Late"), hatch("a", "2", 5, "Early")];
        assert_eq!(name(&[("a", log)]).as_deref(), Some("Early"));
    }

    #[test]
    fn the_event_id_decides_between_equal_times() {
        for (one, other) in [("a", "b"), ("b", "a")] {
            let logs = [
                (one, vec![hatch(one, "1", 5, "Low")]),
                (other, vec![hatch(other, "2", 5, "High")]),
            ];
            assert_eq!(name(&logs).as_deref(), Some("Low"));
        }
    }

    fn rename(device: &str, id: &str, at: u64, buddy: &str, name: &str) -> Event {
        Event {
            kind: Kind::Renamed {
                buddy: buddy.into(),
                name: name.into(),
            },
            ..hatch(device, id, at, "")
        }
    }

    #[test]
    fn the_latest_rename_counts_wherever_its_log_sorts() {
        for (one, other) in [("a", "b"), ("b", "a")] {
            let born = hatch(one, "0", 5, "Born");
            let named = |first: Event, second: Event| {
                name(&[(one, vec![born.clone(), first]), (other, vec![second])]).unwrap()
            };
            let early = rename(one, "9", 7, BUDDY, "Early");
            let late = rename(other, "1", 8, BUDDY, "Late");
            assert_eq!(named(early.clone(), late), "Late");
            // The higher ID of two at the same time.
            let same = rename(other, "8", 7, BUDDY, "Same");
            assert_eq!(named(early.clone(), same), "Early");
            // A clock behind that of the hatch takes nothing from a rename.
            let before = rename(other, "1", 1, BUDDY, "Before");
            assert_eq!(named(before.clone(), before), "Before");
            for name in ["", " x", "a\x1b[2Jb", &"x".repeat(33)] {
                let bad = rename(other, "1", 9, BUDDY, name);
                assert_eq!(named(early.clone(), bad), "Early", "{name:?}");
            }
        }
    }

    #[test]
    fn a_rename_of_a_buddy_that_does_not_count_changes_nothing() {
        const LOST: &str = "00000000-0000-4000-8000-00000000000b";
        let mut lost = hatch("b", "2", 6, "Lost");
        if let Kind::Hatched { buddy, .. } = &mut lost.kind {
            *buddy = LOST.into();
        }
        let theirs = vec![lost, rename("b", "3", 9, LOST, "New")];
        assert_eq!(name(&[("b", theirs.clone())]).as_deref(), Some("New"));
        let logs = [("a", vec![hatch("a", "1", 5, "Born")]), ("b", theirs)];
        assert_eq!(name(&logs).as_deref(), Some("Born"));
        // Without any hatch it makes no Buddy.
        assert_eq!(name(&[("a", vec![rename("a", "1", 5, BUDDY, "x")])]), None);
    }

    fn transform(device: &str, id: &str, at: u64, buddy: &str, species: &str) -> Event {
        Event {
            kind: Kind::Transformed {
                buddy: buddy.into(),
                species: species.into(),
            },
            ..hatch(device, id, at, "")
        }
    }

    #[test]
    fn the_first_change_of_species_counts_wherever_its_log_sorts() {
        for (one, other) in [("a", "b"), ("b", "a")] {
            let born = hatch(one, "0", 5, "Born");
            let became = |first: Event, second: Event| {
                let logs = [(one, vec![born.clone(), first]), (other, vec![second])];
                let logs = logs.map(|(name, log)| (name.to_string(), log)).into();
                let buddy = Buddy::find(&logs).unwrap();
                assert_eq!((buddy.id, buddy.name), (BUDDY, "Born"));
                buddy.species.to_string()
            };
            let late = transform(one, "1", 8, BUDDY, "dragon");
            let early = transform(other, "9", 7, BUDDY, "glint");
            assert_eq!(became(late.clone(), early), "glint");
            // The lower ID of two at the same time.
            let same = transform(other, "2", 8, BUDDY, "glint");
            assert_eq!(became(late.clone(), same), "dragon");
            // A clock behind that of the hatch takes nothing from it.
            let before = transform(other, "9", 1, BUDDY, "glint");
            assert_eq!(became(before.clone(), before), "glint");
            // One that only a newer version knows counts like any other.
            let newer = transform(other, "9", 7, BUDDY, "unicorn");
            assert_eq!(became(late.clone(), newer), "unicorn");
            // That of another Buddy and one that breaks a rule do not.
            let theirs = transform(other, "9", 7, "x", "glint");
            assert_eq!(became(late.clone(), theirs), "dragon");
            for species in ["", "Glint", "a b", "a\x1b[2Jb", &"x".repeat(33)] {
                let bad = transform(other, "9", 7, BUDDY, species);
                assert_eq!(became(late.clone(), bad), "dragon", "{species:?}");
            }
        }
    }

    #[test]
    fn a_name_and_a_species_do_not_wait_for_each_other() {
        let log = vec![
            hatch("a", "1", 5, "Born"),
            transform("a", "2", 9, BUDDY, "dragon"),
            rename("a", "3", 7, BUDDY, "Late"),
        ];
        let logs = Logs::from([("a".into(), log)]);
        let buddy = Buddy::find(&logs).unwrap();
        assert_eq!((buddy.name, buddy.species), ("Late", "dragon"));
        let (renamed, transformed) = (buddy.renamed.unwrap(), buddy.transformed.unwrap());
        assert_eq!((renamed.at, transformed.at), (7, 9));
    }

    #[test]
    fn a_species_of_a_newer_version_counts_and_is_drawn_as_a_sprout() {
        let mut newer = hatch("a", "1", 1, "Newer");
        if let Kind::Hatched { species, .. } = &mut newer.kind {
            *species = "unicorn".into();
        }
        let later = hatch("b", "2", 2, "Later");
        let logs = Logs::from_iter([("a".into(), vec![newer]), ("b".into(), vec![later])]);
        let buddy = Buddy::find(&logs).unwrap();
        assert_eq!((buddy.name, buddy.species), ("Newer", "unicorn"));
        assert_eq!(buddy.drawn_as(), Species::Sprout);
    }

    /// If versions disagreed about this, devices would disagree on who the Buddy is. So it must never change.
    #[test]
    fn a_key_has_1_to_32_lowercase_letters() {
        for key in ["a", "z", &"x".repeat(32)] {
            assert!(is_species_key(key), "{key}");
        }
        for key in [
            "",
            &"x".repeat(33),
            "a-b",
            "a_b",
            "a1",
            "é",
            "aB",
            "a b",
            "a\n",
            "`",
            "{",
        ] {
            assert!(!is_species_key(key), "{key}");
        }
    }

    #[test]
    fn every_species_has_a_key_that_counts() {
        for species in Species::value_variants() {
            assert!(is_species_key(&species.key()), "{species:?}");
        }
    }

    #[test]
    fn a_hatch_that_breaks_a_rule_is_none() {
        let with = |change: fn(&mut String, &mut String, &mut String)| {
            let mut event = hatch("a", "1", 1, "Bad");
            if let Kind::Hatched {
                buddy,
                name,
                species,
            } = &mut event.kind
            {
                change(buddy, name, species);
            }
            event
        };
        for bad in [
            with(|_, name, _| name.clear()),
            with(|_, name, _| *name = " Bad".into()),
            with(|_, name, _| *name = "x".repeat(33)),
            with(|_, name, _| *name = "a\x1b[2Jb".into()),
            with(|_, name, _| *name = "a\u{9b}2Jb".into()),
            with(|_, _, species| *species = "Ember".into()),
            with(|_, _, species| species.clear()),
            with(|_, _, species| *species = "x".repeat(33)),
            with(|_, _, species| *species = "a b".into()),
            with(|_, _, species| *species = "a-b".into()),
            with(|_, _, species| *species = "a1".into()),
            with(|_, _, species| *species = "é".into()),
            with(|_, _, species| *species = "a\x1b[2Jb".into()),
            with(|buddy, _, _| *buddy = "../../x".into()),
            with(|buddy, _, _| *buddy = buddy.to_uppercase()),
        ] {
            assert_eq!(name(&[("a", vec![bad.clone()])]), None, "{bad:?}");
            let good = hatch("b", "2", 2, "Good");
            let logs = [("a", vec![bad]), ("b", vec![good])];
            assert_eq!(name(&logs).as_deref(), Some("Good"));
        }
        let longest = "é".repeat(32);
        let log = vec![hatch("a", "1", 1, &longest)];
        assert_eq!(name(&[("a", log)]), Some(longest));
    }
}
