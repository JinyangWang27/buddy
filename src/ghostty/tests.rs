use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::sync::{Arc, Mutex};
use std::thread;

use super::*;

const ID: &str = "0x00000000000000ab";
const GHOSTTY: i32 = 300;
const SHELL: i32 = 400;
const TERMINAL: i32 = 34816;

/// Stands in for `/proc`.
fn process(proc: &Path, pid: i32, name: &str, [parent, session, terminal]: [i32; 3], id: &str) {
    let folder = proc.join(pid.to_string());
    fs::create_dir_all(&folder).unwrap();
    let stat =
        format!("{pid} ({name}) S {parent} {session} {session} {terminal} {pid} 4194560 1 2");
    fs::write(folder.join("stat"), stat).unwrap();
    fs::write(folder.join("environ"), format!("A=b\0{SURFACE}={id}\0C=\0")).unwrap();
}

/// Ghostty, its shell, an agent there and what runs the hook, which has a session without a terminal.
fn processes(proc: &Path) {
    process(proc, 1, "systemd", [0, 1, 0], "");
    process(proc, GHOSTTY, "ghostty", [1, 1, 0], "");
    process(proc, SHELL, "bash", [GHOSTTY, SHELL, TERMINAL], ID);
    process(proc, 500, "odd) (name", [SHELL, SHELL, TERMINAL], ID);
    process(proc, 600, "sh", [500, 600, 0], ID);
}

fn found(proc: &Path, pid: i32) -> Option<i32> {
    match own_in(proc, pid, ID.into())? {
        Pane::Ghostty { surface, shell } if surface == ID => Some(shell),
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_id_is_what_ghostty_writes_and_nothing_else() {
    assert_eq!(id_of(ID), Some(0xab));
    assert_eq!(id_of("0xffffffffffffffff"), Some(u64::MAX));
    for text in [
        "",
        "ab",
        "0xab",
        "0x0000000000000000",
        "0x+0000000000000ab",
        "0x000000000000000ab",
    ] {
        assert_eq!(id_of(text), None, "{text}");
    }
}

#[test]
fn the_shell_is_the_first_process_above_with_a_terminal_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let proc = dir.path();
    processes(proc);
    for pid in [600, 500, SHELL] {
        assert_eq!(found(proc, pid), Some(SHELL), "{pid}");
    }
    assert_eq!(found(proc, GHOSTTY), None);
    assert_eq!(found(proc, 700), None);
}

#[test]
fn a_terminal_that_only_inherited_the_id_has_no_surface() {
    let dir = tempfile::tempdir().unwrap();
    let proc = dir.path();
    processes(proc);
    // Another terminal, or a server of tmux, that was started from the shell in Ghostty.
    process(proc, 700, "foot", [SHELL, SHELL, TERMINAL], ID);
    process(proc, 710, "bash", [700, 710, TERMINAL + 1], ID);
    process(proc, 720, "claude", [710, 710, TERMINAL + 1], ID);
    assert_eq!(found(proc, 720), None);
    // A second Ghostty gives its shells IDs of their own.
    process(proc, 800, "ghostty", [SHELL, SHELL, TERMINAL], ID);
    process(
        proc,
        810,
        "bash",
        [800, 810, TERMINAL + 2],
        "0x00000000000000cd",
    );
    assert_eq!(found(proc, 810), None);
}

#[test]
fn processes_that_go_round_end_the_search() {
    let dir = tempfile::tempdir().unwrap();
    process(dir.path(), 10, "a", [11, 1, 0], ID);
    process(dir.path(), 11, "b", [10, 1, 0], ID);
    assert_eq!(found(dir.path(), 10), None);
}

#[test]
fn the_path_follows_from_the_class() {
    let path = object_path("com.mitchellh.ghostty-debug");
    assert_eq!(path.as_deref(), Some("/com/mitchellh/ghostty_debug"));
    for class in ["", "ghostty", "a..b", ".a", "a b.c", "--x.y/z", "a.b\n"] {
        assert_eq!(object_path(class), None, "{class}");
    }
}

/// What the stand-ins for Hyprland and `busctl` do.
struct Desk {
    dir: tempfile::TempDir,
    /// Every request to Hyprland that changes something.
    told: Arc<Mutex<Vec<String>>>,
}

/// How Hyprland is set up.
#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Lua,
    Older,
    /// It says that all is well and does nothing.
    Deaf,
}

