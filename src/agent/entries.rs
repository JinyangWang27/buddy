//! Buddy's entries among the hooks of an agent host: which ones are its own, and how to add, update and
//! remove them without touching anything else. Reads no files and knows no terminal.

use std::path::Path;
use std::{mem, slice};

use serde_json::{Map, Value, json};

type Object = Map<String, Value>;

/// What a command may end with, so that a missing binary never breaks a session.
const TAIL: &str = " 2>/dev/null || true";

/// How an agent lays out the list of an event.
#[derive(Clone, Copy, PartialEq)]
pub enum Layout {
    /// A list of groups, each with a matcher and a list of hooks: `[{"matcher": …, "hooks": [{"command": …}]}]`
    Grouped,
    /// A list of hooks, each with its matcher: `[{"matcher": …, "bash": …}]`. Copilot understands groups in it too.
    Flat,
    /// The same with other names, as Hermes has it: `[{"matcher": …, "command": …}]`. It knows no groups and no types,
    /// and runs the command without a shell.
    Plain,
}

impl Layout {
    /// Puts into settings that hold nothing yet what they need beside the hooks. `named` is the file that the user chose
    /// instead of the agent's own.
    pub fn begin(self, settings: &mut Object, named: Option<&Path>) {
        if settings.is_empty() && self.is_file_of_hooks(named) {
            settings.insert("version".into(), 1.into());
        }
    }

    /// Whether it is, by its name, a file for nothing but hooks as Copilot has them, which says its version. Copilot
    /// warns of a version in its `settings.json`, which can hold hooks too.
    fn is_file_of_hooks(self, named: Option<&Path>) -> bool {
        let name = named.and_then(Path::file_name);
        let is_settings = name.is_some_and(|name| name.to_string_lossy().starts_with("settings."));
        self == Self::Flat && !is_settings
    }

    /// Whether an empty `hooks` has to stay in these settings. Copilot reports a file of hooks without `hooks` as broken,
    /// each time it starts. In its settings, with other keys than the version, nothing has to stay.
    ///
    /// Unlike `is_file_of_hooks`, this goes by the keys and not by the name. So the two can differ about a file.
    fn needs_hooks(self, settings: &Object) -> bool {
        self == Self::Flat
            && settings
                .keys()
                .all(|key| key == "hooks" || key == "version")
    }

    /// What a command ends with that Buddy writes.
    fn tail(self) -> &'static str {
        match self {
            Self::Grouped | Self::Flat => TAIL,
            // Without a shell, the tail would be arguments. A missing binary is only a line in the log of Hermes.
            Self::Plain => "",
        }
    }

    /// Whether this item in the list of an event is a hook itself and no group.
    fn is_hook(self, item: &Value) -> bool {
        match self {
            Self::Grouped => false,
            Self::Flat => item.is_object() && item.get("hooks").is_none(),
            Self::Plain => item.is_object(),
        }
    }

    /// Whether this hook runs a command, and not something else.
    fn has_command(self, hook: &Value) -> bool {
        match hook.get("type") {
            _ if self == Self::Plain => true,
            Some(kind) => kind == "command",
            // Copilot takes a hook without a type for a command.
            None => hook.get("bash").is_some(),
        }
    }

    /// The hooks of an item in the list of an event: those of a group, or the item itself.
    fn hooks_in(self, item: &Value) -> &[Value] {
        if self.is_hook(item) {
            return slice::from_ref(item);
        }
        let hooks = item.get("hooks").and_then(Value::as_array);
        hooks.map_or(&[], Vec::as_slice)
    }

    fn hooks_in_mut(self, item: &mut Value) -> &mut [Value] {
        if self.is_hook(item) {
            return slice::from_mut(item);
        }
        let hooks = item.get_mut("hooks").and_then(Value::as_array_mut);
        hooks.map_or(&mut [], Vec::as_mut_slice)
    }

    /// The item for the list of an event that runs `command`.
    fn item(self, entry: &Entry, command: &str) -> Value {
        let mut item = Object::new();
        if let Some(matcher) = entry.matcher {
            item.insert("matcher".into(), matcher.into());
        }
        match self {
            Self::Grouped => {
                let mut hook = json!({"type": "command", "command": command});
                if let Some(timeout) = entry.timeout {
                    hook["timeout"] = timeout.into();
                }
                item.insert("hooks".into(), json!([hook]));
            }
            Self::Flat => {
                item.insert("type".into(), "command".into());
                item.insert("bash".into(), command.into());
                if let Some(timeout) = entry.timeout {
                    item.insert("timeoutSec".into(), timeout.into());
                }
            }
            Self::Plain => {
                item.insert("command".into(), command.into());
                if let Some(timeout) = entry.timeout {
                    item.insert("timeout".into(), timeout.into());
                }
            }
        }
        item.into()
    }
}

