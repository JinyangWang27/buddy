//! Keeps the modules under `src/` from growing together while they move into groups, as
//! `docs/refactoring.md` plans it. It reads the files as text:
//!
//! - It reads every path from `crate::`, and from `super::` if that leads to a top-level module. Paths in attributes
//!   such as `#[serde(with = "crate::…")]` count, too.
//! - It leaves out comments, other strings, and test modules right under `#[cfg(test)]` or `#[cfg(all(test, …))]`.
//! - It refuses what would hide a path from it: another name for the whole crate, `use super::*` that may reach it,
//!   `#[path]`, `include!`, `#[macro_use]`, and a file of tests that is not marked as one.
//! - It sees only paths. A module that calls a method on a value of another module's type, and never names a path, does
//!   not count as its user. Neither does one that takes an item from a module that passes it on. The bare paths in
//!   `src/main.rs` are not read, because `main` may use everything, and `super::Item` for an item of `main.rs` is not
//!   told from one of the file itself.
//!
//! The lists below say how things are today, and they only get shorter:
//!
//! - A module has moved into a group: take it off `TO_MOVE`.
//! - A group no longer uses what it should not: take the pair off `EXCEPTIONS`.
//! - A cycle is gone or has fewer members: change `KNOWN_CYCLES`.
//!
//! The test fails until that is done, so nothing that was won gets lost again. `GROUPS`, `ONLY` and `ROOT` are
//! the plan itself. They change only together with `docs/refactoring.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// The groups, each with the groups it may use. Not all of them exist yet.
const GROUPS: &[(&str, &[&str])] = &[
    ("base", &[]),
    ("events", &["base"]),
    ("terminal", &["base"]),
    ("companion", &["base", "events"]),
    ("store", &["base", "events", "terminal"]),
    ("sync", &["base", "events", "store"]),
    ("skills", &["base", "store"]),
    ("appearance", &["base", "events", "companion", "store"]),
    ("agent", &["base", "events", "store", "terminal", "sync"]),
    (
        "view",
        &[
            "base",
            "events",
            "terminal",
            "companion",
            "store",
            "sync",
            "skills",
            "appearance",
            "agent",
        ],
    ),
];

/// Of some groups, another one may use only these items: who uses it, the group, the items.
const ONLY: &[(&str, &str, &[&str])] = &[("store", "terminal", &["Pane"])];

/// The files that stay beside the groups. They may use every group, and only `main` uses them.
const ROOT: &[&str] = &["main", "hatch", "status", "level"];

/// The one use of a root file by another one.
const BETWEEN_ROOT: (&str, &str) = ("status", "hatch");

/// The modules that still have to move into a group.
const TO_MOVE: &[&str] = &[
    "app",
    "background",
    "beach",
    "child",
    "choice",
    "clock",
    "cmux",
    "config_file",
    "connect",
    "console",
    "daylight",
    "desktop",
    "entries",
    "files",
    "frames",
    "ghostty",
    "git",
    "github",
    "hook",
    "identity",
    "images",
    "journal",
    "json",
    "kitty",
    "line",
    "line_fields",
    "look",
    "names",
    "nap",
    "open",
    "pane",
    "pet",
    "pets",
    "program",
    "progression",
    "raise",
    "recipe",
    "recipes",
    "repository",
    "rex",
    "run",
    "species",
    "sprite",
    "stdio",
    "tab",
    "test_failures",
    "transport",
    "usage",
    "watch",
    "witness",
];

/// What is used today against the rules above: the user, then what it uses.
const EXCEPTIONS: &[(&str, &str)] = &[
    // `events`: phase 2 ends it.
    ("events", "line_fields"),
    // `store`: phase 2 ends `files` and `names`, phase 3 `pane`, and phase 7 at the latest `clock` and `journal`.
    ("store", "clock"),
    ("store", "files"),
    ("store", "journal"),
    ("store", "names"),
    ("store", "pane"),
    // `sync`: phase 2 ends `background`, `names` and `stdio`, and phase 5 the others.
    ("sync", "background"),
    ("sync", "git"),
    ("sync", "github"),
    ("sync", "names"),
    ("sync", "stdio"),
    ("sync", "transport"),
    ("sync", "witness"),
    // `agent`: phase 3 ends `pane`, and phase 6 `entries`.
    ("agent", "entries"),
    ("agent", "pane"),
    // A root file: phase 2 ends it.
    ("watch", "hatch"),
];

