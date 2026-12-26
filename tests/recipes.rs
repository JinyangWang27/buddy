//! Runs the real binary to check what `buddy learn` asks, what `buddy run` starts, and all that it refuses. The
//! repositories are made up, and the programs are small scripts that write recorded output of `cargo test`.
#![cfg(unix)]

mod executable;
mod terminal;

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::io::ioctl_fionread;
use rustix::process::{Pid, Signal, kill_process, kill_process_group, test_kill_process};
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use executable::write_script;
use terminal::LIMIT;

const BUDDY: &str = env!("CARGO_BIN_EXE_buddy");
/// Writes what is in `says` beside it, notes that it ran and how, and ends with the code in `code`.
const TOOL: &str = r#"#!/bin/sh
echo "$PWD|$MARK|$(/bin/cat)|$#|$*" >> "$RAN"
here=$(/usr/bin/dirname "$0")
/bin/cat "$here/says"
exit "$(/bin/cat "$here/code")"
"#;

struct World {
    /// Removes the folders at the end.
    _dir: TempDir,
    data: PathBuf,
    path: PathBuf,
}

/// What `cargo test` wrote, or the answer to it.
fn recorded(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cargo_test");
    fs::read_to_string(path.join(name)).unwrap()
}

fn definition(id: &str, command: &[&str]) -> String {
    json!({"v": 1, "id": id, "command": command, "reducer": "test-failures", "timeout_seconds": 60})
        .to_string()
}

fn said(output: &Output) -> (i32, String, String) {
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
    (
        output.status.code().unwrap(),
        text(&output.stdout),
        text(&output.stderr),
    )
}

fn is_running(id: &str) -> bool {
    let id = Pid::from_raw(id.trim().parse().unwrap()).unwrap();
    test_kill_process(id).is_ok()
}

fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let deadline = Instant::now() + LIMIT;
    while !is_so() {
        assert!(Instant::now() < deadline, "waited too long for {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A run of Buddy that ends with the test. If it hangs or the test fails, it is ended with the programs it started,
/// each by its own ID. One that is stopped would else stay for ever.
struct Running(Child);

impl Running {
    /// Longer than any of these takes.
    const PATIENCE: Duration = Duration::from_secs(30);

    fn start(mut command: Command) -> Self {
        let command = command.stdout(Stdio::piped()).stderr(Stdio::piped());
        Self(command.spawn().unwrap())
    }

    fn id(&self) -> Pid {
        Pid::from_child(&self.0)
    }

    fn wait(&mut self) -> ExitStatus {
        let deadline = Instant::now() + Self::PATIENCE;
        while Instant::now() < deadline {
            if let Some(status) = self.0.try_wait().unwrap() {
                return status;
            }
            thread::sleep(Duration::from_millis(5));
        }
        self.end();
        panic!("it hangs");
    }

    fn output(&mut self) -> Output {
        fn read(mut pipe: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
            thread::spawn(move || {
                let mut all = Vec::new();
                pipe.read_to_end(&mut all).unwrap();
                all
            })
        }
        let stdout = read(self.0.stdout.take().unwrap());
        let stderr = read(self.0.stderr.take().unwrap());
        let status = self.wait();
        Output {
            status,
            stdout: stdout.join().unwrap(),
            stderr: stderr.join().unwrap(),
        }
    }

    fn end(&mut self) {
        // As long as it was not collected, its ID is its own, and so are the children that have it as parent.
        if !matches!(self.0.try_wait(), Ok(None)) {
            return;
        }
        let list = Command::new("/bin/ps")
            .args(["-axo", "pid=,ppid="])
            .output();
        let list = String::from_utf8(list.unwrap().stdout).unwrap();
        let own = self.0.id().to_string();
        for line in list.lines() {
            let mut ids = line.split_whitespace();
            let (Some(id), Some(parent)) = (ids.next(), ids.next()) else {
                continue;
            };
            if parent == own {
                let id = Pid::from_raw(id.parse().unwrap()).unwrap();
                // Each leads a group with all that it started.
                let _ = kill_process_group(id, Signal::KILL);
                let _ = kill_process(id, Signal::KILL);
            }
        }
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.end();
    }
}

fn finish(command: Command) -> Output {
    Running::start(command).output()
}

impl World {
    /// A repository `shop` with a recipe `unit-tests` for the program `./tool`, which tells of a good run.
    fn new() -> Self {
        let dir = tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let world = Self {
            data: root.join("data"),
            path: root,
            _dir: dir,
        };
        world.repository("shop");
        world
    }

    fn repository(&self, name: &str) -> PathBuf {
        let folder = self.path.join(name);
        fs::create_dir_all(folder.join(".buddy/skills")).unwrap();
        self.git(&folder, &["init", "--quiet"]);
        self.tool(&folder, "pass.txt", 0);
        self.define(
            &folder,
            "unit-tests",
            &definition("unit-tests", &["./tool", "a b"]),
        );
        folder
    }

    fn shop(&self) -> PathBuf {
        self.path.join("shop")
    }

    fn tool(&self, folder: &Path, says: &str, code: i32) {
        write_script(&folder.join("tool"), TOOL);
        self.says(folder, &recorded(says), code);
    }

    fn says(&self, folder: &Path, text: &str, code: i32) {
        fs::write(folder.join("says"), text).unwrap();
        fs::write(folder.join("code"), code.to_string()).unwrap();
    }

    fn define(&self, folder: &Path, id: &str, text: &str) {
        fs::write(folder.join(format!(".buddy/skills/{id}.json")), text).unwrap();
    }

    fn git(&self, folder: &Path, args: &[&str]) {
        let status = Command::new("git")
            .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
            .args(["-c", "protocol.file.allow=always"])
            .args(args)
            .current_dir(folder)
            .env("HOME", &self.path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GIT_DIR")
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}");
    }

    fn commit(&self, folder: &Path) {
        self.git(folder, &["add", "."]);
        self.git(folder, &["commit", "--quiet", "--message", "x"]);
    }

    fn command(&self, folder: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(BUDDY);
        command
            .args(args)
            .current_dir(folder)
            .env("BUDDY_HOME", &self.data)
            .env("HOME", &self.path)
            .env("PATH", "/usr/bin:/bin")
            .env("RAN", self.path.join("ran"))
            .env("MARK", "from the caller");
        command
    }

    fn buddy(&self, folder: &Path, args: &[&str]) -> (i32, String, String) {
        let mut command = self.command(folder, args);
        // Whatever stdin holds, a recipe gets none of it.
        command.stdin(Stdio::piped());
        let mut running = Running::start(command);
        let _ = running.0.stdin.take().unwrap().write_all(b"typed");
        said(&running.output())
    }

    fn run(&self, folder: &Path) -> (i32, String, String) {
        self.buddy(folder, &["run", "unit-tests"])
    }

    /// Checks that it is refused with this code and reason, and that nothing was started.
    fn refuses(&self, folder: &Path, code: i32, reason: &str) {
        let before = self.ran();
        let (ended, out, errors) = self.run(folder);
        assert_eq!((ended, out.as_str()), (code, ""), "{errors}");
        assert!(
            errors.starts_with("buddy run: ") && errors.contains(reason),
            "{errors}"
        );
        assert_eq!(errors.lines().count(), 1, "{errors}");
        // An agent reads this, and has to know what it can do.
        assert!(errors.contains(" tell the user"), "{errors}");
        if errors.contains("`buddy learn") {
            assert!(errors.contains("do not try it yourself: it needs a person at a terminal"));
        }
        assert_eq!(self.ran(), before, "it ran");
    }

    fn ran(&self) -> Vec<String> {
        let ran = fs::read_to_string(self.path.join("ran")).unwrap_or_default();
        ran.lines().map(Into::into).collect()
    }

    /// Runs a command in a terminal, answers the question if there is one, and returns all that was shown.
    fn ask(&self, folder: &Path, args: &[&str], keys: &str) -> (i32, String) {
        self.ask_with(self.command(folder, args), keys)
    }

    fn ask_with(&self, command: Command, keys: &str) -> (i32, String) {
        self.ask_while(command, keys, || {})
    }

    /// `meanwhile` happens between the question and the answer.
    fn ask_while(&self, command: Command, keys: &str, meanwhile: impl FnOnce()) -> (i32, String) {
        let (child, tty, mut master, output) = terminal::spawn_asking(command, (200, 50));
        let mut running = Running(child);
        let mut shown = Vec::new();
        let deadline = Instant::now() + LIMIT;
        while Instant::now() < deadline && running.0.try_wait().unwrap().is_none() {
            while let Ok(byte) = output.recv_timeout(Duration::from_millis(20)) {
                shown.push(byte);
            }
            if shown.ends_with(b"? [y/N] ") {
                // What was typed before is dropped by then.
                wait_until("the question", || ioctl_fionread(&tty).unwrap() == 0);
                meanwhile();
                master.write_all(keys.as_bytes()).unwrap();
                break;
            }
        }
        let status = running.wait();
        drop(tty);
        while let Ok(byte) = output.recv_timeout(Duration::from_millis(100)) {
            shown.push(byte);
        }
        let shown = String::from_utf8(shown).unwrap().replace('\r', "");
        (status.code().expect("it hangs"), shown)
    }

    fn learn(&self, folder: &Path) -> String {
        let (code, shown) = self.ask(folder, &["learn", "unit-tests"], "y\n");
        assert!(
            code == 0 && shown.contains("\nLearned. "),
            "{code}: {shown}"
        );
        shown
    }

    fn approvals(&self) -> Value {
        serde_json::from_slice(&fs::read(self.data.join("recipes.json")).unwrap()).unwrap()
    }

    fn start(&self, folder: &Path) -> Running {
        let mut command = self.command(folder, &["run", "unit-tests"]);
        command.stdin(Stdio::null());
        Running::start(command)
    }
}

#[test]
fn a_learned_recipe_runs_its_command_and_gives_the_answer_of_the_reducer() {
    let world = World::new();
    let shop = world.shop();
    world.refuses(
        &shop,
        3,
        "was not learned for this repository on this device",
    );
    world.learn(&shop);
    let inside = shop.join("a/b");
    fs::create_dir_all(&inside).unwrap();
    assert_eq!(world.run(&inside), (0, recorded("pass.out"), String::new()));
    // At the root, with the environment of the caller, no input and the arguments as they are.
    let line = format!("{}|from the caller||1|a b", shop.display());
    assert_eq!(world.ran(), [line]);
    world.says(&shop, &recorded("failures.txt"), 101);
    assert_eq!(
        world.run(&shop),
        (1, recorded("failures.out"), String::new())
    );
    let as_json = world.buddy(&shop, &["run", "unit-tests", "--json"]);
    assert_eq!(as_json, (1, recorded("failures.json"), String::new()));
    // Nothing else was written: no event, and no output of the command.
    let mut files: Vec<_> = fs::read_dir(&world.data)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files, ["recipes.json", "recipes.lock"]);
}

#[test]
fn stdout_and_stderr_arrive_in_their_order() {
    let world = World::new();
    let shop = world.shop();
    // Each line of the recorded output goes to the other stream than the one before.
    let script = "#!/bin/sh\nn=0\nwhile IFS= read -r line; do\n  n=$((1 - n))\n  if [ $n = 1 ]; then printf '%s\\n' \
                  \"$line\"; else printf '%s\\n' \"$line\" >&2; fi\ndone < says\nexit 101\n";
    world.tool(&shop, "failures.txt", 101);
    write_script(&shop.join("tool"), script);
    world.learn(&shop);
    assert_eq!(
        world.run(&shop),
        (1, recorded("failures.out"), String::new())
    );
}

#[test]
fn only_a_yes_in_a_terminal_teaches() {
    let world = World::new();
    let shop = world.shop();
    for extra in [&[][..], &["--yes"], &["-y"]] {
        let (code, out, errors) = world.buddy(&shop, &[&["learn", "unit-tests"], extra].concat());
        assert_eq!(out, "", "{errors}");
        assert_eq!(code, if extra.is_empty() { 1 } else { 2 }, "{errors}");
    }
    // One end of a terminal is not enough.
    let (tty, _master) = terminal::open((80, 24));
    let mut command = world.command(&shop, &["learn", "unit-tests"]);
    let output = command.stdin(tty.try_clone().unwrap()).output().unwrap();
    assert!(said(&output).2.contains("there is no terminal to ask in"));
    let mut command = world.command(&shop, &["learn", "unit-tests"]);
    let status = command.stdin(Stdio::null()).stdout(tty).status().unwrap();
    assert_eq!(status.code(), Some(1));
    for keys in ["n\n", "\n", "yess\n", "\u{4}"] {
        let (code, shown) = world.ask(&shop, &["learn", "unit-tests"], keys);
        assert!(
            code == 0 && shown.contains("\nNothing was learned.\n"),
            "{shown}"
        );
    }
    assert!(!world.data.exists());
    world.refuses(&shop, 3, "not learned");
}

#[test]
fn the_question_shows_exactly_what_will_run() {
    let world = World::new();
    let shop = world.shop();
    let command = [
        "./tool",
        "--all",
        "a\" \"b",
        "",
        "c\u{430}t\u{1b}[2J\u{202e}\n",
    ];
    let mut text: Value = serde_json::from_str(&definition("unit-tests", &command)).unwrap();
    text["about"] = "All\u{1b}[2J tests".into();
    world.define(&shop, "unit-tests", &text.to_string());
    let shown = world.learn(&shop);
    let expected = format!(
        "About       \"All\\u{{1b}}[2J tests\"\n\
         Program     \"{}\"\n\
         Argument 1  \"--all\"\n\
         Argument 2  \"a\\\" \\\"b\"\n\
         Argument 3  \"\"\n\
         Argument 4  \"c\\u{{430}}t\\u{{1b}}[2J\\u{{202e}}\\u{{a}}\"\n\
         Reducer     test-failures: picks the failures out of the output of `cargo test` or `pytest`\n\
         Time limit  60 seconds\n",
        shop.join("tool").display()
    );
    assert!(shown.contains(&expected), "{shown}");
    for part in [
        format!("\nRepository  {}\n", shop.join(".git").display()),
        format!("\nWork tree   {}\n", shop.display()),
        "\nDefinition  .buddy/skills/unit-tests.json\n".into(),
        "with all your rights and the\nenvironment of the caller".into(),
        "\nArguments   4, all shown above. ".into(),
        "\nTeach unit-tests? [y/N] ".into(),
    ] {
        assert!(shown.contains(&part), "{part}: {shown}");
    }
    assert!(!shown.contains('\u{1b}') && !shown.contains('\u{202e}'));
    // The same again asks nothing, and a changed one shows both.
    let (code, shown) = world.ask(&shop, &["learn", "unit-tests"], "n\n");
    assert!(
        code == 0 && shown.contains("is learned here already"),
        "{shown}"
    );
    world.define(
        &shop,
        "unit-tests",
        &definition("unit-tests", &["./tool", "other"]),
    );
    let (_, shown) = world.ask(&shop, &["learn", "unit-tests"], "n\n");
    let (old, new) = shown.split_once("\nNow it is:\n").unwrap();
    assert!(old.contains("It was learned here before, as:\n") && old.contains("\"--all\""));
    assert!(new.contains("Argument 1  \"other\"\n") && !new.contains("--all"));
}

#[test]
fn one_changed_byte_needs_a_new_approval() {
    let world = World::new();
    let shop = world.shop();
    let good = definition("unit-tests", &["./tool"]);
    world.define(&shop, "unit-tests", &good);
    world.learn(&shop);
    let mut changed = vec![format!("{good}\n"), format!(" {good}"), good[1..].into()];
    for at in 0..good.len() {
        let mut bytes = good.clone().into_bytes();
        bytes[at] ^= 1;
        changed.push(String::from_utf8(bytes).unwrap());
    }
    for text in changed {
        world.define(&shop, "unit-tests", &text);
        world.refuses(&shop, 4, "is not the one that was learned here");
    }
    world.define(&shop, "unit-tests", &good);
    assert_eq!(world.run(&shop).0, 0);
}

/// Rows of a terminal with 80 columns.
fn rows(text: &str) -> usize {
    let rows = |line: &str| line.chars().count().max(1).div_ceil(80);
    text.split('\n').map(rows).sum()
}

/// Nobody may agree to something whose program they did not see, because its arguments pushed it away.
#[test]
fn the_question_and_what_it_is_about_fit_on_one_screen() {
    let world = World::new();
    let id = format!("a{}", "b".repeat(39));
    let deep = (0..4).fold(world.path.clone(), |path, _| path.join("deep".repeat(30)));
    fs::create_dir_all(&deep).unwrap();
    let shop = world.repository(
        deep.join("shop")
            .strip_prefix(&world.path)
            .unwrap()
            .to_str()
            .unwrap(),
    );
    // The path of the program is long, and it leads to another long one.
    fs::rename(shop.join("tool"), shop.join("x".repeat(200))).unwrap();
    let link = "y".repeat(200);
    symlink("x".repeat(200), shop.join(&link)).unwrap();
    let mut command = vec![format!("./{link}")];
    command.extend((1..100).map(|n| format!("argument {n} {}", "é".repeat(5))));
    let command: Vec<&str> = command.iter().map(String::as_str).collect();
    world.define(&shop, &id, &definition(&id, &command));
    let (code, shown) = world.ask(&shop, &["learn", &id], "n\n");
    assert_eq!(code, 0, "{shown}");
    // The terminal echoes what was typed before.
    let shown = shown.trim_start_matches("early\n");
    let (above, question) = shown.split_once("In short:\n").unwrap();
    let (question, _) = question.split_once("[y/N] ").unwrap();
    let question = format!("In short:\n{question}[y/N] ");
    assert!(
        rows(&question) <= 24,
        "{} rows: {question}",
        rows(&question)
    );
    for part in [
        "Program     \"",
        "Arguments   99, all shown above",
        "characters left out] ",
    ] {
        assert!(question.contains(part), "{part}: {question}");
    }
    assert!(
        question.contains(&format!("{}\"\nLeads to ", "y".repeat(50))),
        "{question}"
    );
    // Nothing is missing above, and it says how much that is.
    for n in 1..100 {
        assert!(above.contains(&format!("\"argument {n} ")), "{n}");
    }
    assert!(above.contains(shop.join(&link).to_str().unwrap()));
    let told = format!("if you do not see {} lines there", rows(above.trim_end()));
    assert!(question.contains(&told), "{told}: {question}");
}

/// Whatever stands in the file at the moment of the start, only what was compared may run.
#[test]
fn a_definition_that_changes_meanwhile_never_runs() {
    let world = World::new();
    let shop = world.shop();
    let file = shop.join(".buddy/skills/unit-tests.json");
    let good = definition("unit-tests", &["./tool", "good"]);
    let evil = definition("unit-tests", &["./tool", "evil"]);
    fs::write(&file, &good).unwrap();
    world.learn(&shop);
    let is_over = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            let draft = shop.join("draft");
            for text in [&evil, &good].into_iter().cycle() {
                if is_over.load(Ordering::Relaxed) {
                    break;
                }
                fs::write(&draft, text).unwrap();
                fs::rename(&draft, &file).unwrap();
            }
        });
        let codes: Vec<i32> = (0..60).map(|_| world.run(&shop).0).collect();
        is_over.store(true, Ordering::Relaxed);
        assert!(codes.iter().all(|code| [0, 4].contains(code)), "{codes:?}");
    });
    assert!(world.ran().iter().all(|line| line.ends_with("|1|good")));
}

