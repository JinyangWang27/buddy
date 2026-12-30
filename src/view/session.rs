//! What a view knows of the logs.

use crate::agent::Agent;
use crate::events::{Logs, State};
use crate::store::Store;

/// The state for the user of this Claude Code session, or for nobody in particular. The user has just read the reply
/// of the session they call from. Its finished bottle would often be the latest news, and lead nowhere.
pub fn state_for(store: &Store, logs: &Logs, from: Option<&str>) -> State {
    let mut state = State::fold(logs);
    // Without an ID, this device has not written any event yet. The first hook creates it.
    if let Some(session) = from
        && let Some(device) = store.known_device()
    {
        state.hide_finished(&device, Agent::WITH_MOD.name(), session);
    }
    state
}
