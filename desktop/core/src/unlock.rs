//! What the levels of the Buddy unlock for the pet. How XP becomes a level is up to the CLI. What a level is good for on
//! the desktop is here.
//!
//! **A further reward is one more variant, in `ALL` and with its level and name.** The settings keep it from then on, and
//! the pet tells of it when the level rises. Whatever it unlocks asks `Settings::has`.

use serde::{Deserialize, Serialize};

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

/// What the pet tells beside a level that has just risen, about what it unlocked.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub level: u64,
    pub text: String,
}

impl News {
    /// `None` if the level unlocked nothing.
    pub fn new(level: u64, rewards: &[Reward]) -> Option<Self> {
        let names: Vec<_> = rewards.iter().map(|reward| reward.name()).collect();
        (!names.is_empty()).then(|| Self {
            level,
            text: format!("{} unlocked", names.join(" and ")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_news_name_all_that_was_unlocked() {
        let text = |rewards: &[Reward]| News::new(10, rewards).map(|news| news.text);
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
}
