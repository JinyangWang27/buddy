//! Where bottles lie and boats sail, so that each stays put while others come and go.

use std::collections::BTreeMap;
use std::time::Duration;

use crate::events::Event;
use crate::view::animation;
use crate::view::beach::{Boats, Bottle};

/// Where each bottle lies and how long after the view began it drifted in, so the others stay put as they come and go.
#[derive(Default)]
pub(super) struct Berths(BTreeMap<String, (usize, Option<Duration>)>);

impl Berths {
    pub(super) fn update(&mut self, bottles: &[&Event], arrival: Option<Duration>) {
        self.0.retain(|id, _| bottles.iter().any(|b| b.id == *id));
        for bottle in bottles {
            if !self.0.contains_key(&bottle.id) {
                let taken = |slot: &usize| self.0.values().any(|(other, _)| other == slot);
                let slot = (0..).find(|slot| !taken(slot)).unwrap_or_default();
                self.0.insert(bottle.id.clone(), (slot, arrival));
            }
        }
    }

    /// `elapsed` is how long after that it is now. When the animation starts over, a bottle that came before lies there
    /// already, as at the start of the view.
    pub(super) fn bottles(&self, bottles: &[&Event], elapsed: Duration) -> Vec<Bottle> {
        bottles
            .iter()
            .filter_map(|bottle| {
                let &(slot, arrival) = self.0.get(&bottle.id)?;
                Some(Bottle {
                    urgent: bottle.needs_you(),
                    slot,
                    arrival: arrival.and_then(|at| animation::seconds_at(at, elapsed)),
                })
            })
            .collect()
    }
}

/// Device, host and ID of a session.
type Session = (String, String, String);

/// Which boat belongs to which session, so the others stay put as they come and go.
#[derive(Default)]
pub(super) struct Moorings {
    pub(super) slots: BTreeMap<Session, usize>,
    more: usize,
}

impl Moorings {
    pub(super) fn update<'a>(&mut self, working: impl Iterator<Item = &'a Event>, room: usize) {
        let working: Vec<Session> = working
            .map(|event| {
                (
                    event.device.clone(),
                    event.host.clone(),
                    event.session.clone(),
                )
            })
            .collect();
        self.slots
            .retain(|session, slot| *slot < room && working.contains(session));
        for session in &working {
            if self.slots.len() == room {
                break;
            }
            if !self.slots.contains_key(session) {
                // Its own place if that is free, else the next one.
                let wanted = hash(session) as usize % room;
                let taken = |slot: &usize| self.slots.values().any(|other| other == slot);
                let mut slots = (0..room).map(|i| (wanted + i) % room);
                if let Some(slot) = slots.find(|slot| !taken(slot)) {
                    self.slots.insert(session.clone(), slot);
                }
            }
        }
        self.more = working.len() - self.slots.len();
    }

    pub(super) fn boats(&self) -> Boats {
        Boats {
            slots: self.slots.values().copied().collect(),
            more: self.more,
        }
    }
}

/// The same number for the same session in every run, by FNV-1a.
fn hash((device, host, session): &Session) -> u32 {
    let bytes = [device, host, session]
        .into_iter()
        .flat_map(|part| part.bytes().chain([0]));
    bytes.fold(0x811c_9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}
