use std::os::unix::net::UnixListener;
use std::process::Stdio;
use std::sync::{Arc, Mutex, mpsc};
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

const CLASS: &str = "com.mitchellh.ghostty";
const WINDOWS: &str = r#"[
    {"address": "0xaaa", "pid": 9, "class": "chromium"},
    {"address": "0xbbb", "pid": 300, "class": "com.mitchellh.ghostty"},
    {"address": "0xccc", "pid": 300, "class": "com.mitchellh.ghostty"}]"#;
const LUA: &str = r#"dispatch hl.dsp.focus({ window = "address:0xccc" })"#;
const OLDER: &str = "dispatch focuswindow address:0xccc";

/// How the stand-ins for Hyprland and Ghostty behave.
#[derive(Clone, Copy)]
struct Setup {
    /// The window with the focus.
    active: &'static str,
    /// The window of the surface, unless Ghostty does not find it, as behind a zoomed split.
    wanted: Option<&'static str>,
    /// Whether a window that asks for attention gets the focus.
    is_let_in: bool,
    /// The language in which Hyprland takes orders, if it follows any.
    order: &'static str,
    /// The windows whose bell rings right after Ghostty was asked, for each time.
    bells: &'static [&'static str],
    /// How many connections Ghostty has beside its name. With any, the name belongs to another one.
    is_nameless: bool,
    /// Whether the window with the focus is on a workspace that does not show.
    is_hidden: bool,
    /// A window that gets the focus between two steps of Buddy: right after Hyprland was asked for the window with the
    /// focus for the time with this number, and before Ghostty is asked.
    slips_in: Option<(usize, &'static str)>,
    /// A window that the user goes to while Buddy waits, some time after Ghostty was asked for the first time.
    moves_on: Option<&'static str>,
}

const SETUP: Setup = Setup {
    active: "aaa",
    wanted: Some("ccc"),
    is_let_in: false,
    order: "dispatch hl.dsp.focus({ window = ",
    bells: &[],
    is_nameless: false,
    is_hidden: false,
    slips_in: None,
    moves_on: None,
};

#[derive(Default)]
struct Seen {
    active: String,
    is_hidden: bool,
    /// Every request to Hyprland that changes something.
    told: Vec<String>,
}

struct Desk {
    dir: tempfile::TempDir,
    seen: Arc<Mutex<Seen>>,
    cancelled: Arc<AtomicBool>,
}

