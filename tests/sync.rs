//! Runs the real binary with real git against repositories in temporary directories.

#[cfg(unix)]
mod executable;
#[cfg(unix)]
mod terminal;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
#[cfg(unix)]
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
#[cfg(unix)]
use std::sync::mpsc::Receiver;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::value::RawValue;
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

#[cfg(unix)]
use executable::write_script;

const OTHER: &str = "00000000-0000-4000-8000-00000000000b";

/// How long anything that happens in the background may take.
const LIMIT: Duration = Duration::from_secs(20);

/// Every process starts here, one at a time. Otherwise one could inherit the pipe of another that is
/// just being made, and a background process would keep it open.
fn spawn(command: &mut Command) -> Child {
    static SPAWNING: Mutex<()> = Mutex::new(());
    let _alone = SPAWNING.lock().unwrap_or_else(PoisonError::into_inner);
    command.spawn().unwrap()
}

fn output(command: &mut Command) -> Output {
    spawn(command).wait_with_output().unwrap()
}

fn wait_until(what: &str, mut holds: impl FnMut() -> bool) {
    let start = Instant::now();
    while !holds() {
        assert!(start.elapsed() < LIMIT, "waited in vain: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// A place with an empty bare repository and room for devices.
struct World {
    dir: TempDir,
}

impl Drop for World {
    /// Leaves no background process behind. Without a setup, each of them ends.
    fn drop(&mut self) {
        let _ = fs::remove_file(self.dir.path().join("hold"));
        let entries = fs::read_dir(self.dir.path()).unwrap();
        let homes: Vec<PathBuf> = entries.map(|entry| entry.unwrap().path()).collect();
        for home in &homes {
            let _ = fs::remove_file(home.join("sync.json"));
        }
        let start = Instant::now();
        while homes.iter().any(|home| is_syncing(home)) {
            if start.elapsed() > LIMIT {
                assert!(thread::panicking(), "a background sync does not end");
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Whether a background process works for this data directory. This takes the lock for a moment if it is
/// free. A process that wants it right then ends without a sync, so do not wait for one to start with this.
fn is_syncing(home: &Path) -> bool {
    fs::File::open(home.join("sync-background.lock")).is_ok_and(|lock| lock.try_lock().is_err())
}

impl World {
    fn new() -> Self {
        let world = Self {
            dir: tempdir().unwrap(),
        };
        fs::create_dir(world.dir.path().join("person")).unwrap();
        world.repository("remote.git");
        world
    }

    fn repository(&self, name: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        self.git(&["init", "--quiet", "--bare", path.to_str().unwrap()], b"");
        path
    }

    fn remote(&self) -> PathBuf {
        self.dir.path().join("remote.git")
    }

    /// Nothing of the person who runs the tests gets in, neither their settings nor their logins.
    fn isolated(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        command
            .env("HOME", self.dir.path().join("person"))
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("SSH_AUTH_SOCK")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn git(&self, args: &[&str], input: &[u8]) -> String {
        let mut command = self.isolated("git");
        let mut child = spawn(command.args(args).stdin(Stdio::piped()));
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {errors}");
        String::from_utf8(output.stdout).unwrap().trim_end().into()
    }

    /// Git in the remote.
    fn on_remote(&self, args: &[&str], input: &[u8]) -> String {
        let remote = self.remote();
        self.git(
            &[&["--git-dir", remote.to_str().unwrap()], args].concat(),
            input,
        )
    }

    /// Someone puts a log into the remote without Buddy.
    fn plant(&self, branch: &str, file: &str, log: &[u8]) {
        let blob = self.on_remote(&["hash-object", "-w", "--stdin"], log);
        let entry = format!("100644 blob {blob}\t{file}\n");
        let tree = self.on_remote(&["mktree"], entry.as_bytes());
        let who = ["-c", "user.name=x", "-c", "user.email=x@localhost"];
        let commit = [&who[..], &["commit-tree", "-m", "x", &tree]].concat();
        let commit = self.on_remote(&commit, b"");
        self.on_remote(
            &["update-ref", &format!("refs/heads/{branch}"), &commit],
            b"",
        );
    }

    fn branches(&self) -> Vec<String> {
        let format = "--format=%(refname:short)";
        let refs = self.on_remote(&["for-each-ref", format], b"");
        refs.lines().map(Into::into).collect()
    }

    fn device(&self, name: &str) -> Device<'_> {
        Device {
            world: self,
            home: self.dir.path().join(name),
            path: std::env::var_os("PATH").unwrap(),
        }
    }
}

struct Device<'a> {
    world: &'a World,
    home: PathBuf,
    /// Where its programs are found.
    path: OsString,
}

impl Device<'_> {
    fn command(&self, args: &[&str]) -> Command {
        let mut command = self.world.isolated(env!("CARGO_BIN_EXE_buddy"));
        for name in [
            "REX_BLOCK",
            "REX_SERVER",
            "TMUX_PANE",
            "TMUX",
            "CMUX_SURFACE_ID",
            "CMUX_SOCKET_PATH",
            "TERM_PROGRAM",
        ] {
            command.env_remove(name);
        }
        // Remotes in these tests are files or listen on this machine. A proxy of the user's must not get
        // in between, or git never reaches them.
        command
            .args(args)
            .env("BUDDY_HOME", &self.home)
            .env("PATH", &self.path)
            .env("no_proxy", "127.0.0.1");
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        output(&mut self.command(args))
    }

    /// Runs a command that must succeed without a complaint. Returns what it printed.
    fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{args:?}: {errors}");
        assert_eq!(errors, "", "{args:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Runs a command that must fail. Returns the one line it complained with.
    fn fails(&self, args: &[&str]) -> String {
        failure(self.run(args))
    }

    fn set_up(&self) -> String {
        let remote = self.world.remote();
        self.ok(&["sync", "git", remote.to_str().unwrap()])
    }

    /// Records an event as if sync were not set up, so that nothing happens by itself.
    fn ask(&self, session: &str) {
        let (setup, away) = (self.home.join("sync.json"), self.home.join("away"));
        let is_set_up = setup.exists();
        if is_set_up {
            fs::rename(&setup, &away).unwrap();
        }
        self.hook(session);
        if is_set_up {
            fs::rename(&away, &setup).unwrap();
        }
    }

    /// Runs a hook as an agent does. Returns once both of its pipes are closed.
    fn hook(&self, session: &str) {
        let payload = json!({
            "hook_event_name": "Notification",
            "notification_type": "permission_prompt",
            "session_id": session,
            "cwd": format!("/tmp/{session}"),
        });
        let mut command = self.command(&["hook", "claude"]);
        let mut child = spawn(command.stdin(Stdio::piped()));
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(payload.to_string().as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty() && output.stderr.is_empty());
    }

    /// The bottles as `buddy watch` lists them.
    fn bottles(&self) -> String {
        self.ok(&["watch"])
    }

    fn id(&self) -> String {
        fs::read_to_string(self.home.join("device-id")).unwrap()
    }

    fn log_path(&self, device: &str) -> PathBuf {
        self.home.join(format!("events/{device}.jsonl"))
    }

    fn log(&self, device: &str) -> Option<String> {
        fs::read_to_string(self.log_path(device)).ok()
    }

    /// The lines of a log that must exist. A copy may order their fields differently.
    fn events(&self, device: &str) -> Vec<Value> {
        parsed(&self.log(device).unwrap())
    }

    fn branch(&self) -> String {
        format!("device/{}", self.id())
    }
}

fn failure(output: Output) -> String {
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(output.stdout.is_empty());
    assert!(errors.starts_with("buddy sync: "), "{errors}");
    assert_eq!(errors.lines().count(), 1, "{errors}");
    errors
}

fn line(device: &str, id: &str) -> String {
    let event = json!({
        "v": 1, "id": id, "device": device, "device_label": "desk", "at": 1, "host": "claude",
        "session": "s", "project": "web", "kind": "needs_you",
    });
    format!("{event}\n")
}

fn parsed(log: &str) -> Vec<Value> {
    log.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The same without the panes. The hook finds the console on Windows, and the app on macOS, that this test was started
/// in, if there is one.
fn files_but_panes(dir: &Path) -> Vec<String> {
    let mut names = files(dir);
    names.retain(|name| name != "panes.json");
    names
}

#[test]
fn a_bottle_reaches_the_other_device_and_opening_it_there_clears_it_here() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("web");
    let said = a.set_up();
    let sent = "Received the logs of 0 other devices, 0 changed. This device's log was sent.\n";
    assert_eq!(said, sent);
    let said = b.set_up();
    assert!(said.starts_with("Received the log of 1 other device, 1 changed."));
    assert!(said.contains("no events to send"), "{said}");
    let name = format!("device-{}", &a.id()[..4]);
    let bottles = b.bottles();
    assert!(
        bottles.contains("web") && bottles.contains(&name),
        "{bottles}"
    );
    assert_eq!(b.events(&a.id()), a.events(&a.id()));

    let answer: Value = serde_json::from_str(&b.ok(&["open"])).unwrap();
    assert_eq!(answer["type"], "opened");
    assert_eq!(answer["jump"], "elsewhere");
    assert!(a.bottles().contains("web"));
    b.ok(&["sync"]);
    a.ok(&["sync"]);
    assert!(!a.bottles().contains("web"));
    assert_eq!(files(&a.home.join("events")).len(), 2);
}

#[test]
fn two_devices_agree_on_the_earlier_buddy_after_a_sync() {
    let world = World::new();
    let (a, b, c) = (world.device("a"), world.device("b"), world.device("c"));
    let buddy = |device: &Device| -> Value {
        let answer: Value = serde_json::from_str(&device.ok(&["status", "--json"])).unwrap();
        answer["buddy"].clone()
    };
    a.ok(&["hatch", "Early", "--species", "pebble"]);
    // The next one hatches later by the clock too.
    thread::sleep(Duration::from_millis(5));
    b.ok(&["hatch", "Late"]);
    let mut early = buddy(&a);
    assert_eq!(buddy(&b)["name"], "Late");

    a.set_up();
    b.set_up();
    a.ok(&["sync"]);
    // The later hatch is on both devices and counts for nothing.
    assert_eq!(a.events(&b.id())[0]["name"], "Late");
    for device in [&a, &b] {
        assert_eq!(buddy(device), early);
    }

    // A device that never hatched one has it too, and hatching there writes nothing.
    c.set_up();
    assert_eq!(buddy(&c), early);
    let said = c.ok(&["hatch", "Third"]);
    assert!(
        said.starts_with("Early the pebble is already here"),
        "{said}"
    );
    assert!(c.log(&c.id()).is_none());

    // The device appears under its new name everywhere, and nothing else changes.
    a.ok(&["device-name", "studio"]);
    a.ok(&["sync"]);
    b.ok(&["sync"]);
    early["hatched_on"] = "studio".into();
    assert_eq!(buddy(&a), early);
    assert_eq!(buddy(&b), early);
}

#[test]
fn a_rename_reaches_every_device_and_the_later_one_counts() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    let name = |device: &Device| -> Value {
        let answer: Value = serde_json::from_str(&device.ok(&["status", "--json"])).unwrap();
        answer["buddy"]["name"].clone()
    };
    a.ok(&["hatch", "Momo"]);
    a.set_up();
    b.set_up();
    // On two devices before the next sync.
    a.ok(&["rename", "First"]);
    thread::sleep(Duration::from_millis(5));
    b.ok(&["rename", "Second"]);
    for device in [&a, &b, &a] {
        device.ok(&["sync"]);
    }
    assert_eq!((name(&a), name(&b)), ("Second".into(), "Second".into()));
}

impl Device<'_> {
    /// Adds the turns that make level 10 to the log of this device, with a day for every 90.
    fn grow(&self) {
        let id = self.id();
        let turns = (0..450_u64).flat_map(|i| [("working", i, 0), ("finished", i, 6_000)]);
        let turns = turns.map(|(kind, i, after)| {
            let mut event: Value =
                serde_json::from_str(&line(&id, &format!("{kind}-{i}"))).unwrap();
            event["kind"] = kind.into();
            event["session"] = format!("s{}", i / 90).into();
            event["at"] = (i / 90 * 86_400_000 + i % 90 * 10_000 + after).into();
            format!("{event}\n")
        });
        let log = self.log(&id).unwrap() + &turns.collect::<String>();
        fs::write(self.log_path(&id), log).unwrap();
    }
}

#[test]
fn a_change_of_species_reaches_every_device_and_the_first_one_counts() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    let species = |device: &Device| -> Value {
        let answer: Value = serde_json::from_str(&device.ok(&["status", "--json"])).unwrap();
        answer["buddy"]["species"].clone()
    };
    a.ok(&["hatch", "Momo"]);
    a.grow();
    a.set_up();
    b.set_up();
    // On two devices before the next sync.
    a.ok(&["species", "dragon", "--yes"]);
    thread::sleep(Duration::from_millis(5));
    b.ok(&["species", "ember", "--yes"]);
    assert_eq!(
        (species(&a), species(&b)),
        ("dragon".into(), "ember".into())
    );
    for device in [&a, &b, &a] {
        device.ok(&["sync"]);
    }
    assert_eq!(
        (species(&a), species(&b)),
        ("dragon".into(), "dragon".into())
    );
}

/// The first change would count again once it is back, and a second one for nothing.
#[test]
fn a_change_of_species_that_got_lost_here_is_not_made_again() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.grow();
    let before = a.log(&a.id()).unwrap();
    a.set_up();
    a.ok(&["species", "dragon", "--yes"]);
    a.settle();
    a.ok(&["sync"]);
    // The log comes back from an older backup.
    fs::write(a.log_path(&a.id()), &before).unwrap();
    a.held_back();
    let why = "may have changed its species already: the repository holds 1 event of this device that its log \
               here lacks. Take it back with `buddy sync restore`";
    let output = a.run(&["species", "ember", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(errors, format!("buddy species: your Buddy {why}\n"));
    assert_eq!(a.ok(&["species"]), format!("Momo the sprout\nIt {why}\n"));
    assert!(!a.ok(&["status"]).contains("It can change"));
    assert_eq!(a.log(&a.id()).unwrap(), before);
    a.ok(&["sync", "restore"]);
    assert!(a.ok(&["status"]).starts_with("Momo the dragon\n"));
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

#[test]
fn what_leaves_has_the_current_name_a_fixed_identity_and_one_file() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    let id = a.id();
    #[cfg(unix)]
    let host = rustix::system::uname()
        .nodename()
        .to_string_lossy()
        .into_owned();
    #[cfg(not(unix))]
    let host = "old-host".to_string();
    // A line from before devices had names, with a field of a later version.
    let mut old: Value = serde_json::from_str(&line(&id, "old")).unwrap();
    old["device_label"] = json!(host);
    old["later"] = json!({"kept": true});
    let before = format!("{old}\n{}", a.log(&id).unwrap());
    fs::write(a.log_path(&id), &before).unwrap();
    a.ok(&["device-name", "desk"]);
    a.set_up();
    // The log on the device stays as it was.
    assert_eq!(a.log(&id).unwrap(), before);

    let branch = a.branch();
    assert_eq!(world.branches(), [branch.as_str(), "main"]);
    let sent = world.on_remote(&["show", &format!("{branch}:events.jsonl")], b"");
    let sent: Vec<Value> = sent
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|event| event["device_label"] == "desk"));
    assert_eq!(sent[0]["later"], old["later"]);
    let tree = world.on_remote(&["ls-tree", "-r", "--name-only", &branch], b"");
    assert_eq!(tree, "events.jsonl");
    let format = "--format=%an <%ae> %at %cn <%ce> %ct [%P]";
    let commit = world.on_remote(&["log", format, &branch], b"");
    let who = "Buddy <buddy@localhost> 946684800";
    assert_eq!(commit, format!("{who} {who} []"));

    // Every object the remote holds, reachable or not.
    let list = "--batch-check=%(objecttype) %(objectname)";
    let objects = world.on_remote(&["cat-file", "--batch-all-objects", list], b"");
    // Three for the log, and three for the branch that belongs to no device.
    assert_eq!(objects.lines().count(), 6, "{objects}");
    for object in objects.lines() {
        let (kind, name) = object.split_once(' ').unwrap();
        if kind != "tree" {
            let content = world.on_remote(&["cat-file", kind, name], b"");
            assert!(!content.contains(&host), "{kind} holds the host name");
        }
    }
}

#[test]
fn an_unchanged_log_is_not_pushed_and_a_changed_one_replaces_the_commit() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let commit = || world.on_remote(&["rev-parse", &a.branch()], b"");
    let first = commit();
    // A push would fail now.
    let reference = world.remote().join("refs/heads").join(a.branch());
    let lock = reference.with_extension("lock");
    fs::write(&lock, "").unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    assert_eq!(commit(), first);
    a.ask("api");
    assert!(a.fails(&["sync"]).contains("git push failed"));
    fs::remove_file(&lock).unwrap();
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_ne!(commit(), first);
    let count = world.on_remote(&["rev-list", "--count", &a.branch()], b"");
    assert_eq!(count, "1");
    // A branch that disappeared is sent again.
    world.on_remote(
        &["update-ref", "-d", &format!("refs/heads/{}", a.branch())],
        b"",
    );
    assert!(a.ok(&["sync"]).contains("log was sent"));
}

#[test]
fn received_logs_are_checked_and_never_replace_the_own_one() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let (id, own) = (a.id(), a.log(&a.id()));
    let good = line(OTHER, "1");
    let mixed = format!(
        "{good}{}nonsense\n{}",
        line(&id, "2"),
        line(OTHER, "3").trim_end()
    );
    world.plant(&format!("device/{OTHER}"), "events.jsonl", mixed.as_bytes());
    world.plant(&a.branch(), "events.jsonl", line(&id, "forged").as_bytes());
    world.plant("device/not-an-id", "events.jsonl", good.as_bytes());
    world.plant("main", "events.jsonl", good.as_bytes());
    assert!(
        a.held_back()
            .starts_with("Received the log of 1 other device, 1 changed.")
    );
    assert_eq!(a.log(&id), own);
    assert_eq!(a.log(OTHER), Some(good.clone()));
    assert_eq!(files(&a.home.join("events")).len(), 2);

    // The device is gone from the remote, its log stays.
    for branch in [&format!("device/{OTHER}"), &a.branch()] {
        world.on_remote(&["update-ref", "-d", &format!("refs/heads/{branch}")], b"");
    }
    assert!(
        a.ok(&["sync"])
            .starts_with("Received the logs of 0 other devices")
    );
    assert_eq!(a.log(OTHER), Some(good));
}

#[test]
fn a_log_that_is_too_large_or_missing_is_refused_without_stopping_the_rest() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    let large = "00000000-0000-4000-8000-00000000000c";
    let missing = "00000000-0000-4000-8000-00000000000d";
    let mut log = line(large, "1").into_bytes();
    log.resize(32 * 1024 * 1024 + 1, b'\n');
    world.plant(&format!("device/{large}"), "events.jsonl", &log);
    world.plant(&format!("device/{missing}"), "other.txt", b"x");
    let good = line(OTHER, "1");
    world.plant(&format!("device/{OTHER}"), "events.jsonl", good.as_bytes());
    let remote = world.remote();
    let output = a.run(&["sync", "git", remote.to_str().unwrap()]);
    assert!(output.status.success());
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(errors.lines().count(), 2, "{errors}");
    assert!(errors.contains(&format!("{large}: it is too large")));
    assert!(errors.contains(&format!("{missing}: its branch has no events.jsonl")));
    assert_eq!(a.log(OTHER), Some(good));
    assert_eq!(files(&a.home.join("events")).len(), 2);
}

/// What `buddy status` says about the only log it cannot read.
fn gap(device: &Device) -> String {
    let output = device.run(&["status"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    let gap = errors.strip_prefix("buddy status: incomplete, ").unwrap();
    assert_eq!(gap.lines().count(), 1, "{gap}");
    gap.trim_end().into()
}

const THIRD: &str = "00000000-0000-4000-8000-00000000000c";

/// A device that has something to send, while the remote has news in the logs of two others.
fn with_news(world: &World) -> Device<'_> {
    let a = world.device("a");
    a.ask("web");
    world.plant(
        &format!("device/{OTHER}"),
        "events.jsonl",
        line(OTHER, "1").as_bytes(),
    );
    a.set_up();
    for device in [OTHER, THIRD] {
        let log = line(device, "1") + &line(device, "2");
        world.plant(&format!("device/{device}"), "events.jsonl", log.as_bytes());
    }
    a.ask("api");
    a
}

#[cfg(unix)]
#[test]
fn a_copy_of_another_log_that_may_not_be_read_is_replaced() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return;
    }
    let world = World::new();
    let a = with_news(&world);
    fs::set_permissions(a.log_path(OTHER), fs::Permissions::from_mode(0o000)).unwrap();
    assert!(gap(&a).contains(OTHER));
    let said = "Received the logs of 2 other devices, 2 changed. This device's log was sent.\n";
    assert_eq!(a.ok(&["sync"]), said);
    assert!(world.holds(&a, "api"));
    for device in [OTHER, THIRD] {
        assert_eq!(a.events(device).len(), 2);
    }
    a.ok(&["sync", "status"]);
    assert!(a.run(&["status"]).status.success());
}

