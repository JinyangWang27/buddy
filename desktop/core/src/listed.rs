//! Enums that know all their variants.

/// An enum with its variants in `ALL`, in their order. A list by hand could lack a new one, which nothing would notice: a
/// reward that is never unlocked, or a size that is not in the menu.
macro_rules! listed {
    ($(#[$about:meta])* pub enum $enum:ident { $($(#[$doc:meta])* $variant:ident,)* }) => {
        $(#[$about])*
        pub enum $enum {
            $($(#[$doc])* $variant,)*
        }

        impl $enum {
            pub const ALL: [Self; [$(stringify!($variant)),*].len()] = [$(Self::$variant),*];
        }
    };
}
