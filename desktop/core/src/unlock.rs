//! What the levels of the Buddy unlock for the pet. How XP becomes a level is up to the CLI. What a level is good for on
//! the desktop is here.
//!
//! **A further reward is one more variant, in `ALL` and with its level and name.** The settings keep it from then on, and
//! the pet tells of it when the level rises. Whatever it unlocks asks `Settings::has`.

use serde::{Deserialize, Serialize};

use crate::settings::Settings;
use crate::stream::{Evolution, Level};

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
    pub milestone: Option<String>,
    /// The evolution of that milestone was ready then.
    pub can_evolve: bool,
    pub unlocked: Option<String>,
}

impl News {
    /// Takes the level of now, unlocks in the settings what it has, and says whether any of that is new. It is asked
    /// with every line of the stream, of which only the first after a rise unlocks anything. So what is kept of a rise
    /// stays until the next one.
    pub fn follow(kept: &mut Option<Self>, level: &Level, settings: &mut Settings) -> bool {
        let new = settings.reach(level.level);
        let is_kept = kept.as_ref().is_some_and(|news| news.level == level.level);
        // What a view finds at its start is no news.
        if level.rose && !is_kept {
            *kept = Self::new(level, &new);
        }
        !new.is_empty()
    }

    /// `None` if there is neither.
    fn new(level: &Level, rewards: &[Reward]) -> Option<Self> {
        let names: Vec<_> = rewards.iter().map(|reward| reward.name()).collect();
        let unlocked = (!names.is_empty()).then(|| format!("{} unlocked", names.join(" and ")));
        (level.milestone.is_some() || unlocked.is_some()).then(|| Self {
            level: level.level,
            milestone: level.milestone.clone(),
            can_evolve: level.can_evolve,
            unlocked,
        })
    }

    /// As in `Evolution ready · large size unlocked`. `ready` are the evolutions that are ready now: another device may
    /// have done this one meanwhile.
    pub fn text(&self, ready: &[Evolution]) -> String {
        let milestone = self.milestone.as_ref().map(|name| {
            let is_ready = self.can_evolve && ready.iter().any(|next| next.milestone == *name);
            format!("{name}{}", if is_ready { " ready" } else { "" })
        });
        let parts: Vec<_> = milestone.into_iter().chain(self.unlocked.clone()).collect();
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::place::Sides;
    use crate::stream::Stream;
    use crate::view::{Facts, Texts, view};

    fn level(milestone: Option<&str>) -> Level {
        Level {
            level: 10,
            xp: 4500,
            level_xp: 4500,
            next_level_xp: 5500,
            rose: true,
            milestone: milestone.map(Into::into),
            can_evolve: false,
        }
    }

    #[test]
    fn the_news_name_all_that_was_unlocked() {
        let text = |rewards: &[Reward]| News::new(&level(None), rewards).map(|news| news.text(&[]));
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

    /// The pet of a stream whose level rises, as the app has it.
    struct Pet {
        stream: Stream,
        settings: Settings,
        kept: Option<News>,
    }

    impl Pet {
        fn new() -> Self {
            let settings = Settings {
                unlocked: Some(Vec::new()),
                ..Settings::default()
            };
            Self {
                stream: Stream::new(1, Instant::now()),
                settings,
                kept: None,
            }
        }

        /// Takes a `level` line with this after the numbers. Whether it unlocked anything, and what the page is told.
        fn take(&mut self, level: u64, rose: &str) -> (bool, Option<String>) {
            let start = 50 * level * (level - 1);
            let next = start + 100 * level;
            let numbers = format!(
                r#""level":{level},"xp":{start},"level_xp":{start},"next_level_xp":{next}"#
            );
            let line = format!(r#"{{"v":1,"type":"level",{numbers},{rose}}}"#);
            assert!(self.stream.take(line.as_bytes()).view, "{line}");
            self.follow()
        }

        fn follow(&mut self) -> (bool, Option<String>) {
            let level = self.stream.level.clone().unwrap();
            let is_new = News::follow(&mut self.kept, &level, &mut self.settings);
            let view = view(&Facts {
                stream: &self.stream,
                news: self.kept.as_ref(),
                texts: Texts::default(),
                sides: Sides::default(),
                canvas: None,
                is_dragged: false,
                resizing: None,
                pet_height: self.settings.pet_height(),
            });
            (is_new, view.news)
        }
    }

    #[test]
    fn the_page_is_told_the_milestone_of_a_rise() {
        let mut pet = Pet::new();
        // At the start it is no news, whatever that unlocks.
        assert_eq!(pet.take(4, r#""rose":false"#), (false, None));
        let growth = Some("Growth · medium size unlocked".to_string());
        let rise = r#""rose":true,"milestone":"Growth""#;
        assert_eq!(pet.take(5, rise), (true, growth.clone()));
        assert!(pet.settings.has(Reward::MediumSize));
        // The next picture, and then more XP, which says nothing of a milestone.
        assert_eq!(pet.follow(), (false, growth.clone()));
        assert_eq!(pet.take(5, r#""rose":false"#), (false, growth));
        assert_eq!(pet.take(6, r#""rose":true"#), (false, None));
    }

    #[test]
    fn a_milestone_that_unlocks_nothing_reaches_the_page_too() {
        let mut pet = Pet::new();
        assert_eq!(pet.take(29, r#""rose":false"#), (true, None));
        let ascended = Some("First Ascension".to_string());
        let rise = r#""rose":true,"milestone":"First Ascension""#;
        assert_eq!(pet.take(30, rise), (false, ascended.clone()));
        assert_eq!(pet.follow(), (false, ascended));
    }

    #[test]
    fn a_milestone_is_ready_until_it_is_evolved() {
        let form = |key: &str, ready: &str| {
            format!(
                r##"{{"v":1,"type":"form","key":"{key}","title":"","glow":0,"aura":0,"particles":0,"rim":"#ffffff","halo":"#ffffff","colors":["#ffffff","#ffffff"]{ready}}}"##
            )
        };
        let mut pet = Pet::new();
        pet.take(9, r#""rose":false"#);
        let frame = r#"{"v":1,"type":"frame","width":1,"height":1,"pixels":"AAAAAA=="}"#;
        pet.stream.take(frame.as_bytes());
        // As the stream sends them: the form comes before the level.
        let ready = r#","ready":[{"key":"evolved","title":"Evolved","milestone":"Evolution"}]"#;
        pet.stream.take(form("hatchling", ready).as_bytes());
        let rise = r#""rose":true,"milestone":"Evolution","can_evolve":true"#;
        let text = Some("Evolution ready · large size unlocked".to_string());
        assert_eq!(pet.take(10, rise), (true, text));
        // Another device's evolution arrives.
        pet.stream.take(form("evolved", "").as_bytes());
        let text = Some("Evolution · large size unlocked".to_string());
        assert_eq!(pet.follow(), (false, text));

        // A form that the Buddy has evolved to already.
        let mut pet = Pet::new();
        pet.take(29, r#""rose":false"#);
        let rise = r#""rose":true,"milestone":"First Ascension""#;
        assert_eq!(pet.take(30, rise).1.as_deref(), Some("First Ascension"));
    }

    #[test]
    fn a_milestone_is_named_before_what_was_unlocked() {
        let text = |name, rewards: &[Reward]| {
            News::new(&level(Some(name)), rewards).map(|news| news.text(&[]))
        };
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