/// The modules that use each other in a circle today, without `main`.
const KNOWN_CYCLES: &[&[&str]] = &[
    &["app", "cmux", "console", "ghostty", "pane", "rex", "tab"],
    &["nap", "pet"],
];

/// For every module, the modules it uses.
type Graph = BTreeMap<String, BTreeSet<String>>;

/// One file under `src/`, without its tests.
struct Source {
    file: PathBuf,
    /// The top-level module it belongs to.
    owner: String,
    paths: BTreeSet<String>,
    refused: Vec<&'static str>,
}

/// What a file uses, and what in it this test cannot read.
#[derive(Default)]
struct Found {
    /// What follows `crate::`, such as `store::Store`.
    paths: BTreeSet<String>,
    /// What is wrong, and what to do about it. The name of the file goes before it.
    refused: Vec<&'static str>,
}

const WHOLE_CRATE: &str = "reaches for the whole crate, as in `use crate as other;` or `use super::*;`. Write paths \
     from `crate::` and name the module, so that this test can read them.";
const PATH: &str = "has a `#[path]`. Put the file where its module belongs instead, so that this test can tell whose \
     it is.";
const INCLUDE: &str =
    "has an `include!`. Make a module of that file, so that this test can tell whose it is.";
const MACRO_USE: &str =
    "has a `#[macro_use]`. Name the macro by its path, so that this test can read it.";
const UNMARKED: &str = "is named like a file of tests, but the file above it has no `mod tests;` right under a \
     `#[cfg(test)]`. Add that, or give the module another name.";

#[test]
fn every_file_can_be_read() {
    let mut problems = Vec::new();
    for source in sources() {
        for refused in &source.refused {
            problems.push(format!("{} {refused}", source.file.display()));
        }
    }
    report(problems);
}

#[test]
fn every_module_has_its_place() {
    let sources = sources();
    let modules: BTreeSet<&str> = sources.iter().map(|source| source.owner.as_str()).collect();
    report(misplaced(&modules, TO_MOVE));
}

#[test]
fn modules_use_only_what_they_may() {
    let sources = sources();
    let graph = graph(&sources);
    let mut problems = Vec::new();
    for (user, used) in pairs(&graph) {
        if !may_use(user, used) && !EXCEPTIONS.contains(&(user, used)) {
            problems.push(format!(
                "`{user}` may not use `{used}`, as it does in {}. {}",
                files_with(&sources, user, used),
                advice(user, used)
            ));
        }
    }
    for &(user, used) in EXCEPTIONS {
        let is_used = graph.get(user).is_some_and(|all| all.contains(used));
        if !is_used || may_use(user, used) {
            problems.push(format!(
                "`{user}` needs no exception for `{used}` any more. Take it off `EXCEPTIONS`."
            ));
        }
    }
    report(problems);
}

#[test]
fn modules_use_only_the_items_they_may() {
    let mut problems = Vec::new();
    for source in sources() {
        for path in beyond(ONLY, &source.owner, &source.paths) {
            problems.push(format!(
                "{} uses `crate::{path}`, and `ONLY` allows other items of that group. Use one of those, or do \
                 this work in a module that may use the group.",
                source.file.display()
            ));
        }
    }
    report(problems);
}

#[test]
fn the_groups_do_not_use_each_other_in_a_circle() {
    let table = GROUPS
        .iter()
        .map(|(group, used)| {
            (
                (*group).into(),
                used.iter().map(|&name| name.into()).collect(),
            )
        })
        .collect();
    let problems = cycles(&table).into_iter().map(|cycle| {
        format!("`GROUPS` lets {cycle:?} use each other in a circle. One of them has to do without the others.")
    });
    report(problems.collect());
}

