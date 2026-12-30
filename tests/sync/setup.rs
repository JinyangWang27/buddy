//! `buddy sync setup`, with a stand-in for `gh`.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use super::world::{Device, World, output, script};
use crate::terminal;

/// A stand-in for `gh` that answers as version 2.89 does. It knows one account, `you`, whose only repository is the
/// remote of the world.
struct Hub<'a> {
    world: &'a World,
    dir: PathBuf,
}

impl<'a> Hub<'a> {
    const PLACE: &'static str = "you/buddy-events";

    fn new(world: &'a World) -> Self {
        let dir = world.dir.path().join("hub");
        fs::create_dir(&dir).unwrap();
        let hub = Self { world, dir };
        script(
            &hub.dir.join("gh"),
            r#"
cd "$(dirname "$0")" || exit 9
echo "${GH_TOKEN:-none} $*" >> calls
# Colors in the answer, and more on stderr.
[ -z "$GH_FORCE_TTY$CLICOLOR_FORCE" ] || exit 9
[ -z "${GH_DEBUG-$DEBUG}" ] || echo "* Request at 2026-12-28" >&2
fail() { echo "{\"message\":\"$1\",\"status\":\"$2\"}"; echo "gh: $1 (HTTP $2)" >&2; exit 1; }
if [ "$*" = "config get git_protocol --host github.com" ]; then cat protocol; exit; fi
[ "$1 $2 $3" = "api --hostname github.com" ] || exit 9
shift 3
if [ ! -f login ]; then echo "To get started with GitHub CLI, please run:  gh auth login" >&2; exit 4; fi
case "$*" in
    user) [ -f expired ] && fail "Bad credentials" 401; cat login ;;
    repos/you/buddy-events) [ -f repository ] || fail "Not Found" 404; cat repository ;;
    "repos/you/buddy-events/branches?per_page=100") [ -f conflict ] && fail "Git Repository is empty." 409; cat branches ;;
    "--method POST user/repos -f name=buddy-events -f description="*" -F private=true")
        [ -f refusal ] && fail "$(cat refusal)" "$(cat status)"
        cp made repository; cat made ;;
    *) exit 9 ;;
esac"#,
        );
        hub.put("login", r#"{"login":"you","id":1}"#);
        hub.put("protocol", "https\n");
        hub.put("made", &Self::repository("private"));
        // Git goes to the remote of the world instead.
        let remote = world.remote();
        let ways = ["https://github.com/", "git@github.com:"];
        let ways = ways.map(|way| format!("insteadOf = {way}{}.git\n", Self::PLACE));
        let config = format!("[url \"{}\"]\n{}", remote.display(), ways.concat());
        hub.put("gitconfig", &config);
        hub
    }

    fn repository(visibility: &str) -> String {
        json!({
            "full_name": Self::PLACE,
            "private": visibility != "public",
            "visibility": visibility,
        })
        .to_string()
    }

    fn put(&self, file: &str, text: &str) {
        fs::write(self.dir.join(file), text).unwrap();
    }

    /// What `gh` was asked since the last time, each with the login from the environment.
    fn calls(&self) -> String {
        let calls = self.dir.join("calls");
        let text = fs::read_to_string(&calls).unwrap_or_default();
        let _ = fs::remove_file(calls);
        text
    }

    /// Runs `buddy sync setup` with this `gh` alone on the `PATH`, beside git.
    fn command(&self, device: &Device, args: &[&str]) -> Command {
        let branch = |name: String| {
            let commit = self.world.on_remote(&["rev-parse", &name], b"");
            json!({ "name": name, "commit": { "sha": commit } })
        };
        let branches: Vec<Value> = self.world.branches().into_iter().map(branch).collect();
        self.put("branches", &json!(branches).to_string());
        let mut command = device.command(&[&["sync", "setup"], args].concat());
        command.env("PATH", self.path(&self.dir));
        command.env("GIT_CONFIG_GLOBAL", self.dir.join("gitconfig"));
        for name in ["GH_TOKEN", "GITHUB_TOKEN"] {
            command.env_remove(name);
        }
        // Whatever the user has set for other programs.
        for name in ["DEBUG", "GH_FORCE_TTY", "CLICOLOR_FORCE"] {
            command.env(name, "1");
        }
        command
    }

    /// The programs of the system without a `gh` that may be among them, after `first`.
    fn path(&self, first: &Path) -> OsString {
        let programs = self.dir.join("programs");
        if !programs.exists() {
            fs::create_dir(&programs).unwrap();
            let path = std::env::var_os("PATH").unwrap();
            for name in ["git", "sh", "cat", "cp", "dirname"] {
                let folders = std::env::split_paths(&path);
                let program = folders.map(|folder| folder.join(name)).find(|f| f.exists());
                std::os::unix::fs::symlink(program.unwrap(), programs.join(name)).unwrap();
            }
        }
        std::env::join_paths([first, &programs]).unwrap()
    }

    fn ok(&self, device: &Device, args: &[&str]) -> String {
        let output = output(&mut self.command(device, args));
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{errors}");
        assert_eq!(errors, "");
        String::from_utf8(output.stdout).unwrap()
    }

    /// The line it complained with, after what it may have said before.
    fn fails(&self, device: &Device) -> String {
        let output = output(&mut self.command(device, &["--yes"]));
        assert_eq!(output.status.code(), Some(1));
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(errors.lines().count(), 1, "{errors}");
        errors
    }

    fn address(device: &Device) -> Value {
        let setup = fs::read(device.home.join("sync.json")).unwrap();
        serde_json::from_slice::<Value>(&setup).unwrap()["url"].take()
    }
}

