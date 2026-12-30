//! `buddy connect` and `buddy disconnect`: add Buddy's hook entries to the settings of an agent host, or
//! remove them, once the user has seen the changes and agreed.

use std::env;
use std::io::{self, Write};
use std::path::{self, Path, PathBuf};

use clap::Args;
use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Map, Value};

use crate::agent::{self, Adapter, Agent, Settings};
use crate::base::stdio;
use crate::config_file::ConfigFile;
use crate::entries::{self, Change, Layout};
use crate::json::{self, Numbers};

#[derive(Args)]
pub struct Request {
    /// The agent program.
    #[arg(value_name = "HOST", value_enum)]
    host: Agent,
    /// Change this settings file instead of your own one, for example `.claude/settings.json` or
    /// `.codex/hooks.json` of a project.
    #[arg(long, value_name = "PATH")]
    file: Option<PathBuf>,
    /// Agree to the changes in advance.
    #[arg(long)]
    yes: bool,
}

pub fn connect(request: &Request) -> io::Result<()> {
    let Adapter { name, settings, .. } = request.host.adapter();
    if let Some(why) = settings.not_on_windows.filter(|_| cfg!(windows)) {
        return Err(io::Error::other(why));
    }
    // As it was started, so that a link that survives updates stays in the path. Linux resolves it.
    let program = path::absolute(env::current_exe()?)?;
    let program = program
        .to_str()
        .ok_or_else(|| io::Error::other("the path of this program is not valid UTF-8"))?;
    let command = entries::command(program, name);
    if !entries::is_own(&command, name) {
        return Err(io::Error::other(format!(
            "this program is {program:?}. Buddy recognizes its entries by the file name `buddy`, so \
             rename it first"
        )));
    }
    change(
        request,
        "Buddy is already connected. Nothing to change in",
        settings.reminder,
        |file| {
            if file.is_empty() && is_file_of_hooks(request) {
                file.insert("version".into(), 1.into());
            }
            entries::connect(
                file,
                name,
                settings.layout,
                settings.not_events,
                settings.entries,
                &command,
            )
        },
    )
}

/// Whether it is a file for nothing but hooks as Copilot has them, which says its version. Copilot warns of a version
/// in its `settings.json`, which can hold hooks too.
fn is_file_of_hooks(request: &Request) -> bool {
    let named = request.file.as_deref().and_then(Path::file_name);
    let is_settings = named.is_some_and(|name| name.to_string_lossy().starts_with("settings."));
    request.host.adapter().settings.layout == Layout::Flat && !is_settings
}

pub fn disconnect(request: &Request) -> io::Result<()> {
    let Adapter { name, settings, .. } = request.host.adapter();
    change(request, "Buddy has no entries in", None, |file| {
        entries::disconnect(file, name, settings.layout, settings.not_events)
    })
}

/// The user's own settings file.
fn path_of(settings: &Settings) -> io::Result<PathBuf> {
    let set = settings.variable.and_then(env::var_os);
    let set = set.filter(|folder| !folder.is_empty());
    set.map(PathBuf::from)
        .map(|folder| match folder.strip_prefix("~") {
            // The shell has not replaced it, as within quotes.
            Ok(rest) if settings.knows_tilde => {
                env::home_dir().map_or(folder.clone(), |home| home.join(rest))
            }
            _ => folder,
        })
        .or_else(|| Some(env::home_dir()?.join(settings.folder)))
        .map(|folder| folder.join(settings.file))
        .ok_or_else(|| io::Error::other("no home directory"))
}

/// Shows what `edit` would do to the settings, asks, and does it. If that is nothing, it says so, followed
/// by the reminder.
fn change(
    request: &Request,
    nothing_to_do: &str,
    reminder: Option<&str>,
    edit: impl FnOnce(&mut Map<String, Value>) -> Result<Vec<Change>, String>,
) -> io::Result<()> {
    let agent = request.host.adapter();
    let path = match &request.file {
        Some(path) => path.clone(),
        None => path_of(&agent.settings)?,
    };
    let about = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", path.display()));
    let refuse = |why: String| about(io::Error::other(format!("{why}. It was left as it is")));

    let file = ConfigFile::open(&path).map_err(about)?;
    let old = file
        .content()
        .map(|text| str::from_utf8(text).map_err(|_| refuse("it is not valid UTF-8".into())))
        .transpose()?;
    let (mut settings, numbers) = match old {
        Some(text) => match json::parse(text) {
            Ok((Value::Object(settings), numbers)) => (settings, numbers),
            Ok(_) => return Err(refuse("it does not hold a JSON object".into())),
            // Valid JSON, but a repeated key would get lost.
            Err(e) if e.is_data() => return Err(refuse(e.to_string())),
            Err(e) => return Err(refuse(format!("it is not valid JSON ({e})"))),
        },
        None => (Map::new(), Numbers::default()),
    };
    let is_laid_out_anew =
        old.is_some_and(|text| render(&settings, &numbers, text).ok().as_deref() != Some(text));
    let before = settings.clone();
    let changes = edit(&mut settings).map_err(refuse)?;

    let mut out = io::stdout();
    if changes.is_empty() {
        writeln!(out, "{nothing_to_do} {}.", file.named().display())?;
        if let Some(reminder) = reminder {
            writeln!(out, "{reminder}")?;
        }
        return Ok(());
    }
    let new = render(&settings, &numbers, old.unwrap_or("\n"))?;
    preview(&mut out, &file, &changes, is_laid_out_anew)?;
    let moved = entries::moved(&before, &settings, agent.name);
    for caution in cautions(agent, &changes, &moved) {
        writeln!(out, "{caution}")?;
    }
    if !request.yes && !stdio::confirm("Change this file?")? {
        return writeln!(out, "Nothing was changed.");
    }
    file.replace(new.as_bytes()).map_err(about)?;

    // It is done, whether or not someone still reads this.
    let count = match changes.len() {
        1 => "1 entry".into(),
        n => format!("{n} entries"),
    };
    let _ = writeln!(out, "\nChanged {count} in {}.", file.real().display());
    if old.is_some() {
        let backup = file.backup();
        let _ = writeln!(out, "The previous content is in {}.", backup.display());
    }
    for step in (agent.settings.next_steps)(&changes) {
        let _ = writeln!(out, "{step}");
    }
    Ok(())
}

