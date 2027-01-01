//! The command `buddy run`: a bundled skill turns its input into a compact result. A recipe that the user approved
//! gets that input from a command, which Buddy starts itself.
//!
//! It writes nothing but the answer and earns nothing. A bundled skill needs no data directory and starts no
//! process.

use std::io::{self, IsTerminal, Read};
use std::str::FromStr;

use crate::base::stdio::say;

use super::recipe::{self, Reducer};
use super::recipes::{self, Refusal};
use super::test_failures;

/// More than a large suite prints. The input is held in memory.
const LARGEST_INPUT: u64 = 8 * 1024 * 1024;

/// What to run.
#[derive(Clone)]
pub enum Skill {
    Bundled(Reducer),
    Recipe(String),
}

impl FromStr for Skill {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match Reducer::of(text) {
            Some(reducer) => Ok(Self::Bundled(reducer)),
            None if recipe::is_id(text) => Ok(Self::Recipe(text.into())),
            None => Err("this can be no skill. `buddy skills` lists those that are there"),
        }
    }
}

/// Why there is no answer, with the exit code that says so. 1 would mean that something failed.
pub struct Failure {
    pub code: i32,
    pub text: String,
}

/// The input is not understood, or it contradicts the exit code. Wrong arguments end with this too.
const NO_ANSWER: i32 = 2;
const NOT_LEARNED: i32 = 3;
const CHANGED: i32 = 4;
const NOT_HERE: i32 = 5;
const NOT_STARTED: i32 = 6;
#[cfg(unix)]
const ENDED_BY_SIGNAL: i32 = 7;
#[cfg(unix)]
const TIMED_OUT: i32 = 8;

impl Failure {
    fn new(code: i32, text: impl Into<String>) -> Self {
        let text = text.into();
        Self { code, text }
    }
}

impl<E: Into<io::Error>> From<E> for Failure {
    fn from(e: E) -> Self {
        Self::new(NO_ANSWER, e.into().to_string())
    }
}

impl From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Self {
        let (code, text) = match refusal {
            Refusal::NotLearned(text) => (NOT_LEARNED, text),
            Refusal::Changed(text) => (CHANGED, text),
            Refusal::NotHere(text) => (NOT_HERE, text),
            Refusal::NoProgram(text) => (NOT_STARTED, text),
        };
        Self::new(code, text)
    }
}

/// Returns whether the answer is good news. An error means that nothing is known about that.
pub fn run(skill: &Skill, json: bool) -> Result<bool, Failure> {
    match skill {
        Skill::Bundled(Reducer::TestFailures) => {
            let report = test_failures::read(&input()?)
                .map_err(|e| Failure::new(NO_ANSWER, e.to_string()))?;
            answer(&report, json)?;
            Ok(report.is_good())
        }
        Skill::Recipe(id) => start(id, json),
    }
}

fn answer(report: &test_failures::Report, json: bool) -> io::Result<()> {
    say(&if json {
        serde_json::to_string(report)?
    } else {
        report.text()
    })
}

