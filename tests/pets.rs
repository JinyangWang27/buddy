//! Runs the real binary to check `buddy pet add`. How a pet is drawn and which sheets are refused is checked in
//! `frames.rs`.

mod sheet;
#[cfg(unix)]
mod terminal;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use image_webp::{ColorType, WebPEncoder};
use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use sheet::{install, png, sheet_size};

const LAYOUT: &str = "A sheet is a PNG or a lossless WebP with a transparent background, 1536 pixels wide, with 9 to \
                      17 rows of 208 pixels. No pet was added\n";

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_buddy"));
    command
        .args(args)
        .env("BUDDY_HOME", home)
        // Nothing of the person who runs the tests is found.
        .env("HOME", home);
    command
}

fn run(home: &Path, args: &[&str]) -> Output {
    command(home, args).stdin(Stdio::null()).output().unwrap()
}

fn ok(home: &Path, args: &[&str]) -> String {
    let output = run(home, args);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{args:?}: {errors}");
    assert_eq!(errors, "", "{args:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// What a command that fails says on stdout and on stderr.
fn fails(home: &Path, args: &[&str]) -> (String, String) {
    let output = run(home, args);
    assert_eq!(output.status.code(), Some(1), "{args:?}");
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (text(output.stdout), text(output.stderr))
}

/// The ID of the pet that views draw.
fn drawn(home: &Path) -> Value {
    let status: Value = serde_json::from_str(&ok(home, &["status", "--json"])).unwrap();
    status["looks"]["drawn"]["id"].clone()
}

/// One block of this shade in the first frame of the idle row.
fn pixels(shade: u8) -> Vec<u8> {
    let (width, height) = sheet_size(9);
    let is_drawn = |i: u32| i % width < 90 && i / width < 90;
    let pixel = |i| {
        if is_drawn(i) {
            [shade, shade, shade, 255]
        } else {
            [0; 4]
        }
    };
    (0..width * height).flat_map(pixel).collect()
}

fn own_sheet(shade: u8) -> Vec<u8> {
    png(&pixels(shade), sheet_size(9))
}

fn webp(shade: u8) -> Vec<u8> {
    let (width, height) = sheet_size(9);
    let mut file = Vec::new();
    WebPEncoder::new(&mut file)
        .encode(&pixels(shade), width, height, ColorType::Rgba8)
        .unwrap();
    file
}

/// A folder for downloads, and a data directory that is not there yet beside it.
struct Place(TempDir);

impl Place {
    fn new() -> Self {
        let place = Self(tempdir().unwrap());
        fs::create_dir(place.downloads()).unwrap();
        place
    }

    fn downloads(&self) -> std::path::PathBuf {
        self.0.path().join("down loads")
    }

    fn home(&self) -> std::path::PathBuf {
        self.0.path().join("home")
    }

    /// Puts a file into the downloads and returns its path.
    fn download(&self, name: &str, content: &[u8]) -> String {
        let path = self.downloads().join(name);
        fs::write(&path, content).unwrap();
        path.to_str().unwrap().into()
    }

    /// The files of a pet, by their names.
    fn pet(&self, id: &str) -> Vec<(String, Vec<u8>)> {
        let folder = self.home().join("pets").join(id);
        let files = fs::read_dir(folder).unwrap().map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, fs::read(entry.path()).unwrap())
        });
        let mut files: Vec<_> = files.collect();
        files.sort();
        files
    }
}

fn manifest(sheet: &str) -> (String, Vec<u8>) {
    let text = format!("{{\"spritesheetPath\":\"{sheet}\"}}\n");
    ("pet.json".into(), text.into())
}

fn shown(id: &str) -> String {
    format!(
        "Buddy looks like your own pet {id} on this device. Open views follow, except those with a pet or species of \
         their own.\n"
    )
}