const CLASS: &str = "com.mitchellh.ghostty";
const WINDOWS: &str = r#"[
    {"address": "0xaaa", "pid": 9, "class": "chromium"},
    {"address": "0xbbb", "pid": 300, "class": "com.mitchellh.ghostty"},
    {"address": "0xccc", "pid": 300, "class": "com.mitchellh.ghostty"}]"#;

impl Desk {
    /// `active` is the window with the focus. `events` is what Hyprland tells once Ghostty was asked.
    fn new(setup: Setup, active: &str, events: &str) -> Self {
        Self::with(setup, active, events, true)
    }

    fn with(setup: Setup, active: &str, events: &str, is_first: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        processes(&dir.path().join("proc"));
        // One that crashed left its folder and a socket that nobody listens to.
        for name in ["old", "now"] {
            fs::create_dir_all(dir.path().join("hypr").join(name)).unwrap();
        }
        let sockets = dir.path().join("hypr/now");
        drop(UnixListener::bind(dir.path().join("hypr/old/.socket.sock")).unwrap());
        let told = Arc::new(Mutex::new(Vec::new()));

        let requests = UnixListener::bind(sockets.join(".socket.sock")).unwrap();
        let (mut active, log) = (active.to_string(), Arc::clone(&told));
        thread::spawn(move || {
            for socket in requests.incoming() {
                let mut socket = socket.unwrap();
                let mut request = [0; 1024];
                let length = socket.read(&mut request).unwrap();
                let request = String::from_utf8(request[..length].to_vec()).unwrap();
                let answer = match request.as_str() {
                    "j/clients" => WINDOWS.to_string(),
                    "j/activewindow" => format!(r#"{{"address": "{active}", "title": "x"}}"#),
                    other => {
                        log.lock().unwrap().push(other.to_string());
                        let is_understood = match setup {
                            Setup::Lua => other.contains("hl.dsp.focus({ window = "),
                            Setup::Older => other.starts_with("dispatch focuswindow address:"),
                            Setup::Deaf => false,
                        };
                        if is_understood {
                            let (_, rest) = other.split_once("address:").unwrap();
                            active = rest.trim_end_matches(['"', ' ', '}', ')']).to_string();
                        }
                        if is_understood || setup == Setup::Deaf {
                            "ok"
                        } else {
                            "error"
                        }
                        .into()
                    }
                };
                let _ = socket.write_all(answer.as_bytes());
            }
        });

        // The events come once `busctl` has said that Ghostty was asked, through a pipe that both know.
        let asked = UnixListener::bind(dir.path().join("asked.sock")).unwrap();
        let listeners = UnixListener::bind(sockets.join(".socket2.sock")).unwrap();
        let (events, log) = (events.to_string(), dir.path().join("asked"));
        thread::spawn(move || {
            let mut listener = listeners.accept().unwrap().0;
            while !log.exists() {
                thread::sleep(Duration::from_millis(5));
            }
            let _ = listener.write_all(events.as_bytes());
            // Stays open, as Hyprland's does.
            let _ = asked.accept();
        });

        let busctl = dir.path().join("busctl");
        // The first Ghostty has the name, and any other only connections without one.
        let (owner, object) = if is_first {
            ("300", CLASS)
        } else {
            ("301", ":1.8")
        };
        // Written by another process, or Linux may refuse to start it while a test runs beside this one.
        let script = r#"#!/bin/sh
case "$*" in
*ListNames) echo 'as 5 "org.freedesktop.DBus" ":1.5" "com.mitchellh.ghostty" ":1.7" ":1.8"' ;;
*ProcessID*:1.[78]) echo 'u 300' ;;
*ProcessID*ghostty) echo 'u OWNER' ;;
*ProcessID*) echo 'u 9' ;;
*' call OBJECT /com/'*) echo "$*" >"${0%/*}/draft"; mv "${0%/*}/draft" "${0%/*}/asked" ;;
*) exit 1 ;;
esac
"#;
        let mut copy = Command::new("sh")
            .args(["-c", r#"cat >"$0" && chmod 755 "$0""#])
            .arg(&busctl)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        copy.stdin
            .take()
            .unwrap()
            .write_all(
                script
                    .replace("OWNER", owner)
                    .replace("OBJECT", object)
                    .as_bytes(),
            )
            .unwrap();
        assert!(copy.wait().unwrap().success());
        assert_eq!(
            busctl.metadata().unwrap().permissions().mode() & 0o777,
            0o755
        );
        Self { dir, told }
    }

    fn focus(&self) -> Option<()> {
        let system = System {
            proc: self.dir.path().join("proc"),
            hypr: self.dir.path().join("hypr"),
            busctl: self.dir.path().join("busctl"),
        };
        let deadline = Instant::now() + Duration::from_secs(20);
        focus_in(&system, ID, SHELL, deadline, &AtomicBool::new(false))
    }

    fn told(&self) -> Vec<String> {
        self.told.lock().unwrap().clone()
    }

    fn asked(&self) -> Option<String> {
        let file = fs::File::open(self.dir.path().join("asked")).ok()?;
        BufReader::new(file).lines().next()?.ok()
    }
}

