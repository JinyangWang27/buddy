//! The command `buddy pet`: brings a pet of the user's own into the data directory. What a sheet has to be is in
//! `sheet`, and which pet is drawn is decided in `choice`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand};

use crate::base::files::{read_file, read_inside};
use crate::base::stdio::{confirm, say};
use crate::store::Store;

use super::choice::DeviceLook;
use super::look;
use super::sheet;

#[derive(Subcommand)]
pub enum Action {
    /// Check a sprite sheet, copy it into the data directory and show the pet in every view on this device. The file
    /// you name stays as it is, and nothing leaves this device.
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
    /// Agree in advance to replace a pet with the same ID.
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
    let store = Store::open()?;
    let source = &request.source;
    let refused = |why| io::Error::other(format!("{why}. No pet was added"));
    let sheet = find(source).map_err(refused)?;
    sheet::parse(&sheet)
        .map_err(|why| refused(format!("{source:?} is no pet: {why}. {LAYOUT}")))?;
    let id = request.id.clone().or_else(|| name(source));
    let id = id.unwrap_or_else(|| UNNAMED.into());

    let mut folder = store.pet_folder(&id);
    // The files may belong to something else then, so the user has to see where they are.
    if folder.is_symlink() {
        folder = fs::canonicalize(&folder).unwrap_or(folder);
    }
    let present = sheet::find_sheet(|name, longest| store.pet_file(&id, name, longest));
    if present.is_ok_and(|present| present == sheet) {
        say(&format!("Your own pet {id} has this sheet already."))?;
    } else {
        let files = sheet::files(sheet)?;
        let is_there = |(name, _): &(&str, _)| fs::symlink_metadata(folder.join(name)).is_ok();
        if !request.yes && files.iter().any(is_there) {
            say(&format!(
                "There is a pet {id} already, in {folder:?}.\nTo keep it, add this one under another ID with `--id`."
            ))?;
            if !confirm(&format!("Replace the pet {id}?"))? {
                return say("Nothing was changed.");
            }
        }
        store.put_pet(&id, &files).map_err(|e| {
            io::Error::other(format!("cannot write the pet {id} into {folder:?}: {e}"))
        })?;
        say(&format!("Your own pet {id} is now in {folder:?}."))?;
    }
    look::choose(&store, &DeviceLook::Pet { id })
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