#[test]
fn what_is_in_the_way_of_another_log_stops_neither_the_rest_nor_the_own_one() {
    let world = World::new();
    let a = with_news(&world);
    fs::remove_file(a.log_path(OTHER)).unwrap();
    fs::create_dir(a.log_path(OTHER)).unwrap();
    // Both commands name the same fault in the same words.
    let gap = gap(&a);
    let output = a.run(&["sync"]);
    assert_eq!(output.status.code(), Some(1));
    let said = "Received the log of 1 other device, 1 changed. This device's log was sent.\n";
    assert_eq!(String::from_utf8(output.stdout).unwrap(), said);
    let errors = String::from_utf8(output.stderr).unwrap();
    let expected = format!(
        "buddy sync: skipped the log of {OTHER}: {gap}\n\
         buddy sync: a fault on this device kept out at least one log\n"
    );
    assert_eq!(errors, expected);
    assert!(world.holds(&a, "api"));
    assert_eq!(a.events(THIRD).len(), 2);
    let names = files(&a.home.join("events"));
    assert!(names.iter().all(|name| !name.starts_with('.')), "{names:?}");

    // After a sync in the background, only the status can tell.
    let output = a.run(&["sync", "status"]);
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stdout).unwrap();
    let expected = format!("\nThe log of {OTHER} was skipped: {gap}\n");
    assert!(said.ends_with(&expected), "{said}");
    assert_eq!(a.record()["failures"], 0);

    // Without its branch there is nothing to skip.
    let branch = format!("refs/heads/device/{OTHER}");
    let tip = world.on_remote(&["rev-parse", &branch], b"");
    world.on_remote(&["update-ref", "-d", &branch], b"");
    a.ok(&["sync"]);
    assert!(!a.ok(&["sync", "status"]).contains("skipped"));
    world.on_remote(&["update-ref", &branch, &tip], b"");
    assert_eq!(a.run(&["sync"]).status.code(), Some(1));

    fs::remove_dir(a.log_path(OTHER)).unwrap();
    a.ok(&["sync"]);
    assert_eq!(a.events(OTHER).len(), 2);
    assert!(!a.ok(&["sync", "status"]).contains("skipped"));
}

/// Whatever ends a sync after the logs of others had their turn, both commands tell what was skipped.
#[cfg(unix)]
#[test]
fn what_was_skipped_is_told_also_if_the_own_log_does_not_leave() {
    use rustix::process::{Pid, Signal, kill_process};
    let world = World::new();
    let a = with_news(&world);
    fs::remove_file(a.log_path(OTHER)).unwrap();
    fs::create_dir(a.log_path(OTHER)).unwrap();
    let gap = gap(&a);
    let forget = || {
        let mut record = a.record();
        record["kept_out"] = json!([]);
        fs::write(a.home.join("sync-status.json"), record.to_string()).unwrap();
    };
    let tells = |output: Output, end: &str| {
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{errors}");
        let lines: Vec<&str> = errors.lines().collect();
        let skipped = format!("buddy sync: skipped the log of {OTHER}: {gap}");
        assert_eq!((lines.len(), lines[0]), (2, skipped.as_str()), "{errors}");
        assert!(lines[1].contains(end), "{errors}");
        let output = a.run(&["sync", "status"]);
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(
            said.contains(&format!("\nThe log of {OTHER} was skipped: {gap}\n")),
            "{said}"
        );
        forget();
        said
    };

    // The remote refuses the push.
    let hooks = world.remote().join("hooks");
    fs::create_dir_all(&hooks).unwrap();
    script(&hooks.join("pre-receive"), "exit 1");
    let said = tells(a.run(&["sync"]), "git push failed");
    assert!(said.contains("The latest attempt failed"), "{said}");

    // A signal comes during the push.
    let pushing = world.dir.path().join("pushing");
    let wait = format!("echo x > '{}'\nexec /bin/sleep 20", pushing.display());
    script(&hooks.join("pre-receive"), &wait);
    let child = spawn(&mut a.command(&["sync"]));
    wait_until("the push", || pushing.exists());
    kill_process(Pid::from_child(&child), Signal::TERM).unwrap();
    tells(child.wait_with_output().unwrap(), "stopped by a signal");
    fs::remove_file(hooks.join("pre-receive")).unwrap();

    // This device's log cannot be read.
    let (own, kept) = (a.log_path(&a.id()), a.home.join("kept"));
    fs::rename(&own, &kept).unwrap();
    fs::create_dir(&own).unwrap();
    tells(a.run(&["sync"]), "cannot read the event log");
    fs::remove_dir(&own).unwrap();
    fs::rename(&kept, &own).unwrap();

    // It lacks something.
    let away = line(&a.id(), "away");
    world.plant(&a.branch(), "events.jsonl", away.as_bytes());
    let said = tells(a.run(&["sync"]), "is not the one that was sent from here");
    assert!(said.contains("This device's log was not sent"), "{said}");
}

#[cfg(unix)]
#[test]
fn a_damaged_local_repository_is_told_from_a_branch_without_a_log() {
    const WAY_OUT: &str =
        "The local repository seems damaged. `buddy sync git <URL>` builds it again";
    let world = World::new();
    let a = with_news(&world);
    let local = a.home.join("sync/git");
    let object = |device: &str, what: &str| {
        let name = format!("refs/remotes/origin/device/{device}{what}");
        let id = world.git(
            &["--git-dir", local.to_str().unwrap(), "rev-parse", &name],
            b"",
        );
        local.join("objects").join(&id[..2]).join(&id[2..])
    };
    a.ok(&["sync"]);
    // Now it has also fetched its own log.
    a.ok(&["sync"]);

    // The file and the folder that holds it. The fetch does not notice that they are gone.
    for what in [":events.jsonl", "^{tree}"] {
        fs::remove_file(object(OTHER, what)).unwrap();
        a.ask(what);
        let output = a.run(&["sync"]);
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(said.starts_with("Received the log of 1 other device,"));
        assert!(said.ends_with("This device's log was sent.\n"), "{said}");
        let errors = String::from_utf8(output.stderr).unwrap();
        let skipped = format!("buddy sync: skipped the log of {OTHER}: git ");
        assert!(errors.starts_with(&skipped), "{errors}");
        assert!(errors.contains(WAY_OUT) && !errors.contains("its branch has no"));
        assert_eq!(a.run(&["sync", "status"]).status.code(), Some(1));
        // The way out it names.
        assert!(
            a.set_up()
                .starts_with("Received the logs of 2 other devices")
        );
        a.ok(&["sync"]);

        // Nothing is sent or restored without the own copy.
        fs::remove_file(object(&a.id(), what)).unwrap();
        let (log, tip) = (a.log(&a.id()), world.tip(&a));
        for args in [&["sync"][..], &["sync", "restore"]] {
            let errors = a.fails(args);
            let start = "buddy sync: the copy of this device's log cannot be read: git ";
            assert!(errors.starts_with(start), "{errors}");
            assert!(errors.contains(WAY_OUT) && !errors.contains("its branch has no"));
        }
        assert_eq!((a.log(&a.id()), world.tip(&a)), (log, tip));
        a.set_up();
        a.ok(&["sync"]);
    }

    // With a commit that cannot be read, git fetches nothing at all.
    let commit = object(OTHER, "");
    fs::remove_file(&commit).unwrap();
    fs::write(&commit, "damaged").unwrap();
    let errors = a.fails(&["sync"]);
    assert!(
        errors.contains("git fetch failed") && errors.contains(WAY_OUT),
        "{errors}"
    );
    a.set_up();
    // A remote that is not there is no damage.
    fs::rename(world.remote(), world.dir.path().join("away.git")).unwrap();
    let errors = a.fails(&["sync"]);
    assert!(
        errors.contains("git fetch failed") && !errors.contains("damaged"),
        "{errors}"
    );
}

#[cfg(unix)]
#[test]
fn git_speaks_english_in_every_locale_and_still_knows_the_characters() {
    let world = World::new();
    let a = world.device("a");
    let (ssh, seen) = (world.dir.path().join("ssh"), world.dir.path().join("seen"));
    // What git starts gets the environment of git.
    let text = "echo \"${LC_ALL-none} ${LC_MESSAGES-none} ${LC_CTYPE-none}\"";
    script(&ssh, &format!("{text} > '{}'\nexit 1", seen.display()));
    for (all, characters, expected) in [
        ("de_DE.UTF-8", "fr_FR.UTF-8", "none C de_DE.UTF-8\n"),
        // Set but empty, it counts for nothing.
        ("", "fr_FR.UTF-8", "none C fr_FR.UTF-8\n"),
    ] {
        let mut sync = a.command(&["sync", "git", "git@events.invalid:a.git"]);
        sync.env("GIT_SSH_COMMAND", &ssh)
            .env("LC_ALL", all)
            .env("LC_MESSAGES", "de_DE.UTF-8")
            .env("LC_CTYPE", characters);
        failure(output(&mut sync));
        assert_eq!(fs::read_to_string(&seen).unwrap(), expected);
    }

    let (b, remote) = (world.device("gerät"), world.repository("büro.git"));
    b.ask("über");
    let mut sync = b.command(&["sync", "git", remote.to_str().unwrap()]);
    let output = output(sync.env("LC_ALL", "de_DE.UTF-8"));
    assert!(output.status.success());
    let copy = format!("{}:events.jsonl", b.branch());
    let copy = world.git(&["--git-dir", remote.to_str().unwrap(), "show", &copy], b"");
    assert!(copy.contains("über"), "{copy}");
}

#[test]
fn a_refused_address_writes_nothing() {
    let world = World::new();
    let a = world.device("a");
    for url in [
        "-x",
        "--upload-pack=x",
        "ext::sh -c true",
        "http://t0ken@h/a",
        "",
    ] {
        let errors = a.fails(&["sync", "git", url]);
        assert!(!errors.contains("t0ken"), "{errors}");
        assert!(!a.home.exists(), "{url}");
    }
    a.set_up();
    let setup = fs::read(a.home.join("sync.json")).unwrap();
    a.fails(&["sync", "git", "ext::sh -c true"]);
    assert_eq!(fs::read(a.home.join("sync.json")).unwrap(), setup);
}

#[test]
fn sync_needs_a_transport_and_off_forgets_it() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    assert!(a.fails(&["sync"]).contains("buddy sync git <URL>"));
    a.ok(&["sync", "off"]);
    assert!(!a.home.exists());

    b.ask("web");
    b.set_up();
    a.set_up();
    let setup = a.home.join("sync.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&setup).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    a.ok(&["sync", "off"]);
    assert_eq!(files(&a.home), ["device-id", "events", "sync.lock"]);
    assert_eq!(a.events(&b.id()), b.events(&b.id()));
    assert_eq!(world.branches(), [b.branch(), "main".into()]);
    assert!(a.fails(&["sync"]).contains("buddy sync git <URL>"));

    for damaged in ["{", r#"{"transport":"git","url":"ext::sh -c true"}"#] {
        fs::write(&setup, damaged).unwrap();
        assert!(a.fails(&["sync"]).contains("damaged"));
    }
}

#[test]
fn another_address_forgets_what_the_first_repository_held() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    b.ask("web");
    b.set_up();
    a.ask("api");
    a.set_up();
    world.repository("second.git");
    // A relative path is remembered for runs that start elsewhere.
    let mut switch = a.command(&["sync", "git", "second.git"]);
    let output = output(switch.current_dir(world.dir.path()));
    assert!(output.status.success());
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.contains("0 other devices") && said.contains("was sent"),
        "{said}"
    );
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    let refs = a.home.join("sync/git");
    let args = ["--git-dir", refs.to_str().unwrap(), "for-each-ref"];
    assert!(!world.git(&args, b"").contains(&b.id()));
    assert_eq!(a.events(&b.id()), b.events(&b.id()));
}

#[test]
fn remotes_and_push_settings_of_the_user_send_nothing_elsewhere() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    let second = world.repository("second.git");
    let second = second.to_str().unwrap();
    // The second repository holds a log that must not arrive.
    let args = ["push", "--quiet", second, "refs/heads/*:refs/heads/*"];
    let good = line(OTHER, "1");
    world.plant(&format!("device/{OTHER}"), "events.jsonl", good.as_bytes());
    world.on_remote(&args, b"");
    world.on_remote(
        &["update-ref", "-d", &format!("refs/heads/device/{OTHER}")],
        b"",
    );
    let refs = || world.git(&["--git-dir", second, "for-each-ref"], b"");
    let before = refs();

    let config = world.dir.path().join("gitconfig");
    let mut text = String::new();
    // Names Buddy could use, and patterns that git does not know.
    for name in ["origin", "buddy", "buddy-", "buddy-*"] {
        text += &format!(
            "[remote \"{name}\"]\nurl = {second}\npushurl = {second}\nvcs = ext\nmirror = true\n\
             fetch = +refs/*:refs/*\npush = +refs/*:refs/*\n"
        );
    }
    text += "[remote]\npushDefault = origin\n";
    text += "[push]\ndefault = matching\nfollowTags = true\ngpgSign = true\npushOption = x\n";
    // Rewriting an address is the user's choice and keeps working.
    let remote = world.remote();
    let target = remote.to_str().unwrap();
    text += &format!("[url \"{target}\"]\ninsteadOf = ssh://events\n");
    // Git reads a backslash as the start of an escape.
    if cfg!(windows) {
        text = text.replace('\\', "/");
    }
    fs::write(&config, text).unwrap();
    let sync = |device: &Device, args: &[&str]| {
        let mut command = device.command(args);
        let output = output(command.env("GIT_CONFIG_GLOBAL", &config));
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success() && errors.is_empty(), "{errors}");
    };
    a.ask("web");
    b.ask("api");
    sync(&a, &["sync", "git", "ssh://events"]);
    sync(&b, &["sync", "git", remote.to_str().unwrap()]);
    sync(&a, &["sync"]);
    let mut branches = [a.branch(), b.branch(), "main".into()];
    branches.sort();
    assert_eq!(world.branches(), branches);
    assert_eq!(a.events(&b.id()), b.events(&b.id()));
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
    assert_eq!((a.log(OTHER), b.log(OTHER)), (None, None));
    assert_eq!(refs(), before);
    // Not even an object without a branch.
    let count = ["--git-dir", second, "count-objects", "-v"];
    let objects = world.git(&count, b"");
    assert!(
        objects.contains("count: 3") || objects.contains("in-pack: 3"),
        "{objects}"
    );
}

/// A web server on this machine that lets nobody in. Returns its address and the logins it is sent.
#[cfg(unix)]
fn closed_server() -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let (sender, logins) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            for line in lines
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
            {
                if let Some(login) = line.strip_prefix("Authorization: ") {
                    let _ = sender.send(login.into());
                }
            }
            let answer = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    (address, logins)
}

#[cfg(unix)]
fn script(path: &Path, text: &str) {
    write_script(path, &format!("#!/bin/sh\n{text}\n"));
}

#[cfg(unix)]
#[test]
fn git_opens_no_window_for_a_password_but_uses_credential_helpers() {
    let world = World::new();
    let a = world.device("a");
    let (address, logins) = closed_server();
    let path = |name: &str| world.dir.path().join(name);
    let (ask, marker, config) = (path("ask"), path("asked"), path("gitconfig"));
    script(
        &ask,
        &format!("echo asked >> '{}'\necho secret", marker.display()),
    );
    // Buddy refuses http, and a rewrite by the user's own settings leads there.
    let rewrite = format!("[url \"{address}\"]\ninsteadOf = ssh://events/\n");
    let core = format!("[core]\naskPass = {}\n", ask.display());
    let isolate = |command: &mut Command, variable: Option<&str>| {
        for name in ["GIT_ASKPASS", "SSH_ASKPASS"] {
            command.env_remove(name);
        }
        if let Some(name) = variable {
            command.env(name, &ask);
        }
        command
            .env("GIT_CONFIG_GLOBAL", &config)
            .env("no_proxy", "127.0.0.1");
    };
    for (variable, setting) in [
        (Some("GIT_ASKPASS"), ""),
        (Some("SSH_ASKPASS"), ""),
        (None, core.as_str()),
    ] {
        fs::write(&config, format!("{rewrite}{setting}")).unwrap();
        // Git alone would run the program, so this setup does make it ask.
        let mut git = world.isolated("git");
        isolate(&mut git, variable);
        git.args(["ls-remote", "ssh://events/a"])
            .env("GIT_TERMINAL_PROMPT", "0");
        assert!(!output(&mut git).status.success());
        assert!(marker.exists(), "{variable:?}: git did not ask");
        fs::remove_file(&marker).unwrap();
        while logins.try_recv().is_ok() {}

        let mut sync = a.command(&["sync", "git", "ssh://events/a"]);
        isolate(&mut sync, variable);
        let errors = failure(output(&mut sync));
        assert!(errors.contains("could not read Username"), "{errors}");
        assert!(!marker.exists(), "{variable:?}: a program was asked");
        assert!(logins.try_recv().is_err());
    }
    script(
        &path("helper"),
        "test \"$1\" = get && echo username=me && echo password=pw",
    );
    let helper = format!("[credential]\nhelper = {}\n", path("helper").display());
    fs::write(&config, format!("{rewrite}{core}{helper}")).unwrap();
    let mut sync = a.command(&["sync"]);
    isolate(&mut sync, Some("GIT_ASKPASS"));
    failure(output(&mut sync));
    assert!(!marker.exists());
    // `me:pw`
    assert_eq!(logins.try_recv().unwrap(), "Basic bWU6cHc=");
}

#[cfg(unix)]
#[test]
fn the_ssh_command_of_the_user_runs_and_is_told_to_open_no_window() {
    let world = World::new();
    let a = world.device("a");
    let (ssh, seen) = (world.dir.path().join("ssh"), world.dir.path().join("seen"));
    script(
        &ssh,
        &format!(
            "echo \"$SSH_ASKPASS_REQUIRE $*\" >> '{}'\nexit 1",
            seen.display()
        ),
    );
    let mut sync = a.command(&["sync", "git", "git@events.invalid:a.git"]);
    failure(output(sync.env("GIT_SSH_COMMAND", &ssh)));
    let seen = fs::read_to_string(seen).unwrap();
    assert!(
        seen.starts_with("never ") && seen.contains("git@events.invalid"),
        "{seen}"
    );
}

#[cfg(unix)]
#[test]
fn a_login_from_the_environment_of_one_session_is_not_used() {
    let world = World::new();
    let a = world.device("a");
    let (ssh, seen) = (world.dir.path().join("ssh"), world.dir.path().join("seen"));
    // What git starts sees what a credential helper would see.
    let names = [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GITHUB_ENTERPRISE_TOKEN",
    ];
    let shown: Vec<String> = names
        .iter()
        .map(|name| format!("${{{name}:-none}}"))
        .collect();
    script(
        &ssh,
        &format!(
            "echo \"{}\" >> '{}'\nexit 1",
            shown.join(" "),
            seen.display()
        ),
    );
    let mut sync = a.command(&["sync", "git", "git@events.invalid:a.git"]);
    sync.env("GIT_SSH_COMMAND", &ssh);
    for name in names {
        sync.env(name, "of-another-account");
    }
    failure(output(&mut sync));
    let seen = fs::read_to_string(seen).unwrap();
    assert!(seen.starts_with("none none none none\n"), "{seen}");
}

#[cfg(unix)]
#[test]
fn a_signal_ends_the_sync_and_what_git_started() {
    use rustix::process::{Pid, Signal, kill_process, test_kill_process};
    let world = World::new();
    let a = world.device("a");
    let (ssh, seen) = (world.dir.path().join("ssh"), world.dir.path().join("seen"));
    // Git passes SIGTERM on, which does not help with a program that ignores it.
    script(
        &ssh,
        &format!(
            "trap '' TERM\necho $$ > '{}'\nexec /bin/sleep 60",
            seen.display()
        ),
    );
    for signal in [Signal::TERM, Signal::INT, Signal::HUP] {
        let mut sync = a.command(&["sync", "git", "git@events.invalid:a.git"]);
        let child = spawn(sync.env("GIT_SSH_COMMAND", &ssh));
        let start = Instant::now();
        let id = loop {
            let id = fs::read_to_string(&seen).unwrap_or_default();
            if id.ends_with('\n') {
                break Pid::from_raw(id.trim().parse().unwrap()).unwrap();
            }
            assert!(start.elapsed() < Duration::from_secs(20), "ssh never ran");
            thread::sleep(Duration::from_millis(5));
        };
        kill_process(Pid::from_child(&child), signal).unwrap();
        let errors = failure(child.wait_with_output().unwrap());
        assert!(errors.contains("stopped by a signal"), "{errors}");
        assert!(start.elapsed() < Duration::from_secs(20));
        // In a terminal, what git started is not Buddy's to end.
        if fs::File::open("/dev/tty").is_err() {
            assert!(test_kill_process(id).is_err(), "{signal:?}: ssh still runs");
        }
        fs::remove_file(&seen).unwrap();
        a.ok(&["sync", "off"]);
    }
}

