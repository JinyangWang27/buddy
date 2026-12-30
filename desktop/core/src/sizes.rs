//! The submenu of the sizes, which follows the settings alone.

use crate::menu::{Choice, Entry, Submenu};
use crate::settings::{Settings, Size};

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
        let title = size.title();
        match size.reward().filter(|_| !settings.can_have(size)) {
            Some(reward) => Entry::Text(format!("{title} (from level {})", reward.level())),
            None => Entry::Choice {
                choice: Choice::Size(size),
                text: title.into(),
                mark: Some(settings.size == size),
            },
        }
    }));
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
                Entry::Text(text) => format!("gray: {text}"),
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
                "-",
                hint,
            ]
        );
        settings.all_sizes = Some(true);
        let open = ["Grow with the level", "-", "✓ Small", "Medium", "Large"];
        assert_eq!(told(&settings), open);
    }
}
