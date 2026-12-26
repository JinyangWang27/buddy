#[test]
fn fine() {}

#[test]
fn also_good() {}

#[test]
fn overflows() {
    std::thread::sleep(std::time::Duration::from_millis(300));
    std::process::abort();
}
