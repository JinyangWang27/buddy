pub fn depth(n: u64) -> u64 {
    if n == 0 { 0 } else { 1 + std::hint::black_box(depth(std::hint::black_box(n - 1))) }
}

#[test]
fn a_is_right() {
    assert_eq!(depth(3), 3);
}

#[test]
fn b_starts_a_worker() {
    std::thread::sleep(std::time::Duration::from_millis(200));
    let worker = std::thread::Builder::new().name("worker".into());
    worker.spawn(|| depth(u64::MAX)).unwrap().join().unwrap();
}

#[test]
fn c_is_right() {
    assert_eq!(depth(4), 4);
}
