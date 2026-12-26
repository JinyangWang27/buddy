//! The recipes of a repository and the user's approval of them: `buddy learn`, `buddy forget` and `buddy skills`,
//! and what `buddy run` has to check before it starts one.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::events::clean;
use crate::files::read_plain_if_any;
use crate::program::{can_run, on_path};
use crate::recipe::{
    self, Approval, Approvals, Found, LONGEST, Recipe, Reducer, quoted, shortened,
};
use crate::repository::Repository;
use crate::stdio;
use crate::store::Store;

/// Where the definitions are, from the root of the work tree.
const FOLDER: [&str; 2] = [".buddy", "skills"];
/// Files of that folder that are looked at.
const MOST_FILES: usize = 1000;
/// Of the terminal for which the question is laid out, with 24 lines.
const COLUMNS: usize = 80;
/// The end of a refusal that only the user can do something about. Agents read these.
const TELL: &str = "If you are an agent, tell the user, because you cannot change that";
const NO_WINDOWS: &str = "recipes do not work on Windows yet";

/// Why a recipe does not run. Nothing was started.
pub enum Refusal {
    NotLearned(String),
    Changed(String),
    /// There is no repository or no definition that could be meant.
    NotHere(String),
    /// The program that was approved cannot be started.
    NoProgram(String),
}

/// A recipe that may run here, with all that was checked. What the file says from now on makes no difference.
pub struct Approved {
    pub recipe: Recipe,
    pub program: PathBuf,
    /// The work tree the caller stands in. It runs there.
    pub root: PathBuf,
}

/// Checks everything that has to be so before a recipe may run. No text of a definition that was not approved gets
/// into a refusal, because an agent reads it.
pub fn approved(id: &str) -> Result<Approved, Refusal> {
    if cfg!(not(unix)) {
        return Err(Refusal::NotHere(format!(
            "{NO_WINDOWS}. Run the command of the definition itself"
        )));
    }
    let repository = here().map_err(|e| {
        Refusal::NotHere(format!(
            "{e}. Call this in the repository that has the recipe. If this is the one, and you are an agent, tell \
             the user"
        ))
    })?;
    let definition = definition(&repository, id)
        .map_err(|e| Refusal::NotHere(format!("{e}. {TELL}")))?
        .ok_or_else(|| {
            Refusal::NotHere(format!(
                "there is no skill {id}: it is not bundled, and this work tree has no file {}. `buddy skills` \
                 lists those that are there. If none of them is the one you were told to run, tell the user",
                file_of(id).display()
            ))
        })?;
    let how = format!(
        "The user can look at it and approve it with `buddy learn {id}` in a terminal. If you are an agent, tell the \
         user, and do not try it yourself: it needs a person at a terminal"
    );
    let unknown = |e: String| Refusal::NotLearned(format!("{e}. {TELL}"));
    let store = Store::open().map_err(|e| unknown(e.to_string()))?;
    let approvals = load(&store, &repository).map_err(unknown)?;
    let key = key(&repository).map_err(unknown)?;
    let approval = approvals.of(key, id).ok_or_else(|| {
        Refusal::NotLearned(format!(
            "the recipe {id} was not learned for this repository on this device. {how}"
        ))
    })?;
    // Byte for byte. What was read here is what runs.
    if approval.definition != definition {
        return Err(Refusal::Changed(format!(
            "the definition of {id} is not the one that was learned here. {how}"
        )));
    }
    let recipe = recipe::parse(id, &definition).map_err(|_| {
        Refusal::Changed(format!(
            "this version of Buddy does not understand the definition of {id}. {how}"
        ))
    })?;
    let program = program_of(&repository, approval, &recipe, &how)?;
    Ok(Approved {
        recipe,
        program,
        root: repository.root,
    })
}

/// The program that was approved, if it still is what it was. `how` says what the user can do.
fn program_of(
    repository: &Repository,
    approval: &Approval,
    recipe: &Recipe,
    how: &str,
) -> Result<PathBuf, Refusal> {
    let id = &approval.id;
    match (&approval.program, recipe.command[0].contains('/')) {
        (None, true) => in_repository(repository, &recipe.command[0])
            .map_err(|e| Refusal::NoProgram(format!(
                "the program of {id} cannot be started: {e}. See whether it has to be built or restored in this work \
                 tree, or tell the user"
            ))),
        (Some(found), false) => {
            let path = PathBuf::from(&found.path);
            let target = fs::canonicalize(&path);
            if !path.is_absolute() || target.is_err() || !can_run(&path) {
                return Err(Refusal::NoProgram(format!(
                    "the program of {id} is no longer where it was when the recipe was learned, at {}. {how}",
                    clean(&path.display().to_string())
                )));
            }
            // Also if a worktree was added since, where it is.
            if target.is_ok_and(|target| {
                target != Path::new(&found.leads_to) || repository.holds(&target)
            }) {
                return Err(Refusal::Changed(format!(
                    "the program of {id} leads to another file than when the recipe was learned, or that file is in the repository by now, at {}. {how}",
                    clean(&path.display().to_string())
                )));
            }
            Ok(path)
        }
        _ => Err(Refusal::NotLearned(format!(
            "the approval of {id} does not fit its definition. {how}"
        ))),
    }
}