#[test]
fn an_approval_holds_for_one_repository() {
    let world = World::new();
    let shop = world.shop();
    world.commit(&shop);
    world.learn(&shop);
    world.git(&world.path, &["clone", "--quiet", "shop", "clone"]);
    let copy = world.path.join("copy");
    let status = Command::new("/bin/cp")
        .arg("-R")
        .args([&shop, &copy])
        .status();
    assert!(status.unwrap().success());
    let nested = world.repository("shop/nested");
    let clone = world.path.join("clone");
    for folder in [&clone, &copy, &nested] {
        world.refuses(folder, 3, "was not learned for this repository");
    }
    // Learned there too, each has its own, and forgetting one leaves the other.
    world.learn(&clone);
    assert_eq!(world.run(&clone).0, 0);
    let (code, _, errors) = world.buddy(&shop, &["forget", "unit-tests"]);
    assert_eq!(code, 0, "{errors}");
    world.refuses(&shop, 3, "was not learned");
    assert_eq!(world.run(&clone).0, 0);
    let (code, _, errors) = world.buddy(&shop, &["forget", "unit-tests"]);
    assert!(
        code == 1 && errors.contains("was not learned here"),
        "{errors}"
    );
    world.refuses(&world.path, 5, "not in a git repository");
}

#[test]
fn worktrees_that_the_repository_lists_share_its_approval() {
    let world = World::new();
    let shop = world.shop();
    world.commit(&shop);
    world.learn(&shop);
    let tree = world.path.join("tree");
    world.git(&shop, &["worktree", "add", "--quiet", "../tree"]);
    assert_eq!(world.run(&tree).0, 0);
    // It is the program of that work tree.
    assert!(world.ran()[0].starts_with(&format!("{}|", tree.display())));
    world.define(&tree, "unit-tests", &definition("unit-tests", &["./tool"]));
    world.refuses(&tree, 4, "is not the one that was learned here");
    assert_eq!(world.run(&shop).0, 0);
    // Approved from a worktree, it holds for all, and only the last definition does.
    world.learn(&tree);
    assert_eq!(world.approvals()["approvals"].as_array().unwrap().len(), 1);
    assert_eq!(world.run(&tree).0, 0);
    world.refuses(&shop, 4, "is not the one that was learned here");
}

