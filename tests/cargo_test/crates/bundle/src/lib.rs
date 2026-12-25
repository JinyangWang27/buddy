/// All of these compile, so rustdoc puts them into one program, except for the one that wants to be alone.
///
/// ```
/// assert_eq!(bundle::one(), 2);
/// ```
///
/// ```
/// assert_eq!(bundle::one(), 1);
/// ```
///
/// ```standalone_crate
/// assert_eq!(bundle::one(), 1);
/// ```
pub fn one() -> u32 {
    1
}

#[test]
fn is_one() {
    assert_eq!(one(), 1);
}