#[test]
fn a_sheet_is_copied_and_shown_under_the_name_of_its_file() {
    for (name, sheet, id, copy) in [
        (
            "spritesheet.png",
            own_sheet(9),
            "spritesheet",
            "spritesheet.png",
        ),
        // What the file holds counts, and not how it is called.
        ("Levey (1).png", webp(9), "Levey-1", "spritesheet.webp"),
        ("\u{9f99}.png", own_sheet(9), "my-pet", "spritesheet.png"),
    ] {
        let place = Place::new();
        let home = place.home();
        // Another pet and another look do not keep it from being shown.
        install(&home, "other", "sheet.png", &own_sheet(1));
        ok(&home, &["look", "--species=ember"]);
        let file = place.download(name, &sheet);
        let folder = home.join("pets").join(id);
        let expected = format!("Your own pet {id} is now in {folder:?}.\n{}", shown(id));
        assert_eq!(ok(&home, &["pet", "add", &file]), expected);
        assert_eq!(
            place.pet(id),
            [manifest(copy), (copy.into(), sheet.clone())]
        );
        assert_eq!(drawn(&home), id);
        assert_eq!(fs::read(&file).unwrap(), sheet);
        // Nothing about it gets into the logs.
        assert!(!home.join("events").exists());
        // Once more is no change, and no question.
        ok(&home, &["look", "--species=ember"]);
        let expected = format!("Your own pet {id} has this sheet already.\n{}", shown(id));
        assert_eq!(ok(&home, &["pet", "add", &file]), expected);
        assert_eq!(drawn(&home), id);
    }
}

#[test]
fn a_folder_with_a_pet_is_taken_without_what_buddy_does_not_use() {
    let place = Place::new();
    let home = place.home();
    let sheet = webp(9);
    // `install` makes a folder like the one from Codex.
    let codex = place.downloads();
    install(&codex, "tiny.cat", "art.webp", &sheet);
    fs::write(codex.join("pets/tiny.cat/notes.txt"), "mine").unwrap();
    let folder = codex.join("pets/tiny.cat");
    ok(&home, &["pet", "add", folder.to_str().unwrap()]);
    let files = [
        manifest("spritesheet.webp"),
        ("spritesheet.webp".into(), sheet),
    ];
    assert_eq!(place.pet("tiny-cat"), files);
    assert_eq!(drawn(&home), "tiny-cat");
    // The folder one is in has a name as well.
    let output = command(&home, &["pet", "add", "."])
        .current_dir(&folder)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert!(said.starts_with("Your own pet tiny-cat has this sheet already."));
}

#[test]
fn what_is_no_pet_is_refused_and_changes_nothing() {
    let place = Place::new();
    let home = place.home();
    ok(&home, &["look", "--species=ember"]);
    let small = png(&[255; 40 * 40 * 4], (40, 40));
    let clear = png(&[0; 1536 * 1872 * 4], sheet_size(9));
    let opaque = png(&vec![255; 1536 * 1872 * 4], sheet_size(9));
    for (name, content, why) in [
        (
            "a.png",
            &b"GIF89a"[..],
            "is damaged, or neither PNG nor WebP",
        ),
        ("b.png", &small, "has the wrong size, 40 by 40 pixels"),
        ("c.png", &opaque, "has no transparent background"),
    ] {
        let file = place.download(name, content);
        let (said, errors) = fails(&home, &["pet", "add", &file]);
        let expected = format!("buddy pet: {file:?} is no pet: its sprite sheet {why}. {LAYOUT}");
        assert_eq!((said.as_str(), errors), ("", expected));
    }
    let file = place.download("d.png", &clear);
    let (_, errors) = fails(&home, &["pet", "add", &file]);
    let expected = format!("buddy pet: {file:?} is no pet: its idle row is empty. {LAYOUT}");
    assert_eq!(errors, expected);

    let nowhere = place.downloads().join("nowhere.png");
    let (_, errors) = fails(&home, &["pet", "add", nowhere.to_str().unwrap()]);
    let expected = format!("buddy pet: {nowhere:?} is missing. No pet was added\n");
    assert_eq!(errors, expected);
    // A folder that was downloaded cannot bring in a file from elsewhere.
    place.download("secret.png", &own_sheet(9));
    let folder = place.downloads();
    for (manifest, why) in [
        (None, "pet.json is missing"),
        (
            Some("../secret.png"),
            "its sprite sheet is outside its folder",
        ),
        (Some("."), "its sprite sheet is not a file"),
    ] {
        let folder = folder.join("cat");
        fs::create_dir_all(&folder).unwrap();
        if let Some(path) = manifest {
            let text = json!({ "spritesheetPath": path }).to_string();
            fs::write(folder.join("pet.json"), text).unwrap();
        }
        let (_, errors) = fails(&home, &["pet", "add", folder.to_str().unwrap()]);
        let expected = format!("buddy pet: {folder:?} is no pet: {why}. No pet was added\n");
        assert_eq!(errors, expected);
    }
    let file = place.download("good.png", &own_sheet(9));
    for id in ["../up", "a b", ""] {
        let output = run(&home, &["pet", "add", &file, "--id", id]);
        assert_eq!(output.status.code(), Some(2), "{id}");
    }
    assert!(!home.join("pets").exists());
    let said = ok(&home, &["look"]);
    assert_eq!(said, "Buddy looks like the ember on this device.\n");
}

