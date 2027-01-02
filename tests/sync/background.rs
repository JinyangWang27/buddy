//! Syncs that start by themselves, after hooks and while views run.

use std::fs::{self, File};
use std::io::Write;
#[cfg(unix)]
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
#[cfg(unix)]
use std::process::Child;
use std::process::Stdio;
use std::sync::Arc;
#[cfg(unix)]
use std::sync::mpsc::Receiver;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

#[cfg(unix)]
use super::world::{Device, Git, LIMIT, failure};
use super::world::{World, files_but_panes, is_syncing, spawn, wait_until};
#[cfg(unix)]
use crate::terminal;

#[test]
fn an_event_is_sent_by_itself_and_so_is_the_next_one() {
    let world = World::new();
    let a = world.device("a");
    a.set_up();
    for session in ["web", "api"] {
        a.hook(session);
        wait_until(session, || world.holds(&a, session));
    }
    a.settle();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
}

#[test]
fn a_hook_ends_at_once_while_a_remote_says_nothing() {
    let world = World::new();
    let a = world.device("a");
    a.hook("before");
    // Takes connections, and git waits for the first word.
    let silent = Arc::new(TcpListener::bind("127.0.0.1:0").unwrap());
    let url = format!("https://{}/events.git", silent.local_addr().unwrap());
    let setup = json!({"transport": "git", "url": url});
    let file = a.home.join("sync.json");
    fs::write(&file, setup.to_string()).unwrap();
    // A hook that waits for git would do so for long. Then git loses its connections, and without a
    // setup nothing tries again.
    let (returned, has_returned) = channel::<()>();
    let remote = Arc::clone(&silent);
    thread::spawn(move || {
        if has_returned.recv_timeout(Duration::from_secs(8)) == Err(RecvTimeoutError::Timeout) {
            let _ = fs::remove_file(file);
            while remote.accept().is_ok() {}
        }
    });
    let start = Instant::now();
    // Returns once both pipes of the hook are closed, also by whatever it started.
    a.hook("web");
    let took = start.elapsed();
    drop(returned);
    assert!(took < Duration::from_secs(3), "{took:?}");
    // Not by looking at the lock: a process that finds it taken by that look ends without a sync.
    silent.set_nonblocking(true).unwrap();
    let mut connection = None;
    wait_until("git at the remote", || {
        connection = silent.accept().ok();
        connection.is_some()
    });
    assert!(is_syncing(&a.home));
}

#[cfg(unix)]
#[test]
fn a_hook_waits_neither_for_git_nor_with_its_pipes() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.set_up();
    git.hold();
    let before = git.fetches();
    let start = Instant::now();
    a.hook("web");
    let took = start.elapsed();
    wait_until("a fetch", || git.fetches() > before);
    // Another one while the first still runs.
    let start = Instant::now();
    a.hook("api");
    let took = took.max(start.elapsed());
    // Git is still held, so one that waited would not have come back at all.
    assert!(took < LIMIT, "{took:?}");
    assert!(is_syncing(&a.home));
    git.let_go();
    wait_until("both events", || world.holds(&a, "api"));
    assert!(world.holds(&a, "web"));
}

