//! The command `buddy pet`: brings a pet of the user's own into the data directory. What a sheet has to be is in
//! `sheet`, and which pet is drawn is decided in `choice`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};

use crate::base::files::{read_file, read_inside};
use crate::base::stdio::{confirm, say};
use crate::companion::form::{FORMS, Form};
use crate::store::Store;

use super::choice::{DeviceLook, load};
use super::form::evolution;
use super::look;
use super::sheet::{self, Manifest};

#[derive(Subcommand)]
pub enum Action {
    /// Check a sprite sheet, copy it into the data directory and show the pet in every view on this device. The file
    /// you name stays as it is, and nothing leaves this device. With `--form`, a pet that is there gets the sheet for
    /// one of its forms.
    Add(Add),
}

#[derive(Args)]
pub struct Add {
    /// A PNG or lossless WebP in the layout of ChatGPT and Codex pets, or a folder with a `pet.json` that names one.
    #[arg(value_name = "FILE")]
    source: PathBuf,
    /// What to call the pet in `buddy look --pet`, with letters, digits, `-` and `_`. Without it, the name of the file.
    #[arg(long, value_name = "ID", value_parser = id)]
    id: Option<String>,
    /// Add the sheet to the pet with this ID, for the form with this key, such as `evolved`. It shows from that form on,
    /// up to the next one that has a sheet too.
    // Checked later, because a key that no form has is no usage error, as for `buddy evolve`.
    #[arg(long, value_name = "KEY", requires = "id")]
    form: Option<String>,
    /// Agree in advance to replace a pet with the same ID, or the file for the same form.
    #[arg(long)]
    yes: bool,
}

/// For a file whose name has nothing that an ID may have.
const UNNAMED: &str = "my-pet";

const LAYOUT: &str = "A sheet is a PNG or a lossless WebP with a transparent background, 1536 pixels wide, with 9 to \
                      17 rows of 208 pixels";

pub fn run(action: &Action) -> io::Result<()> {
    match action {
        Action::Add(request) => add(request),
    }
}

fn id(text: &str) -> Result<String, &'static str> {
    sheet::is_id(text)
        .then(|| text.into())
        .ok_or("expected up to 64 letters, digits, - and _")
}

fn add(request: &Add) -> io::Result<()> {
    let form = request.form.as_deref().map(form).transpose()?;
    let store = Store::open()?;
    let source = &request.source;
    let what = if form.is_some() { "sheet" } else { "pet" };
    let refused = |why| io::Error::other(format!("{why}. No {what} was added"));
    let sheet = find(source).map_err(refused)?;
    sheet::parse(&sheet)
        .map_err(|why| refused(format!("{source:?} is no pet: {why}. {LAYOUT}")))?;
    let id = request.id.clone().or_else(|| name(source));
    let id = id.unwrap_or_else(|| UNNAMED.into());
    let is_changed = match form {
        Some(form) => add_for_form(&store, &id, form, sheet, request.yes)?,
        None => add_main(&store, &id, sheet, request.yes)?,
    };
    if !is_changed {
        return say("Nothing was changed.");
    }
    look::choose(&store, &DeviceLook::Pet { id })
}

/// Puts the main sheet of a pet in place, and the pet with it if it is new. Returns whether the user agreed.
fn add_main(store: &Store, id: &str, sheet: Vec<u8>, is_agreed: bool) -> io::Result<bool> {
    let read = |name: &str, longest| store.pet_file(id, name, longest);
    if sheet::find_sheet(read).is_ok_and(|present| present == sheet) {
        say(&format!("Your own pet {id} has this sheet already."))?;
        return Ok(true);
    }
    let folder = folder(store, id);
    let files = sheet::files(sheet, Manifest::read(read).ok().as_ref())?;
    if !is_agreed && files.iter().any(|(name, _)| is_there(&folder, name)) {
        say(&format!(
            "There is a pet {id} already, in {folder:?}.\nTo keep it, add this one under another ID with `--id`."
        ))?;
        if !confirm(&format!("Replace the pet {id}?"))? {
            return Ok(false);
        }
    }
    put(store, id, &folder, &files)?;
    say(&format!("Your own pet {id} is now in {folder:?}."))?;
    Ok(true)
}

