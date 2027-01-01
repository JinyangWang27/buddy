//! Which form of the Buddy is drawn, chosen from the menu with `buddy look --form`, so that every view on this device
//! follows. `buddy status` tells which forms there are, and this app has no list of them.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;
use serde_json::Value;

use crate::process;
use crate::text;

/// Longest key and title of a form.
const LONGEST: usize = 32;
/// In place of a key: the form that the Buddy has, as without a choice. No form has this key.
pub const LATEST: &str = "latest";

/// What `buddy status --json` says of the forms.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Forms {
    /// In the order of the levels.
    pub all: Vec<Form>,
    ready: Vec<Ready>,
    /// The key of the chosen one.
    pub chosen: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Form {
    pub key: String,
    pub title: String,
    /// The name of its evolution. `None` for the first form, and from a CLI that cannot play one again.
    pub milestone: Option<String>,
    /// The first level that has it.
    pub level: u64,
    /// Whether that level is there.
    pub reached: bool,
    /// Whether the Buddy has evolved to it, also while its level is not there.
    pub evolved: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Ready {
    key: String,
}

impl Forms {
    /// `None` from a CLI that lets nobody choose yet, or in a way this app does not know. A name that could disturb the
    /// menu is left out.
    pub fn read(forms: &Value) -> Option<Self> {
        forms.get("chosen")?;
        let mut forms: Self = serde_json::from_value(forms.clone()).ok()?;
        let is_plain = |name: &str| !name.is_empty() && text::clean(name, LONGEST) == name;
        (forms.all).retain(|form| is_plain(&form.key) && is_plain(&form.title));
        for form in &mut forms.all {
            form.milestone = form.milestone.take().filter(|name| is_plain(name));
        }
        Some(forms)
    }

    /// The evolutions that the Buddy has had, up to the form that it has: their keys and names, the highest first.
    pub fn had(&self) -> impl Iterator<Item = (&str, &str)> {
        let had = self.all.iter().filter(|form| form.reached && form.evolved);
        had.rev()
            .filter_map(|form| Some((form.key.as_str(), form.milestone.as_deref()?)))
    }

    /// Whether the evolution to this form can begin.
    pub fn is_ready(&self, form: &Form) -> bool {
        self.ready.iter().any(|ready| ready.key == form.key)
    }
}

/// Runs `buddy look --form` with the key of a form or `LATEST`. `buddy` checks again whether the form may be chosen. It
/// holds if this gives no error. The error says why for the user.
pub fn choose(key: &str, buddy: &Path, env: &[(OsString, OsString)]) -> Result<(), String> {
    let mut command = Command::new(buddy);
    // In one argument, as for a pet.
    command
        .args(["look", &format!("--form={key}")])
        .envs(env.iter().cloned());
    process::carry_out(
        command,
        "buddy look",
        "This buddy cannot show a form that you choose. Update it.",
    )
}
