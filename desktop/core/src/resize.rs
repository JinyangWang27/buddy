//! Any size between small and large, which the user gives the pet with the mouse: `Any size…` in the menu, and then the pet
//! is pulled up or pushed down. Its feet stay, and its head goes with the cursor.
//!
//! While that lasts, the window keeps room for the largest pet, so that nothing but the pet changes.

use crate::settings::Size;

/// The smallest and the largest height, in points.
pub const LEAST: u32 = Size::Small.height();
pub const MOST: u32 = Size::Large.height();

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resizing {
    /// The height it began with.
    before: u32,
    height: u32,
    /// Where the cursor was when it took hold of the pet, from the top, and how many of its units make a point of the page.
    /// `None` until then.
    grip: Option<(f64, f64)>,
}

impl Resizing {
    pub fn new(height: u32) -> Self {
        Self {
            before: height,
            height,
            grip: None,
        }
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn is_pulled(&self) -> bool {
        self.grip.is_some()
    }

    /// Takes hold of the pet with the cursor at this height. A point of the page has `unit` of those of the cursor.
    pub fn grab(&mut self, y: f64, unit: f64) {
        self.grip = Some((y, unit));
    }

    /// The cursor is there now. Whether the pet has another height by that.
    pub fn pull(&mut self, y: f64) -> bool {
        let Some((grip, unit)) = self.grip else {
            return false;
        };
        let height = f64::from(self.before) + (grip - y) / unit;
        let height = height.round().clamp(LEAST.into(), MOST.into()) as u32;
        std::mem::replace(&mut self.height, height) != height
    }

    /// The hand is gone without a release. The pet waits for the next one, as high as before.
    pub fn let_go(&mut self) {
        *self = Self::new(self.before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_goes_with_the_cursor_between_small_and_large() {
        let mut resizing = Resizing::new(96);
        // Nobody holds it yet.
        assert!(!resizing.pull(10.0));
        resizing.grab(500.0, 1.0);
        assert!(!resizing.pull(500.0));
        assert!(resizing.pull(489.6));
        assert_eq!(resizing.height(), 106);
        assert!(resizing.pull(0.0));
        assert_eq!(resizing.height(), 128);
        assert!(!resizing.pull(-50.0));
        // Back from there, it follows at once where the cursor passes.
        assert!(resizing.pull(510.0));
        assert_eq!(resizing.height(), 86);
        resizing.pull(900.0);
        assert_eq!(resizing.height(), 64);
        resizing.let_go();
        assert_eq!((resizing.height(), resizing.is_pulled()), (96, false));
        // On Windows with a larger text size, the page is drawn larger.
        resizing.grab(500.0, 1.5);
        resizing.pull(485.0);
        assert_eq!(resizing.height(), 106);
    }
}
