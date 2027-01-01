//! Which species there are, and what each is called on the command line and in the logs. How they look is in
//! `appearance::art`.

use clap::ValueEnum;
use serde::{Deserialize, Serialize};

/// One species for each of the five elements, and a dragon that belongs to none of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Species {
    /// Metal: a little bell with a golden ring
    Glint,
    /// Wood: a seedling with a leaf
    #[default]
    Sprout,
    /// Water: a droplet with a curl
    Ripple,
    /// Fire: a warm coal with a flame
    Ember,
    /// Earth: a stone balancing smaller stones
    Pebble,
    /// Beyond the five elements: a little Chinese dragon with antlers and a long tail
    Dragon,
}

impl Species {
    /// Its name on the command line and in the logs. It must never change.
    pub fn key(self) -> String {
        self.to_possible_value()
            .map_or_else(String::new, |value| value.get_name().into())
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::from_str(key, false).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_in_the_logs_stay_as_they_are() {
        let keys = Species::value_variants()
            .iter()
            .map(|species| species.key());
        let expected = ["glint", "sprout", "ripple", "ember", "pebble", "dragon"];
        assert!(keys.eq(expected));
        for key in expected {
            assert_eq!(Species::from_key(key).unwrap().key(), key);
        }
    }
}