/// Shows a recipe to the user and keeps the approval if they agree.
pub fn learn(id: &str) -> io::Result<()> {
    if Reducer::of(id).is_some() {
        return stdio::say(&format!(
            "{id} is bundled and needs no learning: pipe the output into `buddy run {id}`."
        ));
    }
    if cfg!(not(unix)) {
        return Err(io::Error::other(NO_WINDOWS));
    }
    // Before anything is looked at. There is no way to agree in advance, or an agent could teach itself.
    if !stdio::has_person() {
        return Err(io::Error::other(
            "nothing was learned, because there is no terminal to ask in. Only a person can teach a recipe, so run \
             this in a terminal",
        ));
    }
    let store = Store::open()?;
    let repository = here().map_err(io::Error::other)?;
    let known = load(&store, &repository).map_err(io::Error::other)?;
    let key = key(&repository).map_err(io::Error::other)?;
    let file = file_of(id);
    let about = |e: String| io::Error::other(format!("{}: {e}", file.display()));
    let definition = definition(&repository, id)
        .and_then(|found| found.ok_or_else(|| "it is not there".into()))
        .map_err(about)?;
    let recipe = recipe::parse(id, &definition).map_err(about)?;
    let (program, pinned) = resolve(&repository, &recipe.command[0]).map_err(about)?;
    let approval = Approval {
        repository: key.into(),
        id: id.into(),
        definition,
        program: pinned,
    };
    let old = known.of(key, id);
    if old == Some(&approval) {
        return stdio::say(&format!("{id} is learned here already."));
    }
    let mut text = String::new();
    if let Some(old) = old {
        text += "It was learned here before, as:\n";
        text += &match recipe::parse(id, &old.definition) {
            Ok(recipe) => {
                let program = match &old.program {
                    Some(found) => led(&found.path, &found.leads_to),
                    None => quoted(&recipe.command[0]),
                };
                shown(&recipe, &program)
            }
            Err(_) => "  something that this version of Buddy does not understand\n".into(),
        };
        text += "\nNow it is:\n";
    }
    let path = |path: &Path| clean(&path.display().to_string());
    let target = fs::canonicalize(&program)?;
    let place = led(&program.to_string_lossy(), &target.to_string_lossy());
    text += &shown(&recipe, &place);
    text += &format!(
        "Repository  {}\nWork tree   {}\nDefinition  {}\n",
        path(&repository.common),
        path(&repository.root),
        file.display(),
    );
    stdio::say(&text)?;
    // The rest fits on one screen with the question, whatever the definition holds. All of it is above.
    let lines: usize = text
        .lines()
        .map(|line| line.chars().count().max(1).div_ceil(COLUMNS))
        .sum();
    let arguments = match recipe.command.len() - 1 {
        0 => "none".into(),
        n => format!("{n}, all shown above. Scroll up if you do not see {lines} lines there"),
    };
    let short = |text: &str| shortened(text, 2 * COLUMNS - 50);
    stdio::say(&format!(
        "In short:\nProgram     {}\nLeads to    {}\nArguments   {arguments}\nRepository  {}\n\n\
         If you agree, `buddy run {id}` starts this program in this repository and its\n\
         worktrees, whenever you or an agent calls it, with all your rights and the\n\
         environment of the caller, and without asking again. What the program does\n\
         depends on the code that is there that day. Nothing keeps it inside the\n\
         repository. A changed definition asks again.",
        short(&quoted(&program.to_string_lossy())),
        short(&quoted(&target.to_string_lossy())),
        short(&path(&repository.common)),
    ))?;
    if !stdio::confirm(&format!("Teach {id}?"))? {
        return stdio::say("Nothing was learned.");
    }
    let _lock = store.lock_recipes()?;
    // Another one may have been learned meanwhile.
    let mut approvals = load(&store, &repository).map_err(io::Error::other)?;
    approvals.add(approval);
    store.set_recipes(&serde_json::to_vec_pretty(&approvals)?)?;
    stdio::say(&format!(
        "Learned. `buddy run {id}` runs it, and `buddy forget {id}` takes this back."
    ))
}