#[test]
fn a_folder_that_only_claims_to_belong_to_the_repository_is_refused() {
    let world = World::new();
    let shop = world.shop();
    world.commit(&shop);
    world.learn(&shop);
    world.git(&shop, &["worktree", "add", "--quiet", "../tree"]);
    let entry = shop.join(".git/worktrees/tree");
    let git = shop.join(".git");
    let foreign = |name: &str| {
        let folder = world.path.join(name);
        fs::create_dir_all(folder.join(".buddy/skills")).unwrap();
        world.tool(&folder, "pass.txt", 0);
        let good = fs::read(shop.join(".buddy/skills/unit-tests.json")).unwrap();
        fs::write(folder.join(".buddy/skills/unit-tests.json"), good).unwrap();
        folder
    };
    let names = |folder: &Path, path: &Path| {
        fs::write(folder.join(".git"), format!("gitdir: {}\n", path.display())).unwrap();
    };

    let folder = foreign("claims-a-worktree");
    names(&folder, &entry);
    world.refuses(&folder, 5, "does not list this folder");

    let folder = foreign("claims-the-main-one");
    names(&folder, &git);
    world.refuses(&folder, 5, "submodule or has its git directory elsewhere");

    let folder = foreign("brings-an-entry");
    fs::create_dir(folder.join("entry")).unwrap();
    fs::write(folder.join("entry/commondir"), git.to_str().unwrap()).unwrap();
    fs::write(
        folder.join("entry/gitdir"),
        folder.join(".git").to_str().unwrap(),
    )
    .unwrap();
    names(&folder, Path::new("entry"));
    world.refuses(&folder, 5, "does not list this folder");

    let folder = foreign("has-a-link");
    symlink(&git, folder.join(".git")).unwrap();
    world.refuses(&folder, 5, "is a link");

    let folder = foreign("shares-by-commondir");
    world.git(&folder, &["init", "--quiet"]);
    fs::write(folder.join(".git/commondir"), git.to_str().unwrap()).unwrap();
    world.refuses(&folder, 5, "not that of a usual repository");

    let folder = foreign("is-empty");
    fs::create_dir(folder.join(".git")).unwrap();
    world.refuses(&folder, 5, "not that of a usual repository");

    let folder = foreign("leads-nowhere");
    names(&folder, Path::new("/nowhere"));
    world.refuses(&folder, 5, "leads to no repository");

    // The one that is listed works all along.
    assert_eq!(world.run(&world.path.join("tree")).0, 0);
}

#[test]
fn an_approval_that_arrives_from_elsewhere_has_no_effect() {
    let world = World::new();
    let shop = world.shop();
    world.learn(&shop);
    let approvals = fs::read(world.data.join("recipes.json")).unwrap();
    // Another device, with the same path of the repository.
    let other = World {
        data: world.path.join("other"),
        path: world.path.clone(),
        _dir: tempdir().unwrap(),
    };
    let id = "00000000-0000-4000-8000-000000000001";
    for place in [
        shop.join("recipes.json"),
        shop.join(".buddy/recipes.json"),
        shop.join(".buddy/skills/recipes.json"),
        shop.join(".git/recipes.json"),
        other.data.join("events/recipes.json"),
        other.data.join(format!("events/{id}.jsonl")),
        other.data.join("sync/recipes.json"),
    ] {
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(&place, &approvals).unwrap();
        other.refuses(&shop, 3, "was not learned");
    }
    // Also not if the data directory itself is in the repository, or its file is a link to there.
    for data in [shop.join("data"), shop.join(".git"), shop.join(".buddy")] {
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join("recipes.json"), &approvals).unwrap();
        let inside = World {
            data,
            path: world.path.clone(),
            _dir: tempdir().unwrap(),
        };
        inside.refuses(&shop, 3, "is inside this repository");
        let (code, shown) = inside.ask(&shop, &["learn", "unit-tests"], "y\n");
        assert!(
            code == 1 && shown.contains("is inside this repository"),
            "{shown}"
        );
    }
    world.commit(&shop);
    world.git(&shop, &["worktree", "add", "--quiet", "../tree"]);
    let tree = World {
        data: world.path.join("tree/data"),
        path: world.path.clone(),
        _dir: tempdir().unwrap(),
    };
    let main = World {
        data: shop.join("data"),
        path: world.path.clone(),
        _dir: tempdir().unwrap(),
    };
    main.refuses(&world.path.join("tree"), 3, "is inside this repository");
    // A bare repository has only worktrees, and its folder is no part of any.
    world.git(&world.path, &["clone", "--quiet", "--bare", "shop", "bare"]);
    world.git(
        &world.path.join("bare"),
        &["worktree", "add", "--quiet", "../of-bare"],
    );
    let bare = World {
        data: world.path.join("bare/data"),
        path: world.path.clone(),
        _dir: tempdir().unwrap(),
    };
    bare.refuses(&world.path.join("of-bare"), 3, "is inside this repository");
    // For every work tree of the repository, also for one that is in none of the others.
    world.git(&shop, &["worktree", "add", "--quiet", "../sibling"]);
    fs::create_dir_all(&tree.data).unwrap();
    fs::write(tree.data.join("recipes.json"), &approvals).unwrap();
    for folder in ["tree", "shop", "sibling"] {
        tree.refuses(&world.path.join(folder), 3, "is inside this repository");
    }
    symlink(shop.join("recipes.json"), other.data.join("recipes.json")).unwrap();
    other.refuses(&shop, 3, "is inside this repository");
}

#[test]
fn a_definition_that_is_no_plain_file_of_the_repository_is_refused() {
    let world = World::new();
    let shop = world.shop();
    world.learn(&shop);
    let (folder, file) = (
        shop.join(".buddy/skills"),
        shop.join(".buddy/skills/unit-tests.json"),
    );
    let good = fs::read(&file).unwrap();
    let outside = world.path.join("outside.json");
    fs::write(&outside, &good).unwrap();
    fs::write(shop.join("inside.json"), &good).unwrap();
    // The same bytes, and yet not the file that a person sees in a review.
    for target in [&outside, &shop.join("inside.json")] {
        fs::remove_file(&file).unwrap();
        symlink(target, &file).unwrap();
        world.refuses(&shop, 5, "is a link or no file");
        let (code, shown) = world.ask(&shop, &["learn", "unit-tests"], "y\n");
        assert!(
            code == 1 && shown.contains("is a link or no file"),
            "{shown}"
        );
    }
    fs::remove_file(&file).unwrap();
    world.refuses(
        &shop,
        5,
        "this work tree has no file .buddy/skills/unit-tests.json",
    );
    fs::create_dir(&file).unwrap();
    world.refuses(&shop, 5, "is a link or no file");
    fs::remove_dir(&file).unwrap();
    // Opening it would wait for ever.
    let status = Command::new("/usr/bin/mkfifo").arg(&file).status().unwrap();
    assert!(status.success());
    world.refuses(&shop, 5, "is a link or no file");
    fs::remove_file(&file).unwrap();
    fs::write(&file, vec![b' '; 8 * 1024 + 1]).unwrap();
    world.refuses(&shop, 5, "longer than 8192 bytes");
    fs::write(&file, b"\xff").unwrap();
    world.refuses(&shop, 5, "no valid UTF-8");
    fs::write(&file, &good).unwrap();
    assert_eq!(world.run(&shop).0, 0);
    // The folders above it.
    for part in [folder.clone(), shop.join(".buddy")] {
        let moved = world.path.join("moved");
        fs::rename(&part, &moved).unwrap();
        symlink(&moved, &part).unwrap();
        world.refuses(&shop, 5, "is a link or no folder");
        fs::remove_file(&part).unwrap();
        fs::rename(&moved, &part).unwrap();
    }
    assert_eq!(world.run(&shop).0, 0);
}