#[test]
fn no_new_cycle_and_no_old_one_forgotten() {
    let mut graph = graph(&sources());
    graph.remove("main");
    let found = cycles(&graph);
    let known: Vec<Vec<String>> = KNOWN_CYCLES
        .iter()
        .map(|cycle| cycle.iter().map(|&module| module.into()).collect())
        .collect();
    let mut problems = Vec::new();
    for cycle in found.iter().filter(|cycle| !known.contains(cycle)) {
        let is_smaller = known
            .iter()
            .any(|old| cycle.iter().all(|module| old.contains(module)));
        problems.push(if is_smaller {
            format!("Only {cycle:?} are left of a known cycle. Write that into `KNOWN_CYCLES`.")
        } else {
            format!(
                "{cycle:?} use each other in a circle, which is new. Move what they share into a module that uses \
                 none of them."
            )
        });
    }
    for old in &known {
        // One that got smaller or bigger was told above.
        if !found
            .iter()
            .any(|cycle| cycle.iter().any(|module| old.contains(module)))
        {
            problems.push(format!(
                "The cycle {old:?} is gone. Take it off `KNOWN_CYCLES`."
            ));
        }
    }
    report(problems);
}

/// Fails with all problems at once, one on each line.
fn report(problems: Vec<String>) {
    assert!(problems.is_empty(), "\n\n{}\n", problems.join("\n"));
}

fn is_group(module: &str) -> bool {
    GROUPS.iter().any(|(group, _)| *group == module)
}

fn is_root(module: &str) -> bool {
    ROOT.contains(&module)
}

/// What is wrong with the lists of modules, given those that exist.
fn misplaced(modules: &BTreeSet<&str>, to_move: &[&str]) -> Vec<String> {
    let mut problems = Vec::new();
    for &module in modules {
        let places = [is_group(module), is_root(module), to_move.contains(&module)];
        match places.iter().filter(|&&is_there| is_there).count() {
            0 => {
                let groups: Vec<_> = GROUPS.iter().map(|(group, _)| *group).collect();
                problems.push(format!(
                    "`{module}` is a new top-level module. Put it into one of the groups: {}.",
                    groups.join(", ")
                ));
            }
            1 => {}
            _ => problems.push(format!(
                "`{module}` is in more than one of `GROUPS`, `ROOT` and `TO_MOVE`. Leave it in one."
            )),
        }
    }
    for module in to_move.iter().filter(|&module| !modules.contains(module)) {
        problems.push(format!(
            "`{module}` is no longer a top-level module. Take it off `TO_MOVE`."
        ));
    }
    if !to_move.is_sorted() {
        problems.push("`TO_MOVE` is out of order. Sort it.".into());
    }
    problems
}

/// Whether the rules allow it, leaving `EXCEPTIONS` aside.
fn may_use(user: &str, used: &str) -> bool {
    if is_root(used) {
        return user == "main" || (user, used) == BETWEEN_ROOT;
    }
    // A module that still has to move may use everything but the root files.
    GROUPS
        .iter()
        .find(|(group, _)| *group == user)
        .is_none_or(|(_, allowed)| allowed.contains(&used))
}

/// What to do about a use that is not allowed.
fn advice(user: &str, used: &str) -> String {
    if is_root(used) {
        return format!("Only `main` uses a root file. Move what `{user}` needs into a group.");
    }
    let allowed = GROUPS
        .iter()
        .find(|(group, _)| *group == user)
        .map_or(&[][..], |(_, allowed)| allowed);
    if allowed.is_empty() {
        return format!("`{user}` may use no other module. Hand it what it needs from outside.");
    }
    format!(
        "It may use {}. Hand it what it needs from outside, or move the code.",
        allowed.join(", ")
    )
}

/// The paths that go beyond the items `only` allows. A path to the group itself does, because everything in the group
/// can be reached with it.
fn beyond<'a>(
    only: &[(&str, &str, &[&str])],
    owner: &str,
    paths: &'a BTreeSet<String>,
) -> Vec<&'a str> {
    let is_beyond = |path: &&str| {
        let mut segments = path.split("::");
        let (first, second) = (segments.next(), segments.next());
        only.iter().any(|(user, used, items)| {
            *user == owner
                && Some(*used) == first
                && !second.is_some_and(|item| items.contains(&item))
        })
    };
    paths.iter().map(String::as_str).filter(is_beyond).collect()
}