impl Desk {
    fn new(setup: Setup) -> Self {
        let dir = tempfile::tempdir().unwrap();
        processes(&dir.path().join("proc"));
        // One that crashed left its folder and a socket that nobody listens to.
        for name in ["old", "now"] {
            fs::create_dir_all(dir.path().join("hypr").join(name)).unwrap();
        }
        let sockets = dir.path().join("hypr/now");
        drop(UnixListener::bind(dir.path().join("hypr/old/.socket.sock")).unwrap());
        let seen = Arc::new(Mutex::new(Seen {
            active: setup.active.into(),
            is_hidden: setup.is_hidden,
            told: Vec::new(),
        }));

        let requests = UnixListener::bind(sockets.join(".socket.sock")).unwrap();
        let listeners = UnixListener::bind(sockets.join(".socket2.sock")).unwrap();
        listeners.set_nonblocking(true).unwrap();
        let (connected, connection) = mpsc::channel();
        let shared = Arc::clone(&seen);
        thread::spawn(move || {
            let mut events = None;
            let mut looks = 0;
            for socket in requests.incoming() {
                let mut socket = socket.unwrap();
                let mut request = [0; 1024];
                let length = socket.read(&mut request).unwrap();
                let request = String::from_utf8(request[..length].to_vec()).unwrap();
                // From before anyone was asked. It has to be there before the first answer about the focus, since what
                // comes after that counts. So it is not left to the other thread, which may start late.
                if request == "j/activewindow"
                    && let Ok((mut listener, _)) = listeners.accept()
                {
                    let _ = listener.write_all(b"workspace>>2\nurgent>>bbb\nurgent>>?\nurg");
                    let _ = listener.write_all(b"ent>>aaa\n");
                    events = listener.try_clone().ok();
                    let _ = connected.send(listener);
                }
                let mut seen = shared.lock().unwrap();
                let answer = match request.as_str() {
                    "j/clients" => WINDOWS.to_string(),
                    "j/activewindow" => format!(
                        r#"{{"address": "0x{}", "title": "x", "workspace": {{"id": 2, "name": "2"}}}}"#,
                        seen.active
                    ),
                    "j/activeworkspace" => {
                        let id = if seen.is_hidden { 3 } else { 2 };
                        format!(r#"{{"id": {id}, "name": "x"}}"#)
                    }
                    order => {
                        seen.told.push(order.to_string());
                        if order.starts_with(setup.order) {
                            let (_, rest) = order.split_once("address:0x").unwrap();
                            seen.active = rest[..3].to_string();
                            seen.is_hidden = false;
                        }
                        // Also if it does nothing, so that nobody relies on it.
                        "ok".into()
                    }
                };
                looks += usize::from(request == "j/activewindow");
                // Written before the old answer goes out, so it is surely there when Buddy reads that.
                if let Some((look, window)) = setup.slips_in
                    && request == "j/activewindow"
                    && look == looks
                {
                    seen.active = window.into();
                    let mut events = events.as_ref().unwrap();
                    write!(events, "urgent>>{window}\nactivewindowv2>>{window}\n").unwrap();
                }
                let _ = socket.write_all(answer.as_bytes());
            }
        });

        let (log, shared) = (dir.path().join("asked"), Arc::clone(&seen));
        thread::spawn(move || {
            let Ok(mut listener) = connection.recv() else {
                return;
            };
            let mut bells = setup.bells.iter();
            for asked in 1.. {
                while fs::read_to_string(&log).map_or(0, |text| text.lines().count()) < asked {
                    if !log.parent().unwrap().exists() {
                        return;
                    }
                    thread::sleep(Duration::from_millis(2));
                }
                for window in [bells.next(), setup.wanted.as_ref()].into_iter().flatten() {
                    let mut seen = shared.lock().unwrap();
                    if seen.active != *window {
                        if setup.is_let_in {
                            seen.active = window.to_string();
                            seen.is_hidden = false;
                        }
                        drop(seen);
                        let _ = writeln!(listener, "urgent>>{window}");
                        if setup.is_let_in {
                            let _ = writeln!(listener, "activewindowv2>>{window}");
                        }
                    }
                }
                if let (1, Some(window)) = (asked, setup.moves_on) {
                    // Hyprland says this too when the window that has the focus changes its title.
                    let _ = writeln!(listener, "activewindowv2>>{}", setup.active);
                    thread::sleep(3 * LATE);
                    shared.lock().unwrap().active = window.into();
                    let _ = writeln!(listener, "activewindowv2>>{window}");
                }
            }
        });

        // Written by another process, or Linux may refuse to start it while a test runs beside this one.
        let script = r#"#!/bin/sh
case "$*" in
*' list') printf '%s\n' ':1.5 9 chromium pat' ':1.6 - - -' ':1.7 300 ghostty pat' ':1.8 300 ghostty pat' ;;
*ProcessID*ghostty) echo 'u OWNER' ;;
*ProcessID*) echo 'u 9' ;;
*' call OBJECT /com/'*Describe*) echo '(bgav) true "t" 0' ;;
*' call OBJECT /com/'*) echo "$*" >>"${0%/*}/asked" ;;
*) exit 1 ;;
esac
"#;
        // The first Ghostty has the name, and any other only connections without one.
        let (owner, object) = if setup.is_nameless {
            ("301", ":1.8")
        } else {
            ("300", CLASS)
        };
        let script = script.replace("OWNER", owner).replace("OBJECT", object);
        let mut copy = Command::new("sh")
            .args(["-c", r#"cat >"$0" && chmod 755 "$0""#])
            .arg(dir.path().join("busctl"))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = copy.stdin.take().unwrap();
        stdin.write_all(script.as_bytes()).unwrap();
        drop(stdin);
        assert!(copy.wait().unwrap().success());
        let cancelled = Arc::default();
        Self {
            dir,
            seen,
            cancelled,
        }
    }

    fn focus_until(&self, deadline: Instant) -> Option<()> {
        let system = System {
            proc: self.dir.path().join("proc"),
            hypr: self.dir.path().join("hypr"),
            busctl: self.dir.path().join("busctl"),
        };
        focus_in(&system, ID, SHELL, deadline, &self.cancelled)
    }

    fn focus(&self) -> Option<()> {
        self.focus_until(Instant::now() + Duration::from_secs(60))
    }

    fn told(&self) -> Vec<String> {
        self.seen.lock().unwrap().told.clone()
    }

    fn active(&self) -> String {
        self.seen.lock().unwrap().active.clone()
    }

    /// What Ghostty was asked, each time.
    fn asked(&self) -> Vec<String> {
        let text = fs::read_to_string(self.dir.path().join("asked")).unwrap_or_default();
        text.lines().map(Into::into).collect()
    }
}

