//! The command `buddy hook`: turns one payload from an agent host into at most one event. What is recorded is up to
//! `agent::record`.

use std::error::Error;
use std::io::{self, Read, Write};

use crate::agent::Agent;
use crate::agent::record::record;
use crate::store::Store;

/// Never fails and never writes to stdout, because the host reacts to both.
pub fn run(agent: Option<&str>) {
    if let Err(e) = take(agent) {
        tell(&*e);
    }
}

fn tell(e: &dyn Error) {
    let _ = writeln!(io::stderr(), "buddy hook: {e}");
}

fn take(agent: Option<&str>) -> Result<(), Box<dyn Error>> {
    let mut input = Vec::new();
    io::stdin().read_to_end(&mut input)?;
    let name = agent.unwrap_or_default();
    let agent = Agent::from_name(name)
        .ok_or_else(|| format!("unknown host {name:?}, expected {}", Agent::names()))?
        .adapter();
    let Some(report) = (agent.read)(&input)? else {
        return Ok(());
    };
    Ok(record(&Store::open()?, agent, report, tell)?)
}