fn pairs(graph: &Graph) -> impl Iterator<Item = (&str, &str)> {
    graph
        .iter()
        .flat_map(|(user, all)| all.iter().map(move |used| (user.as_str(), used.as_str())))
}

/// The modules that use each other in a circle, also by way of others. One that only uses itself is none.
fn cycles(graph: &Graph) -> Vec<Vec<String>> {
    let reached: Graph = graph
        .keys()
        .map(|module| (module.clone(), reach(graph, module)))
        .collect();
    let mut found = BTreeSet::new();
    for (module, all) in &reached {
        let back = |other: &&String| reached.get(*other).is_some_and(|all| all.contains(module));
        let cycle: Vec<String> = all.iter().filter(back).cloned().collect();
        if cycle.len() > 1 {
            found.insert(cycle);
        }
    }
    found.into_iter().collect()
}

/// Every module that this one uses, also by way of others.
fn reach(graph: &Graph, module: &str) -> BTreeSet<String> {
    let mut reached = BTreeSet::new();
    let mut next = vec![module];
    while let Some(module) = next.pop() {
        for used in graph.get(module).into_iter().flatten() {
            if reached.insert(used.clone()) {
                next.push(used);
            }
        }
    }
    reached
}

/// Every Rust file under `src/` but the files of tests.
fn sources() -> Vec<Source> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut texts = BTreeMap::new();
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                let text = fs::read_to_string(&path).unwrap();
                texts.insert(path.strip_prefix(&root).unwrap().to_path_buf(), code(&text));
            }
        }
    }
    let is_marked = |file: &Path| {
        let above = above_tests(file)?;
        Some(
            above
                .iter()
                .any(|file| texts.get(file).is_some_and(|code| declares_tests(code))),
        )
    };
    let files: Vec<_> = texts
        .iter()
        .filter(|(file, _)| is_marked(file) != Some(true))
        .collect();
    let modules: BTreeSet<String> = files.iter().map(|(file, _)| owner(file)).collect();
    let read_one = |(file, code): (&PathBuf, &String)| {
        let Found { paths, mut refused } = read(code, depth(file), &modules);
        if is_marked(file) == Some(false) {
            refused.push(UNMARKED);
        }
        Source {
            file: Path::new("src").join(file),
            owner: owner(file),
            paths,
            refused,
        }
    };
    files.into_iter().map(read_one).collect()
}

/// The top-level module of a file, by its path inside `src/`.
fn owner(inside: &Path) -> String {
    let first = inside
        .iter()
        .next()
        .map(Path::new)
        .and_then(Path::file_stem);
    first.unwrap().to_str().unwrap().into()
}

/// How many `super::` lead from a file to the root of the crate.
fn depth(inside: &Path) -> usize {
    inside.iter().count() - usize::from(inside.ends_with("mod.rs"))
}

/// Where the module of tests that a file belongs to by its name has to be declared: one of these files. `None` if it is
/// not named like tests.
fn above_tests(inside: &Path) -> Option<[PathBuf; 2]> {
    let above: PathBuf = inside
        .iter()
        .take_while(|part| *part != "tests" && *part != "tests.rs")
        .collect();
    if above == inside {
        return None;
    }
    let file = if above.as_os_str().is_empty() {
        "main.rs".into()
    } else {
        above.with_extension("rs")
    };
    Some([file, above.join("mod.rs")])
}

fn graph(sources: &[Source]) -> Graph {
    let mut graph: Graph = sources
        .iter()
        .map(|source| (source.owner.clone(), BTreeSet::new()))
        .collect();
    for source in sources {
        let used = source
            .paths
            .iter()
            .map(|path| first(path))
            .filter(|used| *used != source.owner);
        // What is no module is an item of `main.rs`.
        let used: Vec<String> = used
            .map(|used| {
                if graph.contains_key(used) {
                    used
                } else {
                    "main"
                }
                .into()
            })
            .collect();
        graph.get_mut(&source.owner).unwrap().extend(used);
    }
    graph
}

fn first(path: &str) -> &str {
    path.split("::").next().unwrap_or(path)
}

