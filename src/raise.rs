//! Brings the app of a terminal to the front after a jump, for a program outside that terminal.
//!
//! A jump from inside a terminal needs nothing more. From the desktop pet, the terminal may stay behind the app
//! the user is looking at. This uses the system's way to open an app, never AppleScript, so macOS asks for no
//! permission. It brings forward only an app that it has just seen running.

use std::path::Path;
use std::sync::atomic::AtomicBool;
#[cfg(target_os = "macos")]
use std::{
    thread,
    time::{Duration, Instant},
};

use crate::tab;
use crate::terminal::Pane;

/// The bundle ID of the app that shows a pane. tmux runs inside another terminal, which Buddy does not know, so it
/// has none.
///
/// cmux NIGHTLY is a separate app with its own bundle ID and socket, and debug builds have sockets of their own too.
/// Only the name of the socket tells them apart. The release listens on `cmux.sock`, or on `cmux-501.sock` with the
/// ID of the user when the first is taken. A socket with another name raises nothing, rather than another cmux.
/// Without a recorded socket, the jump went to the default one, that of the release.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn app(pane: &Pane) -> Option<&str> {
    match pane {
        Pane::Rex { .. } => Some("com.superlogical.rex"),
        Pane::Cmux { socket: None, .. } => Some("com.cmuxterm.app"),
        Pane::Cmux {
            socket: Some(socket),
            ..
        } => match Path::new(socket).file_name()?.to_str()? {
            "cmux.sock" => Some("com.cmuxterm.app"),
            "cmux-nightly.sock" => Some("com.cmuxterm.app.nightly"),
            name if has_a_user_id(name) => Some("com.cmuxterm.app"),
            _ => None,
        },
        // Its jump brings the window to the front by itself.
        Pane::Ghostty { .. } => None,
        // Windows knows windows and no such IDs.
        Pane::Console { .. } => None,
        Pane::Tmux { .. } => None,
        Pane::AppleTerminal { .. } => Some(tab::TERMINAL),
        Pane::Iterm2 { .. } => Some(tab::ITERM2),
        Pane::App { id, .. } => Some(id),
    }
}

/// Whether a socket has the name of the release's socket for one user, such as `cmux-501.sock`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn has_a_user_id(name: &str) -> bool {
    name.strip_prefix("cmux-")
        .and_then(|rest| rest.strip_suffix(".sock"))
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
}

/// How long Rex may take to come to the front before the jump. On a Mac under load, it took a quarter of a second.
#[cfg(target_os = "macos")]
const SETTLING: Duration = Duration::from_secs(1);

