//! The pet as an image, in a terminal that can show one.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, Command};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};
use tempfile::tempdir;

use super::desk::{block_sheet, code, color};
use crate::sheet::install;
use crate::terminal::{
    LIMIT, read_in_background, read_to_end, spawn_sized, wait, wait_for, wait_for_any,
};

pub const QUESTION: &[u8] = b"\x1b_Gi=1651860480,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";
pub const YES: &[u8] = b"\x1b_Gi=1651860480;OK\x1b\\";
/// What sends the first picture, what ends the command that places one, and what takes the first one away.
pub const SENT: &[u8] = b"\x1b_Ga=t,i=1651860480,f=100,q=1,m=";
const PLACED: &[u8] = b"C=1,q=1\x1b\\";
const FORGOTTEN: &[u8] = b"\x1b_Ga=d,d=I,i=1651860480,q=2\x1b\\";

/// `buddy watch` in a terminal that belongs to nobody and is not inside tmux, with these variables on top.
pub fn watch_for_images(
    home: &Path,
    args: &[&str],
    vars: &[(&str, &str)],
    size: (u16, u16),
) -> (Child, File, File) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .arg("watch")
        .args(args)
        .env("BUDDY_HOME", home)
        .env("BUDDY_TIME", "12:00")
        .env("HOME", home)
        .env("PATH", home.join("no-commands"))
        .env("TERM", "xterm-256color");
    for name in ["TERM_PROGRAM", "REX_BLOCK", "TMUX", "TMUX_PANE", "STY"] {
        command.env_remove(name);
    }
    command.envs(vars.iter().copied());
    spawn_sized(command, false, size)
}

#[test]
fn a_terminal_that_can_gets_the_pet_as_an_image_and_nothing_stays_behind() {
    // The pet starts with its first frame, and shows the second one for the quarter of a second after that. A terminal
    // that answers only then gets that one first, as on a busy machine.
    for late in [0, 350] {
        let home = tempdir().unwrap();
        let home = home.path();
        install(home, "mine", "sheet.png", &block_sheet(200));
        let (mut child, tty, mut master) = watch_for_images(home, &[], &[], (80, 24));
        let output = read_in_background(master.try_clone().unwrap());
        assert!(wait_for(&output, QUESTION));
        // Until there is an answer, it is drawn in blocks.
        let blocks = [0, 1].map(|column| code(color(0, column, 200), false));
        assert!(wait_for_any(&output, &blocks));
        thread::sleep(Duration::from_millis(late));
        master.write_all(YES).unwrap();
        let mut seen = Vec::new();
        read_until(&output, &mut seen, PLACED);
        // From here on, there are only images.
        let from = seen.len();
        // The other frame is sent once, replaces this one, and goes again. This one is not sent again.
        for _ in 0..2 {
            read_until(&output, &mut seen, b"p=1,q=2\x1b\\");
            seen.push(output.recv_timeout(LIMIT).unwrap());
        }
        let told = commands(&seen);
        let (one, other) = (&told[0].1, &told[2].1);
        assert_ne!(one, other);
        let expected = [
            ("send", one),
            ("place", one),
            ("send", other),
            ("place", other),
            ("remove", one),
            ("place", one),
            ("remove", other),
        ];
        assert!(
            told.iter().map(|(what, id)| (*what, id)).eq(expected),
            "{told:?}"
        );
        master.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
        seen.extend(read_to_end(&output, tty));
        let rest = String::from_utf8_lossy(&seen[from..]).into_owned();
        for blocks in &blocks {
            let blocks = str::from_utf8(blocks).unwrap();
            assert!(!rest.contains(blocks), "blocks under the image");
        }
        let (view, _) = rest.split_once("\x1b[?1049l").unwrap();
        let view = [&seen[..from], view.as_bytes()].concat();
        assert!(left_behind(&view).is_empty(), "{:?}", commands(&view));
    }
}

#[test]
fn nobody_is_asked_who_could_not_answer_or_should_not() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    for (args, vars) in [
        (&["--blocks"][..], &[][..]),
        (&[], &[("TMUX", "/tmp/tmux,1,0")]),
        (&[], &[("STY", "1.screen")]),
        // As over SSH from inside tmux.
        (&[], &[("TERM", "tmux-256color")]),
        (&[], &[("TERM", "screen")]),
    ] {
        let (mut child, tty, mut master) = watch_for_images(home, args, vars, (80, 24));
        let output = read_in_background(master.try_clone().unwrap());
        let mut seen = Vec::new();
        let blocks = code(color(0, 0, 200), false);
        while !seen.ends_with(&blocks) {
            seen.push(output.recv_timeout(LIMIT).unwrap());
        }
        master.write_all(b"q").unwrap();
        assert!(wait(&mut child).success());
        seen.extend(read_to_end(&output, tty));
        let has_command = seen.windows(3).any(|part| part == b"\x1b_G");
        assert!(!has_command, "{args:?} {vars:?}");
    }
}

