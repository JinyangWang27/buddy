//! The home directory of the user and the folders that the environment names, asked for in one place.

use std::env;
use std::path::PathBuf;

/// `None` if the system knows none. A relative one counts as none too: it would mean another folder in each place where
/// Buddy is started, and let that place choose what is read, written and run.
pub fn home_dir() -> Option<PathBuf> {
    only_absolute(env::home_dir()?)
}

/// The folder that this variable of the system names, if it is set. A relative one counts as none for the same reason.
pub fn folder_in(variable: &str) -> Option<PathBuf> {
    only_absolute(env::var_os(variable)?.into())
}

fn only_absolute(home: PathBuf) -> Option<PathBuf> {
    home.is_absolute().then_some(home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_home_is_none() {
        assert_eq!(only_absolute(env::temp_dir()), Some(env::temp_dir()));
        for relative in ["", ".", "home/pat", "../pat"] {
            assert_eq!(only_absolute(relative.into()), None, "{relative:?}");
        }
    }
}
