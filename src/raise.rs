//! Brings the app of a terminal to the front after a jump, for a program outside that terminal.
//!
//! A jump from inside a terminal needs nothing more. From the desktop pet, the terminal may stay behind the app
//! the user is looking at. This uses the system's way to open an app, never AppleScript, so macOS asks for no
//! permission. It only ever brings forward an app that runs, and starts none.

use std::sync::atomic::AtomicBool;

/// The bundle ID of the app that shows a terminal's panes. tmux runs inside another terminal, which Buddy does
/// not know, so it has none.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn app(terminal: &str) -> Option<&'static str> {
    match terminal {
        "rex" => Some("com.superlogical.rex"),
        "cmux" => Some("com.cmuxterm.app"),
        _ => None,
    }
}

/// Brings the terminal's app to the front, if it has one and it runs. Whether that worked.
#[cfg(target_os = "macos")]
pub fn raise(terminal: &str, cancelled: &AtomicBool) -> bool {
    use std::process::Command;
    use std::time::Instant;

    use crate::pane::{PATIENCE, run};

    let Some(app) = app(terminal) else {
        return false;
    };
    let deadline = Instant::now() + PATIENCE;
    // `open` would start an app that does not run, which Buddy never does.
    let mut find = Command::new("/usr/bin/lsappinfo");
    find.args(["find", &format!("bundleid={app}")]);
    let is_running = run(find, deadline, cancelled).is_some_and(|found| names_an_app(&found));
    if !is_running {
        return false;
    }
    let mut open = Command::new("/usr/bin/open");
    open.args(["-b", app]);
    run(open, deadline, cancelled).is_some()
}

/// Elsewhere, an app is not brought to the front.
#[cfg(not(target_os = "macos"))]
pub fn raise(_terminal: &str, _cancelled: &AtomicBool) -> bool {
    false
}

/// Whether `lsappinfo find` found a running app. It prints one ID per app, such as `ASN:0x0-0x1d01d:`, and nothing
/// without one.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn names_an_app(found: &[u8]) -> bool {
    String::from_utf8_lossy(found)
        .split_whitespace()
        .any(|word| word.starts_with("ASN:"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_terminals_that_are_apps_themselves_have_one_to_raise() {
        assert_eq!(app("rex"), Some("com.superlogical.rex"));
        assert_eq!(app("cmux"), Some("com.cmuxterm.app"));
        for terminal in ["tmux", "", "Rex", "ghostty"] {
            assert_eq!(app(terminal), None, "{terminal}");
        }
    }

    #[test]
    fn only_an_answer_with_an_app_id_means_that_it_runs() {
        assert!(names_an_app(b"ASN:0x0-0x1d01d:\n"));
        assert!(names_an_app(b"ASN:0x0-0x1d01d: ASN:0x0-0x2e02e:\n"));
        for answer in [&b""[..], b"\n", b"lsappinfo: no such app", b"\xff"] {
            assert!(!names_an_app(answer), "{answer:?}");
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn nothing_is_raised_off_macos() {
        assert!(!raise("rex", &AtomicBool::new(false)));
    }
}
