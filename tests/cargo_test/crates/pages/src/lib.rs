/// One of these does not compile, so rustdoc builds each of them alone.
///
/// ```
/// assert!(true);
/// ```
///
/// ```standalone_crate
/// assert!(false, "alone");
/// ```
///
/// ```compile_fail
/// let a = 1;
/// ```
///
/// ```no_run
/// let a: u8 = "";
/// ```
///
/// ```should_panic
/// let a = 1;
/// ```
pub fn docs() {}
