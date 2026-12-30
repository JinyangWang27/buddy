//! A tab of Terminal or a session of iTerm2 on a Mac, and how to bring it to the front.
//!
//! Both are found from the app and the processes between it and the hook. Variables alone would not do: a terminal that
//! sets none of its own hands on those of the one it was started from. Every other terminal stays a `Pane::App`.

use std::process::Command;

use crate::app::way_up;
use crate::base::names::is_id;
use crate::pane::Pane;

pub const TERMINAL: &str = "com.apple.Terminal";
pub const ITERM2: &str = "com.googlecode.iterm2";
/// The first release of iTerm2 that knows the link below. An older one opens a new window for it, as do its first betas.
const FIRST_ITERM2: (u32, u32) = (3, 5);
/// Goes through the tabs of Terminal for the one with this device. It fails if there is none, or if the user has not
/// allowed it. Windows are named by their ID, because their numbers change when one comes to the front. The device is an
/// argument and no part of the script.
const SELECT_TAB: &str = r#"on run argv
	set wantedDevice to item 1 of argv
	tell application id "com.apple.Terminal"
		repeat with windowID in (get id of windows)
			set theWindow to window id windowID
			try
				set theDevices to tty of tabs of theWindow
			on error
				set theDevices to {}
			end try
			repeat with tabIndex from 1 to count of theDevices
				if item tabIndex of theDevices is wantedDevice then
					if miniaturized of theWindow then set miniaturized of theWindow to false
					set selected of tab tabIndex of theWindow to true
					set index of theWindow to 1
					activate
					return
				end if
			end repeat
		end repeat
	end tell
	error "no such tab"
end run"#;

/// A process in the list of `ps`.
struct Process<'a> {
    id: i32,
    /// Such as `ttys001`, or `??` without one.
    device: &'a str,
    born: String,
}

/// Lists processes with their parent, their terminal and when they were started. Always in the same language and time
/// zone, because the start is compared with that of another day.
pub fn processes() -> Command {
    let mut ps = Command::new("ps");
    ps.env("LC_ALL", "C").env("TZ", "UTC0");
    for column in ["pid=", "ppid=", "tty=", "lstart="] {
        ps.args(["-o", column]);
    }
    ps
}

fn process(table: &str, wanted: i32) -> Option<Process<'_>> {
    table.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let id = fields.next()?.parse().ok()?;
        let (_, device) = (fields.next()?, fields.next()?);
        let born = fields.collect::<Vec<_>>().join(" ");
        (id == wanted).then_some(Process { id, device, born })
    })
}

/// The tab of this app that a hook runs in. `way` are the processes from the hook up to the app, which is the last one, and
/// `table` has the lines of `processes`. `None` for any other app, or if anything does not have the expected shape.
pub fn of(
    id: &str,
    way: &[i32],
    table: &str,
    var: impl Fn(&str) -> Option<String>,
) -> Option<Pane> {
    let (&app, below) = way.split_last()?;
    // The highest one with a terminal, usually `login` or the shell, is there for as long as the tab. Those below it may
    // have a terminal of their own, as in `screen`.
    let shell = below
        .iter()
        .rev()
        .filter_map(|pid| process(table, *pid))
        .find(|process| process.device.starts_with("ttys"))?;
    let (process, born) = (shell.id, shell.born);
    let pane = match id {
        TERMINAL => Pane::AppleTerminal {
            device: format!("/dev/{}", shell.device),
            process,
            born,
            app,
        },
        ITERM2
            if var("TERM_PROGRAM")? == "iTerm.app" && has_links(&var("TERM_PROGRAM_VERSION")?) =>
        {
            Pane::Iterm2 {
                place: var("ITERM_SESSION_ID")?,
                process,
                born,
                app,
            }
        }
        _ => return None,
    };
    pane.is_valid().then_some(pane)
}

