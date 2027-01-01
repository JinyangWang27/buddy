//! An evolution that is played once more, chosen from the menu, only to look at. `buddy frames --again` gives the look
//! before it and the look after it, so this app has no list of forms, looks or colors. The page plays it, and the
//! stream goes on meanwhile.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use serde::Serialize;

use crate::marks::{self, Inset};
use crate::process;
use crate::stream::{Form, Message, parse};
use crate::view::ImageView;

/// What the page plays.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Again {
    pub milestone: String,
    /// `false` while the effects are off.
    pub burst: bool,
    pub before: Look,
    pub after: Look,
}

/// The pet at rest in one form, what is around it, and where the marks stand beside it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Look {
    pub image: ImageView,
    pub form: Form,
    pub inset: Inset,
}

/// Gets the evolution to the form with this key. The error says why for the user.
pub fn ask(key: &str, buddy: &Path, env: &[(OsString, OsString)]) -> Result<Again, String> {
    let mut command = Command::new(buddy);
    // In one argument, as for a pet.
    command
        .args(["frames", &format!("--again={key}")])
        .envs(env.iter().cloned());
    let name = "buddy frames";
    let answer = process::answer(
        command,
        name,
        "This buddy cannot play an evolution again. Update it.",
    )?;
    read(&answer).ok_or_else(|| format!("{name} did not work: this app cannot read its answer"))
}

/// Reads the messages: a picture before each form, but not if it is the same one again. `None` if a line is none of the
/// stream, or if anything is missing.
pub fn read(answer: &[u8]) -> Option<Again> {
    let mut picture = None;
    let mut looks = Vec::new();
    for line in answer.split(|&byte| byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        match parse(line).ok()? {
            Message::Frame(image) => {
                picture = Some((ImageView::frame(&image, true), marks::inset(&image)));
            }
            Message::Picture(_, image) => {
                picture = Some((ImageView::frame(&image, false), Inset::default()));
            }
            Message::Form(form) => {
                let (image, inset) = picture.clone()?;
                looks.push(Look { image, form, inset });
            }
            _ => {}
        }
    }
    let [before, after] = looks.try_into().ok()?;
    Some(Again {
        milestone: after.form.milestone.clone()?,
        burst: after.form.burst,
        before,
        after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::form_line;

    const FRAME: &str = r#"{"v":1,"type":"frame","width":1,"height":1,"pixels":"AAAA/w=="}"#;
    const PICTURE: &str =
        r#"{"v":1,"type":"picture","id":0,"width":1,"height":1,"pixels":"AAAA/w=="}"#;

    /// `ui/types.d.ts` mirrors this text by hand.
    #[test]
    fn the_page_gets_this_json() {
        let before = form_line("egg", "");
        let after = form_line("moth", r#","milestone":"Wings","burst":true"#);
        let again = read([PICTURE, &before, FRAME, &after, ""].join("\n").as_bytes());
        let look = |sharp| {
            format!(
                concat!(
                    r#"{{"image":{{"kind":"frame","width":1,"height":1,"pixels":"AAAA/w==","sharp":{}}},"#,
                    r#""form":{{"glow":0,"aura":0,"particles":0,"rim":[255,255,255],"halo":[255,255,255],"#,
                    r#""colors":[[255,255,255],[255,255,255]]}},"inset":{{"left":0,"top":0,"right":0}}}}"#
                ),
                sharp
            )
        };
        assert_eq!(
            serde_json::to_string(&again.unwrap()).unwrap(),
            format!(
                r#"{{"milestone":"Wings","burst":true,"before":{},"after":{}}}"#,
                look(false),
                look(true)
            )
        );
    }

    #[test]
    fn an_answer_that_lacks_anything_is_none() {
        let before = form_line("egg", "");
        let after = form_line("moth", r#","milestone":"Wings""#);
        let is_read = |lines: &[&str]| read(lines.join("\n").as_bytes()).is_some();
        assert!(is_read(&[FRAME, &before, &after]));
        // A type that only a later `buddy` knows.
        let later = r#"{"v":1,"type":"later"}"#;
        assert!(is_read(&[FRAME, &before, later, &after]));
        for lines in [
            &[][..],
            &[&before, FRAME, &after],
            &[FRAME, &after],
            &[FRAME, &before, &before],
            &[FRAME, &before, &after, &after],
            &[FRAME, &before, &after, "no line"],
            &[&FRAME.replace("\"v\":1", "\"v\":2"), &before, &after],
        ] {
            assert!(!is_read(lines), "{lines:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_older_buddy_is_told_apart_from_one_that_fails() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let ask_one = |name: &str, script: &str| {
            let buddy = dir.path().join(name);
            fs::write(&buddy, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(&buddy, fs::Permissions::from_mode(0o755)).unwrap();
            ask("moth", &buddy, &[]).unwrap_err()
        };
        let older = "This buddy cannot play an evolution again. Update it.";
        assert_eq!(ask_one("older", "exit 2"), older);
        let fails = ask_one("fails", "echo 'buddy frames: not now' >&2; exit 1");
        assert_eq!(fails, "buddy frames did not work: not now");
        let strange = "buddy frames did not work: this app cannot read its answer";
        assert_eq!(ask_one("strange", "echo hello"), strange);
    }
}
