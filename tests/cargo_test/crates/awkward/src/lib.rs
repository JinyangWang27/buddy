//! All of this passes, with words of failure in places where they are harmless.

pub struct Basket<'a, T>(pub &'a [T]);

impl<'a, T> Basket<'a, T> {
    /// ```
    /// assert!(awkward::Basket::<u8>(&[]).is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

pub trait Weigh {
    fn weight(&self) -> u32;
}

impl Weigh for [u8; 3] {
    /// ```
    /// use awkward::Weigh;
    /// assert_eq!([1, 2, 3].weight(), 6);
    /// ```
    fn weight(&self) -> u32 {
        self.iter().map(|n| u32::from(*n)).sum()
    }
}

impl Weigh for &(u8, u8) {
    /// ```
    /// use awkward::Weigh;
    /// assert_eq!((&(1, 2)).weight(), 3);
    /// ```
    fn weight(&self) -> u32 {
        u32::from(self.0) + u32::from(self.1)
    }
}

pub fn unused() {
    let failed = 1;
}

#[cfg(test)]
mod tests {
    #[test]
    fn says_what_failed() {}

    #[test]
    #[ignore = "the server failed last week"]
    fn asks_the_server() {}
}
