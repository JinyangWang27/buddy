mod agent;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod app;
mod background;
mod beach;
mod child;
mod choice;
mod clock;
mod cmux;
mod config_file;
mod connect;
#[cfg(windows)]
mod console;
mod daylight;
mod desktop;
mod entries;
mod events;
mod files;
mod frames;
#[cfg(target_os = "linux")]
mod ghostty;
mod git;
mod github;
mod hatch;
mod hook;
mod identity;
mod images;
mod journal;
mod json;
mod kitty;
mod level;
mod line;
mod line_fields;
mod look;
mod names;
mod nap;
mod open;
mod pane;
mod pet;
mod pets;
mod program;
mod progression;
mod raise;
mod recipe;
mod recipes;
mod repository;
mod rex;
mod run;
mod species;
mod sprite;
mod stdio;
mod store;
mod strip;
mod sync;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
mod tab;
mod test_failures;
mod transport;
mod usage;
mod watch;
mod witness;

use std::io::{self, Write};
use std::process;

use clap::{Args, Parser, Subcommand};

use species::Species;
use store::Store;

/// A terminal pet that shows which of your coding agents is waiting for you.
// Without the name, clap takes that of the package.
#[derive(Parser)]
#[command(name = "buddy", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

// What the user wants to see. No doc comment, because clap would take it for that of the command.
#[derive(Args)]
struct Wish {
    /// Without it and `--pet`, what `buddy look` says. Without that, the only pet of your own, else the species
    /// of the hatched Buddy, else sprout.
    #[arg(long, value_enum)]
    species: Option<Species>,
    /// Show the pet in this folder of `pets/` in the data directory instead of the species.
    #[arg(long, value_name = "ID")]
    pet: Option<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Watch your Buddy on the beach. Press Enter to open a bottle, A to open all finished ones at once, and q, Esc or
    /// Ctrl-C to leave.
    Watch {
        #[command(flatten)]
        wish: Wish,
        /// Draw a pet of your own with colored blocks, also where the terminal could show it as an image.
        #[arg(long)]
        blocks: bool,
        /// Leave when no agent session is left beside it. The strip runs this.
        #[arg(long, hide = true)]
        strip: bool,
    },
    /// Open the most urgent bottle and go to its session, like Enter in `buddy watch`: the longest wait,
    /// else what finished last. Answers with one JSON object.
    Open {
        /// The Claude Code session this is called from. Its own finished bottle is left out, and one that
        /// waits opens without a jump.
        #[arg(long, value_name = "ID", value_parser = id)]
        from: Option<String>,
        /// The `id` of the last answer. Without bottles, the next session that waits follows.
        #[arg(long, value_name = "ID", value_parser = id)]
        after: Option<String>,
        /// This one instead of the most urgent, by the `id` that `buddy frames` gives it. Opens nothing if it is gone.
        #[arg(long, value_name = "ID", value_parser = id, conflicts_with = "after")]
        id: Option<String>,
        /// After the jump, bring the terminal's app to the front, for a program outside the terminal such as a
        /// desktop pet. On macOS only if the app is known and runs. On Windows, a jump brings the
        /// window anyway, and with this the answer says whether it came.
        #[arg(long)]
        raise: bool,
        /// Open every finished bottle at once and go nowhere, like `A` in `buddy watch`. Bottles of sessions that wait
        /// for you stay.
        #[arg(long, conflicts_with_all = ["after", "id", "raise"])]
        finished: bool,
    },
    /// Stream the Buddy alone and the sessions' state as JSON lines, for a program that draws them.
    Frames {
        #[command(flatten)]
        wish: Wish,
        /// The Claude Code session that shows the stream. Its own finished bottle is left out.
        #[arg(long, value_name = "ID", value_parser = id)]
        from: Option<String>,
    },
    /// Hatch your Buddy. If there is one already, here or on a device that has synced, it stays as it is.
    Hatch {
        /// 1 to 32 characters.
        #[arg(value_name = "NAME", value_parser = names::parse_name, default_value = hatch::DEFAULT_NAME)]
        name: String,
        /// Sprout if left out. If you have a pet of your own, it is drawn instead where possible.
        #[arg(long, value_enum)]
        species: Option<Species>,
    },
    /// Give your Buddy another name, on all your devices.
    Rename {
        /// 1 to 32 characters.
        #[arg(value_name = "NAME", value_parser = names::parse_name)]
        name: String,
    },
    /// Turn your Buddy into another species, on all your devices. This works only once, from level 10 on, and asks
    /// first. It stays the same Buddy, with its name and its level. A pet of your own and what `buddy look` chose are
    /// still drawn first.
    Species {
        /// Without it, print the species and whether it can still change.
        #[arg(value_name = "SPECIES", value_enum)]
        species: Option<Species>,
        /// Agree in advance, for scripts.
        #[arg(long, requires = "species")]
        yes: bool,
    },
    /// Choose what your Buddy looks like on this device, in every view at once. Without an option, print it.
    /// It stays the same Buddy, with its name and its level, and your other devices do not follow.
    Look(look::Request),
    /// Bring a pet of your own to this device.
    Pet {
        #[command(subcommand)]
        action: pets::Action,
    },
    /// Print who your Buddy is, when and where it hatched, and its level. Fails if an event log cannot be
    /// read, and names it.
    Status {
        /// Print one JSON object instead.
        #[arg(long)]
        json: bool,
    },
    /// Print the level of your Buddy and what earned it, worked out from the event logs.
    Level {
        /// Print one JSON object instead.
        #[arg(long)]
        json: bool,
    },
    /// Print how many sessions wait for you, have finished and work, in one line for a status line. Fails if
    /// the folder of the event logs cannot be read.
    Line,
    /// Print how much of its 5-hour and weekly limit Claude Code has used, as far as it told its status line.
    Usage {
        /// For the status line of Claude Code, in front of its command, as in `buddy usage --tee | buddy line`. Notes
        /// the limits in what Claude Code sends and passes everything on.
        #[arg(long)]
        tee: bool,
    },
    /// Run a skill on what comes in through a pipe, or a recipe that was learned here. Exits with 1 if the answer is
    /// bad news, such as a failed test, with 2 if there is no answer that can be trusted, and with 3 or more if the
    /// recipe did not run to its end.
    Run {
        /// `test-failures` picks the failures out of the output of `cargo test` or `pytest`: `cargo test
        /// --no-fail-fast 2>&1 | buddy run test-failures`, `pytest 2>&1 | buddy run test-failures`. Any other name
        /// is a recipe of this repository.
        #[arg(value_name = "SKILL")]
        skill: run::Skill,
        /// Print one JSON object instead.
        #[arg(long)]
        json: bool,
    },
    /// List the bundled skills and the recipes of this repository, and which of these were learned here.
    Skills,
    /// Look at a recipe of this repository, `.buddy/skills/NAME.json`, and approve it for `buddy run`. Asks in a
    /// terminal, and only there.
    Learn {
        #[arg(value_name = "NAME", value_parser = recipe_id)]
        name: String,
    },
    /// Take back what `buddy learn` approved in this repository.
    Forget {
        #[arg(value_name = "NAME", value_parser = recipe_id)]
        name: String,
    },
    /// Print the name this device is shown under, or set it. Other devices will see it.
    DeviceName {
        /// 1 to 32 characters. Without it, the current name is printed.
        #[arg(value_name = "NAME", value_parser = names::parse_name)]
        name: Option<String>,
    },
    /// Exchange event logs with your other devices now. Once a repository is set up, this also happens
    /// by itself.
    Sync {
        #[command(subcommand)]
        action: Option<SyncAction>,
    },
    /// Deprecated, to be removed in a later version: the desktop pet will take its place. Let `buddy watch` open
    /// by itself in a small pane below agent sessions, once per window in Rex and once per workspace in cmux.
    /// Without a subcommand, print whether it does.
    Strip {
        #[command(subcommand)]
        action: Option<StripAction>,
    },
    /// Let the desktop pet show on this device while its app is open. It does until you turn it off. The strip
    /// has a switch of its own. Without a subcommand, print whether the pet may show.
    Desktop {
        #[command(subcommand)]
        action: Option<DesktopAction>,
    },
    /// Add Buddy's hook entries to the settings of an agent program. Shows them and asks first.
    Connect(connect::Request),
    /// Remove Buddy's hook entries from the settings of an agent program. Shows them and asks first.
    Disconnect(connect::Request),
    /// Record one event of an agent from stdin. The hooks that `buddy connect` adds run this, not you.
    Hook {
        /// The agent, `claude`, `codex` or `copilot`.
        // Accept anything. A usage error exits with 2, which tells the host to block.
        #[arg(
            value_name = "AGENT",
            trailing_var_arg = true,
            allow_hyphen_values = true
        )]
        args: Vec<String>,
    },
    /// What a jump runs. Prints where the console of a process shows.
    #[cfg(windows)]
    #[command(name = console::FIND, hide = true)]
    FindConsole {
        process: u32,
        /// When it was started, or another process may have its number.
        born: u64,
        /// Select its tab too.
        #[arg(long)]
        tab: bool,
    },
}

