/// Adds two numbers.
///
/// ```
/// assert_eq!(calm::add(1, 2), 3);
/// ```
pub fn add(a: u32, b: u32) -> u32 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds() {
        assert_eq!(add(2, 2), 4);
    }

    #[test]
    #[ignore = "needs a scale"]
    fn weighs() {}
}