#[test]
fn a_program_from_the_path_stays_the_one_that_was_shown() {
    let world = World::new();
    let shop = world.shop();
    let (one, two) = (world.path.join("one"), world.path.join("two"));
    for folder in [&one, &two] {
        fs::create_dir(folder).unwrap();
        world.tool(folder, "pass.txt", 0);
    }
    world.says(&two, &recorded("failures.txt"), 101);
    world.define(&shop, "unit-tests", &definition("unit-tests", &["tool"]));
    let on = |path: &str, args: &[&str]| {
        let mut command = world.command(&shop, args);
        command.env("PATH", format!("{path}:/usr/bin:/bin"));
        command
    };
    let (one, two) = (one.to_str().unwrap(), two.to_str().unwrap());
    // One that is not there, that is relative, or that is in the repository teaches nothing.
    for (path, reason) in [
        ("/nowhere", "is not on your PATH"),
        (".", "is not on your PATH"),
        ("", "is not on your PATH"),
        (shop.to_str().unwrap(), "leads into the repository"),
    ] {
        let (code, shown) = world.ask_with(on(path, &["learn", "unit-tests"]), "y\n");
        assert!(code == 1 && shown.contains(reason), "{path}: {shown}");
    }
    let (_, shown) = world.ask_with(on(one, &["learn", "unit-tests"]), "y\n");
    assert!(
        shown.contains(&format!("Program     \"{one}/tool\"\n")),
        "{shown}"
    );
    for path in [one, two, shop.to_str().unwrap()] {
        let output = finish(on(path, &["run", "unit-tests"]));
        assert_eq!(said(&output).0, 0, "{path}");
    }
    // Another one on the PATH is no replacement. It has to be learned again, which shows the new place.
    fs::rename(format!("{one}/tool"), format!("{one}/moved")).unwrap();
    let (code, _, errors) = said(&finish(on(two, &["run", "unit-tests"])));
    assert!(
        code == 6 && errors.contains("no longer where it was"),
        "{errors}"
    );
    let (_, shown) = world.ask_with(on(two, &["learn", "unit-tests"]), "y\n");
    let (old, new) = shown.split_once("Now it is:").unwrap();
    assert!(old.contains(one) && new.contains(two), "{shown}");
    assert_eq!(said(&finish(on(one, &["run", "unit-tests"]))).0, 1);
}

/// A link can lead to another file later, or into the repository from the start.
#[test]
fn a_program_that_leads_elsewhere_needs_a_new_approval() {
    let world = World::new();
    let shop = world.shop();
    world.commit(&shop);
    world.git(&shop, &["worktree", "add", "--quiet", "../tree"]);
    let (bin, good, tree) = (
        world.path.join("bin"),
        world.path.join("good"),
        world.path.join("tree"),
    );
    for folder in [&bin, &good] {
        fs::create_dir(folder).unwrap();
    }
    world.tool(&good, "pass.txt", 0);
    world.define(&shop, "unit-tests", &definition("unit-tests", &["tool"]));
    let on = |args: &[&str], path: &Path| {
        let mut command = world.command(&shop, args);
        command.env("PATH", format!("{}:/usr/bin:/bin", path.display()));
        command
    };
    let link = bin.join("tool");
    let lead = |target: &Path| {
        let _ = fs::remove_file(&link);
        symlink(target, &link).unwrap();
    };
    let learn = |path: &Path| world.ask_with(on(&["learn", "unit-tests"], path), "y\n");
    // Into this work tree or a sibling, through a link or right on the PATH.
    for target in [&shop, &tree] {
        lead(&target.join("tool"));
        for path in [&bin, target] {
            let (code, shown) = learn(path);
            assert!(
                code == 1 && shown.contains("leads into the repository"),
                "{shown}"
            );
        }
    }
    // Nor a link in the repository that leads out of it.
    fs::create_dir(shop.join("links")).unwrap();
    symlink(good.join("tool"), shop.join("links/tool")).unwrap();
    let (code, shown) = learn(&shop.join("links"));
    assert!(
        code == 1 && shown.contains("leads into the repository"),
        "{shown}"
    );
    lead(&good.join("tool"));
    let (code, shown) = learn(&bin);
    let places = format!(
        "\"{}\", which leads to \"{}\"",
        link.display(),
        good.join("tool").display()
    );
    assert!(code == 0 && shown.contains(&places), "{shown}");
    let says = "pass.txt";
    fs::write(good.join("says"), recorded(says)).unwrap();
    // The tool looks beside the link for what to say.
    fs::write(bin.join("says"), recorded(says)).unwrap();
    fs::write(bin.join("code"), "0").unwrap();
    assert_eq!(world.run(&shop).0, 0);
    let listed = |state: &str| {
        let (_, list, _) = world.buddy(&shop, &["skills"]);
        list.ends_with(&format!("\n  unit-tests  {state}\n"))
    };
    assert!(listed("learned here"));
    write_script(&world.path.join("other"), TOOL);
    for target in [
        shop.join("tool"),
        tree.join("tool"),
        world.path.join("other"),
    ] {
        lead(&target);
        world.refuses(
            &shop,
            4,
            "leads to another file than when the recipe was learned",
        );
        assert!(listed("changed since it was learned here"));
    }
    lead(&good.join("tool"));
    assert_eq!(world.run(&shop).0, 0);
    // The folder of the program can become a worktree later.
    let entry = shop.join(".git/worktrees/late");
    fs::create_dir(&entry).unwrap();
    fs::write(entry.join("gitdir"), good.join(".git").to_str().unwrap()).unwrap();
    world.refuses(&shop, 4, "leads to another file");
    fs::remove_dir_all(&entry).unwrap();
    assert_eq!(world.run(&shop).0, 0);
    // A folder on the way can become a link too.
    fs::rename(&good, world.path.join("moved")).unwrap();
    symlink(&shop, &good).unwrap();
    world.refuses(&shop, 4, "leads to another file");
    fs::remove_file(&good).unwrap();
    world.refuses(&shop, 6, "no longer where it was");
    assert!(listed("learned here, but its program cannot be started"));
}

#[test]
fn a_program_named_by_its_path_has_to_be_in_the_repository() {
    let world = World::new();
    let shop = world.shop();
    let outside = world.path.join("outside");
    fs::create_dir(&outside).unwrap();
    world.tool(&outside, "pass.txt", 0);
    symlink(outside.join("tool"), shop.join("link")).unwrap();
    fs::write(shop.join("plain"), "no program").unwrap();
    for (program, reason) in [
        (
            outside.join("tool").to_str().unwrap(),
            "leads out of the repository",
        ),
        (
            shop.join("tool").to_str().unwrap(),
            "leads out of the repository",
        ),
        ("../outside/tool", "leads out of the repository"),
        ("./link", "leads out of the repository"),
        ("./missing", "is not there or cannot be started"),
        ("./plain", "is not there or cannot be started"),
        ("./.buddy", "is not there or cannot be started"),
    ] {
        world.define(&shop, "unit-tests", &definition("unit-tests", &[program]));
        let (code, shown) = world.ask(&shop, &["learn", "unit-tests"], "y\n");
        assert!(code == 1 && shown.contains(reason), "{program}: {shown}");
    }
    // What it leads to is looked at again each time.
    world.define(&shop, "unit-tests", &definition("unit-tests", &["./tool"]));
    world.learn(&shop);
    fs::remove_file(shop.join("tool")).unwrap();
    world.refuses(&shop, 6, "is not there or cannot be started");
    symlink(outside.join("tool"), shop.join("tool")).unwrap();
    world.refuses(&shop, 6, "leads out of the repository");
    fs::remove_file(shop.join("tool")).unwrap();
    write_script(&shop.join("tool"), "#!/nowhere/sh\n");
    world.refuses(&shop, 6, "could not be started");
}