/// Takes an approval back. The definition may be gone already.
pub fn forget(id: &str) -> io::Result<()> {
    if Reducer::of(id).is_some() {
        return Err(io::Error::other(format!(
            "{id} is bundled and cannot be forgotten"
        )));
    }
    let store = Store::open()?;
    let repository = here().map_err(io::Error::other)?;
    let key = key(&repository).map_err(io::Error::other)?;
    // Without one, nothing is written.
    if load(&store, &repository)
        .map_err(io::Error::other)?
        .of(key, id)
        .is_none()
    {
        return Err(io::Error::other(format!("{id} was not learned here")));
    }
    let _lock = store.lock_recipes()?;
    let mut approvals = load(&store, &repository).map_err(io::Error::other)?;
    approvals.remove(key, id);
    store.set_recipes(&serde_json::to_vec_pretty(&approvals)?)?;
    stdio::say(&format!(
        "Forgotten. `buddy run {id}` does not run here any more."
    ))
}

/// Lists the bundled skills and the recipes of this repository. An agent may read this, so what a definition says
/// about itself is only shown once it was approved.
pub fn list() -> io::Result<()> {
    let mut lines = vec!["Bundled, for the output of a program in a pipe:".to_owned()];
    for reducer in Reducer::ALL {
        lines.push(format!("  {}  {}", reducer.id(), reducer.about()));
    }
    match here() {
        Err(e) => lines.push(format!("No recipes: {e}")),
        Ok(repository) => {
            let known = Store::open()
                .map_err(|e| e.to_string())
                .and_then(|store| load(&store, &repository));
            lines.extend(recipes_in(&repository, &known.map_err(io::Error::other)?)?);
        }
    }
    if cfg!(not(unix)) {
        lines.push(format!("None of them runs, because {NO_WINDOWS}."));
    }
    stdio::say(&lines.join("\n"))
}

fn recipes_in(repository: &Repository, approvals: &Approvals) -> io::Result<Vec<String>> {
    let key = key(repository).map_err(io::Error::other)?;
    let folder = clean(&FOLDER.join("/"));
    let mut others = 0;
    let mut ids = Vec::new();
    if folder_of(repository).map_err(io::Error::other)? {
        for entry in fs::read_dir(repository.root.join(FOLDER[0]).join(FOLDER[1]))?.take(MOST_FILES)
        {
            let name = entry?.file_name();
            let id = name.to_str().and_then(|name| name.strip_suffix(".json"));
            match id.filter(|id| recipe::is_id(id)) {
                Some(id) => ids.push(id.to_owned()),
                None => others += 1,
            }
        }
    }
    let learned = approvals.in_repository(key).map(|known| known.id.clone());
    ids.extend(learned);
    ids.sort();
    ids.dedup();
    if ids.is_empty() && others == 0 {
        return Ok(vec![format!("No recipes in {folder} of this work tree.")]);
    }
    let mut lines = vec![format!("Recipes in {folder} of this work tree:")];
    let width = ids.iter().map(String::len).max().unwrap_or_default();
    for id in ids {
        let approval = approvals.of(key, &id);
        let found = definition(repository, &id);
        let recipe = |text: &str| recipe::parse(&id, text);
        let state = match (&found, approval) {
            (Ok(Some(text)), Some(approval)) if *text == approval.definition => {
                let recipe = recipe(text).ok();
                // As `buddy run` would see it now.
                let program = recipe
                    .as_ref()
                    .map(|recipe| program_of(repository, approval, recipe, ""));
                match (recipe, program) {
                    (Some(recipe), Some(Ok(_))) if recipe.about.is_empty() => "learned here".into(),
                    (Some(recipe), Some(Ok(_))) => {
                        format!("learned here: {}", quoted(&recipe.about))
                    }
                    (_, Some(Err(Refusal::NotLearned(_)))) => "not learned here".into(),
                    (_, Some(Err(Refusal::NoProgram(_)))) => {
                        "learned here, but its program cannot be started".into()
                    }
                    _ => "changed since it was learned here".into(),
                }
            }
            (Ok(Some(_)), Some(_)) => "changed since it was learned here".into(),
            (Ok(None), _) => "learned here, but this work tree has no definition of it".into(),
            (Ok(Some(text)), None) if recipe(text).is_ok() => "not learned here".into(),
            _ => format!("cannot be used, and `buddy learn {id}` in a terminal says why"),
        };
        lines.push(format!("  {id:width$}  {state}"));
    }
    if others > 0 {
        lines.push(format!(
            "  {others} more whose names are no names of recipes"
        ));
    }
    Ok(lines)
}

fn here() -> Result<Repository, String> {
    let folder = std::env::current_dir()
        .map_err(|e| format!("the working directory cannot be read: {e}"))?;
    Repository::of(&folder)
}

/// What identifies the repository in the approvals.
fn key(repository: &Repository) -> Result<&str, String> {
    let key = repository.common.to_str();
    key.ok_or_else(|| {
        "the path of this repository is no valid UTF-8, so it cannot be remembered".into()
    })
}

