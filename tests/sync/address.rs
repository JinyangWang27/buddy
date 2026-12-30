//! `buddy sync git <URL>` and `buddy sync off`: which repository a device uses, and what is known of the one before.

use std::fs;

use serde_json::{Value, json};

use super::world::{LACKS, NOT_OURS, World, files, line, output};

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