#[test]
fn failures_are_one_line_and_cost_nothing() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    let own = a.log(&a.id());
    let nowhere = world.dir.path().join("nowhere.git");
    let errors = a.fails(&["sync", "git", nowhere.to_str().unwrap()]);
    assert!(errors.contains("git fetch failed"), "{errors}");
    // It is remembered, so the next run tries again.
    assert!(a.fails(&["sync"]).contains("git fetch failed"));
    world.repository("nowhere.git");
    assert!(a.ok(&["sync"]).contains("log was sent"));

    let mut without_git = a.command(&["sync"]);
    without_git.env("PATH", world.dir.path().join("person"));
    let errors = failure(output(&mut without_git));
    assert!(errors.contains("git was not found"), "{errors}");
    assert_eq!(a.log(&a.id()), own);
}

#[test]
fn a_second_run_does_not_mix_with_the_first() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let lock = fs::File::create(a.home.join("sync.lock")).unwrap();
    lock.lock().unwrap();
    for args in [&["sync"][..], &["sync", "off"]] {
        assert!(a.fails(args).contains("another `buddy sync` is running"));
    }
    // One that is about to end is waited for.
    thread::scope(|scope| {
        scope.spawn(|| a.ok(&["sync"]));
        thread::sleep(Duration::from_millis(500));
        drop(lock);
    });
    a.ok(&["sync"]);
}

#[test]
fn the_settings_of_a_surrounding_git_command_do_not_matter() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    // As in a hook of another repository, by a person with a name of their own.
    let other = world.repository("other.git");
    a.ask("api");
    let mut sync = a.command(&["sync"]);
    sync.env("GIT_DIR", &other)
        .env("GIT_OBJECT_DIRECTORY", other.join("objects"))
        .env("GIT_AUTHOR_NAME", "Someone Real")
        .env("GIT_COMMITTER_EMAIL", "someone@example.com");
    let output = output(&mut sync);
    assert!(output.status.success());
    let format = "--format=%an %ae %cn %ce";
    let who = world.on_remote(&["log", format, &a.branch()], b"");
    assert_eq!(who, "Buddy buddy@localhost Buddy buddy@localhost");
}

/// Git as the devices in these tests find it. It notes each fetch, holds it while the file `hold`
/// exists, and notes when two commands run at once.
#[cfg(unix)]
struct Git {
    dir: PathBuf,
}

#[cfg(unix)]
impl Git {
    fn new(world: &World) -> Self {
        let dir = world.dir.path().to_path_buf();
        fs::create_dir(dir.join("bin")).unwrap();
        let path = std::env::var_os("PATH").unwrap();
        let real = std::env::split_paths(&path).map(|dir| dir.join("git"));
        let real = real.into_iter().find(|git| git.is_file()).unwrap();
        let text = format!(
            "dir='{}'\n\
             mkdir \"$dir/busy\" || echo x >> \"$dir/overlaps\"\n\
             case \" $* \" in *' fetch '*)\n\
             echo x >> \"$dir/fetches\"\n\
             while [ -e \"$dir/hold\" ]; do /bin/sleep 0.02; done\n\
             [ ! -e \"$dir/before-fetch\" ] || /bin/sh \"$dir/before-fetch\";;\n\
             *' ls-remote '*) echo x >> \"$dir/looks\";;\n\
             *' push '*) echo x >> \"$dir/pushes\"\n\
             [ ! -e \"$dir/before-push\" ] || /bin/sh \"$dir/before-push\";;\n\
             esac\n\
             '{}' \"$@\"\nstatus=$?\n/bin/rmdir \"$dir/busy\"\nexit $status",
            dir.display(),
            real.display()
        );
        script(&dir.join("bin/git"), &text);
        Self { dir }
    }

    /// A device that uses this git. Only one may, or two devices would count as an overlap.
    fn device<'a>(&self, world: &'a World, name: &str) -> Device<'a> {
        let mut device = world.device(name);
        let old = device.path.clone();
        let paths = [self.dir.join("bin")]
            .into_iter()
            .chain(std::env::split_paths(&old));
        device.path = std::env::join_paths(paths).unwrap();
        device
    }

    fn hold(&self) {
        fs::write(self.dir.join("hold"), "").unwrap();
    }

    fn let_go(&self) {
        fs::remove_file(self.dir.join("hold")).unwrap();
    }

    fn fetches(&self) -> usize {
        self.count("fetches")
    }

    fn count(&self, what: &str) -> usize {
        fs::read(self.dir.join(what)).map_or(0, |text| text.len() / 2)
    }

    /// How often it talked to the remote: fetches, looks for a branch, and pushes.
    fn rounds(&self) -> [usize; 3] {
        ["fetches", "looks", "pushes"].map(|what| self.count(what))
    }

    fn overlapped(&self) -> bool {
        self.dir.join("overlaps").exists()
    }
}

impl World {
    /// Whether the remote holds an event of this session, or one that opened a bottle.
    fn holds(&self, device: &Device, text: &str) -> bool {
        self.branches().contains(&device.branch())
            && self
                .on_remote(&["show", &format!("{}:events.jsonl", device.branch())], b"")
                .contains(text)
    }
}

impl Device<'_> {
    /// Waits until everything that was asked for is done.
    fn settle(&self) {
        wait_until("a quiet background", || {
            !self.home.join("sync.wanted").exists() && !is_syncing(&self.home)
        });
    }

    fn record(&self) -> Value {
        let text = fs::read(self.home.join("sync-status.json")).unwrap();
        serde_json::from_slice(&text).unwrap()
    }

    /// Makes it look as if this many attempts had failed, the last one now.
    /// The file is replaced as a whole. A process that finds it empty would start over and wait for long.
    #[cfg(unix)]
    fn pretend_failures(&self, count: u64) {
        let mut record = self.record();
        record["failures"] = json!(count);
        let draft = self.home.join("pretended");
        fs::write(&draft, record.to_string()).unwrap();
        fs::rename(&draft, self.home.join("sync-status.json")).unwrap();
    }

    /// Makes the last attempt look this much older. This stands in for the time that passes, so that
    /// Buddy needs no setting for its intervals.
    #[cfg(unix)]
    fn age(&self, seconds: u64) {
        let mut record = self.record();
        record["attempt"] = json!(record["attempt"].as_u64().unwrap() - seconds * 1000);
        let draft = self.home.join("aged");
        fs::write(&draft, record.to_string()).unwrap();
        fs::rename(&draft, self.home.join("sync-status.json")).unwrap();
    }
}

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

impl World {
    /// What the remote holds of a device. The ID of the commit stands for every byte of it.
    fn tip(&self, device: &Device) -> String {
        self.on_remote(&["rev-parse", &device.branch()], b"")
    }
}

impl Device<'_> {
    /// Syncs while the remote holds something that this device's log lacks. Returns what arrived.
    fn held_back(&self) -> String {
        let before = self.world.tip(self);
        let output = self.run(&["sync"]);
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert_eq!(errors.lines().count(), 1, "{errors}");
        assert!(errors.contains("`buddy sync restore`"), "{errors}");
        assert_eq!(self.world.tip(self), before);
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(said.contains("log was not sent"), "{said}");
        said
    }

    fn sessions(&self) -> Vec<Value> {
        let events = self.events(&self.id()).into_iter();
        events.map(|mut event| event["session"].take()).collect()
    }
}

#[test]
fn a_log_that_lost_something_never_replaces_the_copy_and_gets_it_back() {
    let world = World::new();
    type Damage = fn(&Path, &str, &str);
    let damages: [(&str, Damage); 6] = [
        ("deleted", |path, _, _| fs::remove_file(path).unwrap()),
        ("emptied", |path, _, _| fs::write(path, "").unwrap()),
        ("cut", |path, whole, _| {
            fs::write(path, &whole[..whole.len() - 9]).unwrap()
        }),
        ("older", |path, _, older| fs::write(path, older).unwrap()),
        ("edited", |path, whole, _| {
            fs::write(path, whole.replace("one", "eins")).unwrap()
        }),
        ("swapped", |path, whole, older| {
            fs::write(path, format!("{}{older}", &whole[older.len()..])).unwrap()
        }),
    ];
    let b = world.device("b");
    b.set_up();
    for (name, damage) in damages {
        let a = world.device(name);
        a.ask("one");
        let older = a.log(&a.id()).unwrap();
        a.ask("two");
        let whole = a.log(&a.id()).unwrap();
        a.set_up();
        damage(&a.log_path(&a.id()), &whole, &older);
        // With nothing new on this device, and then with something.
        a.held_back();
        a.ask("late");
        b.ask(name);
        b.ok(&["sync"]);
        let said = a.held_back();
        assert!(said.contains("1 changed"), "{name}: {said}");
        assert!(a.log(&b.id()).unwrap().contains(name));
        let status = a.run(&["sync", "status"]);
        assert_eq!(status.status.code(), Some(1));
        let status = String::from_utf8(status.stdout).unwrap();
        assert!(
            status.contains("was not sent: ") && status.contains("sync restore"),
            "{status}"
        );

        let old = a.log(&a.id());
        let said = a.ok(&["sync", "restore", "--yes"]);
        assert!(
            said.contains("This device's log was sent."),
            "{name}: {said}"
        );
        assert_eq!(a.sessions(), ["one", "two", "late"], "{name}");
        let backup = fs::read_to_string(a.home.join("log-before-restore.jsonl")).ok();
        assert_eq!(backup, old, "{name}");
        assert!(a.ok(&["sync"]).contains("log was unchanged"));
        a.ok(&["sync", "status"]);
        let said = a.ok(&["sync", "restore"]);
        assert!(
            said.starts_with("This device's log lacks nothing"),
            "{said}"
        );
        // The other device gets the whole log, and only its own order counts.
        b.ok(&["sync"]);
        assert_eq!(b.events(&a.id()), a.events(&a.id()), "{name}");
    }
}

#[test]
fn a_hook_leaves_the_copy_alone_after_a_loss_and_sends_again_after_the_way_out() {
    let world = World::new();
    let a = world.device("a");
    a.set_up();
    a.hook("web");
    wait_until("the event", || world.holds(&a, "web"));
    a.settle();
    let before = world.tip(&a);
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.hook("api");
    a.settle();
    assert_eq!(world.tip(&a), before);
    let record = a.record();
    assert_eq!(
        (&record["is_held_back"], &record["failures"]),
        (&json!(true), &json!(0))
    );
    a.ok(&["sync", "restore"]);
    a.hook("docs");
    wait_until("the next event", || world.holds(&a, "docs"));
    assert_eq!(a.sessions(), ["web", "api", "docs"]);
    a.settle();
}

#[test]
fn two_computers_with_one_device_id_do_not_overwrite_each_other() {
    let world = World::new();
    let (a, copy) = (world.device("a"), world.device("copy"));
    a.ask("web");
    a.set_up();
    fs::create_dir_all(copy.home.join("events")).unwrap();
    for file in ["device-id", &format!("events/{}.jsonl", a.id())] {
        fs::copy(a.home.join(file), copy.home.join(file)).unwrap();
    }
    copy.ask("there");
    copy.set_up();
    a.ask("here");
    a.held_back();
    a.ok(&["sync", "restore", "--yes"]);
    assert_eq!(a.sessions(), ["web", "there", "here"]);
    copy.held_back();
}

#[cfg(unix)]
#[test]
fn the_way_out_follows_a_setup_that_changes_while_it_waits() {
    use std::os::unix::fs::OpenOptionsExt;
    let world = World::new();
    let second = world.repository("second.git");
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let other = world.device("other");
    other.ok(&["sync", "git", second.to_str().unwrap()]);
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ask("late");
    let log = a.log(&a.id());
    let setup = a.home.join("sync.json");
    for (new, complaint) in [
        (Some(other.home.join("sync.json")), "holds no copy"),
        (None, "not set up"),
    ] {
        let first = fs::read(&setup).unwrap();
        // What `buddy sync git` and `buddy sync off` do while they hold the lock.
        let lock = fs::File::create(a.home.join("sync.lock")).unwrap();
        lock.lock().unwrap();
        // A pipe with a name in place of the setup shows when it is read, and holds up who reads it.
        fs::remove_file(&setup).unwrap();
        assert!(
            Command::new("mkfifo")
                .arg(&setup)
                .status()
                .unwrap()
                .success()
        );
        let mut command = a.command(&["sync", "restore"]);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = spawn(&mut command);
        let mut pipe = None;
        wait_until("a look at the first setup", || {
            // Without a reader, this fails at once instead of waiting for one.
            let mut options = fs::OpenOptions::new();
            options
                .write(true)
                .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
            pipe = options.open(&setup).ok();
            pipe.is_some()
        });
        fs::remove_file(&setup).unwrap();
        fs::remove_dir_all(a.home.join("sync")).unwrap();
        if let Some(new) = new {
            fs::copy(new, &setup).unwrap();
        }
        // Only now does it get the first setup, and the next look finds the second.
        pipe.unwrap().write_all(&first).unwrap();
        drop(lock);
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert!(errors.contains(complaint), "{errors}");
        assert_eq!(a.log(&a.id()), log);
        let refs = ["--git-dir", second.to_str().unwrap(), "for-each-ref"];
        assert_eq!(world.git(&refs, b""), "");
        fs::write(&setup, first).unwrap();
        fs::create_dir_all(a.home.join("sync")).unwrap();
    }
}

/// A signal at each moment of the way out. The log is as it was or whole again, and nothing is sent.
#[cfg(unix)]
#[test]
fn an_interrupted_way_out_does_nothing_by_halves_and_exchanges_nothing_more() {
    use rustix::process::{Pid, Signal, kill_process};
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixStream;
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ask("late");
    let (log, tip) = (a.log(&a.id()), world.tip(&a));
    let stop = |child: &Child, signal| kill_process(Pid::from_child(child), signal).unwrap();
    let complaint = |child: Child| {
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stderr).unwrap()
    };
    let is_as_before = |errors: &str, fetches: usize| {
        assert!(
            errors.contains("this device's log is as it was"),
            "{errors}"
        );
        assert_eq!((a.log(&a.id()), world.tip(&a)), (log.clone(), tip.clone()));
        assert_eq!(git.fetches(), fetches);
        assert!(!a.home.join("log-before-restore.jsonl").exists());
    };

    // While it fetches.
    let before = git.fetches();
    git.hold();
    let child = spawn(&mut a.command(&["sync", "restore"]));
    wait_until("the fetch", || git.fetches() > before);
    stop(&child, Signal::INT);
    is_as_before(&complaint(child), before + 1);
    git.let_go();
    // The git that was stopped could not tidy up.
    let _ = fs::remove_dir(git.dir.join("busy"));

    // After that, when the new log is about to take its place.
    let lock = fs::File::create(a.home.join("log.lock")).unwrap();
    lock.lock().unwrap();
    let child = spawn(&mut a.command(&["sync", "restore"]));
    let draft = a.home.join(format!("events/.{}.new", a.id()));
    wait_until("the draft", || draft.exists());
    stop(&child, Signal::TERM);
    drop(lock);
    is_as_before(&complaint(child), before + 2);
    assert!(!draft.exists());

    // When it has. The child cannot say so yet, because nobody reads what is already in the way.
    let (mut reader, mut writer) = UnixStream::pair().unwrap();
    writer.set_nonblocking(true).unwrap();
    while writer.write(&[b'.'; 1024]).is_ok() {}
    while writer.write(b".").is_ok() {}
    writer.set_nonblocking(false).unwrap();
    let mut command = a.command(&["sync", "restore"]);
    let command = command.stdout(OwnedFd::from(writer)).stderr(Stdio::piped());
    let child = command.spawn().unwrap();
    // It holds the other end too.
    command.stdout(Stdio::null());
    wait_until("the restored log", || {
        a.sessions() == ["one", "two", "late"]
    });
    stop(&child, Signal::INT);
    let mut said = String::new();
    std::io::Read::read_to_string(&mut reader, &mut said).unwrap();
    let errors = complaint(child);
    assert!(said.contains("2 events came back"), "{said}");
    assert!(
        errors.contains("log was restored, and the next sync sends it"),
        "{errors}"
    );
    assert_eq!((world.tip(&a), git.fetches()), (tip.clone(), before + 3));

    // While it syncs afterwards. What a hook asked for meanwhile waits for the next occasion.
    fs::remove_file(a.log_path(&a.id())).unwrap();
    let script = git.dir.join("before-push");
    fs::write(
        &script,
        "echo x > \"$dir/pushing\"; exec /bin/sleep 20\n"
            .replace("$dir", git.dir.to_str().unwrap()),
    )
    .unwrap();
    fs::write(a.home.join("sync.wanted"), "").unwrap();
    let mut command = a.command(&["sync", "restore"]);
    a.ask("later");
    let child = spawn(&mut command);
    wait_until("the push", || git.dir.join("pushing").exists());
    stop(&child, Signal::INT);
    let errors = complaint(child);
    assert!(errors.contains("log was restored"), "{errors}");
    let fetches = git.fetches();
    thread::sleep(Duration::from_millis(500));
    assert!(!is_syncing(&a.home));
    assert_eq!(git.fetches(), fetches);
    fs::remove_file(&script).unwrap();
    let _ = fs::remove_dir(git.dir.join("busy"));
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(a.sessions(), ["one", "two", "later"]);
}

#[test]
fn the_way_out_takes_nothing_from_a_repository_that_a_sync_refuses() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ask("late");
    let log = a.log(&a.id());
    let tip = world.tip(&a);
    let refused = |complaint: &str| {
        for args in [&["sync"][..], &["sync", "restore"]] {
            let errors = a.fails(args);
            assert!(errors.contains(complaint), "{args:?}: {errors}");
            assert_eq!(a.log(&a.id()), log);
            assert!(!a.home.join("log-before-restore.jsonl").exists());
        }
    };
    let other = |n: usize| format!("refs/heads/device/00000000-0000-4000-8000-{n:012}");
    for n in 0..65 {
        world.on_remote(&["update-ref", &other(n), &tip], b"");
    }
    refused("more than 64 devices");
    for n in 0..65 {
        world.on_remote(&["update-ref", "-d", &other(n)], b"");
    }
    world.plant(
        &a.branch(),
        "events.jsonl",
        &vec![b'\n'; 32 * 1024 * 1024 + 1],
    );
    refused("it is too large");
    world.plant(&a.branch(), "other.jsonl", b"");
    refused("its branch has no events.jsonl");
    let own = format!("refs/heads/{}", a.branch());
    world.on_remote(&["update-ref", &own, &tip], b"");
    a.ok(&["sync", "restore"]);
    assert_eq!(a.sessions(), ["web", "late"]);
}

#[cfg(unix)]
#[test]
fn logs_behind_a_link_that_leads_nowhere_are_not_taken_for_lost() {
    let world = World::new();
    let device = world.device("a");
    device.hook("one");
    device.set_up();
    let (events, disk, away) = (
        device.home.join("events"),
        world.dir.path().join("disk"),
        world.dir.path().join("away"),
    );
    fs::rename(&events, &away).unwrap();
    std::os::unix::fs::symlink(&disk, &events).unwrap();
    let reason = format!("the link {events:?} leads to something that is not there");
    // The way out of a loss would be wrong here.
    for args in [&["sync"][..], &["sync", "restore"]] {
        let error = device.fails(args);
        assert!(error.contains(&reason) && !error.contains("`buddy sync restore`"));
    }
    let answer = device.run(&["status", "--json"]);
    let answer: Value = serde_json::from_slice(&answer.stdout).unwrap();
    assert_eq!(answer.get("lost_events"), None);
    let status = String::from_utf8(device.run(&["sync", "status"]).stdout).unwrap();
    assert!(status.contains(&reason), "{status}");
    // Nothing took its place, and with the disk everything is back.
    fs::rename(&away, &disk).unwrap();
    assert!(
        device
            .ok(&["sync"])
            .contains("This device's log was unchanged.")
    );
    assert!(device.bottles().contains("one"));
}

#[cfg(unix)]
#[test]
fn a_log_that_cannot_be_read_is_neither_sent_nor_restored() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return;
    }
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("web");
    a.set_up();
    a.ask("api");
    b.ask("other");
    b.set_up();
    let (path, log, tip) = (a.log_path(&a.id()), a.log(&a.id()), world.tip(&a));
    let allow = |mode| fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    for args in [&["sync"][..], &["sync", "restore"]] {
        let errors = a.fails(args);
        assert!(errors.contains("cannot read the event log"), "{errors}");
    }
    assert!(!a.run(&["sync", "status"]).status.success());
    assert_eq!(world.tip(&a), tip);
    // The logs of others still arrive.
    assert!(a.log(&b.id()).is_some());
    allow(0o644);
    assert_eq!(a.log(&a.id()), log);
    assert!(a.ok(&["sync"]).contains("log was sent"));
}