/// The name and the pane each wait for a record that others may hold. The other devices get the event meanwhile.
#[test]
fn a_hook_asks_for_a_sync_before_it_waits_for_the_name_or_the_pane() {
    for record in ["session-names.lock", "panes.lock"] {
        let world = World::new();
        let a = world.device("a");
        a.hook("before");
        // The process that would sync finds this taken and ends, so the request stays.
        let sync = File::create(a.home.join("sync-background.lock")).unwrap();
        sync.lock().unwrap();
        a.set_up();
        let request = a.home.join("sync.wanted");
        let busy = File::create(a.home.join(record)).unwrap();
        // The hook gives up after a while and says so. On a busy machine, that may come before this test lets go, so it
        // may try again. A hook that asks only after the wait would give up every time.
        let has_asked = (0..10).any(|n| {
            let _ = fs::remove_file(&request);
            busy.lock().unwrap();
            let mut command = a.command(&["hook", "claude"]);
            command
                .env("TERM_PROGRAM", "rex")
                .env("REX_BLOCK", "block:00000000-0000-7000-8000-000000000001")
                .env("REX_SERVER", "unix:///tmp/rex/server.sock");
            let mut hook = spawn(command.stdin(Stdio::piped()));
            let payload = json!({
                "hook_event_name": "UserPromptSubmit",
                "session_id": format!("s{n}"),
                "session_title": format!("name {n}"),
                "cwd": "/tmp/web",
            });
            let mut stdin = hook.stdin.take().unwrap();
            stdin.write_all(payload.to_string().as_bytes()).unwrap();
            drop(stdin);
            wait_until("a request", || request.exists());
            busy.unlock().unwrap();
            let output = hook.wait_with_output().unwrap();
            assert!(output.status.success() && output.stdout.is_empty());
            let errors = String::from_utf8(output.stderr).unwrap();
            let has_waited = errors.is_empty();
            assert!(has_waited || errors.contains(record), "{errors}");
            has_waited
        });
        assert!(has_asked, "{record}");
    }
}

#[cfg(unix)]
#[test]
fn requests_during_a_sync_make_exactly_one_more_follow() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.set_up();
    git.hold();
    let before = git.fetches();
    a.hook("first");
    wait_until("the first fetch", || git.fetches() == before + 1);
    let sessions = ["one", "two", "three", "four"];
    thread::scope(|scope| {
        for session in sessions {
            let a = &a;
            scope.spawn(move || a.hook(session));
        }
    });
    assert_eq!(git.fetches(), before + 1);
    git.let_go();
    a.settle();
    assert_eq!(git.fetches(), before + 2);
    assert!(!git.overlapped());
    assert!(sessions.iter().all(|session| world.holds(&a, session)));
}

/// What `buddy frames` says about the bottles, for as long as this lives.
#[cfg(unix)]
struct Stream {
    child: Child,
    states: Receiver<String>,
}