fn asked(name: &str) -> String {
    format!(
        "--user --timeout=2 call {name} /com/mitchellh/ghostty org.gtk.Actions Activate sava{{sv}} \
         present-surface 1 t 171 0"
    )
}

#[test]
fn the_window_that_asks_for_attention_comes_to_the_front() {
    for (order, told) in [
        (SETUP.order, vec![LUA]),
        ("dispatch focuswindow address:", vec![LUA, OLDER]),
    ] {
        let desk = Desk::new(Setup { order, ..SETUP });
        assert_eq!(desk.focus(), Some(()));
        assert_eq!(desk.active(), "ccc");
        assert_eq!(desk.told(), told);
        assert_eq!(desk.asked(), [asked(CLASS), asked(CLASS), asked(CLASS)]);
    }
}

#[test]
fn a_window_that_comes_to_the_front_by_itself_needs_no_order() {
    for active in ["aaa", "bbb"] {
        let desk = Desk::new(Setup {
            active,
            is_let_in: true,
            ..SETUP
        });
        assert_eq!(desk.focus(), Some(()));
        assert_eq!(desk.active(), "ccc");
        assert!(desk.told().is_empty());
    }
}

#[test]
fn a_ghostty_without_the_name_is_asked_at_its_own_connection() {
    let desk = Desk::new(Setup {
        is_nameless: true,
        ..SETUP
    });
    assert_eq!(desk.focus(), Some(()));
    assert_eq!(desk.asked()[0], asked(":1.8"));
}

#[test]
fn a_window_that_has_the_focus_already_keeps_it() {
    let desk = Desk::new(Setup {
        active: "ccc",
        ..SETUP
    });
    assert_eq!(desk.focus(), Some(()));
    assert_eq!(desk.active(), "ccc");
    assert!(desk.told().is_empty());
}

#[test]
fn a_window_that_has_the_focus_on_a_hidden_workspace_is_shown() {
    let desk = Desk::new(Setup {
        active: "ccc",
        is_hidden: true,
        ..SETUP
    });
    assert_eq!(desk.focus(), Some(()));
    assert_eq!(desk.told(), [LUA]);
}

#[test]
fn a_bell_in_another_window_does_not_lead_there() {
    for active in ["aaa", "bbb", "ccc"] {
        for is_let_in in [false, true] {
            for bells in [&["bbb"][..], &["bbb", "bbb"], &["bbb", "aaa", "bbb"]] {
                let setup = Setup {
                    active,
                    is_let_in,
                    bells,
                    ..SETUP
                };
                let desk = Desk::new(setup);
                assert_eq!(desk.focus(), Some(()), "{active} {is_let_in} {bells:?}");
                assert_eq!(desk.active(), "ccc", "{active} {is_let_in} {bells:?}");
            }
        }
    }
}

#[test]
fn a_window_that_gets_the_focus_just_before_ghostty_is_asked_is_found() {
    for active in ["aaa", "bbb"] {
        let desk = Desk::new(Setup {
            active,
            slips_in: Some((1, "ccc")),
            ..SETUP
        });
        assert_eq!(desk.focus(), Some(()), "{active}");
        assert_eq!(desk.active(), "ccc", "{active}");
        assert!(desk.told().is_empty(), "{active}");
        assert_eq!(desk.asked().len(), 2, "{active}");
    }
}

#[test]
fn a_window_of_another_app_that_gets_the_focus_meanwhile_is_a_failure() {
    let desk = Desk::new(Setup {
        active: "bbb",
        wanted: None,
        slips_in: Some((1, "aaa")),
        ..SETUP
    });
    assert_eq!(desk.focus(), None);
    assert!(desk.told().is_empty());
    assert_eq!(desk.asked().len(), 1);
}

#[test]
fn bells_before_and_after_a_silent_round_are_not_in_a_row() {
    // The right window has the focus from the second round on, so Ghostty has nothing to say. The bell in the second
    // round is one of another app, which does not count.
    let desk = Desk::new(Setup {
        wanted: None,
        bells: &["bbb", "aaa", "bbb"],
        slips_in: Some((2, "ccc")),
        ..SETUP
    });
    assert_eq!(desk.focus(), Some(()));
    assert_eq!(desk.active(), "ccc");
    assert!(desk.told().is_empty());
    assert_eq!(desk.asked().len(), 4);
}