/// The copy only grows, whether the fragment of an interrupted write is the last line, closed or taken out.
#[test]
fn a_write_that_was_interrupted_never_leaves_and_holds_nothing_back() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let copy = || world.on_remote(&["show", &format!("{}:events.jsonl", a.branch())], b"");
    let path = a.log_path(&a.id());
    let fragment = "{\"v\":1,\"id\":\"to";
    fs::write(&path, a.log(&a.id()).unwrap() + fragment).unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    let before = copy();
    a.ask("api");
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert!(copy().starts_with(&before) && !copy().contains(fragment));
    assert_eq!(copy().lines().count(), 2);
    a.ok(&["sync", "status"]);
    let clean = a
        .log(&a.id())
        .unwrap()
        .replace(&format!("{fragment}\n"), "");
    fs::write(&path, clean).unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    // An event that lacks only its line break is sent once that is there.
    fs::write(
        &path,
        a.log(&a.id()).unwrap() + line(&a.id(), "whole").trim_end(),
    )
    .unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    a.ask("docs");
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(copy().lines().count(), 4);
}

#[test]
fn a_damaged_line_stays_here_and_costs_no_event() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    let log = a.log(&a.id()).unwrap() + "{\"v\":1,\"id\":to}\n";
    fs::write(a.log_path(&a.id()), &log).unwrap();
    a.ask("api");
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(
        world
            .on_remote(&["show", &format!("{}:events.jsonl", a.branch())], b"")
            .lines()
            .count(),
        2
    );
    // Taking the line out changes nothing for the others.
    let clean = a.log(&a.id()).unwrap().replace("{\"v\":1,\"id\":to}\n", "");
    fs::write(a.log_path(&a.id()), clean).unwrap();
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
}

#[test]
fn the_way_out_needs_a_repository_that_holds_a_copy() {
    let world = World::new();
    let a = world.device("a");
    assert!(a.fails(&["sync", "restore"]).contains("not set up"));
    a.set_up();
    assert!(
        a.fails(&["sync", "restore"])
            .contains("no copy of this device's log")
    );
}

#[cfg(unix)]
#[test]
fn a_copy_that_changes_right_before_the_push_is_not_replaced() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("web");
    a.set_up();
    let first = world.tip(&a);
    // Another computer sends under the same ID after this one has compared.
    let newer = format!("{}{}", a.log(&a.id()).unwrap(), line(&a.id(), "there"));
    world.plant(&a.branch(), "events.jsonl", newer.as_bytes());
    let planted = world.tip(&a);
    world.on_remote(
        &["update-ref", &format!("refs/heads/{}", a.branch()), &first],
        b"",
    );
    let script = world.dir.path().join("before-push");
    // The first directory on the path has the git above, which would find itself busy.
    let text = format!(
        "PATH=${{PATH#*:}} git --git-dir '{}' update-ref refs/heads/{} {planted}\n",
        world.remote().display(),
        a.branch()
    );
    fs::write(&script, text).unwrap();
    let sent = a.record()["sent"].clone();
    a.ask("here");
    let errors = a.fails(&["sync"]);
    assert!(errors.contains("git push failed"), "{errors}");
    assert_eq!(world.tip(&a), planted);
    // Nobody has seen how much of the log it holds now.
    assert_eq!(a.record()["sent"], sent);

    // The same where there was no copy.
    world.on_remote(
        &["update-ref", "-d", &format!("refs/heads/{}", a.branch())],
        b"",
    );
    assert!(a.fails(&["sync"]).contains("git push failed"));
    assert_eq!(world.tip(&a), planted);
    fs::remove_file(&script).unwrap();
    a.held_back();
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
        ["device-id", "events", "log.lock", "panes.lock"]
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
        ["device-id", "events", "log.lock", "panes.lock", "sync.lock"]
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

/// Every file and folder in a data directory with its permissions, but without what git creates.
#[cfg(unix)]
fn modes(home: &Path) -> Vec<(PathBuf, bool, u32)> {
    use std::os::unix::fs::PermissionsExt;

    let mut found = Vec::new();
    let mut folders = vec![home.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        found.push((folder.clone(), true, mode(&folder)));
        if folder.ends_with("sync/git") {
            continue;
        }
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                found.push((path.clone(), false, mode(&path)));
            }
        }
    }
    found
}

#[cfg(unix)]
#[test]
fn whatever_buddy_creates_is_for_the_user_only() {
    use std::os::unix::fs::PermissionsExt;

    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    b.ask("there");
    b.set_up();
    let use_it = |text: &str| {
        a.ask(text);
        a.ok(&["device-name", text]);
        a.ok(&["strip", "on"]);
        a.ok(&["look", "--hatched"]);
        a.set_up();
        a.settle();
        a.ok(&["sync"]);
        // The log loses what it had, and gets it back.
        fs::write(a.log_path(&a.id()), "").unwrap();
        a.ask("late");
        a.settle();
        a.ok(&["sync", "restore"]);
        a.settle();
    };
    use_it("web");
    a.ok(&["hatch", "Momo"]);
    a.settle();
    let short = a.log(&a.id()).unwrap();
    fs::write(a.log_path(&a.id()), short.split_once('\n').unwrap().1).unwrap();
    a.ok(&["sync", "keep", "--yes"]);
    let made = modes(&a.home);
    let names: Vec<_> = made
        .iter()
        .map(|(path, ..)| path.strip_prefix(&a.home).unwrap().to_str().unwrap())
        .collect();
    for name in [
        "",
        "copy-before-keep-1.jsonl",
        "device-id",
        "device-name",
        "events",
        "hatch.lock",
        "log-before-restore.jsonl",
        "log.lock",
        "look.json",
        "strip-on",
        "strips.lock",
        "sync",
        "sync/git",
        "sync.json",
        "sync.lock",
        "sync-status.json",
    ] {
        assert!(names.contains(&name), "{name} is not in {names:?}");
    }
    for (path, is_folder, mode) in &made {
        let wanted = if *is_folder { 0o700 } else { 0o600 };
        assert_eq!(*mode, wanted, "{}", path.display());
    }

    // As an earlier version left them. What is written to is closed again. The data directory is not, because
    // the user named it, and what the user put there is not either.
    for (path, is_folder, _) in &made {
        let mode = if *is_folder { 0o755 } else { 0o644 };
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }
    fs::create_dir(a.home.join("pets")).unwrap();
    fs::set_permissions(a.home.join("pets"), fs::Permissions::from_mode(0o755)).unwrap();
    use_it("api");
    let open: Vec<_> = modes(&a.home)
        .into_iter()
        .filter(|(.., mode)| mode & 0o077 != 0)
        .map(|(path, ..)| path.strip_prefix(&a.home).unwrap().to_path_buf())
        .collect();
    let mut open: Vec<_> = open.iter().map(|path| path.to_str().unwrap()).collect();
    // Whether a sync by itself was due the second time depends on when the first one was.
    open.retain(|path| *path != "sync-background.lock");
    open.sort_unstable();
    // Written once or, like the lock of a hatch and the copy of the other device, not again here.
    let other = format!("events/{}.jsonl", b.id());
    assert_eq!(
        open,
        [
            "",
            "copy-before-keep-1.jsonl",
            "device-id",
            &other,
            "hatch.lock",
            "pets"
        ]
    );
}

#[test]
fn a_buddy_that_was_lost_with_the_log_is_not_replaced_by_another() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.set_up();
    assert_eq!(a.record()["sent"], 1);
    let way = "`buddy sync restore`";
    let refuses = || {
        let output = a.run(&["hatch", "Kiki"]);
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert!(errors.contains(way), "{errors}");
    };
    fs::remove_file(a.log_path(&a.id())).unwrap();
    // No sync has noticed yet.
    assert!(a.ok(&["status"]).contains(way));
    refuses();
    a.held_back();
    assert!(a.ok(&["status"]).contains(way));
    refuses();

    a.ok(&["sync", "restore"]);
    let said = a.ok(&["status"]);
    assert!(said.starts_with("Momo the sprout") && !said.contains(way));
    assert_eq!(a.record()["is_held_back"], false);

    // Without sync, nothing else holds them.
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ok(&["sync", "off"]);
    a.ok(&["hatch", "Kiki"]);
}

#[cfg(unix)]
#[test]
fn what_is_recorded_during_a_sync_counts_as_sent_with_the_rest() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("web");
    a.set_up();
    let path = a.log_path(&a.id());
    let before = fs::read(&path).unwrap();
    git.hold();
    let fetches = git.fetches();
    let child = spawn(&mut a.command(&["sync"]));
    wait_until("the fetch", || git.fetches() > fetches);
    // As a hook adds it, but without asking for another sync.
    let log = [&before[..], line(&a.id(), "late").as_bytes()].concat();
    fs::write(&path, &log).unwrap();
    git.let_go();
    assert!(child.wait_with_output().unwrap().status.success());
    assert!(world.holds(&a, "late"));
    assert_eq!(a.record()["sent"], 2);
    assert!(a.ok(&["status"]).starts_with("No Buddy yet."));
    fs::write(&path, &before).unwrap();
    assert!(a.ok(&["status"]).contains("`buddy sync restore`"));
}

/// The sync that follows a restore may fail, and then the restore itself has to tell what the repository holds.
#[cfg(unix)]
#[test]
fn a_loss_right_after_a_restore_is_noticed_also_if_its_sync_failed() {
    let world = World::new();
    let git = Git::new(&world);
    for (name, is_lost) in [("whole", false), ("short", true)] {
        let a = git.device(&world, name);
        a.ask("web");
        a.set_up();
        let path = a.log_path(&a.id());
        assert_eq!(a.record()["sent"], 1);
        if is_lost {
            fs::remove_file(&path).unwrap();
            a.held_back();
        }
        a.ask("late");
        // The repository is out of reach between the fetch and the push.
        let (remote, away) = (world.remote(), world.dir.path().join("away.git"));
        let script = format!("mv '{}' '{}'\n", remote.display(), away.display());
        let script_path = world.dir.path().join("before-push");
        fs::write(&script_path, script).unwrap();
        let output = a.run(&["sync", "restore"]);
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(errors.contains("git push failed"), "{name}: {errors}");
        fs::remove_file(&script_path).unwrap();
        assert_eq!(a.sessions(), ["web", "late"]);
        let record = a.record();
        assert_eq!(
            (&record["is_held_back"], &record["sent"]),
            (&json!(false), &json!(1))
        );
        assert!(a.ok(&["status"]).starts_with("No Buddy yet."));
        fs::remove_file(&path).unwrap();
        assert!(a.ok(&["status"]).contains("`buddy sync restore`"), "{name}");
        fs::rename(&away, &remote).unwrap();
    }
}

/// Whoever restores accepts the copy, so a loss after that is one. The sync that follows would find that out too,
/// so it fails here before it can.
#[cfg(unix)]
#[test]
fn a_copy_that_a_restore_took_over_is_the_only_one_known_after_it() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("web");
    a.set_up();
    let web = a.log(&a.id()).unwrap();
    let (remote, away) = (world.remote(), world.dir.path().join("away.git"));
    let leaves = format!("mv '{}' '{}'\n", remote.display(), away.display());
    // A push that never arrives.
    a.ask("late");
    fs::write(world.dir.path().join("before-push"), &leaves).unwrap();
    assert!(a.fails(&["sync"]).contains("git push failed"));
    fs::remove_file(world.dir.path().join("before-push")).unwrap();
    fs::rename(&away, &remote).unwrap();
    let abandoned = a.record()["sending"].as_str().unwrap().to_string();

    a.forge(&(web + &line(&a.id(), "from elsewhere")));
    let taken = world.tip(&a);
    assert!(a.why().starts_with(NOT_OURS));
    // The restore fetches, and the sync after it cannot any more.
    let once = world.dir.path().join("once");
    let second = format!(
        "[ -e '{0}' ] || {{ : > '{0}'; exit; }}\n{leaves}",
        once.display()
    );
    fs::write(world.dir.path().join("before-fetch"), second).unwrap();
    let output = a.run(&["sync", "restore", "--yes"]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("git fetch failed"), "{errors}");
    fs::remove_file(world.dir.path().join("before-fetch")).unwrap();
    fs::rename(&away, &remote).unwrap();
    assert_eq!(a.record()["mark"], json!(taken));
    assert_eq!(a.record()["sending"], Value::Null);
    assert_eq!(a.events(&a.id()).len(), 3);

    fs::write(a.log_path(&a.id()), "").unwrap();
    assert!(a.why().contains(LACKS));
    assert_eq!(a.difference(), json!(["lacks", true, 2, 0, 0, 0]));
    // Nobody but somebody else can have put the abandoned one there.
    let local = a.home.join("sync/git");
    let branch = format!("+{abandoned}:refs/heads/{}", a.branch());
    let remote = remote.to_str().unwrap();
    let push = [
        "--git-dir",
        local.to_str().unwrap(),
        "push",
        "--quiet",
        remote,
        &branch,
    ];
    world.git(&push, b"");
    assert!(a.why().starts_with(NOT_OURS));
}

#[test]
fn the_same_address_again_does_not_forget_a_loss_if_the_repository_cannot_be_reached() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.set_up();
    a.settle();
    fs::write(a.log_path(&a.id()), "").unwrap();
    assert!(a.why().contains(LACKS));
    let away = world.dir.path().join("away.git");
    fs::rename(world.remote(), &away).unwrap();
    a.set_up_again();
    assert_eq!(a.record()["failures"], 1);
    assert_eq!(a.difference(), json!(["lacks", true, 1, 0, 0, 0]));
    let output = a.run(&["hatch", "Kiki"]);
    assert_eq!(output.status.code(), Some(1));
    fs::rename(&away, world.remote()).unwrap();
    a.ok(&["sync", "restore"]);
    assert!(a.ok(&["status"]).starts_with("Momo the sprout"));
}

/// Whatever a setup that ends halfway leaves behind, the record says nothing about another repository, and what it
/// says about this one stays.
#[test]
fn a_setup_that_ends_halfway_loses_no_loss_and_invents_none() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    fs::write(a.log_path(&a.id()), "").unwrap();
    assert!(a.why().contains(LACKS));
    let [record, setup] = ["sync-status.json", "sync.json"].map(|name| a.home.join(name));
    let [known, first] = [&record, &setup].map(|path| fs::read(path).unwrap());
    let loss = json!(["lacks", true, 1, 0, 0, 0]);
    let second = world.repository("second.git");
    let (same, second) = (world.remote(), second.to_str().unwrap().to_string());
    // The draft has no place.
    for (path, address) in [(&record, same.to_str().unwrap()), (&setup, &second)] {
        let draft = path.with_extension("json.new");
        fs::create_dir(&draft).unwrap();
        a.fails(&["sync", "git", address]);
        assert_eq!(fs::read(&record).unwrap(), known);
        assert_eq!(fs::read(&setup).unwrap(), first);
        assert_eq!(a.difference(), loss);
        fs::remove_dir(&draft).unwrap();
    }
    // The other address is there, and the record of the first one still is too.
    a.ok(&["sync", "git", &second]);
    let other = fs::read(&setup).unwrap();
    fs::write(&record, &known).unwrap();
    assert_eq!(a.difference(), Value::Null);
    assert!(
        !String::from_utf8(a.run(&["sync", "status"]).stdout)
            .unwrap()
            .contains("not sent")
    );
    fs::write(&setup, &first).unwrap();
    assert_eq!(a.difference(), loss);
    fs::write(&setup, &other).unwrap();
    // Nor is it taken for that of the same address then.
    a.ok(&["sync", "git", &second]);
    assert_eq!(a.difference(), Value::Null);
}

#[test]
fn the_same_address_again_does_not_forget_whose_copy_it_is() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    a.forge(&(a.log(&a.id()).unwrap() + &line(&a.id(), "forged")));
    let why = a.why();
    assert!(why.starts_with(NOT_OURS));
    a.set_up_again();
    assert_eq!(a.why(), why);
    // Another one is another matter, also if it holds the same.
    let moved = world.dir.path().join("moved.git");
    fs::rename(world.remote(), &moved).unwrap();
    let output = a.run(&["sync", "git", moved.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(a.difference(), json!(["lacks", null, 1, 0, 0, 0]));
}

/// In a repository from before Buddy sent a branch of its own, that of a device can be the default one, and git
/// hosts refuse to delete that. This goes the way in `docs/sync.md`.
#[test]
fn a_branch_that_may_not_be_deleted_can_go_once_another_is_the_default_one() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    world.on_remote(&["update-ref", "-d", "refs/heads/main"], b"");
    let genuine = a.log(&a.id()).unwrap();
    let head = |branch: &str| {
        world.on_remote(
            &["symbolic-ref", "HEAD", &format!("refs/heads/{branch}")],
            b"",
        );
    };
    head(&a.branch());
    a.forge(&(genuine.clone() + &line(&a.id(), "forged")));
    assert!(a.why().starts_with(NOT_OURS));
    let remote = world.remote();
    let remote = remote.to_str().unwrap();
    let delete = || {
        let args = ["push", remote, "--delete", &a.branch()];
        let mut git = world.isolated("git");
        output(git.args(["-C", remote]).args(args))
    };
    let refused = delete();
    assert!(!refused.status.success());
    let errors = String::from_utf8(refused.stderr).unwrap();
    assert!(
        errors.contains("refusing to delete the current branch"),
        "{errors}"
    );

    let work = world.dir.path().join("default-branch");
    let work = work.to_str().unwrap();
    world.git(&["init", "--quiet", work], b"");
    let who = ["-c", "user.name=x", "-c", "user.email=x@localhost"];
    let commit = ["commit", "--quiet", "--allow-empty", "-m", "Default branch"];
    world.git(&[&["-C", work], &who[..], &commit].concat(), b"");
    world.git(
        &[
            "-C",
            work,
            "push",
            "--quiet",
            remote,
            "HEAD:refs/heads/main",
        ],
        b"",
    );
    // On a host, this is a setting.
    head("main");
    assert!(delete().status.success());
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(a.log(&a.id()).unwrap(), genuine);
    assert_eq!(world.branches(), [a.branch(), "main".into()]);
    // The other branch disturbs nobody.
    let b = world.device("b");
    assert!(
        b.set_up()
            .starts_with("Received the log of 1 other device,")
    );
}

/// Both ways in `docs/recovery.md`. Until then, whatever only reports or refuses leaves everything as it is.
#[test]
fn without_its_id_a_device_is_told_that_and_gets_no_new_one_by_asking() {
    const GONE: &str =
        "the ID of this device is gone, because the file device-id is missing or cannot be read.";
    let world = World::new();
    for is_written_back in [true, false] {
        let name = is_written_back.to_string();
        let a = world.device(&name);
        a.ok(&["hatch", "Momo"]);
        a.set_up();
        a.settle();
        let (id, log) = (a.id(), a.log(&a.id()).unwrap());
        fs::remove_file(a.home.join("device-id")).unwrap();
        fs::remove_dir_all(a.home.join("events")).unwrap();
        for damaged in [None, Some("nonsense")] {
            if let Some(text) = damaged {
                fs::write(a.home.join("device-id"), text).unwrap();
            }
            for is_held_back in [false, true] {
                let mut record = a.record();
                record["is_held_back"] = json!(is_held_back);
                fs::write(a.home.join("sync-status.json"), record.to_string()).unwrap();
                let before = files(&a.home);
                let said = a.ok(&["status"]);
                assert!(
                    said.contains(GONE) && !said.contains("sync restore"),
                    "{said}"
                );
                a.ok(&["status", "--json"]);
                let output = a.run(&["sync", "status"]);
                let said = String::from_utf8(output.stdout).unwrap();
                assert!(said.contains(GONE), "{said}");
                assert_eq!(said.contains("was not sent"), is_held_back, "{said}");
                for command in ["hatch", "rename"] {
                    let output = a.run(&[command, "Kiki"]);
                    assert_eq!(output.status.code(), Some(1));
                    let errors = String::from_utf8(output.stderr).unwrap();
                    assert!(
                        errors.contains(GONE) && !errors.contains("sync restore"),
                        "{errors}"
                    );
                }
                assert_eq!(files(&a.home), before);
            }
        }
        if is_written_back {
            fs::write(a.home.join("device-id"), &id).unwrap();
            a.held_back();
            a.ok(&["sync", "restore"]);
            assert_eq!(a.events(&id).len(), log.lines().count());
        } else {
            fs::remove_file(a.home.join("device-id")).unwrap();
            a.ok(&["sync"]);
            assert_ne!(a.id(), id);
            assert_eq!(a.events(&id).len(), log.lines().count());
        }
        a.ok(&["sync", "status"]);
        assert!(a.ok(&["status"]).starts_with("Momo the sprout"));
    }
}