/// The files in which one module uses another.
fn files_with(sources: &[Source], user: &str, used: &str) -> String {
    let uses_it = |source: &&Source| {
        source.owner == user && source.paths.iter().any(|path| first(path) == used)
    };
    let files: Vec<_> = sources
        .iter()
        .filter(uses_it)
        .map(|source| source.file.display().to_string())
        .collect();
    files.join(", ")
}

/// Reads code that `code` has prepared, of a file that lies `depth` modules below the root of the crate.
fn read(code: &str, depth: usize, modules: &BTreeSet<String>) -> Found {
    let code = without_tests(code);
    let mut found = Found::default();
    let mut paths = BTreeSet::new();
    for at in words(&code, "crate").chain(words(&code, "super")) {
        // `pub(crate)`, `pub(super)` and `pub(in crate::a)` use nothing.
        if !code[..at].ends_with("pub(") && !code[..at].ends_with("pub(in ") {
            read_path(&code[at..], "", &mut paths);
        }
    }
    let mut refuse = |is_there: bool, why| {
        if is_there {
            found.refused.push(why);
        }
    };
    let mut takes_all = false;
    for path in &paths {
        let segments: Vec<&str> = path.split("::").collect();
        let above = segments
            .iter()
            .take_while(|segment| **segment == "super")
            .count();
        let is_from_crate = segments[0] == "crate";
        if !is_from_crate && above < depth {
            continue;
        }
        let rest = &segments[if is_from_crate { 1 } else { above }..];
        match rest.first() {
            None | Some(&"self" | &"*") => takes_all = true,
            // In a module inside the file, `super::` only leads to the file itself. This test does not follow
            // such modules, so it leaves alone what is no top-level module.
            Some(&first) if is_from_crate || modules.contains(first) => {
                found.paths.insert(rest.join("::"));
            }
            Some(_) => {}
        }
    }
    refuse(takes_all, WHOLE_CRATE);
    refuse(has_path_attribute(&code), PATH);
    let is_macro = |at: usize| code[at + "include".len()..].trim_start().starts_with('!');
    refuse(words(&code, "include").any(is_macro), INCLUDE);
    refuse(words(&code, "macro_use").next().is_some(), MACRO_USE);
    found
}

/// Where a word begins, but not where it is part of a longer name.
fn words<'a>(code: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    code.match_indices(word)
        .map(|(at, _)| at)
        .filter(move |&at| {
            !code[..at].ends_with(is_of_name) && !code[at + word.len()..].starts_with(is_of_name)
        })
}

/// Finds `#[path = …]`, also inside `#[cfg_attr(…)]`.
fn has_path_attribute(code: &str) -> bool {
    code.split('#').skip(1).any(|rest| {
        let attribute = rest
            .trim_start()
            .strip_prefix('[')
            .and_then(|rest| rest.split(']').next());
        attribute.is_some_and(|text| {
            words(text, "path").any(|at| text[at + "path".len()..].trim_start().starts_with('='))
        })
    })
}

/// The text without comments and strings, which keeps its lines. Of a string that starts like a path, the path stays.
fn code(text: &str) -> String {
    let mut code = String::new();
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let length = length_of_skipped(rest, code.ends_with(is_of_name));
        if length == 0 {
            code.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let (skipped, after) = rest.split_at(length);
        code.push(' ');
        if !skipped.starts_with('/') {
            let inside = skipped
                .trim_start_matches(['b', 'c', 'r', '#'])
                .trim_start_matches('"');
            if ["crate::", "super::", "self::"]
                .iter()
                .any(|start| inside.starts_with(start))
            {
                code.extend(inside.chars().take_while(|&c| is_of_name(c) || c == ':'));
                code.push(' ');
            }
        }
        code.extend(skipped.chars().filter(|&c| c == '\n'));
        rest = after;
    }
    code
}

