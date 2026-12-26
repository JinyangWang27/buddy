/// The price of some apples. One of these does not compile, so rustdoc builds each of them alone.
///
/// ```
/// assert_eq!(shop::price(2), 7);
/// ```
///
/// ```
/// let price: String = shop::price(2);
/// ```
///
/// ```
/// assert_eq!(shop::price(0), 0);
/// ```
pub fn price(apples: u32) -> u32 {
    apples * 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_when_empty() {
        assert_eq!(price(0), 0);
    }

    #[test]
    fn two_apples() {
        println!("weighing two apples");
        eprintln!("the scale is old");
        assert_eq!(price(2), 7, "with tax");
    }

    #[test]
    fn many_lines() {
        assert_eq!("one\ntwo\n", "one\nthree\n");
    }

    #[test]
    fn is_cheap() {
        assert!(price(100) < 100);
    }

    #[test]
    fn explodes() {
        panic!("no more apples\nplease wait");
    }

    #[test]
    #[should_panic]
    fn refuses_none() {
        price(0);
    }

    #[test]
    #[should_panic(expected = "too many")]
    fn refuses_many() {
        panic!("too few");
    }

    #[test]
    fn reads_a_number() -> Result<(), std::num::ParseIntError> {
        let n: u32 = "twelve".parse()?;
        assert_eq!(n, 12);
        Ok(())
    }

    #[test]
    fn in_a_thread() {
        let worker = std::thread::Builder::new().name("cashier".into());
        let worker = worker.spawn(|| panic!("the till is stuck")).unwrap();
        worker.join().unwrap();
    }

    #[test]
    #[ignore]
    fn later() {}
}
