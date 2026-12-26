#[test]
fn waits() {
    std::thread::sleep(std::time::Duration::from_secs(62));
}

#[test]
fn hurries() {}

#[test]
#[should_panic]
fn waits_and_panics() {
    std::thread::sleep(std::time::Duration::from_secs(62));
    panic!();
}