/// What can stand among the lists of the events and is none.
#[derive(Clone)]
pub enum NotEvents {
    These(&'static [&'static str]),
    /// Whatever Buddy does not know, because the agent goes on without what is no hook.
    Any,
}

impl NotEvents {
    fn has(&self, name: &str) -> bool {
        match self {
            Self::These(names) => names.contains(&name),
            Self::Any => true,
        }
    }
}

/// One entry that a host needs to run `buddy hook`.
pub struct Entry {
    pub event: &'static str,
    /// What the event must be about. Without one, every such event counts.
    pub matcher: Option<&'static str>,
    /// In seconds. Without one, the host's own limit applies.
    pub timeout: Option<u32>,
}

/// One difference between the settings as they were and as they should be.
#[derive(Debug, PartialEq)]
pub enum Change {
    Add {
        event: String,
        matcher: Option<String>,
        timeout: Option<u32>,
        command: String,
    },
    Update {
        event: String,
        from: String,
        to: String,
    },
    Remove {
        event: String,
        command: String,
    },
}

/// The command of an entry that runs this program.
pub fn command(program: &str, host: &str, layout: Layout) -> String {
    format!("{} hook {host}{}", quoted(program), layout.tail())
}

/// A text as one word of a shell command. In fish, that only holds without a backslash in it.
fn quoted(text: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._-+,@%:".contains(c);
    if text.chars().all(is_plain) {
        text.into()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// Whether a command does nothing but run a program called `buddy` with the arguments `hook` and the
/// host, with or without the tail. Mentioning Buddy is not enough.
pub fn is_own(command: &str, host: &str) -> bool {
    let command = command.trim();
    let command = command.strip_suffix(TAIL).unwrap_or(command);
    words(command).is_some_and(|words| match words.as_slice() {
        [program, hook, name] => is_buddy(program, cfg!(windows)) && hook == "hook" && name == host,
        _ => false,
    })
}

/// Whether a path leads to a program called `buddy`. On Windows it may have backslashes, and has an ending.
fn is_buddy(program: &str, is_windows: bool) -> bool {
    if !is_windows {
        return program.rsplit('/').next() == Some("buddy");
    }
    let name = program.rsplit(['/', '\\']).next().unwrap_or_default();
    ["buddy", "buddy.exe"].contains(&name.to_ascii_lowercase().as_str())
}

/// The words of a simple shell command. `None` if the shell would do more with it than run a program.
fn words(command: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        let literal = match (quote, c) {
            (_, c) if c.is_control() && c != '\t' => return None,
            (Some(open), c) if c == open => {
                quote = None;
                continue;
            }
            (Some('"'), '`' | '\\') => return None,
            (Some('"'), '(') if word.as_ref().is_some_and(|w| w.ends_with('$')) => return None,
            (Some(_), c) => c,
            (None, '\'' | '"') => {
                quote = Some(c);
                word.get_or_insert_default();
                continue;
            }
            (None, ' ' | '\t') => {
                words.extend(word.take());
                continue;
            }
            (None, '\\') => chars.next().filter(|c| !c.is_control())?,
            (None, c) if ";&|<>()`#=*?[!".contains(c) => return None,
            (None, c) => c,
        };
        word.get_or_insert_default().push(literal);
    }
    words.extend(word);
    quote.is_none().then_some(words)
}

/// Refuses settings whose hooks are not laid out as Buddy knows them.
fn check(settings: &Object, layout: Layout, not_events: &NotEvents) -> Result<(), String> {
    let Some(hooks) = settings.get("hooks") else {
        return Ok(());
    };
    let hooks = hooks.as_object().ok_or("`hooks` is not an object")?;
    for (event, groups) in hooks {
        if not_events.has(event) {
            continue;
        }
        let groups = groups
            .as_array()
            .ok_or_else(|| format!("`hooks.{event}` is not a list"))?;
        for group in groups {
            if layout.is_hook(group) {
                continue;
            }
            let list = group.get("hooks").and_then(Value::as_array);
            let list = list
                .ok_or_else(|| format!("`hooks.{event}` has an entry without a list of `hooks`"))?;
            if !list.iter().all(Value::is_object) {
                return Err(format!("`hooks.{event}` has a hook that is not an object"));
            }
        }
    }
    Ok(())
}

/// The events in which a hook of someone else is at another place than before. A host may remember a
/// hook by its place.
pub fn moved(before: &Object, after: &Object, host: &str, layout: Layout) -> Vec<String> {
    fn places<'a>(
        settings: &'a Object,
        host: &str,
        layout: Layout,
    ) -> Vec<(&'a str, usize, usize)> {
        let mut places = Vec::new();
        let hooks = settings.get("hooks").and_then(Value::as_object);
        for (event, groups) in hooks.into_iter().flatten() {
            for (i, group) in groups.as_array().into_iter().flatten().enumerate() {
                for (j, hook) in layout.hooks_in(group).iter().enumerate() {
                    if own_command(hook, host, layout).is_none() {
                        places.push((event.as_str(), i, j));
                    }
                }
            }
        }
        places
    }
    // Their order never changes, so the same hook has the same number in both.
    let pairs = places(before, host, layout).into_iter();
    let pairs = pairs.zip(places(after, host, layout));
    let mut events: Vec<String> = pairs
        .filter(|(old, new)| old != new)
        .map(|((event, ..), _)| event.into())
        .collect();
    events.dedup();
    events
}

