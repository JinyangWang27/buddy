#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn a_is_wrong() {
        sleep(Duration::from_millis(200));
        // Not captured, as what a child process writes.
        std::io::stdout().write_all(b"noise ").unwrap();
        panic!("wrong");
    }

    #[test]
    fn b_aborts() {
        sleep(Duration::from_millis(600));
        std::process::abort();
    }

    #[test]
    fn c_is_fine() {}

    #[test]
    fn d_is_fine() {}
}