/// Brings the app of the pane to the front, if it has one and it runs. Whether that worked.
#[cfg(target_os = "macos")]
pub fn raise(pane: &Pane, cancelled: &AtomicBool) -> bool {
    use std::process::Command;

    use crate::terminal::command::{PATIENCE, run};

    let Some(app) = app(pane) else {
        return false;
    };
    let deadline = Instant::now() + PATIENCE;
    // `open` would start an app that does not run, which Buddy must not do. If the app quits between the two commands,
    // it would start again, which is a rare race that is accepted.
    let mut find = Command::new("/usr/bin/lsappinfo");
    find.args(["find", &format!("bundleid={app}")]);
    let Some(found) = run(find, deadline, cancelled).filter(|found| names_an_app(found)) else {
        return false;
    };
    let mut open = Command::new("/usr/bin/open");
    open.args(["-b", app]);
    if run(open, deadline, cancelled).is_none() {
        return false;
    }
    // The jump to a tab of Rex comes next. Rex first goes back to the tab it showed last, a tenth of a second before it
    // is in front. If it does not come in time, the jump is tried all the same.
    if matches!(pane, Pane::Rex { .. }) {
        let deadline = deadline.min(Instant::now() + SETTLING);
        while Instant::now() < deadline {
            let mut front = Command::new("/usr/bin/lsappinfo");
            front.arg("front");
            if run(front, deadline, cancelled).is_none_or(|front| is_among(&front, &found)) {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    true
}

/// Brings the window to the front that has the console of the pane. After a jump that worked, it is there already. If
/// Buddy could not tell which tab it is, this shows the window at least.
#[cfg(windows)]
pub fn raise(pane: &Pane, cancelled: &AtomicBool) -> bool {
    match pane {
        Pane::Console { process, born } => crate::console::raise(*process, *born, cancelled),
        _ => false,
    }
}

/// Elsewhere, an app is not brought to the front.
#[cfg(not(any(target_os = "macos", windows)))]
pub fn raise(_pane: &Pane, _cancelled: &AtomicBool) -> bool {
    false
}

/// Whether `lsappinfo find` found a running app. It prints one ID per app, such as `ASN:0x0-0x1d01d-"Rex":`,
/// and nothing without one.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn names_an_app(found: &[u8]) -> bool {
    String::from_utf8_lossy(found)
        .split_whitespace()
        .any(|word| word.starts_with("ASN:"))
}

/// Whether the app that `lsappinfo front` names, as in `ASN:0x0-0x1d01d:`, is one of those that `lsappinfo find` found.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn is_among(front: &[u8], found: &[u8]) -> bool {
    let front = String::from_utf8_lossy(front);
    let id = front.trim().trim_end_matches(':');
    id.starts_with("ASN:")
        && String::from_utf8_lossy(found)
            .split_whitespace()
            .filter_map(|word| word.strip_prefix(id))
            .any(|rest| rest.starts_with([':', '-']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmux(socket: Option<&str>) -> Pane {
        Pane::Cmux {
            surface: "00000000-0000-4000-8000-0000000000AB".into(),
            socket: socket.map(Into::into),
        }
    }

    #[test]
    fn only_terminals_that_are_apps_themselves_have_one_to_raise() {
        let rex = Pane::Rex {
            block: "block:00000000-0000-7000-8000-000000000001".into(),
            server: None,
        };
        assert_eq!(app(&rex), Some("com.superlogical.rex"));
        let tmux = Pane::Tmux {
            pane: "%1".into(),
            socket: "/tmp/tmux-501/default".into(),
        };
        assert_eq!(app(&tmux), None);
        let wave = Pane::App {
            id: "dev.commandline.waveterm".into(),
            name: "Wave".into(),
        };
        assert_eq!(app(&wave), Some("dev.commandline.waveterm"));
        // Also after a jump there that failed.
        let born = "Tue Dec 29 18:01:02 2026";
        let terminal = Pane::AppleTerminal {
            device: "/dev/ttys001".into(),
            process: 420,
            born: born.into(),
            app: 400,
        };
        assert_eq!(app(&terminal), Some("com.apple.Terminal"));
        let iterm2 = Pane::Iterm2 {
            place: "w0t0p0:00000000-0000-4000-8000-0000000000AB".into(),
            process: 420,
            born: born.into(),
            app: 400,
        };
        assert_eq!(app(&iterm2), Some("com.googlecode.iterm2"));
    }

    #[test]
    fn the_socket_tells_which_cmux_to_raise() {
        for (socket, app_id) in [
            (None, Some("com.cmuxterm.app")),
            (Some("/tmp/cmux.sock"), Some("com.cmuxterm.app")),
            (
                Some("/Users/pat/Library/cmux/cmux.sock"),
                Some("com.cmuxterm.app"),
            ),
            // The release's socket for one user, where the first name was taken.
            (Some("/tmp/cmux-501.sock"), Some("com.cmuxterm.app")),
            (
                Some("/tmp/cmux-nightly.sock"),
                Some("com.cmuxterm.app.nightly"),
            ),
            // Debug builds, tagged ones and any other socket raise nothing rather than the wrong app.
            (Some("/tmp/cmux-debug.sock"), None),
            (Some("/tmp/cmux-debug-feature.sock"), None),
            (Some("/tmp/cmux-staging.sock"), None),
            (Some("/tmp/cmux-.sock"), None),
            (Some("/tmp/cmux-501-debug.sock"), None),
            (Some("/tmp/cmux-501"), None),
            (Some("/tmp/mine.sock"), None),
            (Some("/"), None),
        ] {
            assert_eq!(app(&cmux(socket)), app_id, "{socket:?}");
        }
    }

    #[test]
    fn only_an_answer_with_an_app_id_means_that_it_runs() {
        assert!(names_an_app(b"ASN:0x0-0x1d01d:\n"));
        assert!(names_an_app(b"ASN:0x0-0x1d01d: ASN:0x0-0x2e02e:\n"));
        // As macOS 26 prints it.
        assert!(names_an_app(b"ASN:0x0-0x23023-\"Terminal\":\n"));
        for answer in [&b""[..], b"\n", b"lsappinfo: no such app", b"\xff"] {
            assert!(!names_an_app(answer), "{answer:?}");
        }
    }

    #[test]
    fn the_app_in_front_is_told_by_its_whole_id() {
        let found = b"ASN:0x0-0x2e02e-\"Rex\": ASN:0x0-0x1d01d:\n";
        assert!(is_among(b"ASN:0x0-0x2e02e:\n", found));
        assert!(is_among(b"ASN:0x0-0x1d01d:\n", found));
        for front in [
            &b"ASN:0x0-0x2e02:\n"[..],
            b"ASN:0x0-0x3f03f:\n",
            b"\n",
            b"ASN:",
        ] {
            assert!(!is_among(front, found), "{front:?}");
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn nothing_is_raised_off_macos() {
        assert!(!raise(&cmux(None), &AtomicBool::new(false)));
    }
}
