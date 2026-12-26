fn main() {}

#[test]
fn is_wrong() {
    assert_eq!(1, 2);
}

#[test]
fn leaves() {
    std::process::exit(101);
}