/// Runs a recipe and gives the answer of its reducer. The exit code of the command has to agree with it.
#[cfg(unix)]
fn start(id: &str, json: bool) -> Result<bool, Failure> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use signal_hook::consts::SIGHUP;
    use signal_hook::flag;

    use crate::base::background::{STOPPING, parent};
    use crate::base::child::{End, Limits, Outcome, Start, run_joined};

    // Before anything is started, so that no signal is missed.
    let parent_before = parent();
    let signal = Arc::new(AtomicUsize::new(0));
    for &number in STOPPING {
        let value = number.unsigned_abs() as usize;
        flag::register_usize(number, Arc::clone(&signal), value)?;
    }
    let asked = || match signal.load(Ordering::SeqCst) {
        // The caller is gone, and nobody waits for the answer.
        0 => (parent() != parent_before).then_some(SIGHUP),
        number => i32::try_from(number).ok(),
    };

    let approved = recipes::approved(id)?;
    let recipe = &approved.recipe;
    let command = Start {
        program: &approved.program,
        arguments: &recipe.command[1..],
        folder: &approved.root,
    };
    let limits = Limits {
        patience: recipe.patience,
        longest: LARGEST_INPUT,
    };
    let run = run_joined(&command, &limits, asked).map_err(|e| {
        Failure::new(
            NOT_STARTED,
            format!(
                "the program of {id} could not be started: {e}. See whether the file is whole, or tell the user"
            ),
        )
    })?;
    // Its advice is about a pipe, and here the exit code is known.
    let report = || match recipe.reducer {
        Reducer::TestFailures => test_failures::read(&run.output).map_err(|e| e.reason()),
    };
    let end = match run.outcome {
        Outcome::Stopped(signal) => {
            let text = format!("stopped by a signal, and the program of {id} with it");
            return Err(Failure::new(128 + signal, text));
        }
        Outcome::TimedOut => {
            let limit = recipe.time_limit();
            let mut text = format!(
                "the program of {id} still ran after {limit} and was ended. That is the time limit in its \
                 definition, or the usual one"
            );
            // It can name the test that hangs.
            if let Err(reason) = report() {
                text += &format!(". About its output until then: {reason}");
            }
            text += ". The same call would take as long again. Run the command of the definition itself for fewer \
                     tests, or tell the user, who can approve a longer limit";
            return Err(Failure::new(TIMED_OUT, text));
        }
        Outcome::Ended(end) => end,
    };
    let code = match end {
        End::Code(code) => code,
        End::Signal(signal) => {
            let text = format!(
                "the program of {id} was ended by the signal {signal}, so it gave no result. Run it once more, or tell \
                 the user"
            );
            return Err(Failure::new(ENDED_BY_SIGNAL, text));
        }
    };
    let ended = format!("The program of {id} ended with the exit code {code}");
    if run.is_too_long {
        let text = format!(
            "the output is larger than {} MiB, and it reads no more than that. {ended}",
            LARGEST_INPUT >> 20
        );
        return Err(Failure::new(NO_ANSWER, text));
    }
    let mut report = report().map_err(|e| Failure::new(NO_ANSWER, format!("{e}. {ended}")))?;
    report.set_command(&recipe.command);
    if let Some(meaning) = report.is_contradicted_by(code) {
        let text = format!(
            "the output tells of a failure, but that exit code means that {meaning}. {ended}"
        );
        return Err(Failure::new(NO_ANSWER, text));
    }
    let is_good =
        recipe::verdict(report.is_good(), code).map_err(|e| Failure::new(NO_ANSWER, e))?;
    answer(&report, json)?;
    Ok(is_good)
}

/// Elsewhere, no recipe is ever approved.
#[cfg(not(unix))]
fn start(id: &str, _json: bool) -> Result<bool, Failure> {
    let recipes::Approved {
        recipe,
        program,
        root,
    } = recipes::approved(id)?;
    let _ = (
        recipe.patience,
        recipe.reducer,
        program,
        root,
        recipe::verdict(true, 0),
    );
    Err(Failure::new(NOT_STARTED, "recipes do not work here"))
}

fn input() -> io::Result<Vec<u8>> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        let text = "it reads its input from a pipe, as in `cargo test --no-fail-fast 2>&1 | buddy run test-failures` or `pytest 2>&1 | buddy run test-failures`";
        return Err(io::Error::other(text));
    }
    let mut input = Vec::new();
    let mut stdin = stdin.lock().take(LARGEST_INPUT + 1);
    let read = stdin.read_to_end(&mut input);
    read.map_err(|e| io::Error::new(e.kind(), format!("cannot read the input: {e}")))?;
    if input.len() as u64 > LARGEST_INPUT {
        // Else cargo could not write the rest, and would end with an error that is none of the tests.
        let _ = io::copy(&mut stdin.into_inner(), &mut io::sink());
        let text = format!(
            "the input is larger than {} MiB, and it reads no more than that{}",
            LARGEST_INPUT >> 20,
            test_failures::WAY_OUT.replace("one cargo", "one program")
        );
        return Err(io::Error::other(text));
    }
    Ok(input)
}
