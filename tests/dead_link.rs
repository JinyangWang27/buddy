//! Runs the real binary with a data directory behind a link that leads nowhere, as with a disk that is not
//! connected. What is there may be anything, so no command may take it for empty.
#![cfg(unix)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

/// A folder with a data directory in it, all or part of which is on a disk that can go away.
struct Setup {
    dir: TempDir,
    home: PathBuf,
    /// Where the disk is while it is there.
    disk: PathBuf,
    /// The link to it.
    link: PathBuf,
}

/// Which part is behind the link.
#[derive(Clone, Copy, Debug)]
enum Part {
    Events,
    Home,
    /// The folder that the data directory is in.
    Above,
}

const PARTS: [Part; 3] = [Part::Events, Part::Home, Part::Above];

impl Setup {
    /// The disk is there and holds a Buddy and a session that waits.
    fn new(part: Part) -> Self {
        let dir = tempdir().unwrap();
        let (disk, home) = (dir.path().join("disk"), dir.path().join("home"));
        fs::create_dir(&disk).unwrap();
        fs::create_dir(dir.path().join("person")).unwrap();
        let (link, home) = match part {
            Part::Events => {
                fs::create_dir(&home).unwrap();
                (home.join("events"), home)
            }
            Part::Home => (home.clone(), home),
            Part::Above => (home.clone(), home.join("buddy")),
        };
        symlink(&disk, &link).unwrap();
        let setup = Self {
            dir,
            home,
            disk,
            link,
        };
        assert_eq!(setup.hook("1"), "");
        let (code, said, errors) = setup.run(&["hatch", "Momo"]);
        assert_eq!((code, errors.as_str()), (0, ""), "{said}");
        setup
    }

    fn away(&self) -> PathBuf {
        self.dir.path().join("away")
    }

    fn disconnect(&self) {
        fs::rename(&self.disk, self.away()).unwrap();
    }

    fn connect(&self) {
        // Nobody may have put anything in its place.
        assert!(!self.disk.exists());
        fs::rename(self.away(), &self.disk).unwrap();
    }

    fn command(&self, args: &[&str]) -> Command {
        command(&self.home, &self.dir.path().join("person"), args)
    }

    /// The exit code, stdout and stderr.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        texts(self.command(args).output().unwrap())
    }

    /// Lets a session wait. Returns what the hook wrote to stderr. It must not disturb the agent.
    fn hook(&self, session: &str) -> String {
        let payload = json!({"hook_event_name": "Notification", "cwd": "/tmp/web",
                             "notification_type": "permission_prompt", "session_id": session});
        let mut command = self.command(&["hook", "claude"]);
        command.stdin(Stdio::piped());
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(payload.to_string().as_bytes()).unwrap();
        drop(stdin);
        let (code, said, errors) = texts(child.wait_with_output().unwrap());
        assert_eq!((code, said.as_str()), (0, ""));
        errors
    }

    /// What tells the user which link it is.
    fn reason(&self) -> String {
        format!(
            "the link {:?} leads to something that is not there",
            self.link
        )
    }

    /// Checks that a command fails, names the link and says nothing else.
    fn refuses(&self, args: &[&str]) {
        let (code, said, errors) = self.run(args);
        assert_eq!((code, said.as_str()), (1, ""), "{args:?}: {errors}");
        assert!(errors.contains(&self.reason()), "{args:?}: {errors}");
        assert_eq!(errors.lines().count(), 1, "{args:?}: {errors}");
    }
}

fn command(home: &Path, person: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    for name in [
        "REX_BLOCK",
        "REX_SERVER",
        "TMUX",
        "TMUX_PANE",
        "CMUX_SURFACE_ID",
        "CMUX_SOCKET_PATH",
        "TERM_PROGRAM",
    ] {
        command.env_remove(name);
    }
    command
        .args(args)
        .env("BUDDY_HOME", home)
        .env("HOME", person)
        .env("PATH", person)
        .stdin(Stdio::null());
    command
}

fn texts(output: Output) -> (i32, String, String) {
    let text = |bytes| String::from_utf8(bytes).unwrap();
    let code = output.status.code().unwrap();
    (code, text(output.stdout), text(output.stderr))
}

/// The first state that `buddy frames` sends.
fn state(mut frames: Command) -> Value {
    let mut child = frames.stdout(Stdio::piped()).spawn().unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut messages = lines.map(|line| serde_json::from_str::<Value>(&line.unwrap()).unwrap());
    let state = messages.find(|message| message["type"] == "state").unwrap();
    // It ends once nobody reads.
    drop(messages);
    assert!(child.wait().unwrap().success());
    state
}

