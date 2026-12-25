unsafe extern "C" {
    pub safe fn nobody_has_this_symbol();
}

#[test]
fn calls() {
    nobody_has_this_symbol();
}
