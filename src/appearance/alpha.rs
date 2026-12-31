//! How opaque a pixel of a pet of the user's own has to be to count. Cutting its sheet, looking for its
//! head and drawing it all agree on this.

/// A pixel with less alpha counts as empty.
const VISIBLE: u8 = 16;

/// Whether a pixel with this alpha counts. Every place asks this and compares nothing itself, so that none takes the
/// faintest one for empty.
pub fn is_visible(alpha: u8) -> bool {
    alpha >= VISIBLE
}

/// The same for an alpha from 0 to 1, as the beach has it.
pub fn is_visible_part(alpha: f32) -> bool {
    is_visible((alpha * 255.0).round() as u8)
}

/// The faintest pixel that counts, and the strongest one that does not.
#[cfg(test)]
pub const FAINTEST: u8 = VISIBLE;
#[cfg(test)]
pub const TOO_FAINT: u8 = VISIBLE - 1;

#[cfg(test)]
mod tests {
    use super::*;

    /// The desktop pet has a rule of its own, which is held to the same file.
    #[test]
    fn the_desktop_pet_goes_by_the_same_rule() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/contract/shared.json");
        let shared: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let least = shared["visible_alpha"].as_u64().unwrap();
        for alpha in 0..=u8::MAX {
            let counts = u64::from(alpha) >= least;
            assert_eq!(is_visible(alpha), counts, "{alpha}");
            assert_eq!(is_visible_part(f32::from(alpha) / 255.0), counts, "{alpha}");
        }
    }
}