#[test]
fn the_setup_makes_a_private_repository_and_the_next_device_finds_it() {
    let world = World::new();
    let hub = Hub::new(&world);
    let (a, b) = (world.device("a"), world.device("b"));
    a.ok(&["hatch", "Long", "--species", "dragon"]);

    let said = hub.ok(&a, &["--yes"]);
    assert!(said.contains("has no buddy-events yet"), "{said}");
    assert!(said.contains("names of their folders"), "{said}");
    assert!(said.contains("Made the private repository you/buddy-events."));
    assert!(said.contains("This device's log was sent."), "{said}");
    assert!(hub.calls().contains("private=true"));
    assert_eq!(world.branches(), [a.branch(), "main".into()]);
    assert_eq!(
        Hub::address(&a),
        "https://github.com/you/buddy-events.git",
        "by itself, gh uses https"
    );

    // Not hatched yet, so the Buddy of the first device is the only one.
    let said = hub.ok(&b, &["--yes"]);
    let found =
        "Found your private repository you/buddy-events on GitHub, with the log of 1 device.";
    assert!(said.contains(found), "{said}");
    assert!(said.contains("Received the log of 1 other device, 1 changed."));
    assert!(!hub.calls().contains("POST"));
    assert!(b.ok(&["status"]).contains("Long the dragon"));

    // Once more only syncs, also if there is no `gh` any more.
    fs::remove_file(hub.dir.join("gh")).unwrap();
    let said = hub.ok(&b, &[]);
    assert!(said.starts_with(
        "Sync is set up with https://github.com/you/buddy-events.git already.\nReceived"
    ));
}

#[test]
fn the_setup_uses_ssh_where_gh_does() {
    let world = World::new();
    let hub = Hub::new(&world);
    let a = world.device("a");
    hub.put("protocol", "ssh\n");
    hub.put("repository", &Hub::repository("private"));
    let said = hub.ok(&a, &["--yes"]);
    assert!(said.contains("on GitHub, which is empty."), "{said}");
    assert_eq!(Hub::address(&a), "git@github.com:you/buddy-events.git");
}

#[test]
fn the_setup_asks_and_only_a_yes_makes_or_connects_anything() {
    let world = World::new();
    let hub = Hub::new(&world);
    let a = world.device("a");
    // Nobody is there to ask.
    let output = output(&mut hub.command(&a, &[]));
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("there is no terminal"), "{errors}");

    let answers = |keys: &[u8]| {
        let command = hub.command(&a, &[]);
        let (mut child, tty, mut master, output) = terminal::spawn_asking(command, (80, 24));
        assert!(terminal::wait_for_question(&output, &tty), "no question");
        master.write_all(keys).unwrap();
        let status = terminal::wait(&mut child);
        let said = terminal::read_to_end(&output, tty);
        (status.code(), String::from_utf8(said).unwrap())
    };
    for exists in [false, true] {
        if exists {
            hub.put("repository", &Hub::repository("private"));
        }
        for no in [&b"\n"[..], b"n\n"] {
            let (code, said) = answers(no);
            assert_eq!(code, Some(0));
            assert!(said.contains("Nothing was changed."), "{said}");
        }
    }
    assert!(!hub.calls().contains("POST"));
    assert!(!a.home.join("sync.json").exists());
    assert!(world.branches().is_empty());

    fs::remove_file(hub.dir.join("repository")).unwrap();
    let (code, said) = answers(b"y\n");
    assert_eq!(code, Some(0), "{said}");
    assert!(said.contains("Buddy syncs by itself"), "{said}");
    assert!(hub.calls().contains("POST"));
}

