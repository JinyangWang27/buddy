//! The command `buddy run`: a skill that turns its input into a compact result.
//!
//! It needs no data directory, writes nothing but the answer, starts no process and earns nothing.

use std::io::{self, IsTerminal, Read};

use clap::ValueEnum;

use crate::stdio::say;
use crate::test_failures;

/// More than a large suite prints. The input is held in memory.
const LARGEST_INPUT: u64 = 8 * 1024 * 1024;

/// The bundled skills.
#[derive(Clone, Copy, ValueEnum)]
pub enum Skill {
    /// Pick the failures out of the output of `cargo test`: `cargo test --no-fail-fast 2>&1 | buddy run test-failures`
    TestFailures,
}

/// Returns whether the input holds good news. An error means that it says nothing about that.
pub fn run(skill: Skill, json: bool) -> io::Result<bool> {
    let input = input()?;
    match skill {
        Skill::TestFailures => {
            let report =
                test_failures::read(&input).map_err(|e| io::Error::other(e.to_string()))?;
            say(&if json {
                serde_json::to_string(&report)?
            } else {
                report.text()
            })?;
            Ok(report.is_good())
        }
    }
}

fn input() -> io::Result<Vec<u8>> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        let text = "it reads its input from a pipe, as in `cargo test --no-fail-fast 2>&1 | buddy run test-failures`";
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
            test_failures::WAY_OUT
        );
        return Err(io::Error::other(text));
    }
    Ok(input)
}
