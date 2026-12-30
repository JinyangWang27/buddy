//! What a name and an ID may look like, wherever they come from, and new IDs.

use uuid::Uuid;

/// Longest name of a device or a Buddy in characters.
const LONGEST_NAME: usize = 32;

pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// Whether a text has the shape of the IDs Buddy makes.
pub fn is_id(text: &str) -> bool {
    text.len() == 36 && Uuid::parse_str(text).is_ok()
}

/// Whether a text is such a prefix and a UUID.
pub fn has_id(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(is_id)
}

/// Whether a text is an ID exactly as Buddy writes it. In capitals, a device ID would be another one with
/// the same file on many disks.
pub fn is_canonical_id(text: &str) -> bool {
    is_id(text) && !text.contains(|c: char| c.is_ascii_uppercase())
}

/// What the user calls a session, short enough for a line of text. `None` if nothing is left of it. An agent may take
/// any title, so a long one is cut and not refused.
pub fn short_name(text: &str) -> Option<String> {
    let text = text.trim();
    let mut name: String = text.chars().take(LONGEST_NAME).collect();
    if text.chars().count() > LONGEST_NAME {
        name.pop();
        name.truncate(name.trim_end().len());
        name.push('…');
    }
    (!name.is_empty()).then_some(name)
}

/// The name of a device or a Buddy without the space around it, or what is wrong with it.
pub fn parse_name(text: &str) -> Result<String, &'static str> {
    let name = text.trim();
    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        return Err("expected 1 to 32 characters");
    }
    if name.contains(char::is_control) {
        return Err("control characters are not allowed");
    }
    Ok(name.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_of_a_session_is_cut_and_an_empty_one_is_none() {
        for (text, name) in [
            ("login", Some("login".into())),
            (" two words\n", Some("two words".into())),
            ("", None),
            (" \t ", None),
            (&"海".repeat(32), Some("海".repeat(32))),
            (&"海".repeat(33), Some("海".repeat(31) + "…")),
            // No space before the mark.
            (&("x".repeat(30) + " yz"), Some("x".repeat(30) + "…")),
        ] {
            assert_eq!(short_name(text), name, "{text:?}");
        }
    }
}
