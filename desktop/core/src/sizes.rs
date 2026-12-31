//! The submenu of the sizes, which follows the settings alone.

use crate::menu::{Choice, Entry, Submenu};
use crate::settings::Settings;
use crate::size::Size;
use crate::unlock::Reward;

/// The sizes, with the level that a locked one takes, and how to do without it.
pub fn submenu(settings: &Settings) -> Submenu {
    let mut entries = vec![
        Entry::Choice {
            choice: Choice::Grow,
            text: "Grow with the level".into(),
            mark: Some(settings.grows),
        },
        Entry::Separator,
    ];
    entries.extend(Size::ALL.map(|size| {
        let locked = size.reward().filter(|_| !settings.can_have(size));
        let is_it = settings.height.is_none() && settings.size == size;
        entry(size.title(), locked, Choice::Size(size), is_it)
    }));
    let locked = (!settings.can_resize()).then_some(Reward::AnySize);
    let is_it = settings.height.is_some();
    entries.push(entry("Any size", locked, Choice::Resize, is_it));
    if Size::ALL.iter().any(|size| !settings.can_have(*size)) {
        entries.push(Entry::Separator);
        entries.push(Entry::Text(
            "Hard to see? Set all_sizes to true in the settings".into(),
        ));
    }
    Submenu {
        title: "Size",
        entries,
    }
}

/// One that can be chosen, or in gray with what unlocks it.
fn entry(title: &str, locked: Option<Reward>, choice: Choice, is_it: bool) -> Entry {
    match locked {
        Some(reward) => Entry::Text(format!("{title} (from level {})", reward.level())),
        None => Entry::Choice {
            // The dots say that there is more to do.
            text: match choice {
                Choice::Resize => format!("{title}…"),
                _ => title.into(),
            },
            choice,
            mark: Some(is_it),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_size_says_its_level_and_cannot_be_chosen() {
        let told = |settings: &Settings| -> Vec<String> {
            let shown = |entry: &Entry| match entry {
                Entry::Choice { text, mark, .. } => match mark {
                    Some(true) => format!("✓ {text}"),
                    _ => text.clone(),
                },
                Entry::Text(text) | Entry::Held(text) => format!("gray: {text}"),
                Entry::Separator => "-".into(),
            };
            submenu(settings).entries.iter().map(shown).collect()
        };
        let mut settings = Settings {
            unlocked: Some(Vec::new()),
            grows: true,
            size: Size::Small,
            ..Settings::default()
        };
        let hint = "gray: Hard to see? Set all_sizes to true in the settings";
        assert_eq!(
            told(&settings),
            [
                "✓ Grow with the level",
                "-",
                "✓ Small",
                "gray: Medium (from level 5)",
                "gray: Large (from level 10)",
                "gray: Any size (from level 20)",
                "-",
                hint,
            ]
        );
        settings.reach(5);
        settings.choose(Size::Small);
        assert_eq!(
            told(&settings),
            [
                "Grow with the level",
                "-",
                "✓ Small",
                "Medium",
                "gray: Large (from level 10)",
                "gray: Any size (from level 20)",
                "-",
                hint,
            ]
        );
        settings.all_sizes = Some(true);
        let open = |marked: &str| {
            ["Grow with the level", "-"]
                .into_iter()
                .chain(["Small", "Medium", "Large", "Any size…"])
                .map(|text| match text == marked {
                    true => format!("✓ {text}"),
                    false => text.into(),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(told(&settings), open("Small"));
        settings.resize(100);
        assert_eq!(told(&settings), open("Any size…"));
    }
}
