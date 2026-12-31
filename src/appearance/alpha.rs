//! How opaque a pixel of a pet of the user's own has to be to count. Cutting its sheet, looking for its
//! head and drawing it all agree on this.

/// A pixel with less alpha counts as empty.
pub const VISIBLE: u8 = 16;

#[cfg(test)]
mod tests {
    use super::*;

    /// The desktop pet has a value of its own, which is held to the same file.
    #[test]
    fn the_desktop_pet_goes_by_the_same_value() {
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/contract/shared.json");
        let shared: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        assert_eq!(shared["visible_alpha"], VISIBLE);
    }
}