/// What the record says about one log is never told about another.
#[test]
fn what_is_known_of_a_copy_goes_with_the_id_of_the_device() {
    let world = World::new();
    let quiet = |device: &Device| {
        assert_eq!(device.difference(), Value::Null);
        assert!(device.ok(&["status"]).starts_with("No Buddy yet."));
        assert!(!device.ok(&["sync", "status"]).contains("not sent"));
    };
    // The ID is gone while the log is held back, and this goes on as a new device or gets its ID again.
    for is_written_back in [true, false] {
        let name = is_written_back.to_string();
        let a = world.device(&name);
        a.ask("one");
        a.ask("two");
        a.set_up();
        let id = a.id();
        a.forge(&(a.log(&id).unwrap() + &line(&id, "forged")));
        let why = a.why();
        assert!(why.starts_with(NOT_OURS));
        let id_file = a.home.join("device-id");
        fs::remove_file(&id_file).unwrap();
        if is_written_back {
            fs::write(&id_file, &id).unwrap();
            assert!(a.why().starts_with(NOT_OURS));
            a.delete_branch();
        } else {
            // As the next hook does.
            a.ask("new");
            assert_ne!(a.id(), id);
            quiet(&a);
        }
        a.ok(&["sync"]);
        quiet(&a);
        assert_eq!(a.record()["device"], json!(a.id()));
        // A loss of the log it has now.
        fs::write(a.log_path(&a.id()), "").unwrap();
        assert!(a.ok(&["status"]).contains("`buddy sync restore`"));
        assert!(a.why().contains(LACKS));
        assert_eq!(a.difference()[1], true);
        a.ok(&["sync", "restore"]);
        quiet(&a);
    }

    // Another ID that has a branch already. The marks of the first one say nothing about it.
    let a = world.device("other-id");
    a.ask("one");
    a.set_up();
    let first = a.id();
    world.plant(
        &format!("device/{OTHER}"),
        "events.jsonl",
        line(OTHER, "1").as_bytes(),
    );
    fs::write(a.home.join("device-id"), OTHER).unwrap();
    quiet(&a);
    // The address again keeps what is known only for the same device.
    a.set_up_again();
    assert_eq!(a.difference(), json!(["lacks", null, 1, 0, 0, 0]));
    a.ok(&["sync", "restore"]);
    // Back at the first, nothing of the second is left.
    fs::write(a.home.join("device-id"), &first).unwrap();
    quiet(&a);

    // A record from before the ID was in it counts for the device that reads it.
    a.ok(&["sync"]);
    let mut record = a.record();
    record.as_object_mut().unwrap().remove("device");
    fs::write(a.home.join("sync-status.json"), record.to_string()).unwrap();
    fs::remove_file(a.log_path(&first)).unwrap();
    assert!(a.why().contains(LACKS));
    assert_eq!(a.record()["device"], json!(first));
}

/// `docs/recovery.md`: what a copied data directory recorded goes to the repository before it starts over.
#[test]
fn a_copied_data_directory_starts_over_without_losing_an_event() {
    let world = World::new();
    let (a, copy) = (world.device("a"), world.device("copy"));
    a.ask("web");
    a.set_up();
    fs::create_dir_all(copy.home.join("events")).unwrap();
    let log = format!("events/{}.jsonl", a.id());
    for file in ["device-id", "sync.json", "sync-status.json", &log] {
        fs::copy(a.home.join(file), copy.home.join(file)).unwrap();
    }
    copy.ask("there");
    a.ask("here");
    a.ok(&["sync"]);
    copy.ok(&["sync", "restore", "--yes"]);
    fs::remove_dir_all(&copy.home).unwrap();
    copy.set_up();
    assert_ne!(copy.id(), a.id());
    // The old one takes over what the new one had sent, once.
    assert!(a.why().starts_with(NOT_OURS));
    a.ok(&["sync", "restore", "--yes"]);
    copy.ask("new");
    for device in [&copy, &a, &copy, &a] {
        device.ok(&["sync"]);
    }
    assert_eq!(a.sessions(), ["web", "here", "there"]);
    assert_eq!(copy.events(&a.id()), a.events(&a.id()));
    assert_eq!(a.events(&copy.id()).len(), 1);
}

/// As `docs/recovery.md` says: the damaged lines are deleted, and all others stay as they are.
#[test]
fn deleting_a_damaged_line_after_a_sync_is_no_loss() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.ask("api");
    let path = a.log_path(&a.id());
    let healthy = fs::read_to_string(&path).unwrap();
    let [first, last]: [&str; 2] = healthy.lines().collect::<Vec<_>>().try_into().unwrap();
    let damaged = "x".repeat(500);
    fs::write(&path, format!("{first}\n{damaged}\n{last}\n{damaged}\n")).unwrap();
    a.set_up();
    assert_eq!(a.record()["sent"], 2);
    assert_eq!(a.run(&["status"]).status.code(), Some(1));
    fs::write(&path, &healthy).unwrap();
    let answer: Value = serde_json::from_str(&a.ok(&["status", "--json"])).unwrap();
    assert!(answer.get("lost_events").is_none(), "{answer}");
    assert!(a.ok(&["status"]).starts_with("No Buddy yet."));

    // Together with a line that was sent, it is one.
    fs::write(&path, format!("{first}\n")).unwrap();
    assert!(a.ok(&["status"]).contains("`buddy sync restore`"));
    fs::write(&path, &healthy).unwrap();
    let output = a.run(&["hatch", "Momo"]);
    assert!(output.status.success());
    a.settle();
}

#[test]
fn what_one_repository_held_says_nothing_about_another() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    let nowhere = world.dir.path().join("nowhere.git");
    for is_off_between in [false, true] {
        a.set_up();
        fs::remove_file(a.log_path(&a.id())).unwrap();
        assert!(a.ok(&["status"]).contains("`buddy sync restore`"));
        if is_off_between {
            a.ok(&["sync", "off"]);
        }
        // Nobody knows yet what this one holds.
        a.fails(&["sync", "git", nowhere.to_str().unwrap()]);
        assert_eq!(a.record()["sent"], 0);
        assert!(a.ok(&["status"]).starts_with("No Buddy yet."));
        // Back at the first one, a sync finds out again.
        let remote = world.remote();
        let output = a.run(&["sync", "git", remote.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1));
        assert!(a.ok(&["status"]).contains("`buddy sync restore`"));
        a.ok(&["sync", "restore"]);
    }
}

#[test]
fn a_new_device_without_events_may_hatch_after_a_sync() {
    let world = World::new();
    let a = world.device("a");
    a.set_up();
    assert!(a.ok(&["status"]).starts_with("No Buddy yet."));
    a.ok(&["hatch", "Momo"]);
    a.settle();
}

/// A restore gives up if events are added without a pause.
#[test]
fn the_way_out_that_waits_in_vain_for_the_log_says_why() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    a.set_up();
    fs::remove_file(a.log_path(&a.id())).unwrap();
    a.ask("late");
    let log = a.log(&a.id());
    let lock = fs::File::create(a.home.join("log.lock")).unwrap();
    lock.lock_shared().unwrap();
    let errors = a.fails(&["sync", "restore"]);
    assert!(errors.contains("events are being added"), "{errors}");
    assert!(!errors.contains("log.lock"), "{errors}");
    assert_eq!(a.log(&a.id()), log);
}

const REWRITTEN: &str = "rewritten-logs.json";

impl Device<'_> {
    /// The rewritten logs in `buddy status --json`. Neither they nor their text may change the exit code.
    fn rewritten(&self) -> Vec<Value> {
        let status: Value = serde_json::from_str(&self.ok(&["status", "--json"])).unwrap();
        let findings = status.get("rewritten_logs").map(|list| list.as_array());
        findings.map_or(Vec::new(), |list| list.unwrap().clone())
    }

    /// Replaces this device's log without Buddy, and makes the repository take it. The user can do that by
    /// deleting the branch, and an old version of Buddy replaced it without a look.
    fn rewrite(&self, log: &str) {
        fs::write(self.log_path(&self.id()), log).unwrap();
        let branch = format!("refs/heads/{}", self.branch());
        self.world.on_remote(&["update-ref", "-d", &branch], b"");
        assert!(self.ok(&["sync"]).contains("log was sent"));
    }
}

#[test]
fn a_rewritten_log_is_taken_in_and_reported_once_where_it_arrives() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ok(&["device-name", "laptop"]);
    a.ask("one");
    a.ask("two");
    let two = a.log(&a.id()).unwrap();
    // A turn of a minute, so that there is XP.
    let turn = [("working", 60_000), ("finished", 120_000)].map(|(kind, at)| {
        let mut event: Value = serde_json::from_str(&line(&a.id(), kind)).unwrap();
        (event["kind"], event["at"]) = (json!(kind), json!(at));
        event["device_label"] = json!("laptop");
        format!("{event}\n")
    });
    fs::write(a.log_path(&a.id()), two + &turn.concat()).unwrap();
    a.set_up();
    b.set_up();
    let log = a.log(&a.id()).unwrap();
    let (one, two) = log.split_at(log.find('\n').unwrap() + 1);
    let slipped_in = line(&a.id(), "slipped-in").replace("desk", "laptop");
    a.rewrite(&(one.replace("needs_you", "working") + &slipped_in + two));

    let said =
        "Received the log of 1 other device, 1 changed. This device has no events to send yet.\n";
    assert_eq!(b.ok(&["sync"]), said);
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
    let finding = "\nThe log of laptop no longer begins with the events this device had seen, noticed just now: \
                   1 event changed, 1 inserted\n\
                   Likely causes: you ran `buddy sync keep` on that device, or deleted its branch, the repository went back or you set up \
                   an older one, or somebody wrote the branch by hand.\n\
                   If you did not want this, do not run `buddy sync restore` on that device, even if Buddy \
                   suggests it there: its own log would take over the changes. If its own log is right, run \
                   `buddy sync keep` there.\n";
    let (there, here) = (a.ok(&["status"]), b.ok(&["status"]));
    // The events count as on the device that wrote them, which has nothing to report.
    assert_eq!(here.strip_suffix(finding), there.strip_suffix('\n'));
    let mut found = b.rewritten();
    assert!(found[0]["noticed_at"].take().is_u64());
    let expected = json!([{
        "device": a.id(), "name": "laptop", "noticed_at": null,
        "gone": 0, "changed": 1, "moved": 0, "inserted": 1,
    }]);
    assert_eq!(json!(found), expected);
    let level = b.ok(&["level", "--json"]);
    assert_eq!(level, a.ok(&["level", "--json"]));
    let level: Value = serde_json::from_str(&level).unwrap();
    assert_ne!(level["xp"], 0);
    assert_eq!(a.rewritten(), [] as [Value; 0]);
    assert!(!a.home.join(REWRITTEN).exists());
    // Sync only points to it, and that is no fault.
    let hint = "\nThe log of at least one other device was rewritten, see `buddy status`.\n";
    assert!(b.ok(&["sync", "status"]).ends_with(hint));
    assert!(!a.ok(&["sync", "status"]).contains("rewritten"));

    // The same log again is nothing new, nor is one that goes on from there.
    b.ok(&["sync"]);
    a.ask("three");
    a.ok(&["sync"]);
    b.ask("here");
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 1);
    // The record stays on the device, also without sync.
    for branch in [a.branch(), b.branch()] {
        let names = world.on_remote(&["ls-tree", "-r", "--name-only", &branch], b"");
        assert_eq!(names, "events.jsonl");
    }
    assert!(!world.holds(&b, "slipped-in"));
    #[cfg(unix)]
    {
        let modes = modes(&b.home);
        let record = modes.iter().find(|(path, ..)| path.ends_with(REWRITTEN));
        assert_eq!(record.unwrap().2, 0o600);
    }
    b.ok(&["sync", "off"]);
    b.set_up();
    assert_eq!(b.rewritten().len(), 1);

    // Another rewrite is another finding.
    a.rewrite(two);
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 2);
    let status = b.ok(&["status"]);
    assert!(
        status.contains(
            "noticed 2 times, last just now: 3 events gone (all are in `buddy status --json`)\n"
        ),
        "{status}"
    );
}

#[test]
fn a_repository_that_went_back_is_reported_and_its_way_forward_is_not() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    let old = world.tip(&a);
    a.ask("two");
    a.ok(&["sync"]);
    b.set_up();
    let branch = format!("refs/heads/{}", a.branch());
    world.on_remote(&["update-ref", &branch, &old], b"");
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 1);
    assert_eq!(b.rewritten()[0]["gone"], 1);
    assert!(a.ok(&["sync"]).contains("log was sent"));
    b.ok(&["sync"]);
    assert_eq!(b.events(&a.id()).len(), 2);
    assert_eq!(b.rewritten().len(), 1);
}

#[test]
fn what_is_no_edit_is_not_reported() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.set_up();
    let own = a.log_path(&a.id());
    let log = || a.log(&a.id()).unwrap();
    let add = |text: &str| fs::write(&own, log() + text).unwrap();
    // Each time, something new arrives and all of it is there.
    let arrives = |what: &str| {
        a.ask(what);
        assert!(a.ok(&["sync"]).contains("log was sent"), "{what}");
        assert!(b.ok(&["sync"]).contains(", 1 changed."), "{what}");
        assert_eq!(b.rewritten(), [] as [Value; 0], "{what}");
        assert!(!b.home.join(REWRITTEN).exists(), "{what}");
        assert!(b.log(&a.id()).unwrap().contains(what));
    };
    arrives("growth");

    let first = log().split_inclusive('\n').next().unwrap().to_string();
    add(&first);
    arrives("a line twice");
    let whole = log();

    a.ok(&["device-name", "desk"]);
    arrives("a new name");

    add("{\"v\":1,\"id\":\"to");
    arrives("an interrupted write");
    add("{\"v\":1,\"id\":to}\n");
    arrives("a damaged line");
    fs::write(&own, log().replace("{\"v\":1,\"id\":to}\n", "")).unwrap();
    arrives("without the damaged line");

    // An older log, an edited one, and one with another order. Nothing of that is sent before the way out.
    let swapped = whole[first.len()..].to_string() + &first;
    for damaged in [first.clone(), whole.replace("growth", "edited"), swapped] {
        fs::write(&own, damaged).unwrap();
        a.ask("after the loss");
        a.held_back();
        b.ok(&["sync"]);
        a.ok(&["sync", "restore", "--yes"]);
        arrives("a restore");
    }

    let branch = format!("refs/heads/{}", a.branch());
    world.on_remote(&["update-ref", "-d", &branch], b"");
    b.ok(&["sync"]);
    arrives("a new branch");

    for device in [&a, &b] {
        device.ok(&["sync", "off"]);
    }
    a.ask("alone");
    for device in [&a, &b] {
        device.set_up();
    }
    arrives("sync off and on");

    // The copy that arrived was damaged, cut off or lost here.
    let copy = b.log_path(&a.id());
    let arrived = b.log(&a.id()).unwrap();
    let damaged = arrived.replacen("{\"", "{", 2);
    let cut = arrived[..arrived.len() / 2].to_string();
    for text in [damaged, cut, String::new(), "nonsense".into()] {
        fs::write(&copy, text).unwrap();
        arrives("a damaged copy");
    }
    fs::remove_file(&copy).unwrap();
    arrives("the first copy");
}

#[cfg(unix)]
#[test]
fn a_copy_that_could_not_be_read_is_replaced_without_a_report() {
    use std::os::unix::fs::PermissionsExt;
    if rustix::process::geteuid().is_root() {
        return;
    }
    let world = World::new();
    let a = with_news(&world);
    let path = a.log_path(OTHER);
    fs::write(&path, line(OTHER, "unknown")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    a.ok(&["sync"]);
    assert_eq!(a.events(OTHER).len(), 2);
    assert_eq!(a.rewritten(), [] as [Value; 0]);
}

/// Each of them sends only a log that begins with all that the repository holds. So a third device sees it grow.
#[test]
fn two_computers_with_one_device_id_are_not_reported() {
    let world = World::new();
    let (a, copy, witness) = (
        world.device("a"),
        world.device("copy"),
        world.device("witness"),
    );
    a.ask("web");
    a.set_up();
    witness.set_up();
    fs::create_dir_all(copy.home.join("events")).unwrap();
    for file in ["device-id", &format!("events/{}.jsonl", a.id())] {
        fs::copy(a.home.join(file), copy.home.join(file)).unwrap();
    }
    copy.ask("there");
    copy.set_up();
    witness.ok(&["sync"]);
    for (device, session) in [(&a, "here"), (&copy, "there again"), (&a, "here again")] {
        device.ask(session);
        device.held_back();
        device.ok(&["sync", "restore", "--yes"]);
        witness.ok(&["sync"]);
        assert!(witness.log(&a.id()).unwrap().contains(session));
    }
    assert_eq!(witness.rewritten(), [] as [Value; 0]);
}

#[test]
fn a_finding_stays_in_json_after_30_days_and_a_damaged_record_stops_nothing() {
    const DAY: u64 = 24 * 60 * 60_000;
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.set_up();
    a.rewrite(&line(&a.id(), "1"));
    b.ok(&["sync"]);
    let record = b.home.join(REWRITTEN);
    let mut findings: Value = serde_json::from_slice(&fs::read(&record).unwrap()).unwrap();
    let noticed = findings[0]["noticed_at"].as_u64().unwrap();
    for (days, is_shown) in [(29, true), (30, false)] {
        findings[0]["noticed_at"] = json!(noticed - days * DAY);
        // What the file holds may control no terminal.
        findings[0]["name"] = json!("lap\u{1b}\u{202e}top");
        fs::write(&record, findings.to_string()).unwrap();
        let status = b.ok(&["status"]);
        assert_eq!(status.contains("noticed 29 days ago"), is_shown, "{status}");
        assert_eq!(status.contains("The log of lap??top"), is_shown, "{status}");
        assert_eq!(b.rewritten().len(), 1);
        assert_eq!(b.rewritten()[0]["name"], "lap??top");
    }

    fs::write(&record, "[{\"device\":").unwrap();
    assert_eq!(b.rewritten(), [] as [Value; 0]);
    assert!(!b.ok(&["status"]).contains("no longer begins"));
    a.rewrite(&line(&a.id(), "2"));
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 1);

    // One that cannot be read is not replaced, and the log arrives all the same.
    #[cfg(unix)]
    if !rustix::process::geteuid().is_root() {
        use std::os::unix::fs::PermissionsExt;
        let set = |mode| fs::set_permissions(&record, fs::Permissions::from_mode(mode)).unwrap();
        let before = fs::read(&record).unwrap();
        set(0o000);
        a.rewrite(&line(&a.id(), "unnoted"));
        assert!(b.ok(&["sync"]).contains(", 1 changed."));
        assert_eq!(b.rewritten(), [] as [Value; 0]);
        b.ok(&["sync", "status"]);
        set(0o600);
        assert_eq!(fs::read(&record).unwrap(), before);
    }

    // Without a place for the record, the log arrives all the same.
    fs::remove_file(&record).unwrap();
    fs::create_dir(&record).unwrap();
    a.rewrite(&line(&a.id(), "3"));
    assert!(b.ok(&["sync"]).contains(", 1 changed."));
    assert_eq!(b.events(&a.id())[0]["id"], "3");
    assert_eq!(b.rewritten(), [] as [Value; 0]);
}

/// What the docs say about a branch that somebody wrote by hand. The device it belongs to suggests a restore,
/// and that would make the forgery its own.
#[test]
fn a_forged_branch_is_undone_by_deleting_or_replacing_it_also_after_a_restore() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.ask("two");
    a.set_up();
    b.set_up();
    let (genuine, own) = (a.log(&a.id()).unwrap(), a.log_path(&a.id()));
    let forge = || {
        let forged = genuine.replacen("needs_you", "working", 1);
        world.plant(&a.branch(), "events.jsonl", forged.as_bytes());
    };
    let delete = || {
        let remote = world.remote();
        let remote = remote.to_str().unwrap();
        world.git(
            &[
                "-C",
                remote,
                "push",
                "--quiet",
                remote,
                "--delete",
                &a.branch(),
            ],
            b"",
        );
    };
    let is_forged = |device: &Device| device.log(&a.id()).unwrap().contains("working");

    forge();
    b.ok(&["sync"]);
    assert_eq!(b.rewritten()[0]["changed"], 1);
    a.held_back();
    delete();
    assert!(a.ok(&["sync"]).contains("log was sent"));
    a.ok(&["sync", "status"]);
    b.ok(&["sync"]);
    assert!(!is_forged(&a) && !is_forged(&b));
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
    assert_eq!(b.rewritten().len(), 2);

    // Who followed the suggestion has the log from before.
    forge();
    b.ok(&["sync"]);
    a.held_back();
    a.ok(&["sync", "restore", "--yes"]);
    assert!(is_forged(&a));
    fs::copy(a.home.join("log-before-restore.jsonl"), &own).unwrap();
    a.held_back();
    a.ok(&["sync", "keep", "--yes"]);
    b.ok(&["sync"]);
    assert_eq!(a.log(&a.id()).unwrap(), genuine);
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
}

/// What Buddy says if the repository's copy is not what this device sent.
const NOT_OURS: &str =
    "the repository's copy of this device's log is not the one that was sent from here last: ";
const LACKS: &str = "of this device that its log here lacks. Take";

