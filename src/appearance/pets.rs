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
    /// Add the sheet to the pet with this ID, for the form with this key, such as `evolved`. It shows from that form
    /// on, up to the next one that has a sheet too.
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
    if form.is_some() {
        load(Some(&store), &id, &FORMS[0]).map_err(|why| {
            refused(format!(
                "{why}. Only a pet that is there can get a sheet for a form"
            ))
        })?;
    }
    let folder = folder(&store, &id);
    let change = change(&store, &id, form, &sheet).map_err(refused)?;
    let is_new = change.is_some();
    if let Some(change) = change {
        if !request.yes
            && let Some([why, question]) = &change.question
        {
            say(why)?;
            if !confirm(question)? {
                return say("Nothing was changed.");
            }
        }
        put(&store, &id, form, &sheet, &change, request.yes).map_err(|e| {
            io::Error::other(format!("cannot write the pet {id} into {folder:?}: {e}"))
        })?;
    }
    say(&match (form, is_new) {
        (None, true) => format!("Your own pet {id} is now in {folder:?}."),
        (None, false) => format!("Your own pet {id} has this sheet already."),
        (Some(Form { title, .. }), true) => {
            format!("Your own pet {id} has a sheet for the form {title} now, in {folder:?}.")
        }
        (Some(Form { title, .. }), false) => {
            format!("Your own pet {id} has this sheet for the form {title} already.")
        }
    })?;
    if let Some(form) = form {
        let mut reader = store.reader();
        reader.poll();
        if form.level > evolution(reader.logs()).form().level {
            let title = form.title;
            say(&format!(
                "It shows from the form {title} on, which your Buddy does not have yet."
            ))?;
        }
    }
    look::choose(&store, &DeviceLook::Pet { id })
}

/// What a new sheet changes in the folder of a pet.
struct Change {
    files: [(String, Vec<u8>); 2],
    /// If something would be replaced, what that is, and the question whether to do so.
    question: Option<[String; 2]>,
}

/// Works out what to write, for the main sheet or for that of a form. `None` if the pet has this sheet already. Fails
/// if it would take the place of a file that the pet uses for something else.
fn change(
    store: &Store,
    id: &str,
    form: Option<&Form>,
    sheet: &[u8],
) -> Result<Option<Change>, String> {
    let read = |name: &str, longest| store.pet_file(id, name, longest);
    // A new pet has none, and one that makes no sense is replaced with its main sheet.
    let manifest = Manifest::read(read);
    let present = manifest.as_ref().ok().and_then(|pet| match form {
        Some(form) => pet.sheet_of(form),
        None => Some(pet.main.clone()),
    });
    let present = present.and_then(|name| read(&name, sheet::LONGEST_SHEET).ok());
    if present.is_some_and(|present| present == sheet) {
        return Ok(None);
    }
    let folder = folder(store, id);
    let in_use = manifest.as_ref().map(|pet| pet.in_use_beside(form));
    let in_use = in_use.unwrap_or_default();
    let files = match form {
        Some(form) => sheet::files_for_form(sheet.into(), form, manifest?),
        None => sheet::files(sheet.into(), manifest.ok().as_ref()),
    };
    let files = files.map_err(|e| e.to_string())?;
    let name = &files[0].0;
    // Whatever leads to the same file, so also a link or the same name in capital letters.
    let file = fs::canonicalize(folder.join(name)).ok();
    let is_it = |other: &str| file.is_some() && fs::canonicalize(folder.join(other)).ok() == file;
    if let Some((_, what)) = in_use.iter().find(|(other, _)| is_it(other)) {
        return Err(format!(
            "{name} in {folder:?} is {what} of the pet {id}, which is never replaced this way. Give that file another \
             name, also in its pet.json"
        ));
    }
    let is_there = |name: &str| fs::symlink_metadata(folder.join(name)).is_ok();
    let question = match form {
        Some(_) => is_there(name).then(|| {
            [
                format!("There is a file {name} already, in {folder:?}."),
                format!("Replace the file {name}?"),
            ]
        }),
        None => files.iter().any(|(name, _)| is_there(name)).then(|| {
            [
                format!(
                    "There is a pet {id} already, in {folder:?}.\nTo keep it, add this one under another ID with \
                     `--id`."
                ),
                format!("Replace the pet {id}?"),
            ]
        }),
    };
    Ok(Some(Change { files, question }))
}

/// Writes what the user agreed to. Only one at a time, so each works with the `pet.json` of the one before. Nobody
/// holds the lock during a question.
fn put(
    store: &Store,
    id: &str,
    form: Option<&Form>,
    sheet: &[u8],
    agreed: &Change,
    is_agreed: bool,
) -> io::Result<()> {
    let _lock = store.lock_pets()?;
    let Some(now) = change(store, id, form, sheet).map_err(io::Error::other)? else {
        // Another one has added the same sheet meanwhile.
        return Ok(());
    };
    if !is_agreed && now.question.is_some() && now.question != agreed.question {
        return Err(io::Error::other(
            "it has changed meanwhile. Nothing was changed",
        ));
    }
    store.put_pet(id, &now.files)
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