#[test]
fn a_surface_that_ghostty_does_not_find_moves_nothing() {
    for bells in [&[][..], &["bbb"]] {
        let desk = Desk::new(Setup {
            wanted: None,
            bells,
            ..SETUP
        });
        assert_eq!(desk.focus(), None);
        assert_eq!(desk.active(), "aaa");
        assert!(desk.told().is_empty());
    }
}

/// A known limit. Ghostty is as silent as for a surface in the window that has the focus.
#[test]
fn a_surface_behind_a_zoomed_split_counts_as_shown_while_one_window_of_ghostty_keeps_the_focus() {
    let desk = Desk::new(Setup {
        active: "bbb",
        wanted: None,
        ..SETUP
    });
    assert_eq!(desk.focus(), Some(()));
    assert_eq!(desk.active(), "bbb");
    assert!(desk.told().is_empty());
}

#[test]
fn a_surface_behind_a_zoomed_split_is_a_failure_if_the_user_goes_to_another_window_meanwhile() {
    // From another app, one silent round is enough. From a window of Ghostty, the surface could be there.
    for (active, times) in [("aaa", 1), ("ccc", 2)] {
        let desk = Desk::new(Setup {
            active,
            wanted: None,
            moves_on: Some("bbb"),
            ..SETUP
        });
        assert_eq!(desk.focus(), None, "{active}");
        assert_eq!(desk.active(), "bbb", "{active}");
        assert!(desk.told().is_empty(), "{active}");
        assert_eq!(desk.asked().len(), times, "{active}");
    }
}

#[test]
fn a_surface_that_shows_is_found_again_if_the_user_goes_to_another_window_meanwhile() {
    let desk = Desk::new(Setup {
        active: "ccc",
        moves_on: Some("bbb"),
        ..SETUP
    });
    assert_eq!(desk.focus(), Some(()));
    assert_eq!(desk.active(), "ccc");
    assert_eq!(desk.told(), [LUA]);
}

#[test]
fn a_window_that_stays_behind_is_a_failure() {
    let desk = Desk::new(Setup {
        order: "none",
        ..SETUP
    });
    assert_eq!(desk.focus(), None);
    assert_eq!(desk.told(), [LUA, OLDER]);
}

#[test]
fn a_shell_that_is_gone_moves_nothing() {
    let desk = Desk::new(SETUP);
    // Its number belongs to another process now.
    let proc = desk.dir.path().join("proc");
    process(&proc, SHELL, "bash", [700, SHELL, TERMINAL], ID);
    process(&proc, 700, "foot", [1, 1, 0], "");
    assert_eq!(desk.focus(), None);
    let other = "0x00000000000000cd";
    process(&proc, SHELL, "bash", [GHOSTTY, SHELL, TERMINAL], other);
    assert_eq!(desk.focus(), None);
    fs::remove_dir_all(proc.join(SHELL.to_string())).unwrap();
    assert_eq!(desk.focus(), None);
    assert!(desk.asked().is_empty());
    assert!(desk.told().is_empty());
}

#[test]
fn a_jump_that_was_cancelled_or_is_too_late_asks_nobody() {
    let desk = Desk::new(SETUP);
    assert_eq!(desk.focus_until(Instant::now()), None);
    desk.cancelled.store(true, Ordering::Relaxed);
    assert_eq!(desk.focus(), None);
    assert!(desk.asked().is_empty());
}

#[test]
fn a_jump_that_is_cancelled_while_it_waits_is_none() {
    // It would end well by itself, and only after a while.
    let desk = Desk::new(Setup {
        active: "ccc",
        ..SETUP
    });
    let cancelled = Arc::clone(&desk.cancelled);
    let log = desk.dir.path().join("asked");
    let watch = thread::spawn(move || {
        while !log.exists() {
            thread::sleep(Duration::from_millis(2));
        }
        cancelled.store(true, Ordering::Relaxed);
    });
    assert_eq!(desk.focus(), None);
    watch.join().unwrap();
    assert!(desk.told().is_empty());
}

#[test]
fn hyprland_gets_no_order_after_the_end() {
    let desk = Desk::new(SETUP);
    let folder = desk.dir.path().join("hypr/now");
    let (is_over, goes_on) = (AtomicBool::new(true), AtomicBool::new(false));
    let later = Instant::now() + Duration::from_secs(60);
    for (deadline, cancelled) in [(later, &is_over), (Instant::now(), &goes_on)] {
        let hyprland = Hyprland {
            folder: folder.clone(),
            deadline,
            cancelled,
        };
        assert_eq!(hyprland.focus(0xccc), None);
    }
    assert!(desk.told().is_empty());
}