impl Device<'_> {
    /// Why this device's log is held back, as `buddy sync` says it. All other commands must agree.
    fn why(&self) -> String {
        let output = self.run(&["sync"]);
        assert_eq!(output.status.code(), Some(1));
        let errors = String::from_utf8(output.stderr).unwrap();
        assert_eq!(errors.lines().count(), 1, "{errors}");
        let why = errors.strip_prefix("buddy sync: ").unwrap().trim_end();
        let status = self.run(&["sync", "status"]);
        assert_eq!(status.status.code(), Some(1));
        let status = String::from_utf8(status.stdout).unwrap();
        let expected = format!("\nThis device's log was not sent: {why}.\n");
        assert!(status.contains(&expected), "{status}");
        why.into()
    }

    /// The same in `buddy status --json`: the kind, whose copy it is, and the counts.
    fn difference(&self) -> Value {
        let status: Value = serde_json::from_str(&self.ok(&["status", "--json"])).unwrap();
        let found = status.get("held_back").cloned().unwrap_or_default();
        // The older field says the same in one word.
        assert_eq!(status.get("lost_events").is_some(), found.is_object());
        // No other command knows better.
        let output = self.run(&["sync", "status"]);
        let said = String::from_utf8(output.stdout).unwrap();
        let is_set_up = !said.contains("not set up");
        let is_told = said.contains("\nThis device's log needs attention: ")
            || said.contains("\nThis device's log was not sent: ");
        assert_eq!(is_told && is_set_up, found.is_object(), "{said}");
        let is_well =
            is_set_up && !is_told && !said.contains("failed") && !said.contains("skipped");
        assert_eq!(output.status.success(), is_well, "{said}");
        if found.is_object() && status["buddy"].is_null() && found["kind"] != "repeats" {
            for command in ["hatch", "rename"] {
                let output = self.run(&[command, "Momo"]);
                assert_eq!(output.status.code(), Some(1));
                let errors = String::from_utf8(output.stderr).unwrap();
                assert!(errors.contains("your Buddy"), "{errors}");
            }
        }
        if found.is_null() {
            return found;
        }
        let fields = [
            "kind",
            "is_copy_own",
            "gone",
            "changed",
            "moved",
            "inserted",
        ];
        json!(fields.map(|name| found[name].clone()))
    }

    fn forge(&self, log: &str) {
        self.world
            .plant(&self.branch(), "events.jsonl", log.as_bytes());
    }

    /// Runs `buddy sync git` with the same address where the log is held back after that.
    fn set_up_again(&self) {
        let remote = self.world.remote();
        let output = self.run(&["sync", "git", remote.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1));
    }

    fn delete_branch(&self) {
        let branch = format!("refs/heads/{}", self.branch());
        self.world.on_remote(&["update-ref", "-d", &branch], b"");
    }
}

#[test]
fn a_copy_that_somebody_changed_is_not_taken_for_a_loss() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let (one, two) = genuine.split_at(genuine.find('\n').unwrap() + 1);
    let added = line(&a.id(), "forged");
    for (forged, difference, counts) in [
        (
            format!("{genuine}{added}"),
            json!(["lacks", false, 1, 0, 0, 0]),
            "1 event only there",
        ),
        (
            format!("{}{added}{two}", one.replace("needs_you", "working")),
            json!(["differs", false, 1, 1, 0, 0]),
            "1 event with other content, 1 only there",
        ),
        (
            format!("{two}{one}"),
            json!(["differs", false, 0, 0, 1, 0]),
            "1 event in another place",
        ),
        (
            two.to_string(),
            json!(["differs", false, 0, 0, 0, 1]),
            "1 event only here among the others",
        ),
    ] {
        a.forge(&forged);
        let why = a.why();
        assert!(why.starts_with(&format!("{NOT_OURS}{counts}. ")), "{why}");
        assert!(why.contains(&format!("changed the branch {}. ", a.branch())));
        assert!(why.contains("`buddy sync restore`") && why.contains("`buddy sync keep`"));
        assert_eq!(a.difference(), difference);
        // Without a Buddy, it may be there.
        let maybe = format!("the sync repository may hold your Buddy: {why}");
        let status = a.ok(&["status"]);
        assert!(
            status.starts_with(&format!("No Buddy here, but {maybe}.\n")),
            "{status}"
        );
        assert_eq!(status.matches("Possible causes").count(), 1);
        for (command, what) in [("hatch", "Kiki"), ("rename", "Kiki"), ("species", "ember")] {
            let output = a.run(&[command, what]);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            let errors = String::from_utf8(output.stderr).unwrap();
            assert_eq!(errors, format!("buddy {command}: {maybe}\n"));
        }
        // The way out keeps the log as it is.
        a.delete_branch();
        assert!(a.ok(&["sync"]).contains("log was sent"));
        a.ok(&["sync", "status"]);
        assert_eq!(a.difference(), Value::Null);
        assert_eq!(a.log(&a.id()).unwrap(), genuine);
    }

    // With a Buddy, the status says it too. A hook stays silent and sends nothing.
    a.ok(&["hatch", "Momo"]);
    a.settle();
    a.ok(&["sync"]);
    a.forge(&(a.log(&a.id()).unwrap() + &added));
    let tip = world.tip(&a);
    a.hook("three");
    a.settle();
    assert_eq!(world.tip(&a), tip);
    let why = a.why();
    let status = a.ok(&["status"]);
    assert!(status.starts_with("Momo the sprout\n"), "{status}");
    assert!(
        status.ends_with(&format!("\nThis device's log cannot be sent: {why}.\n")),
        "{status}"
    );
}

#[test]
fn what_happened_to_the_log_here_is_told_as_that() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.ask("one");
    a.ask("two");
    a.set_up();
    let whole = a.log(&a.id()).unwrap();
    let path = a.log_path(&a.id());

    fs::write(&path, whole.replace("\"one\"", "\"eins\"")).unwrap();
    let why = a.why();
    let start = "the log here was changed since this device sent it: 1 event with other content. `buddy sync restore`";
    assert!(why.starts_with(start), "{why}");
    assert_eq!(a.difference(), json!(["differs", true, 0, 1, 0, 0]));
    assert!(a.ok(&["status"]).contains(&why));
    a.ok(&["sync", "restore", "--yes"]);
    assert_eq!(a.difference(), Value::Null);

    // A loss is told as before, also if new events came since.
    let first = whole.split_inclusive('\n').next().unwrap();
    fs::write(&path, first).unwrap();
    // No sync has noticed yet.
    assert_eq!(a.difference(), json!(["lacks", null, 0, 0, 0, 0]));
    a.ask("late");
    let why = a.why();
    assert_eq!(
        why,
        format!("the repository holds 2 events {LACKS} them back with `buddy sync restore`")
    );
    assert_eq!(a.difference(), json!(["lacks", true, 2, 0, 0, 0]));
    assert!(!a.ok(&["status"]).contains("not sent"));
    // What the user puts right is right at once, but only a sync sends it.
    let short = a.log(&a.id()).unwrap();
    fs::write(&path, &whole).unwrap();
    assert_eq!(a.difference(), Value::Null);
    let status = a.ok(&["sync", "status"]);
    assert!(
        status.contains("not sent, but it changed since"),
        "{status}"
    );
    fs::write(&path, short).unwrap();
    a.ok(&["sync", "restore"]);
    assert_eq!(a.events(&a.id()).len(), 4);
    a.ok(&["sync", "status"]);
}

/// Readers count an event once, so a line that repeats one is neither a loss nor a change.
#[test]
fn lines_that_only_repeat_an_event_are_not_taken_for_a_loss() {
    const REPEATS: &str =
        "the log here has every event of the repository's copy, but some are not there equally";
    for is_repeated_here in [true, false] {
        let world = World::new();
        let (a, b) = (world.device("a"), world.device("b"));
        a.ask("one");
        a.ask("two");
        let path = a.log_path(&a.id());
        let once = a.log(&a.id()).unwrap();
        let first = once.split_inclusive('\n').next().unwrap();
        // The second line with that ID says something else, and nobody counts that either.
        let twice = first.to_string() + &first.replace("needs_you", "working") + &once;
        let (here, there) = match is_repeated_here {
            true => (&twice, &once),
            false => (&once, &twice),
        };
        fs::write(&path, there).unwrap();
        a.set_up();
        b.set_up();
        let seen = |device: &Device| (device.bottles(), device.ok(&["level"]));
        let before = (seen(&a), seen(&b));

        fs::write(&path, here).unwrap();
        // Also before a sync noticed.
        assert_eq!(a.difference(), json!(["repeats", null, 0, 0, 0, 0]));
        a.ask("late");
        let tip = world.tip(&a);
        let why = a.why();
        assert!(why.starts_with(REPEATS), "{why}");
        assert_eq!(world.tip(&a), tip);
        assert_eq!(a.difference(), json!(["repeats", true, 0, 0, 0, 0]));
        let status = a.ok(&["status"]);
        assert!(status.starts_with("No Buddy yet."), "{status}");
        assert!(status.contains(&why), "{status}");

        // A loss after that is one at once, and also for the next sync.
        let whole = a.log(&a.id()).unwrap();
        fs::write(&path, format!("{first}{first}{first}")).unwrap();
        assert_eq!(a.difference(), json!(["lacks", true, 0, 0, 0, 0]));
        let refused = a.run(&["hatch", "Momo"]);
        assert_eq!(refused.status.code(), Some(1));
        assert!(
            String::from_utf8(refused.stderr)
                .unwrap()
                .contains("log lacks events")
        );
        assert!(a.why().contains("holds 1 event of this device"));
        assert_eq!(a.difference(), json!(["lacks", true, 1, 0, 0, 0]));
        fs::write(&path, &whole).unwrap();
        assert!(a.why().starts_with(REPEATS));

        // Without the ID, nothing tells that all events are here, also if none was ever sent.
        let id = a.id();
        let mut record = a.record();
        (record["sent"], record["seen"]) = (json!(0), Value::Null);
        fs::write(a.home.join("sync-status.json"), record.to_string()).unwrap();
        fs::remove_file(a.home.join("device-id")).unwrap();
        assert_eq!(a.difference()[0], "unknown");
        assert!(a.ok(&["status"]).contains("the ID of this device is gone"));
        fs::write(a.home.join("device-id"), id).unwrap();

        // The way out takes the lines of the copy, keeps what is new, and the next events leave again.
        let late = whole.split_inclusive('\n').next_back().unwrap();
        let counted = seen(&a);
        a.ok(&["sync", "restore"]);
        assert_eq!(
            a.log(&a.id()).unwrap().lines().count(),
            there.lines().count() + 1
        );
        assert!(a.log(&a.id()).unwrap().ends_with(late));
        assert_eq!(seen(&a), counted);
        assert_eq!(a.difference(), Value::Null);
        assert_eq!(seen(&b), before.1);
        a.ask("later");
        assert!(a.ok(&["sync"]).contains("log was sent"));
        b.ok(&["sync"]);
        assert_eq!(b.rewritten(), [] as [Value; 0]);
        assert_eq!(b.events(&a.id()).len(), a.events(&a.id()).len());

        // No Buddy can be missing, so one may hatch.
        let log = a.log(&a.id()).unwrap();
        fs::write(&path, first.to_string() + &log).unwrap();
        assert!(a.why().starts_with(REPEATS));
        a.ok(&["hatch", "Momo"]);
        a.settle();

        // Somebody else repeated a line there. That is still not the copy from here.
        a.ok(&["sync", "restore"]);
        a.forge(&(first.to_string() + &a.log(&a.id()).unwrap()));
        let why = a.why();
        let counts = "the same events, but some not equally often. Possible causes: ";
        assert!(why.starts_with(&format!("{NOT_OURS}{counts}")), "{why}");
        assert_eq!(a.difference(), json!(["repeats", false, 0, 0, 0, 0]));
    }
}

/// The first sync after an update knows no mark, and must not suspect anybody.
#[test]
fn after_an_update_a_loss_is_a_loss() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let update = |is_held_back: bool| {
        let new = a.record();
        let old: serde_json::Map<String, Value> = [
            "attempt", "success", "failures", "failed", "error", "sent", "kept_out",
        ]
        .into_iter()
        .map(|name| (name.to_string(), new[name].clone()))
        .chain([("is_held_back".to_string(), json!(is_held_back))])
        .collect();
        fs::write(a.home.join("sync-status.json"), json!(old).to_string()).unwrap();
    };
    let path = a.log_path(&a.id());
    let whole = a.log(&a.id()).unwrap();
    update(false);
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    assert!(a.record()["mark"].is_string());

    update(false);
    fs::write(&path, whole.split_inclusive('\n').next().unwrap()).unwrap();
    assert!(a.why().contains(LACKS));
    assert_eq!(a.difference(), json!(["lacks", null, 1, 0, 0, 0]));
    // What the old one held back.
    update(true);
    assert_eq!(a.difference(), json!(["unknown", null, 0, 0, 0, 0]));
    let status = String::from_utf8(a.run(&["sync", "status"]).stdout).unwrap();
    assert!(
        status.contains("not sent: the log here may lack events") && !status.contains("restore"),
        "{status}"
    );
    // One that did not notice yet. The line may have repeated an event.
    update(false);
    assert_eq!(a.difference()[0], "unknown");
    a.ok(&["sync", "restore"]);
    assert_eq!(a.log(&a.id()).unwrap().lines().count(), 2);
    // From here on, it knows.
    a.forge(&(whole.clone() + &line(&a.id(), "forged")));
    assert!(a.why().starts_with(NOT_OURS));

    // Without a mark, a copy that differs is no loss either, and nobody is suspected of having sent it.
    update(false);
    a.forge(&whole.replacen("needs_you", "working", 1));
    let why = a.why();
    assert!(why.starts_with(
        "the repository's copy of this device's log differs from the log here: 1 event with"
    ));
    assert!(why.contains("the log here was edited"));
}

#[test]
fn ordinary_use_never_looks_like_a_changed_copy() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.ask("there");
    b.set_up();
    let path = a.log_path(&a.id());
    // Each time, a loss is a loss, and what was known of the copy is right.
    let loses = |what: &str| {
        let whole = fs::read(&path).unwrap();
        fs::write(&path, "").unwrap();
        a.ask(what);
        let why = a.why();
        assert!(why.contains(LACKS), "{what}: {why}");
        assert_ne!(a.difference()[1], false, "{what}");
        a.ok(&["sync", "restore"]);
        assert!(fs::read(&path).unwrap().len() > whole.len());
        a.ok(&["sync", "status"]);
        b.ok(&["sync"]);
    };
    loses("a loss");
    a.ask("two");
    b.ask("there");
    for device in [&a, &b, &a] {
        device.ok(&["sync"]);
    }
    loses("growth");
    a.ok(&["device-name", "desk"]);
    a.ok(&["sync"]);
    loses("a new name");
    a.ok(&["device-name", "laptop"]);
    loses("a new name that was not sent");
    a.hook("by itself");
    a.settle();
    loses("a sync by itself");
    a.ok(&["sync", "off"]);
    a.set_up();
    loses("sync off and on");
    // The same address again, as `docs/recovery.md` advises for a damaged local repository.
    a.set_up();
    loses("the same address");
    let second = world.repository("second.git");
    a.ok(&["sync", "git", second.to_str().unwrap()]);
    a.ask("elsewhere");
    a.ok(&["sync"]);
    // The first one holds an older copy.
    a.set_up();
    loses("another address and back");
    a.delete_branch();
    a.ok(&["sync"]);
    loses("a new branch");
}

/// The ways in `docs/recovery.md` for a data directory that is gone or came from a backup.
#[test]
fn a_data_directory_that_is_gone_or_from_a_backup_gets_its_events_back() {
    let world = World::new();
    let a = world.device("a");
    a.ok(&["hatch", "Momo"]);
    a.set_up();
    let backup = world.device("backup");
    fs::create_dir_all(backup.home.join("events")).unwrap();
    let log = format!("events/{}.jsonl", a.id());
    for file in ["device-id", "sync.json", "sync-status.json", &log] {
        fs::copy(a.home.join(file), backup.home.join(file)).unwrap();
    }
    a.ask("since");
    a.ok(&["sync"]);
    let whole = a.events(&a.id());

    // All of it is gone. This is a new device then, and nothing is held back.
    let new = world.device("new");
    let said = new.set_up();
    assert!(said.contains("1 changed"), "{said}");
    assert!(new.ok(&["status"]).starts_with("Momo the sprout"));
    assert_eq!(new.difference(), Value::Null);
    new.ask("new");
    new.ok(&["sync"]);

    // Only the logs are gone.
    fs::remove_dir_all(a.home.join("events")).unwrap();
    assert!(a.why().contains(LACKS));
    a.ok(&["sync", "restore"]);
    assert_eq!(a.events(&a.id()), whole);

    // All of it came from a backup. It was another data directory that sent the copy, and that is named.
    let why = backup.why();
    assert!(why.starts_with(NOT_OURS) && why.contains("backup"), "{why}");
    backup.ok(&["sync", "restore", "--yes"]);
    assert_eq!(backup.events(&a.id()), whole);
    backup.ask("later");
    backup.ok(&["sync"]);

    // The same, but without what the last syncs knew.
    fs::write(backup.log_path(&a.id()), "").unwrap();
    backup.set_up_again();
    assert!(backup.why().contains(LACKS));
    backup.ok(&["sync", "restore"]);
}

#[test]
fn two_computers_with_one_device_id_learn_of_each_other_and_none_is_stuck() {
    let world = World::new();
    let (a, copy) = (world.device("a"), world.device("copy"));
    a.ask("web");
    a.set_up();
    fs::create_dir_all(copy.home.join("events")).unwrap();
    let log = format!("events/{}.jsonl", a.id());
    for file in ["device-id", "sync.json", "sync-status.json", &log] {
        fs::copy(a.home.join(file), copy.home.join(file)).unwrap();
    }
    // The first one that has something new sends it as before.
    copy.ask("there");
    copy.ok(&["sync"]);
    for (n, (device, session)) in [(&a, "here"), (&copy, "there again"), (&a, "here again")]
        .into_iter()
        .enumerate()
    {
        device.ask(session);
        let tip = world.tip(&a);
        let why = device.why();
        assert!(why.starts_with(NOT_OURS), "{why}");
        assert!(why.contains("a second computer uses the same device ID"));
        // Nothing happens by itself however often it is tried.
        device.why();
        assert_eq!(world.tip(&a), tip);
        device.ok(&["sync", "restore", "--yes"]);
        assert_eq!(device.sessions().len(), 3 + n);
        device.ok(&["sync", "status"]);
    }
    // Once the other one has started over, nobody is in the way.
    fs::remove_dir_all(&copy.home).unwrap();
    copy.set_up();
    for device in [&a, &copy, &a] {
        device.ask("alone");
        device.ok(&["sync"]);
    }
}

const NO_TERMINAL: &str = "nothing was changed, because there is no terminal to ask in";

impl Device<'_> {
    /// Everything that `keep` and `restore` may change, on both sides.
    fn state(&self) -> (Option<String>, String, Vec<String>) {
        let mut names = files(&self.home);
        names.retain(|name| !name.starts_with("sync"));
        (self.log(&self.id()), self.world.tip(self), names)
    }

    /// What the repository holds of this device, to the letter.
    fn copy(&self) -> String {
        let file = format!("{}:events.jsonl", self.branch());
        self.world.on_remote(&["show", &file], b"") + "\n"
    }

    fn saved(&self, number: u32) -> String {
        fs::read_to_string(self.home.join(format!("copy-before-keep-{number}.jsonl"))).unwrap()
    }
}

#[test]
fn a_device_can_keep_its_own_log_and_the_others_note_it_once() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.ask("two");
    a.ask("three");
    a.set_up();
    b.set_up();
    // Hosts and git itself refuse to delete this branch.
    let head = format!("refs/heads/{}", a.branch());
    world.on_remote(&["symbolic-ref", "HEAD", &head], b"");
    let genuine = a.log(&a.id()).unwrap();
    let forged = genuine.replacen("needs_you", "working", 1) + &line(&a.id(), "forged");
    a.forge(&forged);
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 1);
    assert!(a.why().starts_with(NOT_OURS));

    let said = a.ok(&["sync", "keep", "--yes"]);
    let counts = "last: 1 event with other content, 1 only there.\n";
    assert!(said.contains(counts), "{said}");
    assert!(said.contains("copy-before-keep-1.jsonl"), "{said}");
    assert_eq!(a.log(&a.id()).unwrap(), genuine);
    assert_eq!(a.saved(1), forged);
    assert_eq!(a.difference(), Value::Null);
    a.ok(&["sync", "status"]);
    let tip = world.tip(&a);
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    assert_eq!(world.tip(&a), tip);
    b.ok(&["sync"]);
    assert_eq!(b.events(&a.id()), a.events(&a.id()));
    let counts = |found: &Value| {
        json!(["gone", "changed", "moved", "inserted"].map(|name| found[name].clone()))
    };
    assert_eq!(b.rewritten().len(), 2);
    assert_eq!(counts(&b.rewritten()[1]), json!([1, 1, 0, 0]));
    b.ok(&["sync"]);
    assert_eq!(b.rewritten().len(), 2);

    // A shorter log is kept too. No saved copy ever takes the place of another one, and the same is saved once.
    let short = genuine.split_inclusive('\n').next().unwrap();
    fs::write(a.log_path(&a.id()), short).unwrap();
    assert!(a.why().contains(LACKS));
    let whole = a.copy();
    let said = a.ok(&["sync", "keep", "--yes"]);
    assert!(
        said.contains("differs from the log here: 2 events only there."),
        "{said}"
    );
    assert_eq!((a.saved(1), a.saved(2)), (forged.clone(), whole));
    b.ok(&["sync"]);
    assert_eq!(b.events(&a.id()).len(), 1);
    assert_eq!(b.rewritten().len(), 3);
    assert_eq!(counts(&b.rewritten()[2]), json!([2, 0, 0, 0]));
    a.forge(&forged);
    assert!(
        a.ok(&["sync", "keep", "--yes"])
            .contains("copy-before-keep-1.jsonl")
    );
    assert!(!a.home.join("copy-before-keep-3.jsonl").exists());
    // From here on, all is as ever.
    a.ask("later");
    assert!(a.ok(&["sync"]).contains("log was sent"));
    fs::write(a.log_path(&a.id()), short).unwrap();
    assert_eq!(a.difference()[0], "lacks");
}

