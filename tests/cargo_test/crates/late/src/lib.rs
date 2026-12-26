pub fn nothing() {}

#[cfg(test)]
mod tests {
    // The word is needed to name functions of C. Nothing is done here that Rust could not check.
    unsafe extern "C" {
        safe fn atexit(check: extern "C" fn()) -> i32;
        safe fn _exit(code: i32) -> !;
    }

    /// Fails once all tests are done and told, as a check for leaks can.
    extern "C" fn check() {
        _exit(101);
    }

    #[test]
    fn a() {
        assert_eq!(atexit(check), 0);
    }
}
