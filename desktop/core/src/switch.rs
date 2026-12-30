//! The switch of the desktop pet, `buddy desktop on` and `off`. The stream says how it is set, and the app keeps one
//! answer for as long as it runs, also while no stream does. The rules are in the reference of the stream, "The switch
//! of the desktop pet".

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use crate::process;

/// What a stream says about the switch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    Set(bool),
    /// It cannot be read, for example because the disk of the data directory is away.
    Unknown,
    /// The stream got as far as its first state without a word about it, so this `buddy` has no such switch.
    Missing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Switch {
    /// `None` before anything said so.
    on: Option<bool>,
    is_missing: bool,
}

impl Switch {
    /// Whether the pet may show. On until something says otherwise, so that the pet can also say what is wrong.
    pub fn is_on(self) -> bool {
        self.on.unwrap_or(true)
    }

    /// Whether anything has said so yet.
    pub fn is_known(self) -> bool {
        self.on.is_some()
    }

    /// Whether there is a switch to change.
    pub fn is_there(self) -> bool {
        !self.is_missing
    }

    /// Takes what the stream says. Whether that turned the pet on after it was off.
    pub fn hear(&mut self, news: News) -> bool {
        self.is_missing = news == News::Missing;
        match news {
            News::Set(on) => self.set(on),
            News::Unknown => false,
            // Nothing could turn it on again.
            News::Missing => self.set(true),
        }
    }

    /// Takes what a command has just set. Whether that turned the pet on after it was off.
    pub fn set(&mut self, on: bool) -> bool {
        let was_on = self.is_on();
        self.on = Some(on);
        on && !was_on
    }
}

/// Whether to ask a user who opens the app while the pet is off to turn it on. Nobody else is asked.
#[derive(Debug, Default)]
pub struct Question {
    /// The user opened the app, and nothing has said yet whether the pet is off.
    is_due: bool,
}

impl Question {
    pub fn at_start(is_by_user: bool) -> Self {
        Self { is_due: is_by_user }
    }

    /// The user opened the app while it runs. Whether to ask now. If nothing has said so yet and the pet turns out to be
    /// off, the question comes then.
    pub fn opened(&mut self, switch: Switch) -> bool {
        self.is_due |= !switch.is_known();
        !switch.is_on()
    }

    /// Something was heard of the switch, or changed it. Whether to ask now, which is at most once for each time the app
    /// was opened. An app that the system opened for a click on a notification was not opened to see the pet.
    pub fn heard(&mut self, switch: Switch, is_for_click: bool) -> bool {
        switch.is_known() && std::mem::take(&mut self.is_due) && !switch.is_on() && !is_for_click
    }
}

/// Runs `buddy desktop on` or `off`. It holds if this gives no error. The error says why for the user.
pub fn turn(on: bool, buddy: &Path, env: &[(OsString, OsString)]) -> Result<(), String> {
    let word = if on { "on" } else { "off" };
    let mut command = Command::new(buddy);
    command.args(["desktop", word]).envs(env.iter().cloned());
    process::carry_out(
        command,
        &format!("buddy desktop {word}"),
        "This buddy is older than the switch of the desktop pet. Update it.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_keeps_one_answer_across_streams() {
        let mut switch = Switch::default();
        // Nothing said yet, and a stream that does not know.
        assert!(switch.is_on());
        assert!(!switch.hear(News::Unknown));
        assert!(switch.is_on() && !switch.is_known());
        assert!(!switch.hear(News::Set(false)));
        assert!(!switch.is_on() && switch.is_known());
        // The next stream does not know: still off.
        assert!(!switch.hear(News::Unknown));
        assert!(!switch.is_on() && switch.is_there());
        // From off to on is news, on again is not.
        assert!(switch.hear(News::Set(true)));
        assert!(!switch.hear(News::Set(true)));
        // A command counts at once.
        assert!(!switch.set(false));
        assert!(switch.set(true));
        // An older buddy cannot turn it on again, so it is on.
        switch.set(false);
        assert!(switch.hear(News::Missing));
        assert!(switch.is_on() && !switch.is_there());
        switch.hear(News::Set(false));
        assert!(!switch.is_on() && switch.is_there());
    }

    fn switch(news: News) -> Switch {
        let mut switch = Switch::default();
        switch.hear(news);
        switch
    }

    #[test]
    fn whoever_opens_the_app_is_asked_once_when_the_pet_turns_out_to_be_off() {
        let (on, off) = (switch(News::Set(true)), switch(News::Set(false)));
        let mut question = Question::at_start(true);
        // A stream that cannot know does not use it up.
        assert!(!question.heard(switch(News::Unknown), false));
        assert!(question.heard(off, false));
        assert!(!question.heard(off, false));
        // Nor is anybody asked later, once it was heard that the pet is on.
        let mut question = Question::at_start(true);
        assert!(!question.heard(on, false));
        assert!(!question.heard(off, false));
        // An older buddy has no switch, so the pet is on.
        let mut question = Question::at_start(true);
        assert!(!question.heard(switch(News::Missing), false));
        assert!(!question.heard(off, false));
    }

    #[test]
    fn a_start_at_login_or_for_a_click_asks_nothing() {
        let off = switch(News::Set(false));
        assert!(!Question::at_start(false).heard(off, false));
        let mut question = Question::at_start(true);
        assert!(!question.heard(off, true));
        // The click has used it up.
        assert!(!question.heard(off, false));
    }

    #[test]
    fn opening_the_app_again_asks_at_once_if_the_pet_is_known_to_be_off() {
        let (on, off) = (switch(News::Set(true)), switch(News::Set(false)));
        let mut question = Question::at_start(false);
        assert!(!question.opened(on));
        assert!(!question.heard(off, false));
        assert!(question.opened(off));
        // It was asked right then, so the next word about the switch brings no second one.
        assert!(!question.heard(off, false));
        assert!(question.opened(off));
        // Not known yet: later.
        assert!(!question.opened(Switch::default()));
        assert!(question.heard(off, false));
    }

    #[cfg(unix)]
    #[test]
    fn the_command_says_whether_it_holds_and_why_not() {
        use std::fs;
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let buddy = dir.path().join("buddy");
        let script = r#"#!/bin/sh
[ "$BUDDY_HOME" = /data ] || exit 9
case "$*" in
"desktop on") exit 0 ;;
"desktop off") echo "buddy: the disk is away" >&2; exit 1 ;;
esac
"#;
        let env = [(OsString::from("BUDDY_HOME"), OsString::from("/data"))];
        let write = |script: &str| {
            fs::write(&buddy, script).unwrap();
            fs::set_permissions(&buddy, fs::Permissions::from_mode(0o755)).unwrap();
        };
        write(script);
        assert_eq!(turn(true, &buddy, &env), Ok(()));
        assert_eq!(
            turn(false, &buddy, &env),
            Err("buddy desktop off did not work: buddy: the disk is away".into())
        );
        write("#!/bin/sh\necho 'unrecognized subcommand' >&2; exit 2\n");
        assert!(turn(true, &buddy, &env).unwrap_err().contains("Update it"));
        assert!(turn(true, Path::new("/no/such/buddy"), &env).is_err());
    }
}
