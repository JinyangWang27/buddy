//! What the levels of the Buddy unlock for the pet. How XP becomes a level is up to the CLI. What a level is good for on
//! the desktop is here.
//!
//! **A further reward is one more variant, in `ALL` and with its level and name.** The settings keep it from then on, and
//! the pet tells of it when the level rises. Whatever it unlocks asks `Settings::has`.

use serde::{Deserialize, Serialize};

use crate::stream::Level;

/// Its name in the settings must stay, or whoever has it loses it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reward {
    MediumSize,
    LargeSize,
    /// Every one between small and large.
    AnySize,
}

impl Reward {
    pub const ALL: [Self; 3] = [Self::MediumSize, Self::LargeSize, Self::AnySize];

    /// The first level that has it.
    pub fn level(self) -> u64 {
        match self {
            Self::MediumSize => 5,
            Self::LargeSize => 10,
            Self::AnySize => 20,
        }
    }

    /// As in `Level 5 · medium size unlocked`.
    fn name(self) -> &'static str {
        match self {
            Self::MediumSize => "medium size",
            Self::LargeSize => "large size",
            Self::AnySize => "any size",
        }
    }
}

/// What the pet tells beside a level that has just risen: the milestone that it crossed, and what it unlocked.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub level: u64,
    pub text: String,
}

impl News {
    /// Takes the level of now, with what it has just unlocked. It is asked with every line of the stream, of which only
    /// the first after a rise unlocks anything. So what is kept of a rise stays until the next one.
    pub fn follow(kept: &mut Option<Self>, level: &Level, rewards: &[Reward]) {
        let is_kept = kept.as_ref().is_some_and(|news| news.level == level.level);
        // What a view finds at its start is no news.
        if level.rose && !is_kept {
            *kept = Self::new(level.level, level.milestone.as_deref(), rewards);
        }
    }

    /// `None` if there is neither.
    fn new(level: u64, milestone: Option<&str>, rewards: &[Reward]) -> Option<Self> {
        let names: Vec<_> = rewards.iter().map(|reward| reward.name()).collect();
        let unlocked = (!names.is_empty()).then(|| format!("{} unlocked", names.join(" and ")));
        let parts: Vec<_> = milestone
            .map(Into::into)
            .into_iter()
            .chain(unlocked)
            .collect();
        (!parts.is_empty()).then(|| Self {
            level,
            text: parts.join(" · "),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_news_name_all_that_was_unlocked() {
        let text = |rewards: &[Reward]| News::new(10, None, rewards).map(|news| news.text);
        assert_eq!(text(&[]), None);
        assert_eq!(
            text(&[Reward::LargeSize]).as_deref(),
            Some("large size unlocked")
        );
        // Several levels at once, as after a sync.
        assert_eq!(
            text(&[Reward::MediumSize, Reward::LargeSize]).as_deref(),
            Some("medium size and large size unlocked")
        );
    }

    #[test]
    fn news_stay_until_the_next_rise() {
        let level = |level, rose, milestone: Option<&str>| Level {
            level,
            xp: 0,
            level_xp: 0,
            next_level_xp: 1,
            rose,
            milestone: milestone.map(Into::into),
        };
        let mut kept = None;
        let mut follow = |level: Level, rewards: &[Reward]| {
            News::follow(&mut kept, &level, rewards);
            kept.as_ref().map(|news| news.text.clone())
        };
        // At the start, whatever that unlocks.
        assert_eq!(follow(level(4, false, None), &[Reward::MediumSize]), None);
        let growth = Some("Growth · medium size unlocked".to_string());
        let rise = level(5, true, Some("Growth"));
        assert_eq!(follow(rise.clone(), &[Reward::MediumSize]), growth);
        // The next picture, and then more XP, which says nothing of a milestone.
        assert_eq!(follow(rise, &[]), growth);
        assert_eq!(follow(level(5, false, None), &[]), growth);
        assert_eq!(follow(level(6, true, None), &[]), None);
        let ascended = level(30, true, Some("First Ascension"));
        assert_eq!(follow(ascended, &[]).as_deref(), Some("First Ascension"));
    }

    #[test]
    fn a_milestone_is_named_before_what_was_unlocked() {
        let text =
            |name, rewards: &[Reward]| News::new(5, Some(name), rewards).map(|news| news.text);
        assert_eq!(
            text("Growth", &[Reward::MediumSize]).as_deref(),
            Some("Growth · medium size unlocked")
        );
        // Most of them unlock no size, and neither does one whose size is there already.
        assert_eq!(
            text("First Ascension", &[]).as_deref(),
            Some("First Ascension")
        );
    }
}