const LUA: &str = r#"dispatch hl.dsp.focus({ window = "address:0xccc" })"#;
const OLDER: &str = "dispatch focuswindow address:0xccc";
/// The window of another app asks too, and a line that is no address.
const URGENT: &str = "workspace>>2\nurgent>>aaa\nurgent>>?\nurgent>>ccc\nurgent>>bbb\n";

#[test]
fn the_window_that_asks_for_attention_comes_to_the_front() {
    for (setup, told) in [(Setup::Lua, vec![LUA]), (Setup::Older, vec![LUA, OLDER])] {
        let desk = Desk::new(setup, "0xaaa", URGENT);
        assert_eq!(desk.focus(), Some(()));
        assert_eq!(desk.told(), told);
        assert_eq!(desk.asked().unwrap(), asked(CLASS));
    }
}

fn asked(name: &str) -> String {
    format!(
        "--user --timeout=2 call {name} /com/mitchellh/ghostty org.gtk.Actions Activate sava{{sv}} \
         present-surface 1 t 171 0"
    )
}

#[test]
fn a_second_ghostty_is_asked_at_its_own_connection() {
    let desk = Desk::with(Setup::Lua, "0xaaa", URGENT, false);
    assert_eq!(desk.focus(), Some(()));
    assert_eq!(desk.asked().unwrap(), asked(":1.8"));
}

#[test]
fn a_window_that_came_to_the_front_by_itself_is_left_alone() {
    let desk = Desk::new(Setup::Lua, "0xccc", URGENT);
    assert_eq!(desk.focus(), Some(()));
    assert!(desk.told().is_empty());
}

#[test]
fn without_a_word_from_hyprland_only_a_ghostty_that_has_the_focus_will_do() {
    for (active, answer) in [("0xbbb", Some(())), ("0xaaa", None)] {
        let desk = Desk::new(Setup::Lua, active, "urgent>>aaa\n");
        assert_eq!(desk.focus(), answer, "{active}");
        assert!(desk.told().is_empty());
        assert!(desk.asked().is_some());
    }
}

#[test]
fn a_window_that_stays_behind_is_a_failure() {
    let desk = Desk::new(Setup::Deaf, "0xaaa", URGENT);
    assert_eq!(desk.focus(), None);
    assert_eq!(desk.told(), [LUA, OLDER]);
}

#[test]
fn a_shell_that_is_gone_moves_nothing() {
    let desk = Desk::new(Setup::Lua, "0xaaa", URGENT);
    // Its number belongs to another process now.
    let proc = desk.dir.path().join("proc");
    process(&proc, SHELL, "bash", [700, SHELL, TERMINAL], ID);
    process(&proc, 700, "foot", [1, 1, 0], "");
    assert_eq!(desk.focus(), None);
    process(
        &proc,
        SHELL,
        "bash",
        [GHOSTTY, SHELL, TERMINAL],
        "0x00000000000000cd",
    );
    assert_eq!(desk.focus(), None);
    fs::remove_dir_all(proc.join(SHELL.to_string())).unwrap();
    assert_eq!(desk.focus(), None);
    assert_eq!(desk.asked(), None);
    assert!(desk.told().is_empty());
}

#[test]
fn a_jump_that_was_cancelled_asks_nobody() {
    let desk = Desk::new(Setup::Lua, "0xaaa", URGENT);
    let system = System {
        proc: desk.dir.path().join("proc"),
        hypr: desk.dir.path().join("hypr"),
        busctl: desk.dir.path().join("busctl"),
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    let done = focus_in(&system, ID, SHELL, deadline, &AtomicBool::new(true));
    assert_eq!(done, None);
    assert_eq!(desk.asked(), None);
}
