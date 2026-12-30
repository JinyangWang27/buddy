//! How Buddy runs git, whatever the user's settings, logins and language are.

use std::fs;
#[cfg(unix)]
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::net::TcpListener;
#[cfg(unix)]
use std::process::Command;
#[cfg(unix)]
use std::sync::mpsc::{Receiver, channel};
#[cfg(unix)]
use std::thread;
#[cfg(unix)]
use std::time::{Duration, Instant};

use super::world::{Device, OTHER, World, line, output};
#[cfg(unix)]
use super::world::{failure, script, spawn, with_news};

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