/// What to know before agreeing.
fn cautions(agent: &Adapter, changes: &[Change], moved: &[String]) -> Vec<String> {
    let mut cautions = (agent.settings.cautions)(changes, moved);
    if !agent.tells_when_it_waits && !agent::only_removes(changes) {
        cautions.push(format!(
            "{} does not say when it waits for you, so your Buddy will not wave for it.",
            agent.title
        ));
    }
    if !agent.is_recorded && !agent::only_removes(changes) {
        cautions.push(format!(
            "Nobody has tried Buddy with {} yet. Its sessions may not show up, or your Buddy may not wave when one \
             waits. Please say how it went at https://github.com/JinyangWang27/buddy/issues.",
            agent.title
        ));
    }
    cautions
}

fn preview(
    out: &mut impl Write,
    file: &ConfigFile,
    changes: &[Change],
    is_laid_out_anew: bool,
) -> io::Result<()> {
    writeln!(out, "Settings file: {}", file.named().display())?;
    if file.real() != file.named() {
        writeln!(out, "It leads to:   {}", file.real().display())?;
    }
    if file.content().is_none() {
        writeln!(out, "It does not exist yet and will be created.")?;
    }
    writeln!(out)?;
    for change in changes {
        match change {
            Change::Add {
                event,
                matcher,
                timeout,
                command,
            } => {
                writeln!(out, "Add to {event}:")?;
                writeln!(out, "    {command}")?;
                if let Some(matcher) = matcher {
                    writeln!(out, "    only for {matcher}")?;
                }
                if let Some(timeout) = timeout {
                    writeln!(out, "    stopped after {timeout} seconds")?;
                }
            }
            Change::Update { event, from, to } => {
                writeln!(out, "Change in {event}:")?;
                writeln!(out, "    from {from}")?;
                writeln!(out, "    to   {to}")?;
            }
            Change::Remove { event, command } => {
                writeln!(out, "Remove from {event}:")?;
                writeln!(out, "    {command}")?;
            }
        }
    }
    writeln!(out, "\nAll other settings and hooks stay.")?;
    if is_laid_out_anew {
        writeln!(out, "Line breaks and spaces in the file will change.")?;
    }
    Ok(())
}

/// The settings as text, with the numbers, the indentation and the last line break of the text they came from.
fn render(settings: &Map<String, Value>, numbers: &Numbers, like: &str) -> io::Result<String> {
    let indent = like.lines().find_map(|line| {
        let (indent, rest) = line.split_at(line.len() - line.trim_start().len());
        (!indent.is_empty() && !rest.is_empty()).then_some(indent)
    });
    let formatter = PrettyFormatter::with_indent(indent.unwrap_or("  ").as_bytes());
    let mut text = Vec::new();
    settings.serialize(&mut Serializer::with_formatter(&mut text, formatter))?;
    let text = String::from_utf8(text).map_err(io::Error::other)?;
    let mut text = numbers.restore(&text);
    if like.ends_with('\n') {
        text.push('\n');
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_connects_an_agent_that_does_not_say_when_it_waits_or_was_never_tried_is_told() {
        let command = String::new();
        let added = [Change::Add {
            event: "Stop".into(),
            matcher: None,
            timeout: None,
            command: command.clone(),
        }];
        let event = "Stop".into();
        let removed = [Change::Remove { event, command }];
        // None is like that yet.
        let agent = Agent::Claude.adapter();
        assert!(cautions(agent, &added, &[]).is_empty());
        let silent = Adapter {
            tells_when_it_waits: false,
            ..agent.clone()
        };
        let told = cautions(&silent, &added, &[]);
        assert!(told[0].starts_with("Claude Code does not say when it waits"));
        assert!(cautions(&silent, &removed, &[]).is_empty());

        let untried = Agent::WorkBuddy.adapter();
        let told = cautions(untried, &added, &[]);
        assert!(told[0].starts_with("Nobody has tried Buddy with WorkBuddy yet"));
        assert!(cautions(untried, &removed, &[]).is_empty());
    }
}