/// The fields in which a hook can have a command. Claude Code and Codex know the first one. Copilot knows them all,
/// and takes the one that fits the system best.
const COMMANDS: [&str; 6] = ["command", "bash", "powershell", "linux", "osx", "windows"];

/// The command of a hook if it is Buddy's. One that also has a command of someone else is not.
fn own_command<'a>(hook: &'a Value, host: &str, layout: Layout) -> Option<&'a str> {
    if !layout.has_command(hook) {
        return None;
    }
    let mut own = None;
    for command in COMMANDS.iter().filter_map(|field| hook.get(field)) {
        let command = command.as_str().filter(|command| is_own(command, host))?;
        own.get_or_insert(command);
    }
    own
}

/// Makes every entry of Buddy run `command`, and adds those that are missing. An entry that is there
/// keeps its matcher and its timeout, which the user may have chosen.
pub fn connect(
    settings: &mut Object,
    host: &str,
    layout: Layout,
    not_events: &NotEvents,
    entries: &[Entry],
    command: &str,
) -> Result<Vec<Change>, String> {
    check(settings, layout, not_events)?;
    let mut changes = Vec::new();
    let mut found = Vec::new();
    let hooks = settings.get_mut("hooks").and_then(Value::as_object_mut);
    for (event, groups) in hooks.into_iter().flatten() {
        let groups = groups.as_array_mut().into_iter().flatten();
        for hook in groups.flat_map(|group| layout.hooks_in_mut(group)) {
            if own_command(hook, host, layout).is_none() {
                continue;
            }
            found.push(event.clone());
            let mut old = None;
            for field in COMMANDS {
                if let Some(value) = hook.get_mut(field).filter(|value| **value != command) {
                    let before = mem::replace(value, command.into());
                    old = old.or(before.as_str().map(String::from));
                }
            }
            if let Some(old) = old {
                changes.push(Change::Update {
                    event: event.clone(),
                    from: old,
                    to: command.into(),
                });
            }
        }
    }
    for entry in entries {
        if found.iter().any(|event| event == entry.event) {
            continue;
        }
        settings
            .entry("hooks")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .and_then(|hooks| {
                let groups = hooks.entry(entry.event).or_insert_with(|| json!([]));
                groups.as_array_mut()
            })
            .ok_or_else(|| format!("`hooks.{}` is not a list", entry.event))?
            .push(layout.item(entry, command));
        changes.push(Change::Add {
            event: entry.event.into(),
            matcher: entry.matcher.map(String::from),
            timeout: entry.timeout,
            command: command.into(),
        });
    }
    Ok(changes)
}