/// How long the comment, string or character is that the text starts with. 0 if it starts with none.
fn length_of_skipped(text: &str, is_inside_name: bool) -> usize {
    let up_to = |from: usize, end: &str| {
        text[from..]
            .find(end)
            .map_or(text.len(), |at| from + at + end.len())
    };
    if text.starts_with("//") {
        return text.find('\n').unwrap_or(text.len());
    }
    if text.starts_with("/*") {
        // One comment can hold another.
        let (mut at, mut open) = (2, 1);
        while open > 0 {
            let end = up_to(at, "*/");
            let inner = text[at..end].find("/*");
            (at, open) = inner.map_or((end, open - 1), |inner| (at + inner + 2, open + 1));
            if at == text.len() {
                break;
            }
        }
        return at;
    }
    if !is_inside_name {
        let raw = text.strip_prefix(['b', 'c']).unwrap_or(text);
        if let Some(raw) = raw.strip_prefix('r') {
            let quote = raw.trim_start_matches('#');
            if quote.starts_with('"') {
                let hashes = &raw[..raw.len() - quote.len()];
                return up_to(text.len() - quote.len() + 1, &format!("\"{hashes}"));
            }
        }
    }
    let mut chars = text.char_indices();
    match chars.next() {
        Some((_, '"')) => {
            while let Some((at, c)) = chars.next() {
                match c {
                    '\\' => _ = chars.next(),
                    '"' => return at + 1,
                    _ => {}
                }
            }
            text.len()
        }
        Some((_, '\'')) => match (chars.next(), chars.next()) {
            (Some((_, '\\')), Some((at, c))) => up_to(at + c.len_utf8(), "'"),
            (Some(_), Some((at, '\''))) => at + 1,
            // A lifetime.
            _ => 0,
        },
        _ => 0,
    }
}

/// What comes before a module `tests` that is marked as a test, and what follows its name. The mark has to be on the
/// line above. Any other one is read like all code.
fn split_at_tests(code: &str, opening: char) -> Option<(&str, &str)> {
    let mut before = "";
    let mut start = 0;
    for line in code.split_inclusive('\n') {
        let trimmed = line.trim();
        let after = trimmed
            .strip_prefix("pub ")
            .unwrap_or(trimmed)
            .strip_prefix("mod tests");
        let is_test = before == "#[cfg(test)]"
            || before.starts_with("#[cfg(all(test,") && before.ends_with("))]");
        if is_test && after.is_some_and(|after| after.trim_start().starts_with(opening)) {
            let after = start + line.find(opening).unwrap();
            return Some((&code[..start], &code[after..]));
        }
        before = trimmed;
        start += line.len();
    }
    None
}

/// Leaves out the test modules that are written in the file, each up to its closing brace.
fn without_tests(code: &str) -> String {
    let mut kept = String::new();
    let mut rest = code;
    while let Some((before, module)) = split_at_tests(rest, '{') {
        kept.push_str(before);
        let mut open = 0;
        let end = module.find(|c| {
            open += i32::from(c == '{') - i32::from(c == '}');
            open == 0
        });
        rest = end.map_or("", |end| &module[end + 1..]);
    }
    kept + rest
}

/// Whether a file has its module of tests in another file, and only as a test.
fn declares_tests(code: &str) -> bool {
    split_at_tests(code, ';').is_some() && code.matches("mod tests;").count() == 1
}

/// Reads one path, or all paths of a list in braces, and returns what follows.
fn read_path<'a>(text: &'a str, before: &str, found: &mut BTreeSet<String>) -> &'a str {
    let text = text.trim_start();
    if let Some(mut rest) = text.strip_prefix('{') {
        loop {
            rest = rest.trim_start();
            if let Some(after) = rest.strip_prefix('}') {
                return after;
            }
            if let Some(after) = rest.strip_prefix(',') {
                rest = after;
                continue;
            }
            rest = read_path(rest, before, found);
            // Skips `as other`, too.
            let Some(end) = rest.find([',', '}']) else {
                return "";
            };
            rest = &rest[end..];
        }
    }
    let end = text
        .find(|c| !is_of_name(c) && c != '*')
        .unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    // Before the `<` of `new::<T>`.
    if name.is_empty() {
        found.insert(before.into());
        return rest;
    }
    let path = if before.is_empty() {
        name.into()
    } else {
        format!("{before}::{name}")
    };
    if let Some(rest) = rest.trim_start().strip_prefix("::") {
        return read_path(rest, &path, found);
    }
    found.insert(path);
    rest
}