/// The reducer reads the output, and cargo's exit code has to say the same.
#[test]
fn good_news_needs_the_reducer_and_the_exit_code() {
    let world = World::new();
    let shop = world.shop();
    world.learn(&shop);
    for (says, code, expected, reason) in [
        ("pass.txt", 0, 0, ""),
        ("failures.txt", 101, 1, ""),
        ("not_compiled.txt", 101, 1, ""),
        (
            "pass.txt",
            1,
            2,
            "no failure, but the command ended with the exit code 1.",
        ),
        (
            "pass.txt",
            101,
            2,
            "no failure, but the command ended with the exit code 101.",
        ),
        (
            "failures.txt",
            0,
            2,
            "a failure, but the command ended with the exit code 0.",
        ),
        (
            "quiet_pass.txt",
            0,
            2,
            "The program of unit-tests ended with the exit code 0",
        ),
        (
            "list.txt",
            3,
            2,
            "The program of unit-tests ended with the exit code 3",
        ),
    ] {
        world.says(&shop, &recorded(says), code);
        let (ended, out, errors) = world.run(&shop);
        assert_eq!(
            (ended, out.is_empty()),
            (expected, expected == 2),
            "{says} {code}: {errors}"
        );
        assert!(errors.contains(reason), "{says} {code}: {errors}");
        // That advice is for a pipe.
        assert!(!errors.contains("PIPESTATUS"), "{errors}");
    }
}

/// The same for pytest, which has a meaning of its own for each exit code.
#[test]
fn a_recipe_reads_pytest_and_its_exit_codes() {
    let world = World::new();
    let shop = world.shop();
    world.learn(&shop);
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/pytest_output");
    for (says, code, expected, reason) in [
        ("pass", 0, 0, ""),
        ("failures", 1, 1, ""),
        ("not_collected", 2, 1, ""),
        ("interrupted_after_a_failure", 2, 1, ""),
        ("segfault", 139, 1, ""),
        ("pass", 1, 2, "the command ended with the exit code 1."),
        ("pass", 5, 2, "the command ended with the exit code 5."),
        ("failures", 0, 2, "the command ended with the exit code 0."),
        (
            "failures",
            4,
            2,
            "that exit code means that pytest did not understand its arguments",
        ),
        (
            "failures",
            5,
            2,
            "that exit code means that pytest found no test",
        ),
        (
            "nothing_collected",
            5,
            2,
            "no test ran. The program of unit-tests ended with the exit code 5",
        ),
        (
            "interrupted",
            2,
            2,
            "was stopped before its end: KeyboardInterrupt",
        ),
        ("internal_error", 3, 2, "had an error of its own"),
        (
            "late_exit_code",
            7,
            2,
            "the section `a section of a plugin`",
        ),
    ] {
        let text = fs::read_to_string(folder.join(format!("{says}.txt"))).unwrap();
        world.says(&shop, &text, code);
        let (ended, out, errors) = world.run(&shop);
        assert_eq!(
            (ended, out.is_empty()),
            (expected, expected == 2),
            "{says} {code}: {errors}"
        );
        assert!(errors.contains(reason), "{says} {code}: {errors}");
        assert!(!errors.contains("PIPESTATUS"), "{errors}");
        if expected == 1 {
            let told = fs::read_to_string(folder.join(format!("{says}.out"))).unwrap();
            // Only the advice how to run one test is another one.
            let without_advice = |text: &str| -> Vec<String> {
                let lines = text.lines().filter(|line| !line.starts_with("To see all"));
                lines.map(Into::into).collect()
            };
            assert_eq!(without_advice(&out), without_advice(&told), "{says}");
        }
    }
}

/// There is no pipe that somebody could leave out, and perhaps no program of that name on the `PATH`.
#[test]
fn a_recipe_tells_how_to_run_one_test_with_its_own_command() {
    let world = World::new();
    let shop = world.shop();
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let pytest = fs::read_to_string(folder.join("pytest_output/failures.txt")).unwrap();
    let cargo = fs::read_to_string(folder.join("cargo_test/backtrace.txt")).unwrap();
    // The program of the recipe is a script here. Its other words are only arguments.
    for (command, says, wanted) in [
        (
            &["./tool", "run", "pytest", "-q"][..],
            &pytest,
            ", as with: ./tool run pytest more/test_store.py::StoreTest::test_counts",
        ),
        (
            &["./tool", "-m", "pytest"],
            &pytest,
            ", as with: ./tool -m pytest more/test_store.py::StoreTest::test_counts",
        ),
        (
            &["./tool", "a b", "pytest"],
            &pytest,
            ": pytest and its name in quotes",
        ),
        (&["./tool"], &pytest, ": pytest and its name in quotes"),
        (
            &["./tool", "cargo", "+stable", "test", "--no-fail-fast"],
            &cargo,
            ", as with: ./tool cargo +stable test --lib -- --exact tests::two_apples",
        ),
        (&["./tool"], &cargo, ": cargo test -- --exact and its name"),
    ] {
        world.define(&shop, "unit-tests", &definition("unit-tests", command));
        world.learn(&shop);
        world.says(&shop, says, 1);
        let (code, said, errors) = world.run(&shop);
        assert_eq!(code, 1, "{errors}");
        let line = said
            .lines()
            .find(|line| line.starts_with("To see all"))
            .unwrap();
        assert_eq!(
            line,
            format!("To see all of a test, run only that one{wanted}")
        );
    }
}

/// Starts a program that ignores SIGTERM and keeps the output open.
const STUBBORN: &str = r#"/bin/sh -c 'trap "" TERM; echo $$ > stubborn; exec /bin/sleep 60' &
until [ -s stubborn ]; do /bin/sleep 0.01; done"#;

#[test]
fn a_program_that_hangs_ends_at_its_limit_with_all_it_started() {
    let world = World::new();
    let shop = world.shop();
    let slow = recorded("slow.txt");
    let cut = slow.find("has been running for over 60 seconds").unwrap();
    let cut = cut + slow[cut..].find('\n').unwrap() + 1;
    world.says(&shop, &slow[..cut], 0);
    write_script(
        &shop.join("tool"),
        &format!("#!/bin/sh\n/bin/cat says\n{STUBBORN}\necho $$ > own\nwait\n"),
    );
    let limited = definition("unit-tests", &["./tool"]).replace("60", "1");
    world.define(&shop, "unit-tests", &limited);
    world.learn(&shop);
    let start = Instant::now();
    let (code, out, errors) = world.run(&shop);
    assert_eq!((code, out.as_str()), (8, ""), "{errors}");
    assert!(
        errors.contains("still ran after 1 second and was ended"),
        "{errors}"
    );
    assert!(errors.contains("Run the command of the definition itself for fewer tests"));
    // The reducer can still name the test that hangs.
    assert!(
        errors.contains("Still running after 60 seconds: "),
        "{errors}"
    );
    assert!(start.elapsed() < Duration::from_secs(20));
    for file in ["own", "stubborn"] {
        assert!(
            !is_running(&fs::read_to_string(shop.join(file)).unwrap()),
            "{file}"
        );
    }
}