#[test]
fn nothing_is_replaced_without_a_terminal_unless_that_is_asked_for() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    a.forge(&genuine.replacen("needs_you", "working", 1));
    let before = a.state();
    for command in ["keep", "restore"] {
        let output = a.run(&["sync", command]);
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(
            said.contains("last: 1 event with other content.\n"),
            "{said}"
        );
        assert!(!said.contains("[y/N]"), "{said}");
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(
            errors.contains(NO_TERMINAL) && errors.contains("--yes"),
            "{errors}"
        );
        assert_eq!(errors.lines().count(), 1);
        assert_eq!(a.state(), before);
    }
    // What is only missing comes back without a question, but `keep` always asks.
    a.forge(&genuine);
    a.ok(&["sync"]);
    fs::write(
        a.log_path(&a.id()),
        genuine.split_inclusive('\n').next().unwrap(),
    )
    .unwrap();
    let before = a.state();
    assert_eq!(a.run(&["sync", "keep"]).status.code(), Some(1));
    assert_eq!(a.state(), before);
    a.ok(&["sync", "restore"]);
    assert_eq!(a.events(&a.id()), parsed(&genuine));
    // Unless somebody else wrote what is missing.
    a.forge(&(genuine + &line(&a.id(), "forged")));
    let before = a.state();
    assert_eq!(a.run(&["sync", "restore"]).status.code(), Some(1));
    assert_eq!(a.state(), before);
    a.ok(&["sync", "restore", "--yes"]);
    assert_eq!(a.events(&a.id()).len(), 3);
    // The copy is the one from here, and the log was edited since.
    a.ok(&["sync"]);
    let edited = a.log(&a.id()).unwrap().replacen("needs_you", "working", 1);
    fs::write(a.log_path(&a.id()), edited).unwrap();
    assert!(a.why().contains("was changed since this device sent it"));
    let before = a.state();
    assert_eq!(a.run(&["sync", "restore"]).status.code(), Some(1));
    assert_eq!(a.state(), before);
}

#[test]
fn a_log_that_no_device_would_take_is_not_kept() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    let (tip, id) = (world.tip(&a), a.id());
    let long = "x".repeat(1 << 20);
    let large: String = (0..33).map(|n| line(&id, &format!("{n}{long}"))).collect();
    fs::write(a.log_path(&id), large).unwrap();
    assert!(
        a.fails(&["sync", "keep", "--yes"])
            .contains("too large to send")
    );
    assert_eq!(world.tip(&a), tip);
    assert!(!a.home.join("copy-before-keep-1.jsonl").exists());
}

#[test]
fn keep_refuses_a_log_that_is_not_there_and_replaces_nothing_without_need() {
    let world = World::new();
    let a = world.device("a");
    assert!(a.fails(&["sync", "keep", "--yes"]).contains("not set up"));
    a.ask("one");
    // Not even a branch is needed for what a sync would do anyway.
    let remote = world.remote();
    a.ok(&["sync", "git", remote.to_str().unwrap()]);
    a.delete_branch();
    let said = a.ok(&["sync", "keep"]);
    assert!(
        said.contains("There is nothing to replace.") && said.contains("log was sent"),
        "{said}"
    );
    a.ask("two");
    let said = a.ok(&["sync", "keep"]);
    assert!(
        said.contains("There is nothing to replace.") && said.contains("log was sent"),
        "{said}"
    );
    assert!(!a.home.join("copy-before-keep-1.jsonl").exists());

    let (path, id) = (a.log_path(&a.id()), a.id());
    let whole = a.log(&id).unwrap();
    let tip = world.tip(&a);
    for text in ["", "nonsense\n", &line(OTHER, "1")] {
        fs::write(&path, text).unwrap();
        assert!(
            a.fails(&["sync", "keep", "--yes"])
                .contains("holds no events"),
            "{text}"
        );
    }
    fs::remove_file(&path).unwrap();
    assert!(
        a.fails(&["sync", "keep", "--yes"])
            .contains("holds no events")
    );
    fs::create_dir(&path).unwrap();
    assert!(
        a.fails(&["sync", "keep", "--yes"])
            .contains("cannot read the event log")
    );
    fs::remove_dir(&path).unwrap();
    fs::write(&path, whole.split_inclusive('\n').next().unwrap()).unwrap();
    for damaged in [None, Some("nonsense")] {
        match damaged {
            Some(text) => fs::write(a.home.join("device-id"), text).unwrap(),
            None => fs::remove_file(a.home.join("device-id")).unwrap(),
        }
        let before = files(&a.home);
        for command in ["keep", "restore"] {
            let errors = a.fails(&["sync", command, "--yes"]);
            assert!(errors.contains("the ID of this device is gone"), "{errors}");
        }
        assert_eq!(files(&a.home), before);
    }
    fs::write(a.home.join("device-id"), &id).unwrap();
    assert_eq!(world.tip(&a), tip);
    assert!(!a.home.join("copy-before-keep-1.jsonl").exists());

    // Nothing names another branch or device.
    for more in ["x", OTHER, "--device=x"] {
        assert_eq!(
            a.run(&["sync", "keep", "--yes", more]).status.code(),
            Some(2)
        );
    }
}

#[test]
fn a_copy_that_cannot_be_saved_is_not_replaced() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    let tip = world.tip(&a);
    // Its draft has no place.
    let draft = a.home.join("copy-before-keep.jsonl.new");
    fs::create_dir_all(draft.join("taken")).unwrap();
    assert_eq!(a.run(&["sync", "keep", "--yes"]).status.code(), Some(1));
    assert_eq!(world.tip(&a), tip);
    fs::remove_dir_all(&draft).unwrap();
    a.ok(&["sync", "keep", "--yes"]);
    assert_ne!(world.tip(&a), tip);
}

/// The lease names the copy that was shown, so another one never goes unseen.
#[cfg(unix)]
#[test]
fn a_copy_that_changes_right_before_it_is_replaced_stays() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let id = a.id();
    let newer = format!("{genuine}{}{}", line(&id, "x"), line(&id, "y"));
    a.forge(&newer);
    let new_tip = world.tip(&a);
    a.forge(&genuine.replacen("needs_you", "working", 1));
    let script = format!(
        "exec git --git-dir '{}' update-ref refs/heads/{} {new_tip}\n",
        world.remote().display(),
        a.branch()
    );
    // Not through the stand-in, which would take it for an overlap.
    let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("git"))
        .find(|git| git.is_file())
        .unwrap();
    let script = script.replacen("exec git", &format!("exec '{}'", real.display()), 1);
    fs::write(world.dir.path().join("before-push"), script).unwrap();
    let output = a.run(&["sync", "keep", "--yes"]);
    fs::remove_file(world.dir.path().join("before-push")).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.contains("last: 1 event with other content.\n"),
        "{said}"
    );
    assert!(
        said.contains("Now: ") && said.contains("last: 2 events only there.\n"),
        "{said}"
    );
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("nothing was replaced"), "{errors}");
    assert_eq!(world.tip(&a), new_tip);
    assert_eq!(a.log(&id).unwrap(), genuine);
    assert_eq!(a.difference(), json!(["lacks", false, 2, 0, 0, 0]));
}

/// Nothing is known about the copy, and a push that failed must not make it look like another one.
#[test]
fn a_keep_that_fails_accuses_nobody() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.ok(&["sync", "off"]);
    let edited = a.log(&a.id()).unwrap().replacen("needs_you", "working", 1);
    fs::write(a.log_path(&a.id()), edited).unwrap();
    let remote = world.remote();
    assert!(
        !a.run(&["sync", "git", remote.to_str().unwrap()])
            .status
            .success()
    );
    let expected = json!(["differs", null, 0, 1, 0, 0]);
    assert_eq!(a.difference(), expected);
    world.on_remote(&["config", "receive.denyNonFastForwards", "true"], b"");
    for _ in 0..2 {
        assert_eq!(a.run(&["sync", "keep", "--yes"]).status.code(), Some(1));
        assert_eq!(a.difference(), expected);
    }
}

/// As a host that protects the branch does.
#[test]
fn a_host_that_refuses_to_replace_a_branch_is_quoted_and_nothing_changes() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    world.on_remote(&["config", "receive.denyNonFastForwards", "true"], b"");
    let (tip, why) = (world.tip(&a), a.why());
    let output = a.run(&["sync", "keep", "--yes"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.contains("git push failed") && errors.contains("non-fast-forward"),
        "{errors}"
    );
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("copy-before-keep-1.jsonl")
    );
    assert_eq!(world.tip(&a), tip);
    assert_eq!(a.why(), why);
    world.on_remote(&["config", "receive.denyNonFastForwards", "false"], b"");
    a.ok(&["sync", "keep", "--yes"]);
    assert_eq!(parsed(&a.copy()), a.events(&a.id()));
}

#[cfg(unix)]
impl Device<'_> {
    /// Runs a command in a terminal until it asks, does something else and then types an answer. Returns the exit
    /// code, if no signal ended it, and what it wrote after that.
    fn answers(
        &self,
        args: &[&str],
        meanwhile: impl FnOnce(),
        keys: &[u8],
    ) -> (Option<i32>, String) {
        use std::os::unix::process::ExitStatusExt;

        let (mut child, tty, mut master, output) =
            terminal::spawn_asking(self.command(args), (40, 10));
        assert!(terminal::wait_for_question(&output, &tty), "no question");
        meanwhile();
        master.write_all(keys).unwrap();
        let status = terminal::wait(&mut child);
        // That is how the helper ends one that hangs.
        assert_ne!(
            status.signal(),
            Some(rustix::process::Signal::KILL.as_raw()),
            "it hangs"
        );
        drop(tty);
        let mut said = Vec::new();
        while let Ok(byte) = output.recv_timeout(Duration::from_millis(500)) {
            said.push(byte);
        }
        (status.code(), String::from_utf8(said).unwrap())
    }
}

#[cfg(unix)]
#[test]
fn a_person_is_asked_and_only_a_yes_changes_anything() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let forged = genuine.replacen("needs_you", "working", 1);
    for command in ["keep", "restore"] {
        a.forge(&forged);
        let before = a.state();
        for (keys, code) in [
            (&b"n\n"[..], Some(0)),
            (b"\n", Some(0)),
            (b"maybe\n", Some(0)),
            // The end of the input, and Ctrl-C.
            (b"\x04", Some(0)),
            (b"\x03", None),
        ] {
            let (ended, said) = a.answers(&["sync", command], || {}, keys);
            assert_eq!(ended, code, "{command} {keys:?}: {said}");
            assert_eq!(
                said.contains("Nothing was changed."),
                code.is_some(),
                "{said}"
            );
            assert_eq!(a.state(), before, "{command} {keys:?}");
        }
        // Meanwhile, agents go on working and nobody waits for the answer.
        let meanwhile = || {
            a.ask(command);
            assert_eq!(a.run(&["sync"]).status.code(), Some(1));
        };
        let (ended, said) = a.answers(&["sync", command], meanwhile, b"y\n");
        assert_eq!(ended, Some(0), "{said}");
        assert!(a.log(&a.id()).unwrap().contains(command));
        assert_eq!(
            a.log(&a.id()).unwrap().contains("working"),
            command == "restore"
        );
        assert_eq!(a.difference(), Value::Null);
        assert!(a.ok(&["sync"]).contains("log was unchanged"));
        fs::write(a.log_path(&a.id()), &genuine).unwrap();
        a.delete_branch();
        a.ok(&["sync"]);
    }
}

#[cfg(unix)]
#[test]
fn a_yes_counts_only_for_what_was_shown() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let forged = genuine.replacen("needs_you", "working", 1);
    let second = world.repository("second.git");
    for command in ["keep", "restore"] {
        let reset = || {
            fs::write(a.log_path(&a.id()), &genuine).unwrap();
            a.delete_branch();
            a.ok(&["sync"]);
            a.forge(&forged);
        };
        // The copy, the log here, whose log it is and where.
        let other = forged.clone() + &line(&a.id(), "more");
        reset();
        let (ended, said) = a.answers(&["sync", command], || a.forge(&other), b"y\n");
        assert_eq!(ended, Some(1), "{said}");
        assert!(
            said.contains("last: 1 event with other content, 1 only there."),
            "{said}"
        );
        assert!(said.contains("nothing was replaced"), "{said}");
        assert_eq!(a.copy(), other);
        assert_eq!(a.log(&a.id()).unwrap(), genuine);

        // The next two are sent as before, but no longer read here. The last one only adds a line,
        // but no agent writes one with the ID of an event that the copy has.
        let label = format!("\"device_label\":\"device-{}\",", &a.id()[..4]);
        let more = line(&a.id(), "more");
        let copy = format!("{forged}{more}");
        for edited in [
            genuine.replacen("one", "eins", 1),
            genuine.replacen(&label, "", 1),
            genuine.replacen(&label, &format!("{label}{label}"), 1),
            format!("{genuine}{more}"),
        ] {
            assert_ne!(edited, genuine);
            reset();
            a.forge(&copy);
            let edit = || fs::write(a.log_path(&a.id()), &edited).unwrap();
            let (ended, said) = a.answers(&["sync", command], edit, b"y\n");
            assert_eq!(ended, Some(1), "{said}");
            assert!(said.contains("nothing was replaced"), "{said}");
            assert_eq!(a.log(&a.id()).unwrap(), edited);
            assert_eq!(a.copy(), copy);
        }

        reset();
        let setup = fs::read(a.home.join("sync.json")).unwrap();
        let tip = world.tip(&a);
        let refspec = format!("{tip}:refs/heads/{}", a.branch());
        world.on_remote(
            &[
                "push",
                "--quiet",
                "--force",
                second.to_str().unwrap(),
                &refspec,
            ],
            b"",
        );
        let text = String::from_utf8(setup.clone())
            .unwrap()
            .replace("remote.git", "second.git");
        let switch = || fs::write(a.home.join("sync.json"), &text).unwrap();
        let (ended, said) = a.answers(&["sync", command], switch, b"y\n");
        assert_eq!(ended, Some(1), "{said}");
        let args = [
            "--git-dir",
            second.to_str().unwrap(),
            "rev-parse",
            &a.branch(),
        ];
        assert_eq!(world.git(&args, b""), tip);
        fs::write(a.home.join("sync.json"), &setup).unwrap();
        assert!(!a.home.join("copy-before-keep-1.jsonl").exists());
        assert!(!a.home.join("log-before-restore.jsonl").exists());
    }
}

/// An event that readers do not understand must not cost one that they do, on either side.
#[test]
fn a_restore_mends_what_can_no_longer_be_read_and_keeps_what_can() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.ask("two");
    a.set_up();
    let path = a.log_path(&a.id());
    let whole = a.log(&a.id()).unwrap();
    let bottles = a.bottles();
    // The name of the device is gone from the first line.
    let mut first: Value = serde_json::from_str(whole.lines().next().unwrap()).unwrap();
    first
        .as_object_mut()
        .unwrap()
        .remove("device_label")
        .unwrap();
    let rest = whole.split_once('\n').unwrap().1;
    fs::write(&path, format!("{first}\n{rest}")).unwrap();
    assert_ne!(a.bottles(), bottles);
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
    let said = a.ok(&["sync", "restore"]);
    assert!(said.contains("1 changed back"), "{said}");
    assert_eq!(a.bottles(), bottles);
    assert!(a.ok(&["sync", "restore"]).contains("lacks nothing"));

    // The copy has the first event only as a newer Buddy may have written it.
    let whole = a.log(&a.id()).unwrap();
    a.forge(&whole.replacen("\"v\":1", "\"v\":9", 1));
    a.ok(&["sync", "restore", "--yes"]);
    assert_eq!(a.events(&a.id()).len(), 3);
    assert_eq!(a.bottles().lines().count(), bottles.lines().count());
    assert!(a.bottles().contains("one"));
    assert!(a.ok(&["sync"]).contains("log was unchanged"));
}

/// Whoever can write to the repository can put anything there, and a default branch cannot be deleted.
#[test]
fn a_copy_that_cannot_be_read_can_be_replaced_too() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.set_up();
    let large = "x".repeat(33 << 20);
    let huge = "x".repeat(101 << 20);
    for (n, (name, content, reason)) in [
        ("other.txt", "x", "its branch has no events.jsonl"),
        ("events.jsonl", &*large, "it is too large"),
        ("events.jsonl", &*huge, "it is too large"),
    ]
    .into_iter()
    .enumerate()
    {
        world.plant(&a.branch(), name, content.as_bytes());
        let before = a.state();
        let errors = a.fails(&["sync"]);
        assert!(
            errors.contains(reason) && errors.contains("`buddy sync keep`"),
            "{errors}"
        );
        assert!(a.fails(&["sync", "restore", "--yes"]).contains(reason));
        // It asks like any other.
        let output = a.run(&["sync", "keep"]);
        assert_eq!(output.status.code(), Some(1));
        let said = String::from_utf8(output.stdout).unwrap();
        assert!(said.contains(&format!("cannot be read: {reason}. So nothing tells")));
        assert_eq!(
            said.contains("Nothing of it can be saved"),
            n != 1,
            "{said}"
        );
        assert_eq!(a.state(), before);
        let said = a.ok(&["sync", "keep", "--yes"]);
        assert_eq!(
            said.contains("Nothing of the copy from before was saved."),
            n != 1
        );
        assert_eq!(parsed(&a.copy()), a.events(&a.id()));
        a.ok(&["sync", "status"]);
        b.ok(&["sync"]);
        assert_eq!(b.events(&a.id()), a.events(&a.id()));
    }
    assert!(a.saved(1) == large);
    assert!(!a.home.join("copy-before-keep-2.jsonl").exists());
}

/// Nothing of it can be compared, so only the mark tells that it is another one.
#[cfg(unix)]
#[test]
fn a_copy_that_cannot_be_read_is_replaced_only_as_it_was_shown() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    world.plant(&a.branch(), "other.txt", b"x");
    let meanwhile = || world.plant(&a.branch(), "other.txt", b"y");
    let (ended, said) = a.answers(&["sync", "keep"], meanwhile, b"y\n");
    assert_eq!(ended, Some(1), "{said}");
    assert!(said.contains("nothing was replaced"), "{said}");
    let file = format!("{}:other.txt", a.branch());
    assert_eq!(world.on_remote(&["show", &file], b""), "y");
}

#[test]
fn a_copy_is_saved_to_the_letter() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    let whole = line(&a.id(), "forged");
    let cut = whole.trim_end();
    for copy in [cut, &whole] {
        a.forge(copy);
        a.ok(&["sync", "keep", "--yes"]);
    }
    assert_eq!((&*a.saved(1), &*a.saved(2)), (cut, &*whole));
}

/// Readers skip the first line of the copy, but a restore mends it, and then that is the one that counts.
#[test]
fn a_restore_asks_if_mending_the_copy_changes_an_event() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    let mut nameless = parsed(&genuine).remove(0);
    nameless
        .as_object_mut()
        .unwrap()
        .remove("device_label")
        .unwrap();
    nameless["project"] = json!("forged");
    a.forge(&format!("{nameless}\n{genuine}"));
    a.ok(&["sync", "off"]);
    let remote = world.remote();
    let output = a.run(&["sync", "git", remote.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(a.difference(), json!(["repeats", null, 0, 0, 0, 0]));
    let before = a.state();
    let output = a.run(&["sync", "restore"]);
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(
        said.contains("log here: 1 event with other content.\n"),
        "{said}"
    );
    assert_eq!(a.state(), before);
    a.ok(&["sync", "restore", "--yes"]);
    assert!(a.bottles().contains("forged"));
}

/// What a look finds is on record, whatever becomes of the command.
#[test]
fn what_the_question_shows_is_known_from_then_on() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    assert_eq!(a.difference(), Value::Null);
    assert_eq!(a.run(&["sync", "keep"]).status.code(), Some(1));
    assert_eq!(a.difference(), json!(["lacks", false, 1, 0, 0, 0]));
}

