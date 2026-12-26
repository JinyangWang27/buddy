//! Takes so long to compile that the other crate has failed by then.

macro_rules! many {
    ($deeper:ident: $($name:ident)*) => {
        $(pub mod $name { $deeper!(); })*
    };
}

macro_rules! first {
    () => { many!(second: a b c d e f g h); };
}

macro_rules! second {
    () => { many!(third: a b c d e f g h); };
}

macro_rules! third {
    () => { many!(last: a b c d e f g h); };
}

macro_rules! last {
    () => {
        pub fn say(what: &[String]) -> String {
            format!("{what:?} in {}", module_path!())
        }
    };
}

many!(first: a b);

pub fn wait() {
    let bell = 1;
}
