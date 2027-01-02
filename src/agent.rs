//! The agent programs that Buddy listens to.
//!
//! All that is particular to one of them is in its own file, as one `Adapter`. That is a value and not a
//! trait, so a new agent does not compile until each part is there. Everything else in Buddy knows an agent
//! only by this enum and through its adapter.
//!
//! What works through the adapters is here too: `hook` with `record`, and `connect` with `entries`, `config_file` and
//! `document`, which reads and writes the formats `json` and `yaml`. `processes` is for agents that run their hooks in the
//! background. `usage` is about the limits of Claude Code, and `tokens` about what all agents have used, as the program
//! ccusage counts it, which `ccusage` runs.

mod ccusage;
mod claude;
mod codebuddy;
mod codex;
mod config_file;
pub mod connect;
mod copilot;
mod document;
mod entries;
mod hermes;
pub mod hook;
mod json;
mod like_claude;
mod processes;
mod qwen;
mod qwenwork;
mod record;
pub mod tokens;
pub mod usage;
mod workbuddy;
mod yaml;

use clap::ValueEnum;

use crate::events::Kind;
use crate::store::KnownPane;
use document::Format;
use entries::{Change, Entry, Layout, NotEvents};

// The comments are what `buddy connect --help` says.
#[derive(Clone, Copy, ValueEnum)]
pub enum Agent {
    /// Claude Code
    Claude,
    /// Codex
    Codex,
    /// GitHub Copilot CLI
    Copilot,
    /// Qwen Code
    Qwen,
    /// CodeBuddy Code
    #[value(name = "codebuddy")]
    CodeBuddy,
    /// WorkBuddy
    #[value(name = "workbuddy")]
    WorkBuddy,
    /// QwenWork
    #[value(name = "qwenwork")]
    QwenWork,
    /// Hermes Agent
    Hermes,
}

/// What Buddy has to know about an agent program.
#[derive(Clone)]
struct Adapter {
    /// The argument of `buddy hook`, and part of a session's identity in the log and in the pane record. So it
    /// can never change.
    pub name: &'static str,
    /// What its users call it.
    pub title: &'static str,
    /// Makes a report of what the agent passed to `buddy hook`. `None` if that is nothing Buddy records.
    pub read: fn(&[u8]) -> serde_json::Result<Option<Report>>,
    /// Whether it says when it waits for the user. Without that, the pet never waves for it, and
    /// `buddy connect` says so.
    pub tells_when_it_waits: bool,
    /// Whether the real program was recorded for the tests. If not, the rest follows what is written about it, and
    /// `buddy connect` says so.
    pub is_recorded: bool,
    pub pane: PaneOf,
    pub settings: Settings,
}

/// What a session did, in Buddy's terms. Prompts, messages and tool input are not in it.
struct Report {
    pub session: String,
    pub kind: Kind,
    /// The working directory of the session. `None` if the agent does not tell. The session then keeps the project it is on
    /// record with.
    pub folder: Option<String>,
    /// What the user calls the session, empty if it has no name. `None` if the payload does not tell.
    pub title: Option<String>,
    /// Where the session was started. `None` if the agent does not tell, or if nothing needs it.
    pub start: Option<Start>,
    /// Whether it comes with every tool call, and so is often no news.
    pub is_tool_call: bool,
    /// Whether it says that a plan waits for the user, or that the user has decided about it. Until then, no other tool
    /// call ends the waiting. An agent whose plans are like any approval never says so.
    pub is_about_plan: bool,
    /// Whether the session may be one that no user knows. Then the report counts only if the session is on record
    /// and has not ended.
    pub may_be_unknown: bool,
    /// Whether the folder may be another one than that of the session, such as the one it was resumed from. Then the
    /// project it is on record with counts more.
    pub is_folder_uncertain: bool,
}

/// The directory in which a session was started, as a whole path. It stays on this device.
struct Start {
    pub folder: String,
    /// Whether the agent says so. Else it is the working directory of now, which counts only as long as nothing is known:
    /// the session may have moved since.
    pub is_certain: bool,
}

/// How the pane of a session is found.
#[derive(Clone)]
enum PaneOf {
    /// The agent runs its hooks in the terminal of the session, so their variables name the pane.
    Hook,
    /// The variables may be those of another terminal. This is given what they name, and what the session did. It
    /// takes time.
    Search(fn(Option<KnownPane>, &Report) -> Option<KnownPane>),
}