#[test]
fn a_pet_with_the_same_id_is_never_replaced_unasked() {
    let place = Place::new();
    let home = place.home();
    let file = place.download("cat.png", &own_sheet(9));
    install(&home, "cat", "art.png", &own_sheet(1));
    ok(&home, &["look", "--species=ember"]);
    let before = place.pet("cat");
    let (said, errors) = fails(&home, &["pet", "add", &file]);
    let folder = home.join("pets").join("cat");
    let expected = format!(
        "There is a pet cat already, in {folder:?}.\nTo keep it, add this one under another ID with `--id`.\n"
    );
    assert_eq!(said, expected);
    let expected = "buddy pet: nothing was changed, because there is no terminal to ask in.";
    assert!(errors.starts_with(expected), "{errors}");
    assert_eq!(place.pet("cat"), before);
    assert_eq!(drawn(&home), Value::Null);

    // Beside it.
    ok(&home, &["pet", "add", &file, "--id=cat-2"]);
    assert_eq!(place.pet("cat"), before);
    assert_eq!(drawn(&home), "cat-2");

    // In its place. What Buddy did not write stays.
    fs::write(folder.join("notes.txt"), "mine").unwrap();
    let said = ok(&home, &["pet", "add", &file, "--yes"]);
    let expected = format!("Your own pet cat is now in {folder:?}.\n{}", shown("cat"));
    assert_eq!(said, expected);
    let files = [
        ("art.png".into(), own_sheet(1)),
        ("notes.txt".into(), b"mine".to_vec()),
        manifest("spritesheet.png"),
        ("spritesheet.png".into(), own_sheet(9)),
    ];
    assert_eq!(place.pet("cat"), files);
    // New artwork for it, in the other format.
    let file = place.download("cat.webp", &webp(5));
    fails(&home, &["pet", "add", &file]);
    ok(&home, &["pet", "add", &file, "--yes"]);
    assert!(place.pet("cat").contains(&manifest("spritesheet.webp")));
}

#[test]
fn a_folder_made_by_hand_is_filled_without_a_question() {
    let place = Place::new();
    let home = place.home();
    let folder = home.join("pets").join("cat");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("cat.png"), own_sheet(9)).unwrap();
    let file = place.download("cat.png", &own_sheet(9));
    ok(&home, &["pet", "add", &file]);
    assert_eq!(place.pet("cat").len(), 3);
    assert_eq!(drawn(&home), "cat");
}