#[test]
fn a_terminal_that_refuses_a_picture_gets_blocks_again() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    let (mut child, _tty, mut master) = watch_for_images(home, &[], &[], (80, 24));
    let output = read_in_background(master.try_clone().unwrap());
    assert!(wait_for(&output, QUESTION));
    master.write_all(YES).unwrap();
    assert!(wait_for(&output, SENT));
    // With a letter that would end the view if it were a key.
    master
        .write_all(b"\x1b_Gi=1651860480;EINVAL:quota\x1b\\")
        .unwrap();
    assert!(wait_for(&output, FORGOTTEN));
    assert!(wait_for(&output, &code(color(0, 0, 200), false)));
    master.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}

#[test]
fn another_size_and_another_pet_replace_the_images() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    let (mut child, tty, mut master) = watch_for_images(home, &[], &[], (80, 24));
    let output = read_in_background(master.try_clone().unwrap());
    assert!(wait_for(&output, QUESTION));
    master.write_all(YES).unwrap();
    assert!(wait_for(&output, SENT));
    // Nothing sends SIGWINCH here, but the view looks at the size before each frame.
    let size = rustix::termios::Winsize {
        ws_row: 10,
        ws_col: 60,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    rustix::termios::tcsetwinsize(&tty, size).unwrap();
    assert!(wait_for(&output, FORGOTTEN));
    // In blocks at first, and as an image once the size has stayed the same.
    // Whichever of its two frames the pet shows then: on a busy machine, that moment can be a single one.
    let blocks = [0, 1].map(|column| code(color(0, column, 200), true));
    assert!(wait_for_any(&output, &blocks));
    assert!(wait_for(&output, SENT));

    install(home, "other", "sheet.png", &block_sheet(90));
    let look = Command::new(env!("CARGO_BIN_EXE_buddy"))
        .args(["look", "--pet", "other"])
        .env("BUDDY_HOME", home)
        .env("HOME", home)
        .output()
        .unwrap();
    assert!(look.status.success());
    assert!(wait_for(&output, FORGOTTEN));
    assert!(wait_for(&output, SENT));
    master.write_all(b"q").unwrap();
    assert!(wait(&mut child).success());
}

#[test]
fn a_size_that_never_stays_the_same_is_survived() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    for args in [&[][..], &["--blocks"]] {
        let (mut child, tty, mut master) = watch_for_images(home, args, &[], (90, 30));
        let output = read_in_background(master.try_clone().unwrap());
        assert!(wait_for(&output, b"\x1b[?1049h"));
        master.write_all(YES).unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        for step in (0..40).cycle() {
            let size = rustix::termios::Winsize {
                ws_row: 34 - step / 4,
                ws_col: 100 - step,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            rustix::termios::tcsetwinsize(&tty, size).unwrap();
            thread::sleep(Duration::from_millis(4));
            if Instant::now() > until {
                break;
            }
            assert!(child.try_wait().unwrap().is_none(), "{args:?}: ended");
        }
        master.write_all(b"q").unwrap();
        assert!(wait(&mut child).success(), "{args:?}");
    }
}

#[test]
fn an_answer_that_comes_while_leaving_does_not_reach_the_shell() {
    let home = tempdir().unwrap();
    let home = home.path();
    let (mut child, tty, mut master) = watch_for_images(home, &[], &[], (80, 24));
    let output = read_in_background(master.try_clone().unwrap());
    assert!(wait_for(&output, QUESTION));
    master.write_all(b"q").unwrap();
    thread::sleep(Duration::from_millis(20));
    master.write_all(YES).unwrap();
    assert!(wait(&mut child).success());
    assert_eq!(rustix::io::ioctl_fionread(&tty).unwrap(), 0);
}

/// The commands about pictures in what was written: what each does, and to which one. A picture that arrives in several
/// parts is sent with the first.
fn commands(output: &[u8]) -> Vec<(&'static str, String)> {
    let output = String::from_utf8_lossy(output);
    let commands = output.split("\x1b_G").skip(1);
    let command = |command: &str| {
        let what = [
            ("a=t,", "send"),
            ("a=p,", "place"),
            ("a=d,d=i,", "remove"),
            ("a=d,d=I,", "forget"),
        ];
        let is_it = |(start, _): &&(&str, _)| command.starts_with(start);
        let (start, what) = what.iter().find(is_it)?;
        let picture = command[start.len()..].strip_prefix("i=")?;
        let digits = picture.find(|c: char| !c.is_ascii_digit())?;
        Some((*what, picture[..digits].to_owned()))
    };
    commands.filter_map(command).collect()
}

/// The pictures that are still in the terminal after all of this.
fn left_behind(output: &[u8]) -> BTreeSet<String> {
    let mut left = BTreeSet::new();
    for (what, picture) in commands(output) {
        match what {
            "forget" => left.remove(&picture),
            _ => left.insert(picture),
        };
    }
    left
}

/// Reads until this was written, and keeps all of it.
fn read_until(output: &Receiver<u8>, seen: &mut Vec<u8>, wanted: &[u8]) {
    let deadline = Instant::now() + LIMIT;
    while !seen.ends_with(wanted) {
        let left = deadline.saturating_duration_since(Instant::now());
        seen.push(output.recv_timeout(left).unwrap());
    }
}

