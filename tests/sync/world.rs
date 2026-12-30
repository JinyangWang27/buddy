//! A repository and devices for the tests, and the commands that they run.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

#[cfg(unix)]
use crate::executable::write_script;
#[cfg(unix)]
use crate::terminal;

pub const OTHER: &str = "00000000-0000-4000-8000-00000000000b";

/// How long anything that happens in the background may take.
pub const LIMIT: Duration = Duration::from_secs(20);

/// Every process starts here, one at a time. Otherwise one could inherit the pipe of another that is
/// just being made, and a background process would keep it open.
pub fn spawn(command: &mut Command) -> Child {
    static SPAWNING: Mutex<()> = Mutex::new(());
    let _alone = SPAWNING.lock().unwrap_or_else(PoisonError::into_inner);
    command.spawn().unwrap()
}

pub fn output(command: &mut Command) -> Output {
    spawn(command).wait_with_output().unwrap()
}

pub fn wait_until(what: &str, mut holds: impl FnMut() -> bool) {
    let start = Instant::now();
    while !holds() {
        assert!(start.elapsed() < LIMIT, "waited in vain: {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

/// A place with an empty bare repository and room for devices.
pub struct World {
    pub dir: TempDir,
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
pub fn is_syncing(home: &Path) -> bool {
    fs::File::open(home.join("sync-background.lock")).is_ok_and(|lock| lock.try_lock().is_err())
}

impl World {
    pub fn new() -> Self {
        let world = Self {
            dir: tempdir().unwrap(),
        };
        fs::create_dir(world.dir.path().join("person")).unwrap();
        world.repository("remote.git");
        world
    }

    pub fn repository(&self, name: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        self.git(&["init", "--quiet", "--bare", path.to_str().unwrap()], b"");
        path
    }

    pub fn remote(&self) -> PathBuf {
        self.dir.path().join("remote.git")
    }

    /// Nothing of the person who runs the tests gets in, neither their settings nor their logins.
    pub fn isolated(&self, program: &str) -> Command {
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

    pub fn git(&self, args: &[&str], input: &[u8]) -> String {
        let mut command = self.isolated("git");
        let mut child = spawn(command.args(args).stdin(Stdio::piped()));
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {errors}");
        String::from_utf8(output.stdout).unwrap().trim_end().into()
    }

    /// Git in the remote.
    pub fn on_remote(&self, args: &[&str], input: &[u8]) -> String {
        let remote = self.remote();
        self.git(
            &[&["--git-dir", remote.to_str().unwrap()], args].concat(),
            input,
        )
    }

    /// Someone puts a log into the remote without Buddy.
    pub fn plant(&self, branch: &str, file: &str, log: &[u8]) {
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

    pub fn branches(&self) -> Vec<String> {
        let format = "--format=%(refname:short)";
        let refs = self.on_remote(&["for-each-ref", format], b"");
        refs.lines().map(Into::into).collect()
    }

    pub fn device(&self, name: &str) -> Device<'_> {
        Device {
            world: self,
            home: self.dir.path().join(name),
            path: std::env::var_os("PATH").unwrap(),
        }
    }
}

pub struct Device<'a> {
    pub world: &'a World,
    pub home: PathBuf,
    /// Where its programs are found.
    pub path: OsString,
}

impl Device<'_> {
    pub fn command(&self, args: &[&str]) -> Command {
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

    pub fn run(&self, args: &[&str]) -> Output {
        output(&mut self.command(args))
    }

    /// Runs a command that must succeed without a complaint. Returns what it printed.
    pub fn ok(&self, args: &[&str]) -> String {
        let output = self.run(args);
        let errors = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{args:?}: {errors}");
        assert_eq!(errors, "", "{args:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// Runs a command that must fail. Returns the one line it complained with.
    pub fn fails(&self, args: &[&str]) -> String {
        failure(self.run(args))
    }

    pub fn set_up(&self) -> String {
        let remote = self.world.remote();
        self.ok(&["sync", "git", remote.to_str().unwrap()])
    }

    /// Records an event as if sync were not set up, so that nothing happens by itself.
    pub fn ask(&self, session: &str) {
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
    pub fn hook(&self, session: &str) {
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
    pub fn bottles(&self) -> String {
        self.ok(&["watch"])
    }

    pub fn id(&self) -> String {
        fs::read_to_string(self.home.join("device-id")).unwrap()
    }

    pub fn log_path(&self, device: &str) -> PathBuf {
        self.home.join(format!("events/{device}.jsonl"))
    }

    pub fn log(&self, device: &str) -> Option<String> {
        fs::read_to_string(self.log_path(device)).ok()
    }

    /// The lines of a log that must exist. A copy may order their fields differently.
    pub fn events(&self, device: &str) -> Vec<Value> {
        parsed(&self.log(device).unwrap())
    }

    pub fn branch(&self) -> String {
        format!("device/{}", self.id())
    }
}

pub fn failure(output: Output) -> String {
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(output.stdout.is_empty());
    assert!(errors.starts_with("buddy sync: "), "{errors}");
    assert_eq!(errors.lines().count(), 1, "{errors}");
    errors
}

pub fn line(device: &str, id: &str) -> String {
    let event = json!({
        "v": 1, "id": id, "device": device, "device_label": "desk", "at": 1, "host": "claude",
        "session": "s", "project": "web", "kind": "needs_you",
    });
    format!("{event}\n")
}

pub fn parsed(log: &str) -> Vec<Value> {
    log.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

pub fn files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The same without the panes. The hook finds the console on Windows, and the app on macOS, that this test was started
/// in, if there is one.
pub fn files_but_panes(dir: &Path) -> Vec<String> {
    let mut names = files(dir);
    names.retain(|name| name != "panes.json");
    names
}

impl Device<'_> {
    /// Adds the turns that make level 10 to the log of this device, with a day for every 90.
    pub fn grow(&self) {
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

/// What `buddy status` says about the only log it cannot read.
pub fn gap(device: &Device) -> String {
    let output = device.run(&["status"]);
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    let gap = errors.strip_prefix("buddy status: incomplete, ").unwrap();
    assert_eq!(gap.lines().count(), 1, "{gap}");
    gap.trim_end().into()
}

pub const THIRD: &str = "00000000-0000-4000-8000-00000000000c";

/// A device that has something to send, while the remote has news in the logs of two others.
pub fn with_news(world: &World) -> Device<'_> {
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
pub fn script(path: &Path, text: &str) {
    write_script(path, &format!("#!/bin/sh\n{text}\n"));
}

/// Git as the devices in these tests find it. It notes each fetch, holds it while the file `hold`
/// exists, and notes when two commands run at once.
#[cfg(unix)]
pub struct Git {
    pub dir: PathBuf,
}

#[cfg(unix)]
impl Git {
    pub fn new(world: &World) -> Self {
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
    pub fn device<'a>(&self, world: &'a World, name: &str) -> Device<'a> {
        let mut device = world.device(name);
        let old = device.path.clone();
        let paths = [self.dir.join("bin")]
            .into_iter()
            .chain(std::env::split_paths(&old));
        device.path = std::env::join_paths(paths).unwrap();
        device
    }

    pub fn hold(&self) {
        fs::write(self.dir.join("hold"), "").unwrap();
    }

    pub fn let_go(&self) {
        fs::remove_file(self.dir.join("hold")).unwrap();
    }

    pub fn fetches(&self) -> usize {
        self.count("fetches")
    }

    pub fn count(&self, what: &str) -> usize {
        fs::read(self.dir.join(what)).map_or(0, |text| text.len() / 2)
    }

    /// How often it talked to the remote: fetches, looks for a branch, and pushes.
    pub fn rounds(&self) -> [usize; 3] {
        ["fetches", "looks", "pushes"].map(|what| self.count(what))
    }

    pub fn overlapped(&self) -> bool {
        self.dir.join("overlaps").exists()
    }
}

impl World {
    /// Whether the remote holds an event of this session, or one that opened a bottle.
    pub fn holds(&self, device: &Device, text: &str) -> bool {
        self.branches().contains(&device.branch())
            && self
                .on_remote(&["show", &format!("{}:events.jsonl", device.branch())], b"")
                .contains(text)
    }
}

impl Device<'_> {
    /// Waits until everything that was asked for is done.
    pub fn settle(&self) {
        wait_until("a quiet background", || {
            !self.home.join("sync.wanted").exists() && !is_syncing(&self.home)
        });
    }

    pub fn record(&self) -> Value {
        let text = fs::read(self.home.join("sync-status.json")).unwrap();
        serde_json::from_slice(&text).unwrap()
    }

    /// Makes it look as if this many attempts had failed, the last one now.
    /// The file is replaced as a whole. A process that finds it empty would start over and wait for long.
    #[cfg(unix)]
    pub fn pretend_failures(&self, count: u64) {
        let mut record = self.record();
        record["failures"] = json!(count);
        let draft = self.home.join("pretended");
        fs::write(&draft, record.to_string()).unwrap();
        fs::rename(&draft, self.home.join("sync-status.json")).unwrap();
    }

    /// Makes the last attempt look this much older. This stands in for the time that passes, so that
    /// Buddy needs no setting for its intervals.
    #[cfg(unix)]
    pub fn age(&self, seconds: u64) {
        let mut record = self.record();
        record["attempt"] = json!(record["attempt"].as_u64().unwrap() - seconds * 1000);
        let draft = self.home.join("aged");
        fs::write(&draft, record.to_string()).unwrap();
        fs::rename(&draft, self.home.join("sync-status.json")).unwrap();
    }
}

impl World {
    /// What the remote holds of a device. The ID of the commit stands for every byte of it.
    pub fn tip(&self, device: &Device) -> String {
        self.on_remote(&["rev-parse", &device.branch()], b"")
    }
}

impl Device<'_> {
    /// Syncs while the remote holds something that this device's log lacks. Returns what arrived.
    pub fn held_back(&self) -> String {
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

    pub fn sessions(&self) -> Vec<Value> {
        let events = self.events(&self.id()).into_iter();
        events.map(|mut event| event["session"].take()).collect()
    }
}

/// Every file and folder in a data directory with its permissions, but without what git creates.
#[cfg(unix)]
pub fn modes(home: &Path) -> Vec<(PathBuf, bool, u32)> {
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

impl Device<'_> {
    /// The rewritten logs in `buddy status --json`. Neither they nor their text may change the exit code.
    pub fn rewritten(&self) -> Vec<Value> {
        let status: Value = serde_json::from_str(&self.ok(&["status", "--json"])).unwrap();
        let findings = status.get("rewritten_logs").map(|list| list.as_array());
        findings.map_or(Vec::new(), |list| list.unwrap().clone())
    }

    /// Replaces this device's log without Buddy, and makes the repository take it. The user can do that by
    /// deleting the branch, and an old version of Buddy replaced it without a look.
    pub fn rewrite(&self, log: &str) {
        fs::write(self.log_path(&self.id()), log).unwrap();
        let branch = format!("refs/heads/{}", self.branch());
        self.world.on_remote(&["update-ref", "-d", &branch], b"");
        assert!(self.ok(&["sync"]).contains("log was sent"));
    }
}

/// What Buddy says if the repository's copy is not what this device sent.
pub const NOT_OURS: &str =
    "the repository's copy of this device's log is not the one that was sent from here last: ";
pub const LACKS: &str = "of this device that its log here lacks. Take";

impl Device<'_> {
    /// Why this device's log is held back, as `buddy sync` says it. All other commands must agree.
    pub fn why(&self) -> String {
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
    pub fn difference(&self) -> Value {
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

    pub fn forge(&self, log: &str) {
        self.world
            .plant(&self.branch(), "events.jsonl", log.as_bytes());
    }

    /// Runs `buddy sync git` with the same address where the log is held back after that.
    pub fn set_up_again(&self) {
        let remote = self.world.remote();
        let output = self.run(&["sync", "git", remote.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1));
    }

    pub fn delete_branch(&self) {
        let branch = format!("refs/heads/{}", self.branch());
        self.world.on_remote(&["update-ref", "-d", &branch], b"");
    }
}

impl Device<'_> {
    /// Everything that `keep` and `restore` may change, on both sides.
    pub fn state(&self) -> (Option<String>, String, Vec<String>) {
        let mut names = files(&self.home);
        names.retain(|name| !name.starts_with("sync"));
        (self.log(&self.id()), self.world.tip(self), names)
    }

    /// What the repository holds of this device, to the letter.
    pub fn copy(&self) -> String {
        let file = format!("{}:events.jsonl", self.branch());
        self.world.on_remote(&["show", &file], b"") + "\n"
    }

    pub fn saved(&self, number: u32) -> String {
        fs::read_to_string(self.home.join(format!("copy-before-keep-{number}.jsonl"))).unwrap()
    }
}

#[cfg(unix)]
impl Device<'_> {
    /// Runs a command in a terminal until it asks, does something else and then types an answer. Returns the exit
    /// code, if no signal ended it, and what it wrote after that.
    pub fn answers(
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
