//! How opaque a pixel of a pet of the user's own has to be to count. Cutting its sheet, looking for its
//! head and drawing it all agree on this.

/// A pixel with less alpha counts as empty.
pub const VISIBLE: u8 = 16;