#[test]
fn signals_take_the_images_away() {
    // The start of a key without its end keeps the loop from cleaning up itself.
    for (signal, keys) in [
        (Signal::TERM, ""),
        (Signal::TERM, "\x1b["),
        (Signal::HUP, "\x1b["),
    ] {
        let home = tempdir().unwrap();
        let home = home.path();
        install(home, "mine", "sheet.png", &block_sheet(200));
        let (mut child, tty, mut master) = watch_for_images(home, &[], &[], (80, 24));
        let output = read_in_background(master.try_clone().unwrap());
        assert!(wait_for(&output, QUESTION));
        master.write_all(YES).unwrap();
        // Whichever frame of the pet that is.
        let mut seen = Vec::new();
        read_until(&output, &mut seen, PLACED);
        assert!(!left_behind(&seen).is_empty());
        if !keys.is_empty() {
            master.write_all(keys.as_bytes()).unwrap();
            // Time enough to read it.
            thread::sleep(Duration::from_millis(300));
        }
        kill_process(Pid::from_child(&child), signal).unwrap();
        assert!(wait(&mut child).success());
        seen.extend(read_to_end(&output, tty));
        let left = left_behind(&seen);
        assert!(left.is_empty(), "{signal:?} {keys:?}: {left:?}");
    }
}

/// How a terminal looks that a busy machine lets wait: it takes nothing for a while, and then goes on.
#[test]
fn a_terminal_that_is_slow_gets_all_that_belongs_to_the_end() {
    let home = tempdir().unwrap();
    let home = home.path();
    install(home, "mine", "sheet.png", &block_sheet(200));
    unreadable_log(home);
    let (mut child, tty, master) = watch_for_images(home, &[], &[], (200, 60));
    let mut seen = Vec::new();
    let mut read_until = |wanted: &[u8]| {
        let mut chunk = [0; 4096];
        let deadline = Instant::now() + LIMIT;
        while !seen.windows(wanted.len()).any(|part| part == wanted) {
            // The beach never stops, so there is always something to read.
            assert!(Instant::now() < deadline);
            let count = (&master).read(&mut chunk).unwrap();
            seen.extend(&chunk[..count]);
        }
    };
    read_until(QUESTION);
    (&master).write_all(YES).unwrap();
    read_until(PLACED);
    // The beach fills up what the terminal holds, and then the view waits in the middle of a frame.
    thread::sleep(Duration::from_millis(500));
    kill_process(Pid::from_child(&child), Signal::TERM).unwrap();
    thread::sleep(Duration::from_millis(700));
    let output = read_in_background(master);
    assert!(wait(&mut child).success());
    seen.extend(read_to_end(&output, tty));
    let left = left_behind(&seen);
    assert!(left.is_empty(), "{left:?}");
    let end = String::from_utf8_lossy(&seen).into_owned();
    let (_, end) = end.rsplit_once("\x1b[?1049l").expect("not restored");
    assert_eq!(end.matches(UNREAD).count(), 1, "{end:?}");
    // The frame that was stuck does not go on over the shell.
    assert!(!end.contains("\x1b[38;2;"), "{end:?}");
}

/// What the view says of it once it has been left.
const UNREAD: &str = "buddy watch: part of the event logs cannot be read";

fn unreadable_log(home: &Path) {
    fs::create_dir_all(home.join("events")).unwrap();
    fs::write(home.join("events/other.jsonl"), "garbage\n").unwrap();
}

#[test]
fn the_last_messages_are_told_whatever_keeps_the_view_from_leaving() {
    for (keys, pause) in [
        ("", 0),
        // Half an answer of the terminal, for whose rest the loop waits longer than the guard lets it.
        ("\x1b_G", 20),
        // The start of a key, for whose rest the input library waits forever.
        ("\x1b[", 300),
    ] {
        let home = tempdir().unwrap();
        let home = home.path();
        unreadable_log(home);
        let args = ["--pet", "nobody"];
        let (mut child, tty, mut master) = watch_for_images(home, &args, &[], (80, 24));
        let output = read_in_background(master.try_clone().unwrap());
        let mut seen = Vec::new();
        read_until(&output, &mut seen, QUESTION);
        // The cursor is hidden after the first frame.
        read_until(&output, &mut seen, b"\x1b[?25l");
        master.write_all(keys.as_bytes()).unwrap();
        thread::sleep(Duration::from_millis(pause));
        kill_process(Pid::from_child(&child), Signal::TERM).unwrap();
        assert!(wait(&mut child).success(), "{keys:?}");
        seen.extend(read_to_end(&output, tty));
        let end = String::from_utf8_lossy(&seen).into_owned();
        let (_, end) = end.rsplit_once("\x1b[?1049l").expect("not restored");
        for told in [UNREAD, "buddy watch: pet nobody not shown"] {
            assert_eq!(end.matches(told).count(), 1, "{keys:?}: {told} in {end:?}");
        }
    }
}
