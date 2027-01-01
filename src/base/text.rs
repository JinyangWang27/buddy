//! Text that is safe to show, and how long ago something was in words.

use super::time::{DAY, MINUTE};

/// Text from a log may come from another device. Nothing in it may control the terminal or change the order
/// in which the rest of the line is shown. Every text from a log goes through here before it is shown.
///
/// `base::names::parse_name` still accepts the direction characters: if this version refused a hatch or a rename
/// that an older one counts, two devices could name different Buddies.
pub fn clean(text: &str) -> String {
    text.replace(|c: char| c.is_control() || is_direction(c), "?")
}

/// The characters with the Unicode property `Bidi_Control`. They are invisible and set the direction of the
/// text around them. The other invisible ones (category Cf) stay, because names need them: U+200D joins the
/// parts of an emoji, and U+200C keeps letters apart, for example in Persian.
fn is_direction(c: char) -> bool {
    matches!(
        c,
        // The marks.
        '\u{61c}' | '\u{200e}' | '\u{200f}'
        // The embeddings and overrides, and the end of either.
        | '\u{202a}'..='\u{202e}'
        // The isolates and their end.
        | '\u{2066}'..='\u{2069}'
    )
}

/// A text of at most that many characters. One that was longer ends in `…`, without a space or another `…` before it.
pub fn cut(text: &str, longest: usize) -> String {
    if text.chars().count() <= longest {
        return text.into();
    }
    let start: String = text.chars().take(longest.saturating_sub(1)).collect();
    let start = start.trim_end_matches(|c: char| c.is_whitespace() || c == '…');
    format!("{start}…")
}

/// How long something took, from milliseconds. `None` for less than a minute.
pub fn span(time: u64) -> Option<String> {
    match time / MINUTE {
        0 => None,
        minutes @ 1..60 => Some(format!("{minutes}m")),
        minutes => Some(format!("{}h", minutes / 60)),
    }
}

/// How long ago something was, from milliseconds.
pub fn ago(age: u64) -> String {
    span(age).map_or_else(|| "just now".into(), |span| format!("{span} ago"))
}

/// The same for what can be years old.
pub fn days_ago(age: u64) -> String {
    match age / DAY {
        0 => ago(age),
        1 => "1 day ago".into(),
        days => format!("{days} days ago"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_leaves_one_mark_and_no_space_before_it() {
        for (text, longest, expected) in [
            ("abcdef", 6, "abcdef"),
            ("abcdefg", 6, "abcde…"),
            ("abcd efg", 6, "abcd…"),
            // It was cut before.
            ("abcd… · efg", 6, "abcd…"),
            ("abc …  · efg", 6, "abc…"),
            ("abcde…", 6, "abcde…"),
            ("……………", 2, "…"),
        ] {
            assert_eq!(cut(text, longest), expected, "{text:?}");
        }
    }

    #[test]
    fn cleaning_keeps_joined_characters() {
        // A family, a Persian word, and Hebrew letters, which have a direction of their own.
        for name in ["👨\u{200d}👩\u{200d}👧", "می\u{200c}خواهم", "שלום"] {
            assert_eq!(clean(name), name);
        }
    }
}