#[derive(Subcommand)]
enum SyncAction {
    /// Set up sync with a private repository `buddy-events` of your GitHub account. Finds it there, or makes it
    /// after asking. Run this on each device. Needs `gh`, and says what to do by hand without it.
    Setup {
        /// Agree in advance.
        #[arg(long)]
        yes: bool,
    },
    /// Use a git repository, now and by itself from then on. Keep it private, it shows the folder name of each session.
    Git {
        /// https://, ssh://, file://, user@host:path or a local path.
        // Checked later, because a usage error would repeat an address that may hold a token.
        #[arg(value_name = "URL", allow_hyphen_values = true)]
        url: String,
    },
    /// Print whether sync is set up, when it last worked, and what went wrong. Exits with 1 if it is not
    /// set up, the last attempt failed, this device's log was not sent or a fault here kept out another one.
    Status,
    /// Take back what the repository holds of this device's log and the log here lacks. What was recorded
    /// here since then stays and follows it. Asks first if more than that differs, or if somebody else may have
    /// written what the repository holds.
    Restore {
        /// Agree in advance.
        #[arg(long)]
        yes: bool,
    },
    /// Replace what the repository holds of this device's log with the log here. Shows how they differ and asks
    /// first. What the repository held is saved on this device.
    Keep {
        /// Agree in advance.
        #[arg(long)]
        yes: bool,
    },
    /// Forget the repository. Logs that arrived stay, and the repository stays as it is.
    Off,
    /// What hooks and views start. Prints nothing.
    #[command(name = sync::BACKGROUND, hide = true)]
    Background,
}

