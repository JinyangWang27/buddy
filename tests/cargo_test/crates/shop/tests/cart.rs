mod checkout {
    #[test]
    fn two_apples() {
        assert_ne!(shop::price(2), 6);
    }

    #[test]
    fn pays() {}
}
