//! The sizes of the pet: how high each one is, what unlocks it, and the bounds for any size between them.

use serde::{Deserialize, Serialize};

use crate::unlock::Reward;

/// The smallest and the largest height, in points.
pub const LEAST: u32 = Size::Small.height();
pub const MOST: u32 = Size::Large.height();

/// From the smallest to the largest.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// What unlocks it. `None` for the one that every pet has.
    pub fn reward(self) -> Option<Reward> {
        match self {
            Self::Small => None,
            Self::Medium => Some(Reward::MediumSize),
            Self::Large => Some(Reward::LargeSize),
        }
    }

    /// As in the menu.
    pub fn title(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    /// The height the pet aims for, in CSS pixels.
    pub const fn height(self) -> u32 {
        match self {
            Self::Small => 64,
            Self::Medium => 96,
            Self::Large => 128,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_size_aims_for_a_height() {
        let heights = [Size::Small, Size::Medium, Size::Large].map(Size::height);
        assert_eq!(heights, [64, 96, 128]);
    }
}