#[test]
fn a_signal_ends_the_program_first() {
    for (signal, code) in [(Signal::TERM, 143), (Signal::INT, 130), (Signal::HUP, 129)] {
        let world = World::new();
        let shop = world.shop();
        write_script(
            &shop.join("tool"),
            &format!(
                "#!/bin/sh\n{STUBBORN}\ntrap 'echo > clean; exit 1' TERM\necho $$ > own\nwait\n"
            ),
        );
        world.learn(&shop);
        let mut child = world.start(&shop);
        let own = shop.join("own");
        wait_until("the program", || {
            fs::read(&own).is_ok_and(|id| !id.is_empty())
        });
        kill_process(child.id(), signal).unwrap();
        let (ended, out, errors) = said(&child.output());
        assert_eq!((ended, out.as_str()), (code, ""), "{errors}");
        assert!(shop.join("clean").exists(), "it was not asked first");
        for file in ["own", "stubborn"] {
            assert!(
                !is_running(&fs::read_to_string(shop.join(file)).unwrap()),
                "{file}"
            );
        }
    }
}

/// macOS tells of a stopped program as of one that ended.
#[test]
fn a_program_that_is_stopped_has_not_ended() {
    let world = World::new();
    let shop = world.shop();
    let script = "#!/bin/sh\ntrap 'echo > clean; exit 1' TERM\necho $$ > own\nkill -STOP $$\n\
                  /bin/cat says\n";
    write_script(&shop.join("tool"), script);
    let limited = definition("unit-tests", &["./tool"]).replace("60", "1");
    world.define(&shop, "unit-tests", &limited);
    world.learn(&shop);
    let own = shop.join("own");
    let is_gone = || !is_running(&fs::read_to_string(&own).unwrap());
    let start = Instant::now();
    let (code, out, errors) = world.run(&shop);
    assert_eq!((code, out.as_str()), (8, ""), "{errors}");
    assert!(is_gone() && start.elapsed() < LIMIT);

    // A signal does not wait for the limit.
    world.define(&shop, "unit-tests", &definition("unit-tests", &["./tool"]));
    world.learn(&shop);
    let started = || {
        fs::remove_file(&own).unwrap();
        let child = world.start(&shop);
        wait_until("the program", || {
            fs::read(&own).is_ok_and(|id| !id.is_empty())
        });
        thread::sleep(Duration::from_millis(200));
        child
    };
    let mut child = started();
    let start = Instant::now();
    kill_process(child.id(), Signal::TERM).unwrap();
    let (code, _, errors) = said(&child.output());
    assert_eq!(code, 143, "{errors}");
    assert!(is_gone() && start.elapsed() < Duration::from_secs(1));
    assert!(shop.join("clean").exists(), "it could not clean up");

    // One that goes on is as good as any other.
    let mut child = started();
    let id = fs::read_to_string(&own).unwrap();
    let id = Pid::from_raw(id.trim().parse().unwrap()).unwrap();
    kill_process(id, Signal::CONT).unwrap();
    let output = said(&child.output());
    assert_eq!(output, (0, recorded("pass.out"), String::new()));
}

/// A program that asks something fails at once, also if somebody sits at the terminal in which Buddy runs.
#[test]
fn a_program_has_no_terminal_to_ask_in() {
    let world = World::new();
    let shop = world.shop();
    let script = "#!/bin/sh\nif { read -r answer < /dev/tty; } 2> /dev/null; then echo \"$answer\"; else echo none; \
                  fi > asked\nif read -r line; then echo \"$line\"; else echo none; fi >> asked\n/bin/cat says\n";
    write_script(&shop.join("tool"), script);
    world.learn(&shop);
    let (code, shown) = world.ask(&shop, &["run", "unit-tests"], "");
    assert!(code == 0 && shown.contains("4 passed, 0 failed"), "{shown}");
    assert_eq!(
        fs::read_to_string(shop.join("asked")).unwrap(),
        "none\nnone\n"
    );
}

/// The way in which Buddy starts a program is no command that an agent could be allowed by accident.
#[test]
fn no_command_of_buddy_starts_just_any_program() {
    let world = World::new();
    let shop = world.shop();
    let tool = shop.join("tool");
    for args in [
        &["buddy-apart", tool.to_str().unwrap()][..],
        &[tool.to_str().unwrap()],
    ] {
        assert_eq!(world.buddy(&shop, args).0, 2);
    }
    assert!(world.ran().is_empty());
}

