/// All tests pass, and print what libtest and cargo print. With `--show-output`, libtest repeats that.
#[test]
fn a_prints_a_run() {
    println!("     Running unittests src/other.rs (target/debug/deps/other-0123456789abcdef)\n");
    println!("running 1 test\ntest example ... FAILED\n\nfailures:\n    example\n");
    println!("test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n");
}

#[test]
fn b_prints_a_summary() {
    println!("running 3 tests\nsuccesses:\n    a_prints_a_run\n");
    println!("test result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s\n");
}

#[test]
#[ignore = "one more kind of result"]
fn c_is_ignored() {}