/// Removes every entry of Buddy, and what only they filled. What was empty before stays.
pub fn disconnect(
    settings: &mut Object,
    host: &str,
    layout: Layout,
    not_events: &NotEvents,
) -> Result<Vec<Change>, String> {
    check(settings, layout, not_events)?;
    let mut changes = Vec::new();
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return Ok(changes);
    };
    hooks.retain(|event, groups| {
        let Some(groups) = groups.as_array_mut() else {
            return true;
        };
        let mut is_foreign = |hook: &Value| {
            let Some(command) = own_command(hook, host, layout) else {
                return true;
            };
            changes.push(Change::Remove {
                event: event.clone(),
                command: command.into(),
            });
            false
        };
        let before = groups.len();
        groups.retain_mut(|group| {
            if layout.is_hook(group) {
                return is_foreign(group);
            }
            let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                return true;
            };
            let before = list.len();
            list.retain(&mut is_foreign);
            list.len() == before || !list.is_empty()
        });
        groups.len() == before || !groups.is_empty()
    });
    let is_empty = hooks.is_empty();
    if !changes.is_empty() && is_empty && !layout.needs_hooks(settings) {
        // Plain `remove` would move the last key here.
        settings.shift_remove("hooks");
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_command_that_just_runs_buddy_is_its_own() {
        for command in [
            "buddy hook claude",
            "  buddy  hook claude ",
            "buddy hook claude 2>/dev/null || true",
            "/usr/local/bin/buddy hook claude",
            "~/.cargo/bin/buddy hook claude",
            "\"$HOME/.cargo/bin/buddy\" hook claude",
            "'/My Tools (new)/buddy' hook claude 2>/dev/null || true",
            "\"/My Tools (new)/buddy\" hook claude",
            r"/My\ Tools/buddy hook claude",
        ] {
            assert!(is_own(command, "claude"), "{command}");
        }
        for command in [
            "",
            "buddy",
            "buddy hook",
            "buddy hook codex",
            "buddy hook claude --more",
            "buddy watch",
            "my-buddy hook claude",
            "/opt/buddy/run hook claude",
            "buddy.sh hook claude",
            "echo buddy hook claude",
            "notify 'buddy hook claude'",
            "'buddy hook claude'",
            "buddy hook claude; say done",
            "buddy hook claude && say done",
            "buddy hook claude || true",
            "buddy hook claude > log",
            "buddy hook claude\nsay done",
            "tee log | buddy hook claude",
            "NAME=/a/buddy hook claude",
            "\"$(pick)/buddy\" hook claude",
            "`pick`/buddy hook claude",
            "'buddy hook claude",
        ] {
            assert!(!is_own(command, "claude"), "{command}");
        }
    }

    #[test]
    fn the_program_has_an_ending_only_on_windows() {
        for (program, on_windows, elsewhere) in [
            ("buddy", true, true),
            ("/c/tools/buddy", true, true),
            ("buddy.exe", true, false),
            (r"C:\My Tools\buddy.exe", true, false),
            (r"C:\tools\Buddy.EXE", true, false),
            (r"C:\buddy\run.exe", false, false),
            (r"C:\tools\my-buddy.exe", false, false),
            ("buddy.exe.sh", false, false),
        ] {
            assert_eq!(is_buddy(program, true), on_windows, "{program}");
            assert_eq!(is_buddy(program, false), elsewhere, "{program}");
        }
    }

    #[test]
    fn hooks_of_others_move_only_if_an_own_one_before_them_goes() {
        let own = json!({"type": "command", "command": "buddy hook codex"});
        let other = json!({"type": "command", "command": "say done"});
        let settings = json!({"hooks": {
            "Group": [{"hooks": [own]}, {"hooks": [other]}, {"hooks": [other]}],
            "Same": [{"hooks": [own, other]}],
            "Last": [{"hooks": [other, own]}, {"hooks": [own]}],
            "Kept": [{"hooks": [other]}],
        }});
        let before = settings.as_object().unwrap();
        let mut after = before.clone();
        disconnect(&mut after, "codex", Layout::Grouped, &NotEvents::Any).unwrap();
        let layout = Layout::Grouped;
        assert_eq!(moved(before, &after, "codex", layout), ["Group", "Same"]);
        let mut after = before.clone();
        connect(
            &mut after,
            "codex",
            Layout::Grouped,
            &NotEvents::Any,
            &[],
            "/new/buddy hook codex",
        )
        .unwrap();
        assert!(moved(before, &after, "codex", layout).is_empty());
    }

    #[test]
    fn a_command_for_any_path_is_recognized_again() {
        for program in ["/bin/buddy", "/My Tools/buddy", "/it's $1 \"a\"=`b`/buddy"] {
            for layout in [Layout::Grouped, Layout::Flat, Layout::Plain] {
                let command = command(program, "claude", layout);
                assert!(is_own(&command, "claude"), "{command}");
                let words = words(command.strip_suffix(layout.tail()).unwrap()).unwrap();
                assert_eq!(words, [program, "hook", "claude"]);
            }
        }
        let other = command("/bin/buddy-dev", "claude", Layout::Grouped);
        assert!(!is_own(&other, "claude"));
    }
}