/// The approvals of this device. One that lies in the repository could come from there, and has no effect.
fn load(store: &Store, repository: &Repository) -> Result<Approvals, String> {
    let file = store.recipes_path().map_err(|e| e.to_string())?;
    // The nearest part that is there tells where it really is.
    let real = file
        .ancestors()
        .find_map(|path| fs::canonicalize(path).ok());
    if real.is_none_or(|real| repository.holds(&real)) {
        return Err(
            "the data directory of Buddy is inside this repository, and nothing in a repository counts as an \
             approval"
                .into(),
        );
    }
    let place = clean(&file.display().to_string());
    let content = store
        .recipes()
        .map_err(|e| format!("{place} cannot be read: {e}"))?;
    Approvals::parse(content.as_deref()).map_err(|e| {
        format!("{place} is damaged or from a newer version, so nothing in it counts: {e}")
    })
}

fn file_of(id: &str) -> PathBuf {
    let folder: PathBuf = FOLDER.iter().collect();
    folder.join(format!("{id}.json"))
}

/// Whether the folder of the definitions is there. A link could lead out of the repository.
fn folder_of(repository: &Repository) -> Result<bool, String> {
    let mut path = repository.root.clone();
    for part in FOLDER {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return Err(format!("{part} is a link or no folder")),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(format!("{part} cannot be read: {e}")),
        }
    }
    Ok(true)
}

/// Reads the definition once. Whoever calls this uses what it returns, and never the file again.
fn definition(repository: &Repository, id: &str) -> Result<Option<String>, String> {
    if !folder_of(repository)? {
        return Ok(None);
    }
    let content = read_plain_if_any(&repository.root.join(file_of(id)), LONGEST)
        .map_err(|e| format!("the definition cannot be used: {e}"))?;
    let text = content.map(String::from_utf8).transpose();
    text.map_err(|_| "the definition is no valid UTF-8".into())
}

/// Finds the program of a recipe that is about to be learned: where it is, and what the approval keeps of that.
fn resolve(repository: &Repository, name: &str) -> Result<(PathBuf, Option<Found>), String> {
    if name.contains('/') {
        return in_repository(repository, name).map(|path| (path, None));
    }
    let path =
        on_path(name).ok_or_else(|| format!("the program {} is not on your PATH", quoted(name)))?;
    let real = |path: &Path| fs::canonicalize(path).map_err(|e| e.to_string());
    let target = real(&path)?;
    let folder = real(path.parent().unwrap_or(&path))?;
    // It would be that of one work tree, also in the others.
    if repository.holds(&folder) || repository.holds(&target) {
        return Err(format!(
            "your PATH leads into the repository for the program {}. Name it by its path from the root instead, \
             such as \"./bin/tool\"",
            quoted(name)
        ));
    }
    let text = |path: &Path| {
        let text = path.to_str().map(str::to_owned);
        text.ok_or("the path of the program is no valid UTF-8, so it cannot be remembered")
    };
    let found = Found {
        path: text(&path)?,
        leads_to: text(&target)?,
    };
    Ok((path, Some(found)))
}

/// A program that the definition names by its path from the root of the work tree.
fn in_repository(repository: &Repository, name: &str) -> Result<PathBuf, String> {
    // Without `./`, so that it is shown as what it is.
    let path: PathBuf = repository.root.join(name).components().collect();
    let real = fs::canonicalize(&path);
    if Path::new(name).is_absolute()
        || real
            .as_ref()
            .is_ok_and(|real| !real.starts_with(&repository.root))
    {
        return Err(format!("{} leads out of the repository", quoted(name)));
    }
    if real.is_err() || !can_run(&path) {
        return Err(format!(
            "{} is not there or cannot be started",
            quoted(name)
        ));
    }
    Ok(path)
}

/// A program and the file that it is, if it is a link or behind one.
fn led(program: &str, target: &str) -> String {
    if program == target {
        quoted(program)
    } else {
        format!("{}, which leads to {}", quoted(program), quoted(target))
    }
}

/// The command as it will be started, one argument in each line.
fn shown(recipe: &Recipe, program: &str) -> String {
    let mut text = String::new();
    if !recipe.about.is_empty() {
        text += &format!("About       {}\n", quoted(&recipe.about));
    }
    text += &format!("Program     {program}\n");
    let arguments = &recipe.command[1..];
    if arguments.is_empty() {
        text += "Arguments   none\n";
    }
    for (n, argument) in arguments.iter().enumerate() {
        text += &format!("Argument {:<2} {}\n", n + 1, quoted(argument));
    }
    text += &format!(
        "Reducer     {}: {}\nTime limit  {}\n",
        recipe.reducer.id(),
        recipe.reducer.about(),
        recipe.time_limit()
    );
    text
}