#[test]
fn the_setup_sends_nothing_to_a_repository_that_is_not_meant_for_it() {
    let world = World::new();
    let hub = Hub::new(&world);
    let a = world.device("a");
    a.ask("web");
    let elsewhere = r#"{"full_name":"them/events","visibility":"private"}"#;
    for (repository, why) in [
        (Hub::repository("public"), "but not private"),
        (Hub::repository("internal"), "but not private"),
        (elsewhere.into(), "has moved to them/events"),
        (r#"{"full_name":"you/a b"}"#.into(), "was not understood"),
    ] {
        hub.put("repository", &repository);
        let errors = hub.fails(&a);
        assert!(errors.contains(why), "{errors}");
    }
    hub.put("repository", &Hub::repository("private"));
    world.plant("main", "notes.txt", b"mine");
    assert!(
        hub.fails(&a)
            .contains("holds something that is not from Buddy")
    );
    assert_eq!(world.branches(), ["main"]);

    // GitHub does not make one, or not as it was asked to.
    fs::remove_file(hub.dir.join("repository")).unwrap();
    hub.put("refusal", "Repository creation failed.");
    hub.put("status", "422");
    assert!(hub.fails(&a).contains("`gh auth refresh -s repo`"));
    hub.put("refusal", "Not allowed");
    hub.put("status", "403");
    assert!(hub.fails(&a).contains("gh failed: Not allowed (HTTP 403)"));
    fs::remove_file(hub.dir.join("refusal")).unwrap();
    hub.put("made", &Hub::repository("public"));
    assert!(hub.fails(&a).contains("not as a private repository"));
    assert_eq!(world.branches(), ["main"]);
    assert!(!a.home.join("sync.json").exists());
}

#[test]
fn without_a_login_in_gh_the_setup_says_what_to_do() {
    let world = World::new();
    let hub = Hub::new(&world);
    let a = world.device("a");
    let told = |command: &mut Command| {
        let output = output(command);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(said.contains("https://github.com/new?name=buddy-events&visibility=private"));
        assert!(said.contains("buddy sync git git@github.com:YOU/buddy-events.git"));
        said
    };
    fs::remove_file(hub.dir.join("login")).unwrap();
    let said = told(&mut hub.command(&a, &["--yes"]));
    assert!(
        said.contains("is not signed in here. Run `gh auth login`"),
        "{said}"
    );
    assert!(!said.contains("does not count"));

    hub.put("login", r#"{"login":"you"}"#);
    hub.put("expired", "");
    assert!(told(&mut hub.command(&a, &["--yes"])).contains("is not signed in here"));
    fs::remove_file(hub.dir.join("login")).unwrap();

    // One session's login is not that of the device, as for git.
    hub.calls();
    let said = told(hub.command(&a, &["--yes"]).env("GH_TOKEN", "of-a-session"));
    assert!(
        said.contains("The login in GH_TOKEN does not count"),
        "{said}"
    );
    assert_eq!(hub.calls(), "none api --hostname github.com user\n");

    fs::remove_file(hub.dir.join("gh")).unwrap();
    let said = told(&mut hub.command(&a, &["--yes"]));
    assert!(said.contains("https://cli.github.com"), "{said}");
    assert!(!a.home.exists());
}

#[test]
fn a_setup_that_git_cannot_reach_says_how_and_goes_on_after_that() {
    let world = World::new();
    let hub = Hub::new(&world);
    let a = world.device("a");
    a.ask("web");
    let config = fs::read_to_string(hub.dir.join("gitconfig")).unwrap();
    hub.put("gitconfig", &config.replace("remote.git", "gone.git"));
    for _ in 0..2 {
        let errors = hub.fails(&a);
        assert!(
            errors.starts_with("buddy sync: git fetch failed"),
            "{errors}"
        );
        assert!(errors.contains("`gh auth setup-git`"), "{errors}");
    }
    hub.put("gitconfig", &config);
    assert!(hub.ok(&a, &[]).contains("This device's log was sent."));
    // It was made only once.
    assert_eq!(hub.calls().matches("POST").count(), 1);
}

#[test]
fn a_repository_of_buddy_without_a_log_is_no_other_one() {
    let world = World::new();
    let hub = Hub::new(&world);
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("web");
    hub.ok(&a, &["--yes"]);
    a.ok(&["sync", "off"]);
    // As after a first send that stopped halfway.
    let log = format!("refs/heads/{}", a.branch());
    world.on_remote(&["update-ref", "-d", &log], b"");
    assert_eq!(world.branches(), ["main"]);
    let said = hub.ok(&b, &["--yes"]);
    assert!(said.contains("which is empty"), "{said}");

    // Some questions about an empty repository are answered with a conflict.
    hub.put("conflict", "");
    assert!(hub.ok(&a, &["--yes"]).contains("which is empty"));
}