#[cfg(unix)]
#[test]
fn an_answer_counts_only_after_the_question() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    let genuine = a.log(&a.id()).unwrap();
    a.forge(&genuine.replacen("needs_you", "working", 1));
    let before = a.state();
    for command in ["keep", "restore"] {
        let fetches = git.fetches();
        git.hold();
        let command = a.command(&["sync", command]);
        let (mut child, tty, mut master) = terminal::spawn(command, true);
        let output = terminal::read_in_background(master.try_clone().unwrap());
        wait_until("the fetch", || git.fetches() > fetches);
        master.write_all(b"y\ny\ny").unwrap();
        // The terminal repeats what it has got.
        assert!(terminal::wait_for(&output, b"y\r\ny\r\ny"));
        git.let_go();
        assert!(terminal::wait_for_question(&output, &tty));
        thread::sleep(Duration::from_millis(300));
        assert!(child.try_wait().unwrap().is_none(), "it took an old answer");
        master.write_all(b"n\n").unwrap();
        assert_eq!(terminal::wait(&mut child).code(), Some(0));
        assert_eq!(a.state(), before);
    }
}

#[cfg(unix)]
#[test]
fn half_a_terminal_is_none() {
    let world = World::new();
    let a = world.device("a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    let before = a.state();
    for is_input in [false, true] {
        let (tty, mut master) = terminal::open((80, 20));
        let mut command = a.command(&["sync", "keep"]);
        command.stderr(Stdio::piped());
        if is_input {
            command.stdin(tty).stdout(Stdio::piped());
        } else {
            command.stdin(Stdio::piped()).stdout(tty);
        }
        let mut child = spawn(&mut command);
        if is_input {
            master.write_all(b"y\n").unwrap();
        } else {
            child.stdin.take().unwrap().write_all(b"y\n").unwrap();
        }
        assert_eq!(terminal::wait(&mut child).code(), Some(1), "{is_input}");
        let mut errors = String::new();
        std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut errors).unwrap();
        assert!(errors.contains(NO_TERMINAL), "{errors}");
        assert_eq!(a.state(), before);
    }
}

/// Only while it asks does a signal end Buddy at once. After that, it says what became of the log.
#[cfg(unix)]
#[test]
fn a_signal_during_the_push_after_a_yes_is_answered() {
    use rustix::process::{Pid, Signal, kill_process};

    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    a.forge(&line(&a.id(), "forged"));
    let tip = world.tip(&a);
    let pushing = git.dir.join("pushing");
    let script = format!("echo x > '{}'; exec /bin/sleep 20\n", pushing.display());
    fs::write(git.dir.join("before-push"), script).unwrap();
    let command = a.command(&["sync", "keep"]);
    let (mut child, tty, mut master, output) = terminal::spawn_asking(command, (200, 20));
    assert!(terminal::wait_for_question(&output, &tty));
    master.write_all(b"y\n").unwrap();
    wait_until("the push", || pushing.exists());
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    assert_eq!(terminal::wait(&mut child).code(), Some(1));
    let wanted = b"stopped by a signal. The next `buddy sync` tells";
    assert!(terminal::wait_for(&output, wanted));
    assert_eq!(world.tip(&a), tip);
    assert_eq!(a.difference()[0], "unknown");
    fs::remove_file(git.dir.join("before-push")).unwrap();
    let _ = fs::remove_dir(git.dir.join("busy"));
    assert!(a.why().starts_with(NOT_OURS));
}

/// Nobody can compare such a copy, so its replacement must be on record in another way than one of a copy that
/// differs. Else the log here seems to be all there is, and another Buddy could hatch.
#[cfg(unix)]
#[test]
fn a_keep_of_an_unreadable_copy_that_may_have_arrived_is_not_forgotten() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    world.plant(&a.branch(), "other.txt", b"x");
    let remote = world.remote();
    let away = world.dir.path().join("away.git");
    let script = format!("mv '{}' '{}'\n", remote.display(), away.display());
    fs::write(git.dir.join("before-push"), script).unwrap();
    assert_eq!(a.difference(), Value::Null);
    let output = a.run(&["sync", "keep", "--yes"]);
    fs::remove_file(git.dir.join("before-push")).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(errors.contains("The next `buddy sync` tells"), "{errors}");
    let unknown = json!(["unknown", null, 0, 0, 0, 0]);
    assert_eq!(a.difference(), unknown);
    assert_eq!(a.run(&["hatch", "Momo"]).status.code(), Some(1));
    // As long as nothing can be compared, that stays.
    a.fails(&["sync"]);
    assert_eq!(a.difference(), unknown);
    fs::rename(&away, &remote).unwrap();
    assert!(a.fails(&["sync"]).contains("cannot be read"));
    assert_eq!(a.difference(), unknown);
    a.ok(&["sync", "keep", "--yes"]);
    assert_eq!(a.difference(), Value::Null);
    a.ok(&["hatch", "Momo"]);
}

/// What another device did about a forged event is its own, and `keep` cannot take that back.
#[test]
fn who_opened_a_forged_bottle_keeps_that_event_and_nothing_else() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    a.ask("one");
    a.set_up();
    b.set_up();
    let xp = b.ok(&["level", "--json"]);
    let genuine = a.log(&a.id()).unwrap();
    let mut forged = parsed(&genuine).remove(0);
    forged["id"] = json!("00000000-0000-4000-8000-0000000000ff");
    forged["session"] = json!("forged session");
    forged["project"] = json!("forged project");
    // Else the genuine one is the first to open.
    forged["at"] = json!(forged["at"].as_u64().unwrap() - 60_000);
    a.forge(&format!("{genuine}{forged}\n"));
    b.ok(&["sync"]);
    assert!(b.bottles().contains("forged project"));
    assert!(b.ok(&["open"]).contains("forged"));
    let id = b.id();
    a.ok(&["sync", "keep", "--yes"]);
    for device in [&b, &a, &b] {
        device.ok(&["sync"]);
    }
    for device in [&a, &b] {
        assert!(!device.bottles().contains("forged"));
        assert!(device.bottles().contains("one"));
        let log = device.log(&id).unwrap();
        assert!(log.contains("forged session") && log.contains("forged project"));
        assert_eq!(device.ok(&["level", "--json"]), xp);
    }
}

/// Whoever can change files here can act for another device. That one still loses nothing of its own.
#[test]
fn a_device_whose_log_another_one_replaced_sends_it_again() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    b.ask("one");
    b.set_up();
    a.ask("here");
    a.set_up();
    fs::write(a.home.join("device-id"), b.id()).unwrap();
    b.ask("two");
    b.ok(&["sync"]);
    let whole = b.events(&b.id());
    assert!(a.why().contains(LACKS));
    a.ok(&["sync", "keep", "--yes"]);
    assert_eq!(parsed(&b.copy()).len(), 1);
    b.ok(&["sync"]);
    assert_eq!(b.events(&b.id()), whole);
    assert_eq!(parsed(&b.copy()), whole);
}

/// What is about to be replaced is on record before the push begins.
#[cfg(unix)]
#[test]
fn a_keep_that_is_killed_during_the_push_leaves_a_record() {
    use rustix::process::{Pid, Signal, kill_process};

    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    world.plant(&a.branch(), "other.txt", b"x");
    let [pushing, go] = ["pushing", "go"].map(|name| git.dir.join(name));
    let script = format!(
        "echo x > '{}'; while [ ! -e '{}' ]; do /bin/sleep 0.02; done\n",
        pushing.display(),
        go.display()
    );
    fs::write(git.dir.join("before-push"), script).unwrap();
    let mut child = spawn(&mut a.command(&["sync", "keep", "--yes"]));
    wait_until("the push", || pushing.exists());
    kill_process(Pid::from_child(&child), Signal::KILL).unwrap();
    child.wait().unwrap();
    assert_eq!(a.difference()[0], "unknown");
    // Git goes on, and the log arrives after all.
    fs::write(&go, "").unwrap();
    wait_until("the end of git", || !git.dir.join("busy").exists());
    a.ok(&["sync"]);
    assert_eq!(a.difference(), Value::Null);
    assert_eq!(parsed(&a.copy()), a.events(&a.id()));
}

/// Hosts make the first branch of an empty repository the default one. A repository on a disk does not, its `HEAD`
/// names a branch from the start. So a hook does it here.
#[cfg(unix)]
#[test]
fn the_first_branch_in_an_empty_repository_belongs_to_no_device() {
    let world = World::new();
    let (a, b) = (world.device("a"), world.device("b"));
    world.on_remote(&["symbolic-ref", "HEAD", "refs/heads/none"], b"");
    script(
        &world.remote().join("hooks/post-receive"),
        "git rev-parse --quiet --verify HEAD && exit\nread -r old new ref\ngit symbolic-ref HEAD \"$ref\"",
    );
    // Without anything to send, nothing gets there.
    b.set_up();
    assert!(world.branches().is_empty());
    a.ask("web");
    a.set_up();
    assert_eq!(world.branches(), [a.branch(), "main".into()]);
    let head = world.on_remote(&["symbolic-ref", "HEAD"], b"");
    assert_eq!(head, "refs/heads/main");

    // It says what the repository is, and nothing about anybody.
    let names = world.on_remote(&["ls-tree", "-r", "--name-only", "main"], b"");
    assert_eq!(names, "README.md");
    let text = world.on_remote(&["show", "main:README.md"], b"");
    assert!(text.contains("written by [Buddy]") && text.contains("`device/<ID>`"));
    // Not the bare beginning of the ID: four hex digits such as "defa" stand in ordinary words of the text.
    assert!(!text.contains(&a.id()) && !text.contains(&format!("device-{}", &a.id()[..4])));
    let format = "--format=%an <%ae> %at %cn <%ce> %ct [%P] %B";
    let who = "Buddy <buddy@localhost> 946684800";
    let commit = world.on_remote(&["log", format, "main"], b"");
    assert_eq!(commit, format!("{who} {who} [] Default branch"));
    // Every device is meant to send this very commit. A new text gives another ID. That harms no repository that has
    // the old one: Buddy sends no second one there, and if two versions send first at the same time, the later push is
    // refused and its log is sent all the same.
    let id = world.on_remote(&["rev-parse", "main"], b"");
    assert_eq!(id, "cef3697fc50a2d0a04f223f7f2cb2418e02d7039");

    // It is no device, whatever somebody puts there, and nothing puts it back.
    let good = line(OTHER, "1");
    world.plant("main", "events.jsonl", good.as_bytes());
    let main = || world.on_remote(&["rev-parse", "main"], b"");
    let planted = main();
    let said = b.ok(&["sync"]);
    assert!(said.starts_with("Received the log of 1 other device, 1 changed."));
    for command in ["keep", "restore"] {
        a.forge(&line(&a.id(), "forged"));
        a.ok(&["sync", command, "--yes"]);
        let has_forged = a.log(&a.id()).unwrap().contains("forged");
        assert_eq!(has_forged, command == "restore");
        assert_eq!(parsed(&a.copy()), a.events(&a.id()));
    }
    b.ok(&["sync"]);
    let logs = [format!("{}.jsonl", a.id())];
    assert_eq!(files(&b.home.join("events")), logs);
    assert!(!b.rewritten().is_empty());
    assert!(b.rewritten().iter().all(|found| found["device"] == a.id()));
    assert_eq!(main(), planted);

    // The branch of a device can go, and comes back.
    let (remote, branch) = (world.remote(), a.branch());
    world.git(
        &[
            "-C",
            remote.to_str().unwrap(),
            "push",
            "--quiet",
            ".",
            "--delete",
            &branch,
        ],
        b"",
    );
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(main(), planted);
}

#[test]
fn a_repository_that_has_a_branch_gets_no_other_one() {
    for name in ["trunk", "device/no-device", &format!("device/{OTHER}")] {
        let world = World::new();
        let a = world.device("a");
        a.ask("web");
        world.plant(name, "events.jsonl", line(OTHER, "1").as_bytes());
        a.set_up();
        let mut wanted = [a.branch(), name.into()];
        wanted.sort();
        assert_eq!(world.branches(), wanted);
    }
    // A tag is none.
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    world.plant("trunk", "file", b"x");
    world.on_remote(&["update-ref", "refs/tags/v1", "refs/heads/trunk"], b"");
    world.on_remote(&["update-ref", "-d", "refs/heads/trunk"], b"");
    a.set_up();
    assert_eq!(world.branches(), [a.branch(), "main".into(), "v1".into()]);
}

#[cfg(unix)]
#[test]
fn a_branch_that_appears_right_before_the_push_stays_and_stops_nothing() {
    // What somebody put there, and what another device sends.
    for is_device in [false, true] {
        let world = World::new();
        let git = Git::new(&world);
        let (a, b) = (git.device(&world, "a"), world.device("b"));
        a.ask("web");
        b.ask("api");
        let remote = world.remote();
        world.plant("main", "file", b"x");
        let planted = world.on_remote(&["rev-parse", "main"], b"");
        world.on_remote(&["update-ref", "-d", "refs/heads/main"], b"");
        let meanwhile = match is_device {
            true => format!(
                "BUDDY_HOME='{}' '{}' sync git '{}'",
                b.home.display(),
                env!("CARGO_BIN_EXE_buddy"),
                remote.display()
            ),
            false => format!(
                "git --git-dir '{}' update-ref refs/heads/main {planted}",
                remote.display()
            ),
        };
        let script = world.dir.path().join("before-push");
        let text = format!(
            "/bin/rm '{}'\nexport PATH=\"${{PATH#*:}}\"\n{meanwhile} >&2\n",
            script.display()
        );
        fs::write(&script, text).unwrap();
        assert!(a.set_up().contains("log was sent"));
        assert!(!script.exists());
        // One push for the branch, and one for the log.
        assert_eq!(git.rounds(), [1, 1, 2]);
        let main = world.on_remote(&["rev-parse", "main"], b"");
        assert_eq!(main == planted, !is_device);
        let mut wanted = vec![a.branch(), "main".into()];
        if is_device {
            wanted.push(b.branch());
        }
        wanted.sort();
        assert_eq!(world.branches(), wanted);
        a.ok(&["sync", "status"]);
    }
}

#[test]
fn two_devices_can_send_first_at_the_same_time() {
    for _ in 0..5 {
        let world = World::new();
        let devices = [world.device("a"), world.device("b")];
        for device in &devices {
            device.ask("web");
        }
        thread::scope(|scope| {
            for device in &devices {
                scope.spawn(|| assert!(device.set_up().contains("log was sent")));
            }
        });
        let mut wanted = vec![devices[0].branch(), devices[1].branch(), "main".into()];
        wanted.sort();
        assert_eq!(world.branches(), wanted);
    }
}

#[cfg(unix)]
#[test]
fn a_host_that_refuses_the_default_branch_still_gets_the_log() {
    let world = World::new();
    let a = world.device("a");
    a.ask("web");
    let hook = world.remote().join("hooks/update");
    script(&hook, "echo 'not here' >&2\nexit 1");
    let remote = world.remote();
    // If it takes nothing at all, the error is that of the log.
    let errors = a.fails(&["sync", "git", remote.to_str().unwrap()]);
    assert!(errors.contains(&a.branch()), "{errors}");
    script(
        &hook,
        "case \"$1\" in refs/heads/device/*) ;; *) exit 1;; esac",
    );
    assert!(a.ok(&["sync"]).contains("log was sent"));
    assert_eq!(world.branches(), [a.branch()]);
    a.ok(&["sync", "status"]);
}

#[cfg(unix)]
#[test]
fn only_the_first_send_to_an_empty_repository_costs_more() {
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("one");
    a.set_up();
    assert_eq!(git.rounds(), [1, 1, 2]);
    a.ok(&["sync"]);
    assert_eq!(git.rounds(), [2, 1, 2]);
    a.ask("two");
    a.ok(&["sync"]);
    assert_eq!(git.rounds(), [3, 1, 3]);

    // The first send of a later device sees the branch of another one.
    let world = World::new();
    let git = Git::new(&world);
    let (a, b) = (world.device("a"), git.device(&world, "b"));
    a.ask("one");
    a.set_up();
    b.ask("two");
    b.set_up();
    assert_eq!(git.rounds(), [1, 0, 1]);
}

#[cfg(unix)]
#[test]
fn a_signal_before_the_log_is_on_its_way_leaves_nothing_to_explain() {
    use rustix::process::{Pid, Signal, kill_process};
    let world = World::new();
    let git = Git::new(&world);
    let a = git.device(&world, "a");
    a.ask("web");
    let (script, pushing) = (git.dir.join("before-push"), git.dir.join("pushing"));
    let text = format!("echo x > '{}'; exec /bin/sleep 20\n", pushing.display());
    fs::write(&script, text).unwrap();
    let remote = world.remote();
    let child = spawn(&mut a.command(&["sync", "git", remote.to_str().unwrap()]));
    wait_until("the push", || pushing.exists());
    kill_process(Pid::from_child(&child), Signal::INT).unwrap();
    let errors = failure(child.wait_with_output().unwrap());
    assert!(errors.contains("stopped by a signal"), "{errors}");
    assert!(world.branches().is_empty());
    assert_eq!(a.record()["sending"], Value::Null);
    fs::remove_file(&script).unwrap();
    let _ = fs::remove_dir(git.dir.join("busy"));
    a.ok(&["sync"]);
    assert_eq!(world.branches(), [a.branch(), "main".into()]);
}

/// Whoever can write to the repository can put anything into a line, and a newer Buddy adds fields.
#[test]
fn an_event_with_large_or_unknown_fields_is_an_event_like_any_other() {
    let list = format!("[{}0]", "0,".repeat(50_000));
    let text = format!("\"{}\"", "a".repeat(100_000));
    let many: String = (0..10_000).map(|n| format!("\"{n}\":{n},")).collect();
    // Each with a change deep inside. Only the fields themselves are changed, never another part of a log.
    let large = [
        (format!("\"x\":{list},"), "0,", "7,"),
        (format!("\"name\":{list},"), "0,", "7,"),
        (format!("\"x\":{text},"), "aaaa", "aaab"),
        (many, ":0,", ":7,"),
        // Of ordinary size, and with numbers that no other type holds.
        (
            r#""later":{"b":1.50,"a":[1e2,123456789012345678901234567890],"b":null},"#.into(),
            "1.50",
            "1.5",
        ),
    ];
    // The fields of a line, each value as it was written.
    let raw = |line: &str| -> BTreeMap<String, String> {
        let fields: BTreeMap<String, Box<RawValue>> = serde_json::from_str(line).unwrap();
        let fields = fields.into_iter();
        fields
            .map(|(name, value)| (name, value.get().into()))
            .collect()
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let now = format!("\"at\":{}", now.as_millis());
    for (n, (more, before, after)) in large.iter().enumerate() {
        let world = World::new();
        let (a, b) = (world.device("a"), world.device("b"));
        a.ask("one");
        let own = a.log(&a.id()).unwrap();
        // It waits as well, so it shows whether a reader counts it.
        let event = |more: &str| {
            let line = line(&a.id(), "large").replacen("\"at\":1", &now, 1);
            line.replacen('{', &format!("{{{more}"), 1)
        };
        let large = event(more);
        let log = format!("{own}{large}");
        fs::write(a.log_path(&a.id()), &log).unwrap();
        let status: Value = serde_json::from_str(&a.ok(&["status", "--json"])).unwrap();
        assert_eq!(status["gaps"], Value::Null, "{n}");
        assert_eq!(a.ok(&["line"]), "2 waiting\n", "{n}");
        assert!(a.set_up().contains("log was sent"), "{n}");
        // Every value left as it was written.
        let copy = world.on_remote(&["show", &format!("{}:events.jsonl", a.branch())], b"");
        let (mut wanted, mut sent) = (raw(&large), raw(copy.lines().nth(1).unwrap()));
        assert_ne!(wanted.remove("device_label"), sent.remove("device_label"));
        assert!(wanted.len() > 8 && wanted == sent, "{n}");
        assert_eq!(parsed(&copy).len(), 2);
        assert!(
            b.set_up()
                .starts_with("Received the log of 1 other device, 1 changed.")
        );
        assert_eq!(b.log(&a.id()).unwrap().trim_end(), copy);
        assert_eq!(b.ok(&["line"]), "2 waiting\n", "{n}");
        assert!(a.ok(&["sync"]).contains("log was unchanged"), "{n}");

        // It is lost, and comes back as it was.
        fs::write(a.log_path(&a.id()), &own).unwrap();
        a.held_back();
        a.ok(&["sync", "restore"]);
        assert_eq!(a.log(&a.id()).unwrap().trim_end(), copy, "{n}");
        b.ok(&["sync"]);
        assert!(b.rewritten().is_empty(), "{n}");

        // It says something else, deep inside, and the owner keeps that.
        let other = more.replacen(before, after, 1);
        assert_ne!(other, *more);
        let changed = format!("{own}{}", event(&other));
        fs::write(a.log_path(&a.id()), &changed).unwrap();
        assert_eq!(a.run(&["sync"]).status.code(), Some(1), "{n}");
        a.ok(&["sync", "keep", "--yes"]);
        b.ok(&["sync"]);
        assert_eq!(b.rewritten()[0]["changed"], 1, "{n}");
        assert_eq!(b.ok(&["line"]), "2 waiting\n", "{n}");
    }
}

/// A stand-in for `gh` that answers as version 2.89 does. It knows one account, `you`, whose only repository is the
/// remote of the world.
#[cfg(unix)]
struct Hub<'a> {
    world: &'a World,
    dir: PathBuf,
}

#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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

#[cfg(unix)]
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