fn is_of_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// What a file with this text at this place uses, in a crate with the modules `a` and `store`.
fn read_file(file: &str, text: &str) -> Found {
    read(&code(text), depth(Path::new(file)), &names(&["a", "store"]))
}

fn paths(text: &str) -> BTreeSet<String> {
    let found = read_file("a.rs", text);
    assert_eq!(found.refused, [""; 0], "{text}");
    found.paths
}

fn names(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|&name| name.into()).collect()
}

#[test]
fn reads_lists_in_braces() {
    let text =
        "use crate::{a, b::c, d::{e, f::{self, G}},\n    h as other, i::*,\n};\nuse crate::j;";
    let expected = [
        "a",
        "b::c",
        "d::e",
        "d::f::self",
        "d::f::G",
        "h",
        "i::*",
        "j",
    ];
    assert_eq!(paths(text), names(&expected));
}

#[test]
fn reads_paths_inside_code() {
    let text =
        "fn f(x: &crate::a::A) {\n    crate::b::c(crate::d::new::<u8>(x));\n}\npub(crate) mod e;";
    assert_eq!(paths(text), names(&["a::A", "b::c", "d::new"]));
}

#[test]
fn reads_no_comments() {
    let text = "//! crate::a\n/// [`crate::b`]\nf(); // crate::c\ng(\"https://x\", crate::d::D);";
    assert_eq!(paths(text), names(&["d::D"]));
}

#[test]
fn reads_only_paths_from_the_crate() {
    assert_eq!(
        paths("use super::b;\nuse self::b;\nuse std::c;\nuse other_crate::d;"),
        names(&[])
    );
}

#[test]
fn reads_only_code() {
    for text in [
        "/* crate::b /* crate::c */ crate::d */",
        "f(\"use crate::b \\\" crate::c\");",
        "f(r#\"a \" crate::b\"#, br\"\\\");",
        "f(\"crate\", 'x');",
    ] {
        let text = format!("{text} crate::e::f();");
        assert_eq!(paths(&text), names(&["e::f"]), "{text}");
    }
    // Neither of these starts a string or a comment.
    let text = "fn f<'a>(x: &'a str) { g('\"', b'\\'', \"//\", crate::b::c()) }";
    assert_eq!(paths(text), names(&["b::c"]));
    assert_eq!(paths("#[serde(with = \"crate::b::c\")]"), names(&["b::c"]));
}

#[test]
fn follows_super_to_the_root() {
    let read = |file, text| read_file(file, text).paths;
    assert_eq!(
        read("a.rs", "use super::store::Store;"),
        names(&["store::Store"])
    );
    assert_eq!(
        read("a.rs", "use super::{a, store::{Store, now}};"),
        names(&["a", "store::Store", "store::now"])
    );
    assert_eq!(
        read("a/b.rs", "super::super::store::now();"),
        names(&["store::now"])
    );
    assert_eq!(read("a/b/c.rs", "super::super::store::now();"), names(&[]));
    assert_eq!(read("a/b.rs", "super::sibling::f();"), names(&[]));
    assert_eq!(read("a/mod.rs", "use super::store;"), names(&["store"]));
    assert_eq!(read("a.rs", "mod x {\n    use super::Item;\n}"), names(&[]));
}

#[test]
fn refuses_what_it_cannot_read() {
    let refused = |text| read_file("a.rs", text).refused;
    for text in [
        "use crate as other;",
        "use crate::{self as other};",
        "use crate::*;",
        "extern crate self as other;",
        "use super::*;",
        "m!(crate::$module::f);",
    ] {
        assert_eq!(refused(text), [WHOLE_CRATE], "{text}");
    }
    assert_eq!(refused("#[path = \"b.rs\"]\nmod c;"), [PATH]);
    assert_eq!(
        refused("#[cfg_attr(unix, path = \"b.rs\")]\nmod c;"),
        [PATH]
    );
    assert_eq!(refused("include!(\"b.rs\");"), [INCLUDE]);
    assert_eq!(refused("#[macro_use]\nmod b;"), [MACRO_USE]);
    let fine = "pub(crate) fn f() {}\npub(super) fn g() {}\npub(in crate::a) fn h() {}\nlet path = include_str!(\"x\");";
    assert_eq!(refused(fine), [""; 0]);
    assert_eq!(read_file("a/b.rs", "use super::*;").refused, [""; 0]);
}

