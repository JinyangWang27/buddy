pub fn depth(n: u64) -> u64 {
    if n == 0 { 0 } else { 1 + std::hint::black_box(depth(std::hint::black_box(n - 1))) }
}

#[test]
fn a_is_wrong() {
    assert_eq!(depth(3), 4);
}

#[test]
fn b_never_ends() {
    assert_eq!(depth(u64::MAX), u64::MAX);
}

#[test]
fn c_is_right() {
    assert_eq!(depth(3), 3);
}
