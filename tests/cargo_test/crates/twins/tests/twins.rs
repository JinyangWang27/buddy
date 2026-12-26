#[test]
fn dies() {
    std::process::abort();
}

#[test]
fn leaves() {
    std::process::exit(101);
}