#[test]
fn skips_only_marked_test_modules() {
    let module = "mod tests {\n    use crate::b;\n    fn f() {}\n}\nuse crate::c;";
    for mark in [
        "#[cfg(test)]\n",
        "#[cfg(all(test, unix))]\n",
        "#[cfg(test)]\npub ",
    ] {
        assert_eq!(paths(&format!("{mark}{module}")), names(&["c"]), "{mark}");
    }
    for mark in [
        "",
        "#[cfg(unix)]\n",
        "#[cfg(not(test))]\n",
        "#[cfg(any(test, unix))]\n",
        "// #[cfg(test)]\n",
    ] {
        assert_eq!(
            paths(&format!("{mark}{module}")),
            names(&["b", "c"]),
            "{mark}"
        );
    }
    let inner = "mod x {\n    #[cfg(test)]\n    mod tests {\n        use crate::b;\n    }\n}\nuse crate::c;";
    assert_eq!(paths(inner), names(&["c"]));
    assert_eq!(
        paths("#[cfg(test)]\nmod tests {}\nuse crate::c;"),
        names(&["c"])
    );
}

#[test]
fn knows_which_files_are_tests() {
    assert!(declares_tests("use crate::b;\n#[cfg(test)]\nmod tests;\n"));
    assert!(!declares_tests("mod tests;"));
    assert!(!declares_tests("#[cfg(unix)]\nmod tests;"));
    assert!(!declares_tests("#[cfg(test)]\nmod tests {}"));
    let above = |file: &str| above_tests(Path::new(file)).map(|[file, _]| file);
    assert_eq!(above("sync/tests.rs"), Some("sync.rs".into()));
    assert_eq!(above("sync/tests/merge.rs"), Some("sync.rs".into()));
    assert_eq!(above("tests.rs"), Some("main.rs".into()));
    assert_eq!(above("sync/merge.rs"), None);
}

#[test]
fn finds_the_place_of_a_file() {
    let place = |file: &str| (owner(Path::new(file)), depth(Path::new(file)));
    assert_eq!(place("pane.rs"), ("pane".into(), 1));
    assert_eq!(place("sync/merge.rs"), ("sync".into(), 2));
    assert_eq!(place("agent/codex/pane.rs"), ("agent".into(), 3));
}

#[test]
fn allows_only_some_items_of_a_group() {
    let only: &[(&str, &str, &[&str])] = &[("store", "terminal", &["Pane"])];
    let paths =
        paths("use crate::terminal::{self, Pane, jump};\nuse crate::base;\nuse crate::terminal;");
    assert_eq!(
        beyond(only, "store", &paths),
        ["terminal", "terminal::jump", "terminal::self"]
    );
    assert_eq!(beyond(only, "agent", &paths), [""; 0]);
}

#[test]
fn keeps_the_root_files_for_main() {
    assert!(may_use("main", "hatch") && may_use("status", "hatch"));
    assert!(!may_use("hatch", "status") && !may_use("view", "level") && !may_use("nap", "hatch"));
}

#[test]
fn asks_for_a_place_for_every_module() {
    let modules = BTreeSet::from(["main", "nap", "store"]);
    assert_eq!(misplaced(&modules, &["nap"]), [""; 0]);
    let problems = misplaced(&modules, &["store", "gone"]).join("\n");
    for expected in [
        "`nap` is a new",
        "`store` is in more",
        "`gone` is no longer",
        "Sort it",
    ] {
        assert!(problems.contains(expected), "{expected}: {problems}");
    }
}

#[test]
fn finds_cycles() {
    let uses = [
        ("a", "b"),
        ("b", "c"),
        ("c", "a"),
        ("c", "d"),
        ("d", "e"),
        ("f", "g"),
        ("g", "f"),
    ];
    let mut graph = Graph::new();
    for (user, used) in uses {
        graph.entry(user.into()).or_default().insert(used.into());
    }
    assert_eq!(cycles(&graph), [vec!["a", "b", "c"], vec!["f", "g"]]);
}
