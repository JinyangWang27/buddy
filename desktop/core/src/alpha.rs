//! How opaque a pixel of the pet has to be to count as drawn. The mouse, the icon and the effects of the page agree on
//! this with each other and with the CLI, where it is `appearance::alpha`.

/// A pixel with less alpha counts as empty. `tests/contract/shared.json` holds it for all of them.
const VISIBLE: u8 = 16;

/// Whether a pixel with this alpha counts as drawn.
pub fn is_visible(alpha: u8) -> bool {
    alpha >= VISIBLE
}
