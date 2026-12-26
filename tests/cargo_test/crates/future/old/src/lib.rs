//! Something that a later Rust will refuse. Cargo says that after the build.
#![warn(pub_use_of_private_extern_crate)]

extern crate core as inner;
pub use inner as reexported;

pub fn one() -> u32 {
    1
}