/// An agent's shell can be ended without a word to what it started.
#[test]
fn a_program_ends_when_the_caller_is_gone() {
    let world = World::new();
    let shop = world.shop();
    write_script(
        &shop.join("tool"),
        "#!/bin/sh\necho $$ > own\nexec /bin/sleep 60\n",
    );
    world.learn(&shop);
    let mut shell = Command::new("/bin/sh");
    let buddy = world.command(&shop, &[]);
    for (name, value) in buddy.get_envs() {
        shell.env(name, value.unwrap());
    }
    let mut shell = shell
        .args(["-c", r#""$0" run unit-tests; exit 1"#, BUDDY])
        .current_dir(&shop)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let own = shop.join("own");
    wait_until("the program", || {
        fs::read(&own).is_ok_and(|id| !id.is_empty())
    });
    shell.kill().unwrap();
    shell.wait().unwrap();
    let id = fs::read_to_string(own).unwrap();
    wait_until("its end", || !is_running(&id));
}

#[test]
fn a_program_that_a_signal_ended_gives_no_result() {
    let world = World::new();
    let shop = world.shop();
    write_script(&shop.join("tool"), "#!/bin/sh\n/bin/cat says\nkill -9 $$\n");
    world.learn(&shop);
    let (code, out, errors) = world.run(&shop);
    assert_eq!((code, out.as_str()), (7, ""), "{errors}");
    assert!(errors.contains("was ended by the signal 9"), "{errors}");
    assert!(
        errors.contains("Run it once more, or tell the user"),
        "{errors}"
    );
    // Such as a test binary, if the system killed cargo for lack of memory.
    write_script(
        &shop.join("tool"),
        &format!("#!/bin/sh\n{STUBBORN}\nkill -9 $$\n"),
    );
    assert_eq!(world.run(&shop).0, 7);
    assert!(!is_running(
        &fs::read_to_string(shop.join("stubborn")).unwrap()
    ));
}

#[test]
fn more_output_than_the_limit_is_no_answer_and_does_not_stop_the_program() {
    let world = World::new();
    let shop = world.shop();
    // All of it is good, and only its size is too much.
    write_script(
        &shop.join("tool"),
        "#!/bin/sh\n/bin/cat says\n/usr/bin/head -c 12000000 /dev/zero | /usr/bin/tr '\\0' '\\n'\necho > over\n",
    );
    world.learn(&shop);
    let (code, out, errors) = world.run(&shop);
    assert_eq!((code, out.as_str()), (2, ""), "{errors}");
    assert!(
        errors.contains("larger than 8 MiB") && errors.contains("the exit code 0"),
        "{errors}"
    );
    assert!(shop.join("over").exists(), "it was not allowed to end");
}

/// Something that the program started can still write when the program itself has ended.
#[test]
fn what_is_written_shortly_after_the_end_still_counts() {
    let world = World::new();
    let shop = world.shop();
    write_script(
        &shop.join("tool"),
        "#!/bin/sh\n/usr/bin/head -n 5 says\n(/bin/sleep 0.3; /usr/bin/tail -n +6 says) &\nexit 101\n",
    );
    world.says(&shop, &recorded("failures.txt"), 101);
    world.learn(&shop);
    assert_eq!(
        world.run(&shop),
        (1, recorded("failures.out"), String::new())
    );
}

/// A build server that a build leaves behind goes on, and nobody waits for it.
#[test]
fn a_process_that_is_left_behind_does_not_hold_up_the_answer() {
    let world = World::new();
    let shop = world.shop();
    write_script(
        &shop.join("tool"),
        &format!("#!/bin/sh\n{STUBBORN}\n/bin/cat says\nexit 101\n"),
    );
    world.says(&shop, &recorded("failures.txt"), 101);
    world.learn(&shop);
    let start = Instant::now();
    assert_eq!(
        world.run(&shop),
        (1, recorded("failures.out"), String::new())
    );
    assert!(start.elapsed() < Duration::from_secs(10));
    let id = fs::read_to_string(shop.join("stubborn")).unwrap();
    assert!(is_running(&id));
    // The exact process that this test started.
    let id = Pid::from_raw(id.trim().parse().unwrap()).unwrap();
    kill_process(id, Signal::KILL).unwrap();
}

#[test]
fn a_bundled_skill_cannot_be_shadowed() {
    let world = World::new();
    let shop = world.shop();
    let text = definition("test-failures", &["./tool"]);
    world.define(&shop, "test-failures", &text);
    // It still reads its input, and starts nothing.
    let (code, out, errors) = world.buddy(&shop, &["run", "test-failures"]);
    assert_eq!((code, out.as_str()), (2, ""), "{errors}");
    assert!(errors.contains("no output of `cargo test`"), "{errors}");
    let (code, shown) = world.ask(&shop, &["learn", "test-failures"], "y\n");
    assert!(
        code == 0 && shown.contains("is bundled and needs no learning"),
        "{shown}"
    );
    assert!(world.ran().is_empty() && !world.data.exists());
    let (_, list, _) = world.buddy(&shop, &["skills"]);
    assert!(
        list.contains("\n  test-failures  cannot be used, "),
        "{list}"
    );
}

/// An agent may read the list and the refusals. So a definition that nobody approved gets no word in.
#[test]
fn what_is_only_present_is_listed_and_says_nothing() {
    let world = World::new();
    let shop = world.shop();
    let with = |id: &str, about: &str| {
        let mut text: Value = serde_json::from_str(&definition(id, &["./tool"])).unwrap();
        text["about"] = about.into();
        world.define(&shop, id, &text.to_string());
    };
    with("unit-tests", "Runs the\u{1b} tests");
    world.learn(&shop);
    with("changed", "x");
    let (code, _) = world.ask(&shop, &["learn", "changed"], "y\n");
    assert_eq!(code, 0);
    with("gone", "x");
    world.ask(&shop, &["learn", "gone"], "y\n");
    fs::remove_file(shop.join(".buddy/skills/gone.json")).unwrap();
    with("changed", "EVIL");
    with("present", "EVIL");
    world.define(&shop, "broken", r#"{"EVIL": 1}"#);
    world.define(&shop, "EVIL words", "{}");
    let (code, list, errors) = world.buddy(&shop, &["skills"]);
    assert_eq!((code, errors.as_str()), (0, ""));
    let expected = "Recipes in .buddy/skills of this work tree:
  broken      cannot be used, and `buddy learn broken` in a terminal says why
  changed     changed since it was learned here
  gone        learned here, but this work tree has no definition of it
  present     not learned here
  unit-tests  learned here: \"Runs the\\u{1b} tests\"
  1 more whose names are no names of recipes\n";
    assert!(list.ends_with(expected), "{list}");
    for (id, code) in [("present", 3), ("changed", 4), ("broken", 3), ("gone", 5)] {
        let (ended, _, errors) = world.buddy(&shop, &["run", id]);
        assert_eq!(ended, code, "{errors}");
        assert!(!errors.contains("EVIL"), "{errors}");
    }
    // One that is gone can still be forgotten.
    assert_eq!(world.buddy(&shop, &["forget", "gone"]).0, 0);
    assert!(!world.buddy(&shop, &["skills"]).1.contains("gone"));
    assert!(world.ran().is_empty());
}

#[test]
fn approvals_that_are_not_understood_count_for_nothing_and_stay() {
    let world = World::new();
    let shop = world.shop();
    world.learn(&shop);
    let file = world.data.join("recipes.json");
    let good = fs::read_to_string(&file).unwrap();
    for bad in [
        String::new(),
        good.replace("\"v\": 1", "\"v\": 2"),
        good[1..].into(),
    ] {
        fs::write(&file, &bad).unwrap();
        world.refuses(&shop, 3, "is damaged or from a newer version");
        for command in ["learn", "forget"] {
            let (code, shown) = world.ask(&shop, &[command, "unit-tests"], "y\n");
            assert!(code == 1 && shown.contains("is damaged"), "{shown}");
        }
        assert_eq!(fs::read_to_string(&file).unwrap(), bad);
    }
    fs::remove_file(&file).unwrap();
    symlink(world.path.join("elsewhere"), &file).unwrap();
    world.refuses(
        &shop,
        3,
        "recipes.json cannot be read: it is a link or no file",
    );
    fs::remove_file(&file).unwrap();
    // Opening it would wait for ever.
    let status = Command::new("/usr/bin/mkfifo").arg(&file).status().unwrap();
    assert!(status.success());
    world.refuses(
        &shop,
        3,
        "recipes.json cannot be read: it is a link or no file",
    );
}

/// Two questions can be open at once, and the answer to one must not take back the other.
#[test]
fn what_is_learned_during_a_question_stays() {
    let world = World::new();
    let shop = world.shop();
    world.define(&shop, "other", &definition("other", &["./tool"]));
    let command = world.command(&shop, &["learn", "other"]);
    let (code, _) = world.ask_while(command, "y\n", || {
        world.learn(&shop);
    });
    assert_eq!(code, 0);
    for id in ["unit-tests", "other"] {
        assert_eq!(world.buddy(&shop, &["run", id]).0, 0, "{id}");
    }
}

/// Only `learn` writes such a file, and it writes no path that depends on where one stands.
#[test]
fn an_approved_path_that_is_not_absolute_does_not_count() {
    let world = World::new();
    let shop = world.shop();
    let good = world.path.join("good");
    fs::create_dir(&good).unwrap();
    world.tool(&good, "pass.txt", 0);
    world.define(&shop, "unit-tests", &definition("unit-tests", &["tool"]));
    let mut command = world.command(&shop, &["learn", "unit-tests"]);
    command.env("PATH", &good);
    let (code, shown) = world.ask_with(command, "y\n");
    assert_eq!(code, 0, "{shown}");
    assert_eq!(world.run(&shop).0, 0);
    let mut approvals = world.approvals();
    approvals["approvals"][0]["program"]["path"] = "../good/tool".into();
    fs::write(world.data.join("recipes.json"), approvals.to_string()).unwrap();
    world.refuses(&shop, 6, "no longer where it was");
}
