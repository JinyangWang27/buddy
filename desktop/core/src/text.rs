//! Text from the stream that is shown as it is, such as the name of the Buddy.

/// Most characters of a name, as in the mod.
pub const LONGEST_NAME: usize = 32;
/// Most characters of a line in a bubble.
pub const LONGEST_LINE: usize = 200;

/// Characters that change the direction of the text around them. A name could otherwise turn the title or a menu.
fn turns_direction(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// Without control characters and those that turn the direction of text, trimmed and cut to `longest` characters.
pub fn clean(text: &str, longest: usize) -> String {
    let kept: String = text
        .chars()
        .filter(|c| !c.is_control() && !turns_direction(*c))
        .collect();
    kept.trim().chars().take(longest).collect()
}

/// The name of the Buddy for a title or a menu. `None` if nothing is left of it.
pub fn name(text: &str) -> Option<String> {
    Some(clean(text, LONGEST_NAME)).filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_loses_what_could_disturb_where_it_is_shown() {
        assert_eq!(name(" Levey ").as_deref(), Some("Levey"));
        assert_eq!(name("a\u{1b}[2Jb").as_deref(), Some("a[2Jb"));
        assert_eq!(name("\u{202E}olleh").as_deref(), Some("olleh"));
        assert_eq!(name("x".repeat(40).as_str()), Some("x".repeat(32)));
        assert_eq!(name("é".repeat(40).as_str()).unwrap().chars().count(), 32);
        for nothing in ["", "  ", "\n\u{2066}"] {
            assert_eq!(name(nothing), None, "{nothing:?}");
        }
    }
}
