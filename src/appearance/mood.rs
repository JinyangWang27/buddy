//! What the pet does, from the state of the sessions, and where a sheet has the frames for it.

use crate::events::State;

use super::nap;

/// What the pet is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood {
    #[default]
    Idle,
    Waiting,
    Working,
    Review,
    Napping,
}

impl Mood {
    pub(super) const ALL: [Self; 5] = [
        Self::Idle,
        Self::Waiting,
        Self::Working,
        Self::Review,
        Self::Napping,
    ];

    /// What the pet does while the sessions are in this state.
    pub fn of(state: &State, now: u64) -> Self {
        let has_finished = state.bottles(now).iter().any(|bottle| !bottle.needs_you());
        Self::new(
            state.needs_you(now),
            state.is_napping(now),
            has_finished,
            state.working(now) > 0,
        )
    }

    /// What needs the user comes first: a blocked session, then a result nobody has looked at. After a while
    /// without any news, that result does not keep the pet awake.
    fn new(is_waiting: bool, is_napping: bool, has_finished: bool, is_working: bool) -> Self {
        if is_waiting {
            Self::Waiting
        } else if is_napping {
            Self::Napping
        } else if has_finished {
            Self::Review
        } else if is_working {
            Self::Working
        } else {
            Self::Idle
        }
    }

    pub(super) fn row(self) -> usize {
        match self {
            // The layout has no row for a nap.
            Self::Idle | Self::Napping => 0,
            Self::Waiting => 6,
            Self::Working => 7,
            Self::Review => 8,
        }
    }

    /// How long one frame stays, and how long the first one rests after each round, in milliseconds.
    pub(super) fn pace(self) -> (u64, u64) {
        match self {
            Self::Idle => (250, 4000),
            Self::Waiting | Self::Working => (250, 0),
            Self::Review => (500, 0),
            Self::Napping => (nap::STEP, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_needs_the_user_comes_first() {
        for (state, mood) in [
            ((true, true, true, true), Mood::Waiting),
            ((false, true, true, false), Mood::Napping),
            ((false, true, false, false), Mood::Napping),
            ((false, false, true, true), Mood::Review),
            ((false, false, false, true), Mood::Working),
            ((false, false, false, false), Mood::Idle),
        ] {
            assert_eq!(Mood::new(state.0, state.1, state.2, state.3), mood);
        }
    }
}