/// The file that holds the agent's hooks, and what `buddy connect` and `buddy disconnect` do and say about it.
#[derive(Clone)]
struct Settings {
    /// The variable that names the folder of the file, if it is set.
    pub variable: Option<&'static str>,
    /// Whether the agent itself takes a `~` at the start of that variable for the home directory.
    pub knows_tilde: bool,
    /// The folder otherwise, in the home directory.
    pub folder: &'static str,
    pub file: &'static str,
    pub format: Format,
    pub layout: Layout,
    /// What else can stand among the lists of the events. Buddy leaves it alone.
    pub not_events: NotEvents,
    pub entries: &'static [Entry],
    /// Why Buddy does not connect it on Windows, if so. [Architecture](../docs/architecture.md#windows) says the same.
    pub not_on_windows: Option<NotOnWindows>,
    /// What to know before agreeing. The second argument names the events in which hooks of others change places.
    pub cautions: fn(&[Change], &[String]) -> Vec<String>,
    /// What may still be missing although every entry is there.
    pub reminder: Option<&'static str>,
    /// What is left to the user after the change.
    pub next_steps: fn(&[Change]) -> Vec<&'static str>,
}

/// Why Buddy does not connect an agent on Windows.
#[derive(Clone, Copy)]
enum NotOnWindows {
    /// It runs hooks there in another shell than on Unix. The entries need a command that this one understands.
    AnotherShell,
    /// Nobody has tried it there. The entries may work as they are, or not.
    Untried,
}

impl NotOnWindows {
    /// What `buddy connect` says about the agent with this title.
    fn text(self, title: &str) -> String {
        let why = match self {
            Self::AnotherShell => {
                "It runs hooks there in another shell, and the entries of Buddy are for a Unix one"
            }
            Self::Untried => "Nobody has tried it there",
        };
        format!("Buddy does not connect {title} on Windows yet. {why}")
    }
}

impl Agent {
    /// The one that can show Buddy inside its own interface, by the mod. Only its sessions call `buddy frames` and
    /// `buddy open` with `--from`.
    pub const WITH_MOD: Self = Self::Claude;

    fn from_name(name: &str) -> Option<Self> {
        Self::value_variants()
            .iter()
            .copied()
            .find(|agent| agent.name() == name)
    }

    /// Every name, for a sentence: `claude, codex or copilot`.
    fn names() -> String {
        let names: Vec<_> = Self::value_variants().iter().map(|a| a.name()).collect();
        match names.as_slice() {
            [first @ .., last] if !first.is_empty() => format!("{} or {last}", first.join(", ")),
            _ => names.concat(),
        }
    }

    pub fn name(self) -> &'static str {
        self.adapter().name
    }

    fn adapter(self) -> &'static Adapter {
        match self {
            Self::Claude => &claude::ADAPTER,
            Self::Codex => &codex::ADAPTER,
            Self::Copilot => &copilot::ADAPTER,
            Self::Qwen => &qwen::ADAPTER,
            Self::CodeBuddy => &codebuddy::ADAPTER,
            Self::WorkBuddy => &workbuddy::ADAPTER,
            Self::QwenWork => &qwenwork::ADAPTER,
            Self::Hermes => &hermes::ADAPTER,
        }
    }
}

/// An entry for all of an event, with the time Buddy needs.
const fn entry(event: &'static str) -> Entry {
    Entry {
        event,
        matcher: None,
        timeout: Some(5),
    }
}

/// Whether the changes only take entries of Buddy away.
fn only_removes(changes: &[Change]) -> bool {
    changes.iter().all(|c| matches!(c, Change::Remove { .. }))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn each_agent_is_called_the_same_everywhere() {
        for agent in Agent::value_variants() {
            let argument = agent.to_possible_value().unwrap();
            assert_eq!(argument.get_name(), agent.name());
            assert_eq!(
                argument.get_help().unwrap().to_string(),
                agent.adapter().title
            );
            let found = Agent::from_name(agent.name()).unwrap();
            assert_eq!(found.name(), agent.name());
        }
        assert!(Agent::from_name("").is_none());
        assert_eq!(
            Agent::names(),
            "claude, codex, copilot, qwen, codebuddy, workbuddy, qwenwork or hermes"
        );
    }

    /// The table is about each agent, and says what `buddy connect` says.
    #[test]
    fn the_docs_give_the_same_reason_for_each_agent_that_is_refused_on_windows() {
        let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/architecture.md");
        let docs = std::fs::read_to_string(docs).unwrap();
        for agent in Agent::value_variants() {
            let command = format!("`buddy connect {}`", agent.name());
            let mut rows = docs
                .lines()
                .filter(|line| line.starts_with('|') && line.contains(&command));
            let (Some(row), None) = (rows.next(), rows.next()) else {
                panic!("not one row for {command}");
            };
            let adapter = agent.adapter();
            let Some(why) = adapter.settings.not_on_windows else {
                assert!(!row.contains("Refuses."), "{row}");
                continue;
            };
            let text = why.text(adapter.title);
            let (_, reason) = text.split_once(" yet. ").unwrap();
            assert!(row.contains(&format!("| Refuses. {reason}.")), "{row}");
        }
    }

    /// `buddy connect` warns of the others.
    #[test]
    fn only_an_agent_with_a_recording_counts_as_recorded() {
        let recordings = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/payloads");
        for agent in Agent::value_variants() {
            let is_there = recordings.join(agent.name()).is_dir();
            assert_eq!(agent.adapter().is_recorded, is_there, "{}", agent.name());
        }
    }
}
