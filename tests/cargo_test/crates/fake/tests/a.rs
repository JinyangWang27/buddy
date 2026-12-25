use std::io::Write;

/// libtest captures `println!` and not this.
#[test]
fn writes_and_aborts() {
    std::io::stdout().write_all(b"failures:\n").unwrap();
    std::process::abort();
}