#[derive(Subcommand)]
enum StripAction {
    /// Open strips from now on, also in windows and workspaces where you closed one.
    On,
    /// Open no strips. Those that are open close within seconds.
    Off,
    /// Print whether strips open.
    Status,
    /// What hooks start. Prints nothing.
    #[command(name = strip::OPEN, hide = true)]
    Open,
}

#[derive(Subcommand)]
enum DesktopAction {
    /// Show the pet while its app is open. Does not open the app.
    On,
    /// Hide the pet, within seconds if it is there. Its app stays open.
    Off,
    /// Print whether the pet may show.
    Status,
}

/// IDs are only compared, and yet nothing but an ID gets in.
fn id(text: &str) -> Result<String, &'static str> {
    names::is_id(text)
        .then(|| text.into())
        .ok_or("expected a UUID")
}

fn recipe_id(text: &str) -> Result<String, &'static str> {
    recipe::is_id(text)
        .then(|| text.into())
        .ok_or("expected up to 40 lowercase letters, digits and hyphens, with a letter first")
}

fn device_name(name: Option<String>) -> io::Result<()> {
    let store = Store::open()?;
    let name = match name {
        Some(name) => {
            store.set_device_name(&name)?;
            name
        }
        None => store.device_name(&store.device()?),
    };
    stdio::say(&name)
}

fn sync(action: Option<SyncAction>) -> io::Result<()> {
    let store = Store::open()?;
    let consent = |is_given| sync::Consent {
        is_given,
        ask: &stdio::confirm,
    };
    match action {
        None => sync::run(&store),
        Some(SyncAction::Setup { yes }) => sync::set_up(&store, consent(yes)).map(exit_unless),
        Some(SyncAction::Git { url }) => sync::use_git(&store, &url),
        Some(SyncAction::Status) => sync::status(&store).map(exit_unless),
        Some(SyncAction::Restore { yes }) => sync::restore(&store, consent(yes)),
        Some(SyncAction::Keep { yes }) => sync::keep(&store, consent(yes)),
        Some(SyncAction::Off) => sync::off(&store),
        Some(SyncAction::Background) => {
            sync::background(&store);
            Ok(())
        }
    }
}

