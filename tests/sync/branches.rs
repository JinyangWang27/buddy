//! The branches in the repository: a device's own, the default one, and who gets there first.

#[cfg(unix)]
use std::fs;
use std::thread;

#[cfg(unix)]
use serde_json::Value;

#[cfg(unix)]
use super::world::{Git, failure, files, parsed, script, spawn, wait_until};
use super::world::{NOT_OURS, OTHER, World, line, output};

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