#[test]
fn every_command_that_reads_says_that_it_cannot() {
    for part in PARTS {
        let setup = Setup::new(part);
        setup.disconnect();
        setup.refuses(&["line"]);
        setup.refuses(&["notes", "--sessions"]);

        let (code, said, errors) = setup.run(&["status"]);
        assert_eq!(code, 1, "{part:?}");
        assert!(!said.contains("Hatch one"), "{said}");
        let start = "buddy status: incomplete, cannot read the event logs: ";
        assert!(errors.starts_with(&format!("{start}{}", setup.reason())));
        let (code, said, errors) = setup.run(&["status", "--json"]);
        assert_eq!((code, errors.as_str()), (1, ""));
        let answer: Value = serde_json::from_str(&said).unwrap();
        assert_eq!(answer["gaps"][0]["log"], Value::Null);
        let reason = answer["gaps"][0]["reason"].as_str().unwrap();
        assert!(reason.starts_with(&setup.reason()), "{reason}");

        for name in ["level", "watch", "open"] {
            let (code, _, errors) = setup.run(&[name]);
            assert_eq!(code, 0, "{name}");
            let start = format!("buddy {name}: part of the event logs cannot be read");
            assert!(errors.starts_with(&start), "{errors}");
        }
        assert_eq!(state(setup.command(&["frames"]))["incomplete"], true);

        // Reading has put nothing there, and all is back with the disk.
        setup.connect();
        assert_eq!(setup.run(&["line"]).1, "1 waiting\n");
    }
}

#[test]
fn nothing_is_written_in_place_of_what_is_away() {
    for part in PARTS {
        let setup = Setup::new(part);
        setup.disconnect();
        // All of these would decide by the logs what to write.
        setup.refuses(&["hatch", "Pip"]);
        setup.refuses(&["rename", "Pip"]);
        setup.refuses(&["species", "dragon", "--yes"]);
        let errors = setup.hook("2");
        let expected = format!("buddy hook: {}", setup.reason());
        assert!(errors.starts_with(&expected), "{errors}");
        if !matches!(part, Part::Events) {
            for args in [
                &["device-name", "desk"][..],
                &["look"],
                &["look", "--pet=mine"],
                &["look", "--hatched"],
                &["look", "--reset"],
                &["notes"],
                &["notes", "--file=Chat.md"],
                &["notes", "--reset"],
                &["desktop", "on"],
                &["desktop", "off"],
                &["desktop", "status"],
                &["desktop"],
                &["sync"],
                &["sync", "status"],
                &["sync", "restore"],
                &["sync", "git", "/nowhere"],
            ] {
                setup.refuses(args);
            }
        }
        setup.connect();
        // The event that came meanwhile is lost, and nothing else.
        assert_eq!(setup.run(&["line"]).1, "1 waiting\n");
        assert!(setup.run(&["status"]).1.starts_with("Momo the sprout\n"));
        assert_eq!(setup.hook("3"), "");
        assert_eq!(setup.run(&["line"]).1, "2 waiting\n");
    }
}

#[test]
fn a_slash_at_the_end_does_not_create_what_the_link_leads_to() {
    for end in ["/", "//", "/."] {
        let mut setup = Setup::new(Part::Home);
        setup.home = format!("{}{end}", setup.link.display()).into();
        assert_eq!(setup.run(&["line"]).1, "1 waiting\n");
        setup.disconnect();
        let errors = setup.hook("2");
        let expected = format!("buddy hook: {}", setup.reason());
        assert!(errors.starts_with(&expected), "{end}: {errors}");
        setup.refuses(&["line"]);
        setup.refuses(&["device-name", "desk"]);
        assert!(!setup.disk.exists(), "{end}");
        setup.connect();
        assert_eq!(setup.run(&["line"]).1, "1 waiting\n");
    }
}

#[test]
fn a_link_to_a_folder_that_is_there_works() {
    for part in PARTS {
        let setup = Setup::new(part);
        assert_eq!(setup.run(&["line"]), (0, "1 waiting\n".into(), "".into()));
        let (code, said, errors) = setup.run(&["status"]);
        assert_eq!((code, errors.as_str()), (0, ""));
        assert!(said.starts_with("Momo the sprout\n"), "{said}");
        for name in ["level", "watch", "open"] {
            let (code, _, errors) = setup.run(&[name]);
            assert_eq!((code, errors.as_str()), (0, ""), "{name}");
        }
        let state = state(setup.command(&["frames"]));
        assert_eq!(
            (&state["waiting"], state.get("incomplete")),
            (&json!(1), None)
        );
    }
}

#[test]
fn what_is_simply_not_there_yet_is_empty() {
    let dir = tempdir().unwrap();
    let there = dir.path().join("there");
    fs::create_dir(&there).unwrap();
    symlink(&there, dir.path().join("link")).unwrap();
    // Also in a folder behind a link, if that leads somewhere.
    for home in ["there", "missing", "missing/too", "link/missing"] {
        let run = |args: &[&str]| {
            let mut command = command(&dir.path().join(home), &there, args);
            texts(command.output().unwrap())
        };
        assert_eq!(run(&["line"]), (0, "nothing waiting\n".into(), "".into()));
        for name in ["status", "level", "watch", "open"] {
            let (code, _, errors) = run(&[name]);
            assert_eq!((code, errors.as_str()), (0, ""), "{home}: {name}");
        }
    }
    assert!(!dir.path().join("missing").exists());
    assert_eq!(fs::read_dir(&there).unwrap().count(), 0);
}