fn strip(action: Option<StripAction>) -> io::Result<()> {
    let store = Store::open()?;
    match action {
        None | Some(StripAction::Status) => strip::status(&store),
        Some(StripAction::On) => strip::on(&store),
        Some(StripAction::Off) => strip::off(&store),
        Some(StripAction::Open) => {
            strip::open(&store);
            Ok(())
        }
    }
}

fn desktop(action: Option<DesktopAction>) -> io::Result<()> {
    let store = Store::open()?;
    match action {
        None | Some(DesktopAction::Status) => desktop::status(&store),
        Some(DesktopAction::On) => desktop::on(&store),
        Some(DesktopAction::Off) => desktop::off(&store),
    }
}

/// Ends with exit code 1 if the answer that was printed is no good news.
fn exit_unless(is_good: bool) {
    if !is_good {
        process::exit(1);
    }
}

/// Tells why a command failed, and ends with exit code 1 then.
fn finish(command: &str, result: io::Result<()>) {
    if let Err(e) = result {
        // Nothing helps if stderr is closed.
        let _ = writeln!(io::stderr(), "buddy {command}: {e}");
        process::exit(1);
    }
}

/// Runs a skill. Exit code 1 is about the result, so everything else that goes wrong has another one.
fn run(skill: &run::Skill, json: bool) {
    match run::run(skill, json) {
        Ok(is_good) => exit_unless(is_good),
        Err(e) => {
            let _ = writeln!(io::stderr(), "buddy run: {}", e.text);
            process::exit(e.code);
        }
    }
}

fn main() {
    #[cfg(unix)]
    child::exec_if_apart();
    match Cli::parse().command {
        Command::Watch {
            wish,
            blocks,
            strip,
        } => {
            let result = watch::run(wish.species, wish.pet.as_deref(), strip, blocks);
            finish("watch", result);
        }
        // These tell by themselves what went wrong.
        Command::Open {
            from,
            finished: true,
            ..
        } => open::run_finished(from.as_deref()),
        Command::Open {
            from,
            after,
            id,
            raise,
            finished: false,
        } => open::run(from.as_deref(), after.as_deref(), id.as_deref(), raise),
        Command::Hook { args } => hook::run(args.first().map(String::as_str)),
        #[cfg(windows)]
        Command::FindConsole { process, born, tab } => console::find(process, born, tab),
        Command::Frames { wish, from } => {
            let result = frames::run(wish.species, wish.pet.as_deref(), from.as_deref());
            finish("frames", result);
        }
        Command::Hatch { name, species } => finish("hatch", hatch::hatch(&name, species)),
        Command::Rename { name } => finish("rename", hatch::rename(&name)),
        Command::Species { species, yes } => finish("species", hatch::species(species, yes)),
        Command::Look(request) => finish("look", look::run(&request)),
        Command::Pet { action } => finish("pet", pets::run(&action)),
        Command::Status { json } => finish("status", hatch::status(json).map(exit_unless)),
        Command::Level { json } => finish("level", level::run(json)),
        Command::Line => finish("line", line::run()),
        Command::Usage { tee: true } => finish("usage", usage::tee()),
        Command::Usage { tee: false } => finish("usage", usage::show()),
        Command::Run { skill, json } => run(&skill, json),
        Command::Skills => finish("skills", recipes::list()),
        Command::Learn { name } => finish("learn", recipes::learn(&name)),
        Command::Forget { name } => finish("forget", recipes::forget(&name)),
        Command::DeviceName { name } => finish("device-name", device_name(name)),
        Command::Sync { action } => finish("sync", sync(action)),
        Command::Strip { action } => finish("strip", strip(action)),
        Command::Desktop { action } => finish("desktop", desktop(action)),
        Command::Connect(request) => finish("connect", connect::connect(&request)),
        Command::Disconnect(request) => finish("disconnect", connect::disconnect(&request)),
    }
}