#[cfg(unix)]
impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(unix)]
impl Stream {
    fn start(device: &Device) -> Self {
        let mut child = spawn(&mut device.command(&["frames"]));
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let (sender, states) = channel();
        thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                if line.contains(r#""type":"state""#) && sender.send(line).is_err() {
                    return;
                }
            }
        });
        Self { child, states }
    }

    fn wait_for(&self, what: &str, wanted: impl Fn(&str) -> bool) {
        let start = Instant::now();
        while let Some(left) = LIMIT.checked_sub(start.elapsed()) {
            match self.states.recv_timeout(left) {
                Ok(state) if wanted(&state) => return,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        panic!("the stream never showed {what}");
    }
}

#[cfg(unix)]
#[test]
fn views_receive_by_themselves_and_an_opened_bottle_disappears_elsewhere() {
    let world = World::new();
    let git = Git::new(&world);
    let (a, b) = (git.device(&world, "a"), world.device("b"));
    a.set_up();
    b.set_up();
    let before = git.fetches();
    // As many as there are Claude Code sessions.
    let streams = [(); 4].map(|()| Stream::start(&a));
    for stream in &streams {
        stream.wait_for("the beach", |state| !state.contains("web"));
    }
    b.hook("web");
    wait_until("the event", || world.holds(&b, "web"));
    // The last sync is recent, so nobody asked for another one.
    assert_eq!(git.fetches(), before);
    a.age(30);
    for stream in &streams {
        stream.wait_for("the bottle", |state| state.contains("web"));
    }
    a.settle();
    assert_eq!(git.fetches(), before + 1);

    let stream = Stream::start(&b);
    stream.wait_for("the bottle", |state| state.contains("web"));
    a.ok(&["open"]);
    wait_until("the opened bottle", || world.holds(&a, "opened"));
    b.settle();
    b.age(30);
    stream.wait_for("an empty beach", |state| !state.contains("· web ·"));
    b.settle();
    assert!(!git.overlapped());
}

/// Nobody presses a key until the bottle is there.
#[cfg(unix)]
#[test]
fn an_open_live_view_receives_by_itself() {
    // The note in the bottle of a session that waits, on the full beach. Nothing else has this color.
    const NOTE: &[u8] = b"2;240;104;88";
    let world = World::new();
    let git = Git::new(&world);
    let (a, b) = (git.device(&world, "a"), world.device("b"));
    a.set_up();
    b.set_up();
    let before = git.fetches();
    let size = (80, 24);
    let mut command = a.command(&["watch"]);
    command.env("BUDDY_TIME", "12:00");
    let (mut child, _tty, mut master) = terminal::spawn_sized(command, false, size);
    let output = terminal::read_in_background(master.try_clone().unwrap());
    let mut written = Vec::new();
    let mut screen_until = |what: &str, wanted: &[u8]| {
        // The view never stops writing, so this is for the whole wait.
        let deadline = Instant::now() + LIMIT;
        while !written.ends_with(wanted) {
            let left = deadline.saturating_duration_since(Instant::now());
            written.push(output.recv_timeout(left).unwrap_or_else(|_| {
                let screen = terminal::screen(&String::from_utf8_lossy(&written), size);
                panic!("the view never showed {what}. The last screen:\n{screen}")
            }));
        }
        written.windows(NOTE.len()).any(|part| part == NOTE)
    };
    // The sky at the top, which is in the first frame.
    assert!(!screen_until("the beach", b"2;96;182;236"));
    b.hook("web");
    wait_until("the event", || world.holds(&b, "web"));
    // The last sync is recent, so the view asked for none.
    assert_eq!(git.fetches(), before);
    a.age(30);
    assert!(screen_until("the bottle", NOTE));
    a.settle();
    assert_eq!(git.fetches(), before + 1);
    assert!(!git.overlapped());
    master.write_all(b"q").unwrap();
    assert!(terminal::wait(&mut child).success());
}

#[cfg(unix)]
#[test]
fn without_a_setup_nothing_starts_and_nothing_is_written() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    let said = a.run(&["sync", "status"]);
    assert_eq!(said.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&said.stdout).contains("not set up"));
    assert!(!a.home.exists());
    a.hook("web");
    let stream = Stream::start(&a);
    stream.wait_for("the bottle", |state| state.contains("web"));
    a.ok(&["open"]);
    stream.wait_for("an empty beach", |state| !state.contains("· web ·"));
    a.ok(&["sync", "background"]);
    assert_eq!(
        files_but_panes(&a.home),
        [
            "device-id",
            "events",
            "log.lock",
            "panes.lock",
            "session-folders.json",
            "session-folders.lock",
        ]
    );
    assert!(!git.dir.join("fetches").exists());
}

#[cfg(unix)]
#[test]
fn failures_are_told_by_the_status_and_make_attempts_rare() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.set_up();
    let said = a.ok(&["sync", "status"]);
    let remote = world.remote();
    let expected = format!(
        "Sync is set up with {}.\nIt last worked just now.\n",
        remote.display()
    );
    assert_eq!(said, expected);

    let away = world.dir.path().join("away.git");
    fs::rename(&remote, &away).unwrap();
    let before = git.fetches();
    let failures = |count| {
        wait_until("a failure", || a.record()["failures"] == count);
        assert_eq!(git.fetches() as u64, before as u64 + count);
    };
    a.hook("web");
    failures(1);
    let said = a.run(&["sync", "status"]);
    assert_eq!(said.status.code(), Some(1));
    let said = String::from_utf8(said.stdout).unwrap();
    assert!(said.contains("It last worked just now."), "{said}");
    let failed = "The latest attempt failed just now: git fetch failed: ";
    assert!(said.contains(failed), "{said}");

    // The next event does not make git start. The one that waits goes on when the time has come.
    a.hook("api");
    thread::sleep(Duration::from_secs(1));
    failures(1);
    a.age(30);
    failures(2);
    a.age(30);
    thread::sleep(Duration::from_secs(1));
    failures(2);
    a.age(30);
    failures(3);
    // From the longest pause on nobody waits, and yet the request is kept.
    a.pretend_failures(6);
    wait_until("the end of the process", || !is_syncing(&a.home));
    a.hook("docs");
    assert!(a.home.join("sync.wanted").exists());

    // The user does not have to wait, and starts over also when it fails again.
    assert!(a.fails(&["sync"]).contains("git fetch failed"));
    assert_eq!(a.record()["failures"], 1);
    fs::rename(&away, &remote).unwrap();
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(a.ok(&["sync", "status"]), expected);
    a.settle();
    a.hook("last");
    wait_until("the next event", || world.holds(&a, "last"));
    assert!(!git.overlapped());
}

