//! The sessions and the folders that a note can be taken for, as `buddy notes --sessions` lists them.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::is_id;
use crate::process::{self, PATIENCE};
use crate::text;

/// Most characters of what shows of a session. `buddy` sends less.
const LONGEST: usize = 100;
/// The same of a folder, which can be called by more than one part of its path.
const LONGEST_FOLDER: usize = 300;

/// A session to choose, for the page.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Session {
    pub id: String,
    /// Its folder and its name.
    pub text: String,
    /// What it does and since when.
    pub state: String,
    /// The path of the folder in the list that it belongs to, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

/// A folder to choose, for the page.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Folder {
    /// Names it for `buddy`, and is never shown.
    pub path: String,
    pub text: String,
}

/// What a note can be taken for, in the order of `buddy`.
#[derive(Debug, PartialEq, Serialize)]
pub struct Listed {
    pub sessions: Vec<Session>,
    /// `None` if nobody knows them, as with a `buddy` that is older.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folders: Option<Vec<Folder>>,
}

#[derive(Deserialize)]
struct Answer {
    v: u64,
    sessions: Vec<Session>,
    folders: Option<Vec<Folder>>,
}

/// Asks `buddy` for them. `None` if it does not say, for whatever reason: an older one does not know the command.
/// The user is not told, because a note can be taken all the same.
pub fn list(buddy: &Path, env: &[(OsString, OsString)]) -> Option<Listed> {
    list_within(PATIENCE, buddy, env)
}

fn list_within(patience: Duration, buddy: &Path, env: &[(OsString, OsString)]) -> Option<Listed> {
    let mut command = Command::new(buddy);
    command
        .args(["notes", "--sessions"])
        .envs(env.iter().cloned());
    let finished = process::run(command, patience).ok()?;
    (finished.code == Some(0)).then(|| parse(&finished.stdout))?
}

/// What is in an answer, or `None` if this app does not understand it.
pub fn parse(answer: &[u8]) -> Option<Listed> {
    let answer: Answer = serde_json::from_slice(answer).ok()?;
    let sessions = answer.sessions.into_iter();
    let sessions = sessions.filter(|session| is_id(&session.id));
    let sessions = sessions.map(|session| Session {
        id: session.id,
        text: text::clean(&session.text, LONGEST),
        state: text::clean(&session.state, LONGEST),
        folder: session.folder,
    });
    let folders = answer.folders.map(|folders| {
        let folders = folders.into_iter().map(|folder| Folder {
            text: text::clean(&folder.text, LONGEST_FOLDER),
            path: folder.path,
        });
        folders.collect()
    });
    (answer.v == 1).then(|| Listed {
        sessions: sessions.collect(),
        folders,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "00000000-0000-4000-8000-000000000001";

    #[test]
    fn an_answer_is_read_and_cleaned() {
        let answer = format!(
            r#"{{"v":1,"more":1,"sessions":[
                {{"id":"{ID}","text":"web\u0007 · \u202elogin","state":"working","more":1}},
                {{"id":"--done","text":"a","state":"b"}}
            ]}}"#
        );
        let expected = Session {
            id: ID.into(),
            text: "web · login".into(),
            state: "working".into(),
            folder: None,
        };
        let only = |sessions| Listed {
            sessions,
            folders: None,
        };
        assert_eq!(parse(answer.as_bytes()), Some(only(vec![expected])));
        assert_eq!(parse(br#"{"v":1,"sessions":[]}"#), Some(only(vec![])));
        for strange in [
            "",
            "Notes go to \"/data/notes/Buddy.md\".",
            r#"{"v":2,"sessions":[]}"#,
            r#"{"v":1}"#,
        ] {
            assert_eq!(parse(strange.as_bytes()), None, "{strange}");
        }
    }

    /// What shows is cleaned, and the path is that of `buddy` to the letter.
    #[test]
    fn folders_keep_their_path_as_it_is() {
        let path = "/a/w\\u001bb ";
        let answer = format!(
            r#"{{"v":1,"sessions":[{{"id":"{ID}","text":"a","state":"b","folder":"{path}"}}],
                "folders":[{{"path":"{path}","text":"w\u001bb","more":1}}]}}"#
        );
        let listed = parse(answer.as_bytes()).unwrap();
        let folders = listed.folders.unwrap();
        assert_eq!(
            (&*folders[0].path, &*folders[0].text),
            ("/a/w\u{1b}b ", "wb")
        );
        assert_eq!(listed.sessions[0].folder.as_ref(), Some(&folders[0].path));
        let none = parse(br#"{"v":1,"sessions":[],"folders":[]}"#).unwrap();
        assert_eq!(none.folders, Some(vec![]));
    }

    #[cfg(unix)]
    #[test]
    fn a_buddy_that_is_older_fails_or_hangs_lists_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let buddy = folder.path().join("buddy");
        let run = |script: &str, patience| {
            process::write_script(&buddy, &format!("#!/bin/sh\n{script}\n"));
            list_within(patience, &buddy, &[])
        };
        let list = |script: &str| run(script, PATIENCE);
        let answer = r#"[ "$*" = "notes --sessions" ] && echo '{"v":1,"sessions":[]}'"#;
        // What it cannot read, it says on stderr.
        assert_eq!(
            list(&format!("{answer}; echo no >&2")),
            Some(Listed {
                sessions: vec![],
                folders: None
            })
        );
        for script in ["exit 2", "exit 1", "echo no JSON"] {
            assert_eq!(list(&format!("{answer}; {script}")), None, "{script}");
        }
        let hangs = format!("{answer}; sleep 10");
        assert_eq!(run(&hangs, Duration::from_millis(300)), None);
        assert_eq!(super::list(Path::new("/no/such/buddy"), &[]), None);
    }
}