/// The same for the sheet of one form of a pet that is there.
fn add_for_form(
    store: &Store,
    id: &str,
    form: &'static Form,
    sheet: Vec<u8>,
    is_agreed: bool,
) -> io::Result<bool> {
    let title = form.title;
    let refused = |why| io::Error::other(format!("{why}. No sheet was added"));
    // Its main sheet is what the other forms show, so it has to be one.
    load(Some(store), id, &FORMS[0]).map_err(|why| {
        refused(format!(
            "{why}. Only a pet that is there can get a sheet for a form"
        ))
    })?;
    let read = |name: &str, longest| store.pet_file(id, name, longest);
    let manifest = Manifest::read(read).map_err(refused)?;
    let present = manifest.sheet_of(form);
    let present = present.and_then(|name| read(&name, sheet::LONGEST_SHEET).ok());
    if present.is_some_and(|present| present == sheet) {
        say(&format!(
            "Your own pet {id} has this sheet for the form {title} already."
        ))?;
    } else {
        let folder = folder(store, id);
        let main = folder.join(&manifest.main);
        let files = sheet::files_for_form(sheet, form, manifest)?;
        let name = &files[0].0;
        // Whatever leads to the same file, so also a link or the same name in capital letters.
        let is_main = fs::canonicalize(folder.join(name))
            .is_ok_and(|file| fs::canonicalize(main).is_ok_and(|main| main == file));
        if is_main {
            return Err(refused(format!(
                "{name} in {folder:?} is the main sheet of the pet {id}, which is never replaced this way. Give that \
                 file another name, also in its pet.json"
            )));
        }
        if !is_agreed && is_there(&folder, name) {
            say(&format!("There is a file {name} already, in {folder:?}."))?;
            if !confirm(&format!("Replace the file {name}?"))? {
                return Ok(false);
            }
        }
        put(store, id, &folder, &files)?;
        say(&format!(
            "Your own pet {id} has a sheet for the form {title} now, in {folder:?}."
        ))?;
    }
    let mut reader = store.reader();
    reader.poll();
    if form.level > evolution(reader.logs()).form().level {
        say(&format!(
            "It shows from the form {title} on, which your Buddy does not have yet."
        ))?;
    }
    Ok(true)
}

/// The form with this key, if it can have a sheet of its own.
fn form(key: &str) -> io::Result<&'static Form> {
    let form = Form::from_key(key).filter(|form| **form != FORMS[0]);
    form.ok_or_else(|| {
        let why = match key == FORMS[0].key {
            true => format!("a {key} always has the main sheet, which is added without `--form`"),
            false => "no form has this key".into(),
        };
        let keys: Vec<_> = FORMS[1..].iter().map(|form| form.key).collect();
        let keys = keys.join(", ");
        io::Error::other(format!("{why}. Those with a sheet of their own are {keys}"))
    })
}

/// Where the files of a pet are. They may belong to something else behind a link, so the user has to see that place.
fn folder(store: &Store, id: &str) -> PathBuf {
    let folder = store.pet_folder(id);
    match folder.is_symlink() {
        true => fs::canonicalize(&folder).unwrap_or(folder),
        false => folder,
    }
}

fn is_there(folder: &Path, name: &str) -> bool {
    fs::symlink_metadata(folder.join(name)).is_ok()
}

fn put(store: &Store, id: &str, folder: &Path, files: &[(String, Vec<u8>)]) -> io::Result<()> {
    store
        .put_pet(id, files)
        .map_err(|e| io::Error::other(format!("cannot write the pet {id} into {folder:?}: {e}")))
}

/// The file with the sheet, from the file or folder the user named.
fn find(source: &Path) -> Result<Vec<u8>, String> {
    if source.is_dir() {
        // It may have been downloaded, so what it names has to be in it.
        return sheet::find_sheet(|name, longest| read_inside(source, name, longest))
            .map_err(|why| format!("{source:?} is no pet: {why}"));
    }
    read_file(source, sheet::LONGEST_SHEET).map_err(|why| format!("{source:?} {why}"))
}

/// The ID that a file or folder suggests.
fn name(source: &Path) -> Option<String> {
    if !source.is_dir() {
        return sheet::id_from(&source.file_stem()?.to_string_lossy());
    }
    // `.` has a name too.
    let folder = match source.file_name() {
        Some(_) => source.into(),
        None => fs::canonicalize(source).ok()?,
    };
    sheet::id_from(&folder.file_name()?.to_string_lossy())
}