#[test]
fn the_status_never_shows_or_keeps_a_login() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    // Nothing listens on this port of this machine.
    let url = "https://me:t0ken@127.0.0.1:1/x.git";
    a.fails(&["sync", "git", url]);
    let said = String::from_utf8(a.run(&["sync", "status"]).stdout).unwrap();
    assert!(said.starts_with("Sync is set up with https://127.0.0.1:1/x.git.\n"));
    assert!(said.contains("It has not worked yet."), "{said}");
    let record = a.record().to_string();
    assert!(!said.contains("t0ken") && !record.contains("t0ken"));
    a.ok(&["sync", "off"]);
    assert_eq!(
        files_but_panes(&a.home),
        [
            "device-id",
            "events",
            "log.lock",
            "panes.lock",
            "session-folders.json",
            "session-folders.lock",
            "sync.lock",
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_request_that_a_failed_sync_by_hand_took_is_tried_again() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.set_up();
    // A pause that is long enough for all that follows.
    a.pretend_failures(1);
    a.hook("web");
    wait_until("a process that waits", || is_syncing(&a.home));
    git.hold();
    let before = git.fetches();
    let by_hand = spawn(&mut a.command(&["sync"]));
    wait_until("the sync by hand", || git.fetches() > before);
    // It took the request, so nothing is left to wait for.
    wait_until("the end of the process", || !is_syncing(&a.home));
    let (remote, away) = (world.remote(), world.dir.path().join("away.git"));
    fs::rename(&remote, &away).unwrap();
    git.let_go();
    assert!(failure(by_hand.wait_with_output().unwrap()).contains("git fetch failed"));
    fs::rename(&away, &remote).unwrap();
    wait_until("another process that waits", || is_syncing(&a.home));
    assert!(!world.holds(&a, "web"));
    a.age(30);
    wait_until("the event", || world.holds(&a, "web"));
    a.settle();
}

#[cfg(unix)]
#[test]
fn an_interrupted_sync_by_hand_does_not_hide_the_last_failure() {
    use rustix::process::{Pid, Signal, kill_process};
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.set_up();
    let (remote, away) = (world.remote(), world.dir.path().join("away.git"));
    fs::rename(&remote, &away).unwrap();
    a.fails(&["sync"]);
    a.pretend_failures(3);
    let failed = a.record();
    git.hold();
    let before = git.fetches();
    let by_hand = spawn(&mut a.command(&["sync"]));
    wait_until("the sync by hand", || git.fetches() > before);
    let shows_failure = || {
        let output = a.run(&["sync", "status"]);
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(said.contains("git fetch failed: "), "{said}");
        for key in ["failures", "failed", "error", "success"] {
            assert_eq!(a.record()[key], failed[key], "{key}");
        }
    };
    // Neither while it runs nor after it was stopped.
    shows_failure();
    kill_process(Pid::from_child(&by_hand), Signal::INT).unwrap();
    assert!(failure(by_hand.wait_with_output().unwrap()).contains("stopped by a signal"));
    shows_failure();

    git.let_go();
    fs::rename(&away, &remote).unwrap();
    a.ok(&["sync"]);
    assert!(!a.ok(&["sync", "status"]).contains("failed"));
}

#[test]
fn a_hatch_and_a_rename_are_sent_by_themselves() {
    let world = World::new();
    let a = world.device("a");
    a.set_up();
    for (command, name) in [("hatch", "Momo"), ("rename", "Kiki")] {
        a.ok(&[command, name]);
        wait_until("the name arrives", || {
            let branch = a.branch();
            world.branches().contains(&branch)
                && world
                    .on_remote(&["show", &format!("{branch}:events.jsonl")], b"")
                    .contains(name)
        });
    }
}
