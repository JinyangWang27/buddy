//! What the pet looks like and whether there are effects around it, chosen from the menu with `buddy look`, so that
//! every view on this device follows.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::process;
use crate::text;

/// Longest name of a species or ID of a pet, as in the CLI.
const LONGEST: usize = 64;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Look {
    /// A pet of the user's own, by its ID.
    Pet {
        id: String,
    },
    Species {
        species: String,
    },
}

impl Look {
    /// How the menu calls it. An ID stays as the user wrote it.
    pub fn title(&self) -> String {
        match self {
            Self::Pet { id } => id.clone(),
            Self::Species { species } => {
                let mut letters = species.chars();
                let first = letters.next().map(|first| first.to_ascii_uppercase());
                first.into_iter().chain(letters).collect()
            }
        }
    }

    /// Runs `buddy look`. It holds if this gives no error. The error says why for the user.
    pub fn choose(&self, buddy: &Path, env: &[(OsString, OsString)]) -> Result<(), String> {
        // In one argument, so that an ID that starts with a dash is no option.
        let option = match self {
            Self::Pet { id } => format!("--pet={id}"),
            Self::Species { species } => format!("--species={species}"),
        };
        let mut command = Command::new(buddy);
        command.args(["look", &option]).envs(env.iter().cloned());
        process::carry_out(
            command,
            "buddy look",
            "This buddy does not know that pet. Update it.",
        )
    }
}

/// Runs `buddy look --effects on` or `off`. It holds if this gives no error. The error says why for the user.
pub fn turn_effects(on: bool, buddy: &Path, env: &[(OsString, OsString)]) -> Result<(), String> {
    let word = if on { "on" } else { "off" };
    let mut command = Command::new(buddy);
    command
        .args(["look", "--effects", word])
        .envs(env.iter().cloned());
    process::carry_out(
        command,
        "buddy look",
        "This buddy is older than the switch of the effects. Update it.",
    )
}

/// What `buddy status --json` offers.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Looks {
    /// What is drawn now, also if nothing was chosen.
    pub drawn: Look,
    species: Vec<String>,
    pets: Vec<String>,
}

impl Looks {
    /// The species and then the user's own pets. A name that could disturb the menu is left out.
    pub fn all(&self) -> Vec<Look> {
        let is_plain = |name: &&String| !name.is_empty() && text::clean(name, LONGEST) == **name;
        let species = self.species.iter().filter(is_plain);
        let pets = self.pets.iter().filter(is_plain);
        species
            .cloned()
            .map(|species| Look::Species { species })
            .chain(pets.cloned().map(|id| Look::Pet { id }))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_species_come_first_and_a_strange_name_is_left_out() {
        let answer = r#"{"drawn":{"kind":"pet","id":"dragon"},"species":["sprout","dragon","\u202Ex"],"pets":["dragon","","a\nb"]}"#;
        let looks: Looks = serde_json::from_str(answer).unwrap();
        let titles: Vec<_> = looks.all().iter().map(Look::title).collect();
        assert_eq!(titles, ["Sprout", "Dragon", "dragon"]);
        // A pet of the user's own may be called like a species, and is not taken for it.
        let marked: Vec<_> = looks
            .all()
            .iter()
            .map(|look| *look == looks.drawn)
            .collect();
        assert_eq!(marked, [false, false, true]);
    }

    #[cfg(unix)]
    #[test]
    fn a_choice_runs_buddy_look_and_a_refusal_says_why() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let buddy = dir.path().join("buddy");
        let script = r#"#!/bin/sh
[ "$BUDDY_HOME" = /data ] || exit 9
case "$1 $2" in
"look --species=dragon"|"look --pet=-x") exit 0 ;;
"look --effects") [ "$3" = off ] && exit 0; [ "$3" = on ] && echo "buddy look: disk full" >&2; exit 1 ;;
"look --pet=torn") echo "buddy look: pet torn not shown" >&2; exit 1 ;;
esac
exit 2
"#;
        fs::write(&buddy, script).unwrap();
        fs::set_permissions(&buddy, fs::Permissions::from_mode(0o755)).unwrap();
        let env = [(OsString::from("BUDDY_HOME"), OsString::from("/data"))];
        let pet = |id: &str| Look::Pet { id: id.into() }.choose(&buddy, &env);
        let species = |name: &str| {
            let species = name.into();
            Look::Species { species }.choose(&buddy, &env)
        };
        assert_eq!(species("dragon"), Ok(()));
        assert_eq!(pet("-x"), Ok(()));
        assert_eq!(
            pet("torn"),
            Err("buddy look did not work: pet torn not shown".into())
        );
        assert!(species("unicorn").unwrap_err().contains("Update it"));
        assert_eq!(turn_effects(false, &buddy, &env), Ok(()));
        assert_eq!(
            turn_effects(true, &buddy, &env),
            Err("buddy look did not work: disk full".into())
        );
    }
}