/// Whether this version of iTerm2, such as `3.7.10` or `3.5.0beta18`, knows the link.
fn has_links(version: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    matches!((parts.next(), parts.next()), (Some(Some(major)), Some(Some(minor))) if (major, minor) >= FIRST_ITERM2)
}

/// Whether this is a device of a terminal on macOS, such as `/dev/ttys001`.
pub fn is_device(text: &str) -> bool {
    let number = text.strip_prefix("/dev/ttys").unwrap_or_default();
    (1..=6).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit())
}

/// Whether this is what iTerm2 sets `ITERM_SESSION_ID` to, such as `w0t1p0:` and a UUID.
pub fn is_place(text: &str) -> bool {
    let Some((position, id)) = text.split_once(':') else {
        return false;
    };
    position.len() <= 32
        && position.starts_with('w')
        && position
            .bytes()
            .all(|b| b.is_ascii_digit() || b"wtp".contains(&b))
        && is_id(id)
}

/// Whether this can be a start as `ps` writes it, such as `Tue Dec 29 18:01:02 2026`.
pub fn is_start(text: &str) -> bool {
    (1..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" :".contains(&b))
}

/// Selects the tab and brings its app to the front. `run` returns what a command printed if it succeeded. `None` if the
/// tab is gone, it no longer belongs to the app, or the app did not do it.
pub fn focus(pane: &Pane, mut run: impl FnMut(Command) -> Option<Vec<u8>>) -> Option<()> {
    let (tab, start, owner, jump) = match pane {
        Pane::AppleTerminal {
            device,
            process,
            born,
            app,
        } => {
            let mut select = Command::new("/usr/bin/osascript");
            select.args(["-e", SELECT_TAB, device]);
            (*process, born, *app, select)
        }
        Pane::Iterm2 {
            place,
            process,
            born,
            app,
        } => {
            let mut open = Command::new("/usr/bin/open");
            open.args(["-b", ITERM2, &format!("iterm2:reveal?sessionid={place}")]);
            (*process, born, *app, open)
        }
        _ => return None,
    };
    let mut ps = processes();
    ps.arg("-A");
    let table = String::from_utf8_lossy(&run(ps)?).into_owned();
    // A new tab gets the device of one that was closed. And iTerm2 does not say that it has no such session.
    if process(&table, tab)?.born != *start {
        return None;
    }
    // Shells of iTerm2 outlive it. The command would then start the app, and one that was started again may have taken
    // them over under other names. In both cases, the app that was recorded is no longer above them.
    if !way_up(&table, tab).contains(&owner) {
        return None;
    }
    run(jump).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: &str = "w0t1p0:00000000-0000-4000-8000-0000000000AB";
    const BORN: &str = "Tue Dec 29 18:01:02 2026";
    /// App, server of iTerm2, login, shell, agent, and the shell of a hook. The agent runs in a `screen` in the tab.
    const TABLE: &str = "\
  400     1 ??       Tue Dec 29 08:00:00 2026
  410   400 ??       Tue Dec 29 08:00:01 2026
  420   410 ttys003  Tue Dec 29 18:01:02 2026
  421   420 ttys003  Tue Dec 29 18:01:03 2026
  430   421 ttys009  Tue Dec  1 18:02:00 2026
  431   430 ??       Tue Dec 29 18:03:00 2026
";
    const WAY: [i32; 6] = [431, 430, 421, 420, 410, 400];

    fn iterm2(name: &str) -> Option<String> {
        let value = match name {
            "TERM_PROGRAM" => "iTerm.app",
            "TERM_PROGRAM_VERSION" => "3.7.10",
            "ITERM_SESSION_ID" => PLACE,
            _ => return None,
        };
        Some(value.into())
    }

    fn terminal_tab() -> Pane {
        Pane::AppleTerminal {
            device: "/dev/ttys003".into(),
            process: 420,
            born: BORN.into(),
            app: 400,
        }
    }

    fn iterm2_session() -> Pane {
        Pane::Iterm2 {
            place: PLACE.into(),
            process: 420,
            born: BORN.into(),
            app: 400,
        }
    }

    #[test]
    fn the_highest_process_with_a_terminal_names_the_tab() {
        let nothing = |_: &str| None;
        assert_eq!(of(TERMINAL, &WAY, TABLE, nothing), Some(terminal_tab()));
        assert_eq!(of(ITERM2, &WAY, TABLE, iterm2), Some(iterm2_session()));
        // Any other app, also one that was started from iTerm2 and hands on its variables.
        assert_eq!(of("com.microsoft.VSCode", &WAY, TABLE, iterm2), None);
        // Nothing between the app and the hook has a terminal, as when an app runs an agent itself.
        assert_eq!(of(TERMINAL, &[431, 410, 400], TABLE, nothing), None);
        assert_eq!(of(TERMINAL, &[], TABLE, nothing), None);
        assert_eq!(of(TERMINAL, &WAY, "", nothing), None);
    }

    #[test]
    fn a_session_of_iterm2_needs_its_variables_and_a_version_with_links() {
        for (name, value) in [
            // tmux or an editor inside, whose session it is not.
            ("TERM_PROGRAM", Some("tmux")),
            ("TERM_PROGRAM", None),
            ("ITERM_SESSION_ID", None),
            ("ITERM_SESSION_ID", Some("w0t1p0")),
            ("ITERM_SESSION_ID", Some("w0t1p0:1&x=2")),
            ("TERM_PROGRAM_VERSION", None),
            ("TERM_PROGRAM_VERSION", Some("3.4.23")),
            ("TERM_PROGRAM_VERSION", Some("next")),
        ] {
            let var = |wanted: &str| match wanted == name {
                true => value.map(Into::into),
                false => iterm2(wanted),
            };
            assert_eq!(of(ITERM2, &WAY, TABLE, var), None, "{name} {value:?}");
        }
        for version in [
            "3.5.0",
            "3.5.0beta18",
            "3.10.1",
            "4.0",
            "3.6.20260101-nightly",
        ] {
            assert!(has_links(version), "{version}");
        }
    }

    #[test]
    fn a_record_with_another_shape_is_refused() {
        for device in ["", "/dev/ttys", "/dev/ttys1x", "ttys001", "/dev/tty", "-e"] {
            assert!(!is_device(device), "{device}");
        }
        for place in [
            "",
            ":",
            "--help",
            "w0 t0:",
            &PLACE[1..],
            &format!("{PLACE}&a=b"),
        ] {
            assert!(!is_place(place), "{place}");
        }
        assert!(is_start(BORN));
        for born in ["", "a\nb", "-x", &"a".repeat(65)] {
            assert!(!is_start(born), "{born}");
        }
        for (pane, terminal) in [
            (terminal_tab(), "apple_terminal"),
            (iterm2_session(), "iterm2"),
        ] {
            assert!(pane.is_valid());
            assert_eq!(pane.terminal(), terminal);
            let record = serde_json::to_value(&pane).unwrap();
            assert_eq!(record["terminal"], terminal);
            assert_eq!(serde_json::from_value::<Pane>(record).unwrap(), pane);
        }
    }

    /// Runs a jump with these answers in place of `ps` and the app. Returns the commands that ran.
    fn jump(pane: &Pane, answers: [Option<&str>; 2]) -> (Option<()>, Vec<Vec<String>>) {
        let mut ran = Vec::new();
        let done = focus(pane, |command| {
            let words = [command.get_program()]
                .into_iter()
                .chain(command.get_args());
            let words = words.map(|word| word.to_str().unwrap().to_string());
            ran.push(words.collect::<Vec<_>>());
            answers[ran.len() - 1].map(|answer| answer.as_bytes().to_vec())
        });
        (done, ran)
    }

    #[test]
    fn a_jump_names_the_tab_and_nothing_else() {
        let (done, ran) = jump(&terminal_tab(), [Some(TABLE), Some("")]);
        assert_eq!((done, ran.len()), (Some(()), 2));
        let script = ["/usr/bin/osascript", "-e", SELECT_TAB, "/dev/ttys003"];
        assert_eq!(ran[1], script);
        let (done, ran) = jump(&iterm2_session(), [Some(TABLE), Some("")]);
        assert_eq!((done, ran.len()), (Some(()), 2));
        let link = format!("iterm2:reveal?sessionid={PLACE}");
        assert_eq!(
            ran[1],
            ["/usr/bin/open", "-b", "com.googlecode.iterm2", &link]
        );
    }

    /// The start is compared with one that was written on another day, so language and time zone matter as much as the
    /// columns.
    #[test]
    fn the_processes_are_listed_in_the_same_form_every_time() {
        const COLUMNS: [&str; 8] = ["-o", "pid=", "-o", "ppid=", "-o", "tty=", "-o", "lstart="];
        let check = |command: &Command, args: &[&str]| {
            assert_eq!(command.get_program(), "ps");
            assert_eq!(command.get_args().collect::<Vec<_>>(), args);
            // In the order of their names. A variable that is taken away would be here with `None`.
            let variables: Vec<_> = command
                .get_envs()
                .map(|(name, value)| (name.to_str().unwrap(), value.and_then(|v| v.to_str())))
                .collect();
            assert_eq!(variables, [("LC_ALL", Some("C")), ("TZ", Some("UTC0"))]);
        };
        check(&processes(), &COLUMNS);
        for pane in [terminal_tab(), iterm2_session()] {
            let mut ran = 0;
            let done = focus(&pane, |command| {
                ran += 1;
                check(&command, &[&COLUMNS[..], &["-A"]].concat());
                None
            });
            assert_eq!((done, ran), (None, 1));
        }
    }

    /// The hook hands `of` its own environment, and the reference names these three.
    #[test]
    fn only_iterm2_is_asked_for_by_variables() {
        use std::cell::RefCell;

        for (id, expected) in [
            (TERMINAL, &[][..]),
            (
                ITERM2,
                &["TERM_PROGRAM", "TERM_PROGRAM_VERSION", "ITERM_SESSION_ID"],
            ),
        ] {
            let asked = RefCell::new(Vec::new());
            let pane = of(id, &WAY, TABLE, |name| {
                asked.borrow_mut().push(name.to_string());
                iterm2(name)
            });
            assert!(pane.is_some());
            assert_eq!(asked.into_inner(), expected);
        }
    }

    #[test]
    fn a_tab_that_is_closed_or_has_lost_its_app_is_left_alone() {
        let without = |id: &str| {
            let lines = TABLE
                .lines()
                .filter(|line| !line.trim_start().starts_with(id));
            lines.collect::<Vec<_>>().join("\n")
        };
        let gone = without("420");
        // Another process has the number of the one in the tab.
        let other = TABLE.replace("18:01:02", "19:00:00");
        // iTerm2 has quit and its server goes on, and then iTerm2 was started again and took it over.
        let quit = without("400").replace("  410   400", "  410     1");
        let again = format!("  500     1 ??       Tue Dec 29 20:00:00 2026\n{quit}");
        for pane in [terminal_tab(), iterm2_session()] {
            for table in [
                None,
                Some(""),
                Some(&gone),
                Some(&other),
                Some(&quit),
                Some(&again),
            ] {
                let (done, ran) = jump(&pane, [table, Some("")]);
                assert_eq!((done, ran.len()), (None, 1), "{table:?}");
            }
            // No such tab, or the user has not allowed it.
            let (done, ran) = jump(&pane, [Some(TABLE), None]);
            assert_eq!((done, ran.len()), (None, 2));
        }
    }

    // Without the permission, a script with a mistake would fail in the same way as one without a mistake.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_script_for_terminal_compiles() {
        let dir = tempfile::tempdir().unwrap();
        let mut compile = Command::new("/usr/bin/osacompile");
        compile.arg("-o").arg(dir.path().join("tab.scpt"));
        let output = compile.args(["-e", SELECT_TAB]).output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}
