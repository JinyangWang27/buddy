//! The key that does from any app what a click on the pet does. What the user writes in the settings is read here, and
//! `platform` in the app takes the key from the system.

use std::fmt;

use crate::text;

/// Three keys to hold, so that hardly any app has it. Not Ctrl and Alt together, which VoiceOver goes by.
#[cfg(target_os = "macos")]
pub const DEFAULT: &str = "Ctrl+Shift+Cmd+B";
/// Windows keeps what is pressed with its own key for itself.
#[cfg(not(target_os = "macos"))]
pub const DEFAULT: &str = "Ctrl+Alt+Shift+B";

/// Whether the app can take a key from all others. On Wayland, only the compositor can.
pub const CAN_TAKE: bool = cfg!(any(windows, target_os = "macos"));

/// The other keys with a name. Media keys are not among them: on macOS, listening to those needs a permission.
const NAMED: &[&str] = &[
    "Space", "Up", "Down", "Left", "Right", "Home", "End", "PageUp", "PageDown",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Shortcut {
    held: Vec<Held>,
    key: String,
}

/// In the order in which both systems write them.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Held {
    Ctrl,
    Alt,
    Shift,
    Cmd,
}

impl Held {
    fn of(word: &str) -> Option<Self> {
        Some(match word.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => Self::Ctrl,
            "alt" | "option" => Self::Alt,
            "shift" => Self::Shift,
            "cmd" | "command" | "win" | "super" => Self::Cmd,
            _ => return None,
        })
    }

    fn word(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
            Self::Cmd => "Cmd",
        }
    }

    fn sign(self) -> &'static str {
        match self {
            Self::Ctrl => "⌃",
            Self::Alt => "⌥",
            Self::Shift => "⇧",
            Self::Cmd => "⌘",
        }
    }
}

impl Shortcut {
    /// Reads a key such as `Ctrl+Alt+B`, or says what is wrong with it.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut words: Vec<&str> = text.split('+').map(str::trim).collect();
        let last = words.pop().unwrap_or_default();
        let key = key(last).ok_or_else(|| {
            "it has to end in a letter, a digit, F1 to F20, Space, an arrow such as Up, Home, End, PageUp or PageDown"
                .to_string()
        })?;
        let mut held = words
            .into_iter()
            .map(|word| {
                Held::of(word)
                    .ok_or("only Ctrl, Alt, Shift and Cmd or Win can stand before the key")
            })
            .collect::<Result<Vec<_>, _>>()?;
        held.sort_unstable();
        held.dedup();
        // With Alt, letters and digits write characters on a Mac, and on some keyboards common ones such as `@`.
        let is_with = |some: &[Held]| held.iter().any(|held| some.contains(held));
        if key.len() == 1 && !is_with(&[Held::Ctrl, Held::Cmd]) {
            return Err(
                "a letter or a digit needs Ctrl or Cmd, or you could not type with it in any app"
                    .into(),
            );
        }
        if NAMED.contains(&key.as_str()) && !is_with(&[Held::Ctrl, Held::Alt, Held::Cmd]) {
            return Err("it needs Ctrl, Alt or Cmd, or you could not use it in any app".into());
        }
        Ok(Self { held, key })
    }

    /// As the menu shows it: with the signs of a Mac there, and in words elsewhere.
    pub fn shown(&self) -> String {
        if cfg!(target_os = "macos") {
            let signs: String = self.held.iter().map(|held| held.sign()).collect();
            signs + &self.key
        } else {
            self.to_string().replace("Cmd", "Win")
        }
    }
}

/// As in the settings.
impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for held in &self.held {
            write!(f, "{}+", held.word())?;
        }
        f.write_str(&self.key)
    }
}

/// The key as Buddy writes it, if it is one.
fn key(word: &str) -> Option<String> {
    let upper = word.to_ascii_uppercase();
    let is_one = word.len() == 1 && word.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if is_one || is_function(&upper) {
        return Some(upper);
    }
    let named = NAMED.iter().find(|name| name.eq_ignore_ascii_case(word));
    named.map(ToString::to_string)
}

fn is_function(key: &str) -> bool {
    (1..=20).any(|number| key == format!("F{number}"))
}

/// The item in the menu. `works` is false if it is turned on and the system did not give the key.
pub fn title(shortcut: Option<&Shortcut>, works: bool) -> String {
    let key = shortcut.map_or_else(|| "a key".into(), Shortcut::shown);
    let but = if works { "" } else { " (does not work now)" };
    format!("Next session with {key}{but}")
}

/// The line beside the pet while the key is turned on and does not work.
pub fn complaint(shortcut: Result<&Shortcut, &str>, why: &str) -> String {
    let what = match shortcut {
        Ok(shortcut) => format!(
            "The key {} for the next session does not work",
            shortcut.shown()
        ),
        Err(said) => format!(
            "\"{}\" in the settings is no key for the next session",
            text::clean(said, 40)
        ),
    };
    let advice = if CAN_TAKE {
        "Set another one as shortcut in the settings, or turn it off in the menu"
    } else {
        "Take shortcut_on out of the settings"
    };
    format!("{what}: {why}. {advice}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_read_however_it_is_written() {
        for text in ["Ctrl+Alt+Cmd+B", "cmd + option+control+b", "Win+Ctrl+Alt+b"] {
            assert_eq!(Shortcut::parse(text).unwrap().to_string(), "Ctrl+Alt+Cmd+B");
        }
        for text in ["F13", "Shift+F5", "Alt+Space", "Ctrl+PageDown", "Ctrl+7"] {
            assert_eq!(Shortcut::parse(text).unwrap().to_string(), text);
        }
        let default = Shortcut::parse(DEFAULT).unwrap();
        assert_eq!(default.to_string(), DEFAULT);
        let shown = if cfg!(target_os = "macos") {
            "⌃⇧⌘B"
        } else {
            DEFAULT
        };
        assert_eq!(default.shown(), shown);
    }

    #[test]
    fn a_key_that_the_user_types_with_is_refused() {
        for text in ["B", "Shift+B", "Alt+L", "Alt+Shift+7", "Space", "Shift+Up"] {
            let why = Shortcut::parse(text).unwrap_err();
            assert!(why.contains("in any app"), "{text}: {why}");
        }
        for text in [
            "",
            "Ctrl",
            "Ctrl+",
            "+B",
            "Ctrl+B+C",
            "Ctrl+B+Alt",
            "Ctrl+MediaPlayPause",
            "Ctrl+F21",
            "Ctrl+é",
        ] {
            assert!(Shortcut::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn the_menu_names_the_key_and_whether_it_works() {
        let shortcut = Shortcut::parse("Ctrl+F5").unwrap();
        let shown = shortcut.shown();
        assert_eq!(
            title(Some(&shortcut), true),
            format!("Next session with {shown}")
        );
        assert_eq!(
            title(Some(&shortcut), false),
            format!("Next session with {shown} (does not work now)")
        );
        assert_eq!(
            title(None, false),
            "Next session with a key (does not work now)"
        );
    }

    #[test]
    fn a_complaint_names_the_key_or_what_the_settings_say_instead() {
        let shortcut = Shortcut::parse("Ctrl+F5").unwrap();
        let taken = complaint(Ok(&shortcut), "another app has it");
        let start = format!("The key {} for the next session does", shortcut.shown());
        assert!(taken.starts_with(&start), "{taken}");
        assert!(taken.contains("work: another app has it. "), "{taken}");
        let empty = complaint(Err(""), "it has no end");
        assert!(
            empty.starts_with("\"\" in the settings is no key"),
            "{empty}"
        );
    }
}