#[cfg(unix)]
#[test]
fn only_a_yes_replaces_a_pet() {
    use std::io::Write;

    for (keys, is_replaced) in [("y\n", true), ("\n", false), ("n\n", false)] {
        let place = Place::new();
        let home = place.home();
        install(&home, "cat", "spritesheet.png", &own_sheet(1));
        ok(&home, &["look", "--species=ember"]);
        let before = place.pet("cat");
        let file = place.download("cat.png", &own_sheet(9));
        let (mut child, tty, mut master, output) =
            terminal::spawn_asking(command(&home, &["pet", "add", &file]), (100, 20));
        assert!(terminal::wait_for_question(&output, &tty), "no question");
        master.write_all(keys.as_bytes()).unwrap();
        assert!(terminal::wait(&mut child).success());
        assert_eq!(place.pet("cat") != before, is_replaced, "{keys:?}");
        assert_eq!(drawn(&home) == "cat", is_replaced, "{keys:?}");
    }
}

/// The folder of a pet may lead to where the pet is made. Then the question names that place.
#[cfg(unix)]
#[test]
fn a_folder_behind_a_link_is_told_by_its_real_place() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    let home = place.home();
    let file = place.download("cat.png", &own_sheet(9));
    install(&place.downloads(), "real", "art.png", &own_sheet(1));
    let real = fs::canonicalize(place.downloads().join("pets/real")).unwrap();
    fs::create_dir_all(home.join("pets")).unwrap();
    symlink(&real, home.join("pets/cat")).unwrap();
    let (said, _) = fails(&home, &["pet", "add", &file]);
    let expected = format!("There is a pet cat already, in {real:?}.\n");
    assert!(said.starts_with(&expected), "{said}");
    // A folder to add keeps the name it was given.
    let link = place.downloads().join("linked");
    symlink(&real, &link).unwrap();
    let said = ok(&home, &["pet", "add", link.to_str().unwrap()]);
    assert!(said.starts_with("Your own pet linked is now in "), "{said}");
}

#[test]
fn a_failure_leaves_nothing_that_looks_like_a_pet() {
    let place = Place::new();
    let home = place.home();
    let file = place.download("cat.png", &own_sheet(9));
    // Nothing can take the place of a folder that is not empty.
    let folder = home.join("pets").join("cat");
    fs::create_dir_all(folder.join("pet.json/inside")).unwrap();
    let (said, errors) = fails(&home, &["pet", "add", &file, "--yes"]);
    assert_eq!(said, "");
    let expected = format!("buddy pet: cannot write the pet cat into {folder:?}: ");
    assert!(errors.starts_with(&expected), "{errors}");
    let names = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name());
    assert_eq!(names.collect::<Vec<_>>(), ["pet.json"]);
}

/// A file of the pet that is a link is replaced itself, and never what it leads to.
#[cfg(unix)]
#[test]
fn a_file_that_is_a_link_is_replaced_itself_and_only_the_user_can_read_the_files() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let place = Place::new();
    let home = place.home();
    let file = place.download("cat.png", &own_sheet(9));
    let outside = place.download("outside", b"keep");
    let folder = home.join("pets").join("cat");
    fs::create_dir_all(&folder).unwrap();
    for name in ["pet.json", "spritesheet.png"] {
        symlink(&outside, folder.join(name)).unwrap();
    }
    ok(&home, &["pet", "add", &file, "--yes"]);
    assert_eq!(fs::read(&outside).unwrap(), b"keep");
    for name in ["pet.json", "spritesheet.png"] {
        let metadata = fs::symlink_metadata(folder.join(name)).unwrap();
        assert!(metadata.is_file(), "{name}");
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600, "{name}");
    }

    // Behind a link to a disk that is away, nothing is made.
    let away = place.0.path().join("away");
    let link = place.0.path().join("link");
    symlink(&away, &link).unwrap();
    let (said, errors) = fails(&link, &["pet", "add", &file]);
    assert_eq!(said, "");
    assert!(
        errors.contains("leads to something that is not there"),
        "{errors}"
    );
    assert!(!away.exists());
}
