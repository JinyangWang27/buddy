//! What a name and an ID may look like, wherever they come from.

use uuid::Uuid;

/// Longest name of a device or a Buddy in characters.
const LONGEST_NAME: usize = 32;

/// Whether a text has the shape of the IDs Buddy makes.
pub fn is_id(text: &str) -> bool {
    text.len() == 36 && Uuid::parse_str(text).is_ok()
}

/// Whether a text is an ID exactly as Buddy writes it. In capitals, a device ID would be another one with
/// the same file on many disks.
pub fn is_canonical_id(text: &str) -> bool {
    is_id(text) && !text.contains(|c: char| c.is_ascii_uppercase())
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
