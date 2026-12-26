#[test]
fn zero() {
    assert_eq!(calm::add(0, 0), 0);
}

#[test]
fn large() {
    assert_eq!(calm::add(1000, 1), 1001);
}
