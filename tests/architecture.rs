//! Keeps the modules under `src/` from growing together while they move into groups, as
//! `docs/refactoring.md` plans it. It reads the files and looks at every path that starts with `crate::`,
//! outside comments and test modules. It does not see `super::`, or the bare paths in `src/main.rs`.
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
    /// What follows `crate::` in it, such as `store::Store`.
    paths: BTreeSet<String>,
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

/// Every Rust file under `src/` that is not a file of tests.
fn sources() -> Vec<Source> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut sources = Vec::new();
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let inside = path.strip_prefix(&root).unwrap();
            if let Some(owner) = owner(inside) {
                let text = fs::read_to_string(&path).unwrap();
                let file = Path::new("src").join(inside);
                sources.push(Source {
                    file,
                    owner,
                    paths: paths(&text),
                });
            }
        }
    }
    sources.sort_by(|a, b| a.file.cmp(&b.file));
    sources
}

/// The top-level module of a file, by its path inside `src/`. `None` for tests and for what is not Rust.
fn owner(inside: &Path) -> Option<String> {
    let is_tests = inside
        .iter()
        .any(|part| part == "tests" || part == "tests.rs");
    if is_tests || inside.extension()? != "rs" {
        return None;
    }
    Some(
        Path::new(inside.iter().next()?)
            .file_stem()?
            .to_str()?
            .into(),
    )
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

/// Every path that starts with `crate::` in the text of a file, without the `crate::`.
fn paths(text: &str) -> BTreeSet<String> {
    let code = code(text);
    let mut found = BTreeSet::new();
    for (at, start) in code.match_indices("crate::") {
        if !code[..at].ends_with(is_of_name) {
            read_path(&code[at + start.len()..], "", &mut found);
        }
    }
    found
}

/// The text without line comments and without its test modules. A test module ends at the brace that is indented as far
/// as its first line, because code can follow it.
fn code(text: &str) -> String {
    let mut code = String::new();
    let mut end_of_tests = None;
    for line in text.lines() {
        if let Some(end) = &end_of_tests {
            if line == end {
                end_of_tests = None;
            }
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed
            .strip_prefix("pub ")
            .unwrap_or(trimmed)
            .starts_with("mod tests {")
        {
            end_of_tests = Some(format!("{}}}", &line[..line.len() - trimmed.len()]));
            continue;
        }
        code.push_str(without_comment(line));
        code.push('\n');
    }
    code
}

/// The `//` of an address, as in `https://`, starts no comment.
fn without_comment(line: &str) -> &str {
    let comment = line
        .match_indices("//")
        .find(|(at, _)| !line[..*at].ends_with(':'));
    comment.map_or(line, |(at, _)| &line[..at])
}

/// Reads one path, or all paths of a list in braces, and returns what follows.
fn read_path<'a>(text: &'a str, before: &str, found: &mut BTreeSet<String>) -> &'a str {
    let text = text.trim_start();
    if let Some(mut rest) = text.strip_prefix('{') {
        loop {
            rest = read_path(rest, before, found);
            // Skips `as other`, too.
            let Some(end) = rest.find([',', '}']) else {
                return "";
            };
            let is_last = rest[end..].starts_with('}');
            rest = &rest[end + 1..];
            if is_last {
                return rest;
            }
        }
    }
    let end = text
        .find(|c| !is_of_name(c) && c != '*')
        .unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    // After the last comma of a list, or before the `<` of `new::<T>`.
    if name.is_empty() {
        if !before.is_empty() {
            found.insert(before.into());
        }
        return rest;
    }
    let path = if before.is_empty() {
        name.into()
    } else {
        format!("{before}::{name}")
    };
    if let Some(rest) = rest.strip_prefix("::") {
        return read_path(rest, &path, found);
    }
    found.insert(path);
    rest
}

fn is_of_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn names(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|&name| name.into()).collect()
}

#[test]
fn reads_lists_in_braces() {
    let text = "use crate::{a, b::c, d::{e, f::{self, G}},\n    h as other, i::*};\nuse crate::j;";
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
        paths("use super::a;\nuse self::b;\nuse std::c;\nuse other_crate::d;"),
        names(&[])
    );
}

#[test]
fn reads_no_test_modules() {
    let text =
        "use crate::a;\n#[cfg(test)]\nmod tests {\n    use crate::b;\n    fn f() {\n    }\n}\n";
    assert_eq!(paths(text), names(&["a"]));
    assert_eq!(
        paths("#[cfg(test)]\npub mod tests {\n    use crate::b;\n}\n"),
        names(&[])
    );
    let inner = "mod x {\n    #[cfg(test)]\n    mod tests {\n        use crate::b;\n    }\n}\nuse crate::c;";
    assert_eq!(paths(inner), names(&["c"]));
    assert_eq!(
        paths("#[cfg(test)]\nmod tests;\nuse crate::a;"),
        names(&["a"])
    );
}

#[test]
fn finds_the_owner_of_a_file() {
    let owner = |parts: &[&str]| owner(&parts.iter().collect::<PathBuf>());
    assert_eq!(owner(&["pane.rs"]).as_deref(), Some("pane"));
    assert_eq!(owner(&["sync", "merge.rs"]).as_deref(), Some("sync"));
    assert_eq!(
        owner(&["agent", "codex", "pane.rs"]).as_deref(),
        Some("agent")
    );
    assert_eq!(owner(&["sync", "tests.rs"]), None);
    assert_eq!(owner(&["sync", "tests", "merge.rs"]), None);
    assert_eq!(owner(&["sync", "notes.md"]), None);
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
