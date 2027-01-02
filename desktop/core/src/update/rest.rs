//! Has others update what is theirs: cargo or Homebrew the program `buddy`, and Claude Code the mod. The pet only runs
//! them, after a click that named each of them, and looks at what came of it. One that fails stops no other.
//!
//! They are looked for on the `PATH` that the processes of the pet get, which has the usual folders too, and get the
//! same variables. So Claude Code updates the mod in its default folder, or in the one that `CLAUDE_CONFIG_DIR` names to
//! the pet.

use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;

use super::{Answer, NEWEST, Offer, Part, Program, Version};
use crate::process::{self, Finished};
use crate::{locate, text};

/// The mod, as Claude Code names it, and where it is installed for every project of the user. Other places are left alone.
const MOD: [&str; 2] = ["buddy@buddy", "user"];
/// The steps of its update, and the same for the user to type.
const MOD_STEPS: [&[&str]; 2] = [
    &["plugin", "marketplace", "update", "buddy"],
    &["plugin", "update", MOD[0], "--scope", MOD[1]],
];
const MOD_COMMAND: &str =
    "claude plugin marketplace update buddy\nclaude plugin update buddy@buddy --scope user";

/// How long Claude Code may take to list its plugins.
const LOOK: Duration = Duration::from_secs(30);
/// How long the update of the program may take, for which cargo compiles it, and then each step of that of the mod.
const PATIENCE: [Duration; 2] = [Duration::from_secs(30 * 60), Duration::from_secs(5 * 60)];

/// Whether the mod is installed for the user. Without Claude Code, or if it says anything else, it is not.
pub fn has_mod(env: &[(OsString, OsString)]) -> bool {
    let list = || {
        let mut command = tool("claude", env)?;
        command.args(["plugin", "list", "--json"]);
        let finished = process::run(command, LOOK).ok()?;
        (finished.code == Some(0)).then_some(finished.stdout)
    };
    let plugins = list().and_then(|said| serde_json::from_slice::<Vec<Value>>(&said).ok());
    plugins.unwrap_or_default().iter().any(|plugin| {
        let [id, scope] = MOD;
        plugin["id"] == id && plugin["scope"] == scope
    })
}

/// What the parts are updated with.
pub struct Wanted<'a> {
    pub newest: Version,
    pub program: Option<&'a Program>,
    pub home: Option<&'a Path>,
    pub env: &'a [(OsString, OsString)],
}

/// How far `run` is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Begins(Part),
    Worked(Part),
}

/// What came of it.
#[derive(Debug)]
pub struct Report {
    newest: Version,
    worked: Vec<Part>,
    failed: Vec<Failed>,
    /// The hooks name the folder of one version, which is gone.
    has_moved: bool,
}

#[derive(Debug)]
struct Failed {
    part: Part,
    why: String,
    command: &'static str,
}

/// Updates these parts, one after the other.
pub fn run(parts: &[Part], wanted: &Wanted, hear: impl FnMut(Event)) -> Report {
    run_within(PATIENCE, parts, wanted, hear)
}

fn run_within(
    patience: [Duration; 2],
    parts: &[Part],
    wanted: &Wanted,
    mut hear: impl FnMut(Event),
) -> Report {
    let mut report = Report {
        newest: wanted.newest,
        worked: Vec::new(),
        failed: Vec::new(),
        has_moved: false,
    };
    for &part in parts {
        hear(Event::Begins(part));
        let (command, result) = match part {
            Part::Program => update_program(patience[0], wanted),
            Part::Mod => (MOD_COMMAND, update_mod(patience[1], wanted.env)),
        };
        match result {
            Ok(()) => {
                hear(Event::Worked(part));
                report.worked.push(part);
            }
            Err(why) => report.failed.push(Failed { part, why, command }),
        }
    }
    let by_homebrew = |program: &Program| program.is_from_homebrew(wanted.home);
    report.has_moved = cfg!(target_os = "linux")
        && report.worked.contains(&Part::Program)
        && wanted.program.is_some_and(by_homebrew);
    report
}

/// The command that does the same, and what came of it.
fn update_program(patience: Duration, wanted: &Wanted) -> (&'static str, Result<(), String>) {
    let program = wanted.program;
    let way = program.and_then(|program| program.own_way(wanted.home));
    let (Some(program), Some(way)) = (program, way) else {
        return (super::NPX, Err("It is not where it was".into()));
    };
    let newest = wanted.newest.to_string();
    let update = || {
        let mut command = tool(way.tool, wanted.env).ok_or_else(|| not_found(way.tool))?;
        let args = way.args.iter();
        command.args(args.map(|arg| if *arg == NEWEST { &newest } else { *arg }));
        command.envs(way.env.iter().copied());
        finish(way.name, command, patience)?;
        // Only what the pet runs now counts.
        match Version::of_program(&program.file, wanted.env) {
            Some(version) if version >= wanted.newest => Ok(()),
            Some(version) => Err(format!(
                "{} found nothing wrong, but it is still {version}. {}",
                way.name, way.stays
            )),
            None => Err(format!("{} does not run now", program.file.display())),
        }
    };
    (way.command, update())
}

fn update_mod(patience: Duration, env: &[(OsString, OsString)]) -> Result<(), String> {
    // The second one alone would look only at what the last refresh has brought.
    MOD_STEPS.iter().try_for_each(|args| {
        let mut command = tool("claude", env).ok_or_else(|| not_found("claude"))?;
        command.args(*args);
        finish("Claude Code", command, patience)
    })
}

fn not_found(tool: &str) -> String {
    format!("The program {tool} was not found")
}

/// One of the programs of others, with the variables of the pet's processes and without colors in what it says.
fn tool(name: &str, env: &[(OsString, OsString)]) -> Option<Command> {
    let (_, path) = env.iter().find(|(name, _)| name == "PATH")?;
    let file: PathBuf = locate::on_path(name, path)?;
    let mut command = Command::new(file);
    command.envs(env.iter().cloned()).env("NO_COLOR", "1");
    Some(command)
}

/// Runs it to its end. The error says why it did not work, for the user.
fn finish(name: &str, command: Command, patience: Duration) -> Result<(), String> {
    let finished = process::run(command, patience).map_err(|e| match e.kind() {
        ErrorKind::TimedOut => format!("{name} took too long"),
        _ => format!("{name} did not start: {e}"),
    })?;
    if finished.code == Some(0) {
        return Ok(());
    }
    Err(match reason(&finished) {
        Some(line) => format!("{name} says: {line}"),
        None => format!("{name} failed and did not say why"),
    })
}

/// The last line that names an error, or the last one that says anything. Hints can come after the error.
fn reason(finished: &Finished) -> Option<String> {
    let last = |said: &[u8]| {
        let said = String::from_utf8_lossy(said);
        let lines = said.split(['\n', '\r']).rev();
        let mut lines = lines
            .map(|line| text::clean(line, text::LONGEST_LINE))
            .filter(|line| line.contains(char::is_alphanumeric));
        let last = lines.next()?;
        let is_error = |line: &String| line.to_lowercase().starts_with("error");
        if is_error(&last) {
            return Some(last);
        }
        Some(lines.find(is_error).unwrap_or(last))
    };
    last(&finished.stderr).or_else(|| last(&finished.stdout))
}

impl Report {
    /// One line if all of it worked and the hooks still do. Otherwise what did not and why, with the commands that do it by hand.
    pub fn answer<U>(&self) -> Answer<U> {
        let worked = self.worked.iter().map(|part| match part {
            Part::Program if self.has_moved => format!(
                "The program buddy is {} now. Run buddy connect again, because the hooks name the folder of the old one",
                self.newest
            ),
            Part::Program => format!("The program buddy is {} now", self.newest),
            Part::Mod => "The mod is the newest now. Type /reload-plugins in open sessions of Claude Code".into(),
        });
        let worked = worked.collect::<Vec<_>>().join(". ");
        if self.failed.is_empty() && self.has_moved {
            return Answer::Note(format!("{worked}."));
        }
        if self.failed.is_empty() {
            return Answer::Tell(worked);
        }
        let mut texts: Vec<_> = (self.failed.iter())
            .map(|failed| {
                let name = failed.part.name().replacen("the", "The", 1);
                format!(
                    "{name} was not updated. {}.",
                    failed.why.trim_end_matches('.')
                )
            })
            .collect();
        if !worked.is_empty() {
            texts.push(format!("{worked}."));
        }
        let commands: Vec<_> = self.failed.iter().map(|failed| failed.command).collect();
        let commands = commands.join("\n");
        texts.push(format!(
            "To update by hand, run this in a terminal:\n{commands}"
        ));
        Answer::Ask {
            text: texts.join("\n\n"),
            offer: Offer::Copy(commands),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(worked: &[Part], failed: &[(Part, &str)], has_moved: bool) -> Report {
        let failed = failed.iter().map(|(part, why)| Failed {
            part: *part,
            why: (*why).into(),
            command: match part {
                Part::Program => "brew upgrade buddy",
                Part::Mod => MOD_COMMAND,
            },
        });
        Report {
            newest: "0.9.0".parse().unwrap(),
            worked: worked.into(),
            failed: failed.collect(),
            has_moved,
        }
    }

    #[test]
    fn one_line_says_what_was_updated() {
        for (worked, line) in [
            (&[Part::Program][..], "The program buddy is 0.9.0 now"),
            (
                &[Part::Program, Part::Mod],
                "The program buddy is 0.9.0 now. The mod is the newest now. Type /reload-plugins in open sessions of Claude Code",
            ),
        ] {
            let answer = report(worked, &[], false).answer::<()>();
            assert_eq!(answer, Answer::Tell(line.into()));
        }
    }

    #[test]
    fn hooks_that_need_the_user_are_told_in_a_window() {
        let answer = report(&[Part::Program], &[], true).answer::<()>();
        let text = "The program buddy is 0.9.0 now. Run buddy connect again, because the hooks name the folder of the \
                    old one.";
        assert_eq!(answer, Answer::Note(text.into()));
    }

    #[test]
    fn what_was_not_updated_is_told_with_the_reason_and_the_commands() {
        let said = |report: Report| match report.answer::<()>() {
            Answer::Ask {
                text,
                offer: Offer::Copy(command),
            } => (text, command),
            other => panic!("{other:?}"),
        };
        let (text, command) = said(report(&[Part::Mod], &[(Part::Program, "No room.")], false));
        assert_eq!(command, "brew upgrade buddy");
        assert_eq!(
            text,
            "The program buddy was not updated. No room.\n\n\
             The mod is the newest now. Type /reload-plugins in open sessions of Claude Code.\n\n\
             To update by hand, run this in a terminal:\nbrew upgrade buddy"
        );
        let both = [(Part::Program, "No room"), (Part::Mod, "No network")];
        let (text, command) = said(report(&[], &both, false));
        assert_eq!(command, format!("brew upgrade buddy\n{MOD_COMMAND}"));
        assert!(text.contains("\n\nThe mod in Claude Code was not updated. No network.\n\n"));
    }

    #[test]
    fn the_commands_for_the_user_are_those_that_the_pet_runs() {
        let steps = MOD_STEPS.map(|args| format!("claude {}", args.join(" ")));
        assert_eq!(steps.join("\n"), MOD_COMMAND);
    }

    #[test]
    fn the_reason_is_the_last_error_or_the_last_words() {
        let reason = |stdout: &str, stderr: &str| {
            reason(&Finished {
                code: Some(1),
                stdout: stdout.into(),
                stderr: stderr.into(),
            })
        };
        let cargo = "  Compiling a\nerror: linking failed\n\nCaused by:\n  x\nerror: could not compile\nTo reuse those artifacts, set a variable\n\n";
        for (stdout, stderr, expected) in [
            ("", cargo, Some("error: could not compile")),
            ("noise", "Error: No such keg\n", Some("Error: No such keg")),
            ("10 %\r20 %\rno network\n---\n", " \n", Some("no network")),
            ("", "\u{1b}]0;a\u{7}no\u{202e} room", Some("]0;ano room")),
            ("\n", "", None),
        ] {
            assert_eq!(reason(stdout, stderr).as_deref(), expected, "{stderr:?}");
        }
        let long = reason("", &"x".repeat(5000)).unwrap();
        assert_eq!(long.len(), text::LONGEST_LINE);
    }
}

/// With scripts in the place of the programs. Their `PATH` has one folder of the test and no other, so none of this can
/// reach the real ones. Each writes down what it was asked.
#[cfg(all(test, unix))]
mod with_programs {
    use std::fs;
    use std::os::unix::fs::symlink;
    use std::time::Instant;

    use super::*;
    use crate::process::write_script;

    const BOTH: &[Part] = &[Part::Program, Part::Mod];

    struct Device {
        dir: tempfile::TempDir,
        program: Program,
        env: Vec<(OsString, OsString)>,
    }

    fn version(text: &str) -> Version {
        text.parse().unwrap()
    }

    fn says(version: &str) -> String {
        format!("#!/bin/sh\necho 'buddy {version}'\n")
    }

    impl Device {
        /// With `buddy` 0.8.0 from cargo, or from Homebrew.
        fn new(is_from_homebrew: bool) -> Self {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir(dir.path().join("bin")).unwrap();
            let file = if is_from_homebrew {
                let keg = dir.path().join("homebrew/Cellar/buddy/0.8.0/bin");
                fs::create_dir_all(&keg).unwrap();
                write_script(&keg.join("buddy"), &says("0.8.0"));
                let link = dir.path().join("homebrew/bin/buddy");
                fs::create_dir(link.parent().unwrap()).unwrap();
                symlink(keg.join("buddy"), &link).unwrap();
                link
            } else {
                let file = dir.path().join(".cargo/bin/buddy");
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                write_script(&file, &says("0.8.0"));
                file
            };
            Self {
                program: Program {
                    file,
                    version: version("0.8.0"),
                },
                env: vec![("PATH".into(), dir.path().join("bin").into())],
                dir,
            }
        }

        /// Puts a program there that does this, after it has written down its arguments.
        fn put(&self, name: &str, does: &str) {
            let asked = self.dir.path().join("asked");
            let script = format!(
                "#!/bin/sh\necho \"{name} $*\" >> '{}'\n{does}\n",
                asked.display()
            );
            write_script(&self.dir.path().join("bin").join(name), &script);
        }

        /// What a script does that puts this version into the place of the old one.
        fn renews(&self, version: &str) -> String {
            let new = self.dir.path().join("new");
            write_script(&new, &says(version));
            format!(
                "/bin/cp '{}' '{}'",
                new.display(),
                self.program.file.display()
            )
        }

        fn asked(&self) -> Vec<String> {
            let asked = fs::read_to_string(self.dir.path().join("asked")).unwrap_or_default();
            asked.lines().map(Into::into).collect()
        }

        /// What the user hears, and the command to copy.
        fn run_within(&self, patience: Duration, parts: &[Part]) -> (String, Option<String>) {
            let wanted = Wanted {
                newest: version("0.9.0"),
                program: Some(&self.program),
                home: Some(self.dir.path()),
                env: &self.env,
            };
            match run_within([patience; 2], parts, &wanted, |_| {}).answer::<()>() {
                Answer::Tell(text) | Answer::Note(text) => (text, None),
                Answer::Ask {
                    text,
                    offer: Offer::Copy(command),
                } => (text, Some(command)),
                other => panic!("{other:?}"),
            }
        }

        fn run(&self, parts: &[Part]) -> (String, Option<String>) {
            self.run_within(Duration::from_secs(20), parts)
        }
    }

    #[test]
    fn cargo_and_claude_code_update_what_is_theirs() {
        let device = Device::new(false);
        device.put("cargo", &device.renews("0.9.0"));
        device.put("claude", "");
        let wanted = Wanted {
            newest: version("0.9.0"),
            program: Some(&device.program),
            home: Some(device.dir.path()),
            env: &device.env,
        };
        let mut heard = Vec::new();
        let report = run(BOTH, &wanted, |event| heard.push(event));
        assert!(matches!(report.answer::<()>(), Answer::Tell(_)));
        assert_eq!(
            heard,
            [
                Event::Begins(Part::Program),
                Event::Worked(Part::Program),
                Event::Begins(Part::Mod),
                Event::Worked(Part::Mod),
            ]
        );
        assert_eq!(
            device.asked(),
            [
                "cargo install buddy-cli --version 0.9.0 --locked",
                "claude plugin marketplace update buddy",
                "claude plugin update buddy@buddy --scope user",
            ]
        );
    }

    #[test]
    fn homebrew_looks_for_a_release_of_today() {
        let device = Device::new(true);
        let does = format!(
            "[ \"$HOMEBREW_AUTO_UPDATE_SECS\" = 1 ] || exit 1\n{}",
            device.renews("0.9.1")
        );
        device.put("brew", &does);
        // One that is newer still is fine too.
        let (text, command) = device.run(&[Part::Program]);
        assert!(text.starts_with("The program buddy is 0.9.0 now"), "{text}");
        assert_eq!(command, None);
        assert_eq!(device.asked(), ["brew upgrade buddy"]);
    }

    #[test]
    fn without_a_new_version_nothing_is_claimed() {
        let device = Device::new(true);
        device.put("brew", "echo 'Warning: buddy 0.8.0 already installed' >&2");
        let (text, command) = device.run(&[Part::Program]);
        assert!(text.contains(
            "The program buddy was not updated. Homebrew found nothing wrong, but it is still 0.8.0. Homebrew gets a new version some time after its release.\n"
        ), "{text}");
        assert_eq!(command.as_deref(), Some("brew upgrade buddy"));
        let file = device.program.file.display();
        device.put("brew", &format!("/bin/rm '{file}'"));
        let (text, _) = device.run(&[Part::Program]);
        assert!(
            text.contains(&format!("{file} does not run now.")),
            "{text}"
        );
        // By now it is no link of Homebrew any more, and nobody is asked.
        let (text, _) = device.run(&[Part::Program]);
        assert!(text.contains("It is not where it was."), "{text}");
        assert_eq!(device.asked().len(), 2);
    }

    #[test]
    fn a_step_that_fails_does_not_stop_the_others() {
        let device = Device::new(false);
        device.put(
            "cargo",
            "echo 'error: it requires rustc 2.0' >&2; echo hint >&2; exit 101",
        );
        device.put("claude", "");
        let (text, command) = device.run(BOTH);
        assert!(text.starts_with(
            "The program buddy was not updated. cargo says: error: it requires rustc 2.0.\n\nThe mod is the newest now."
        ), "{text}");
        assert_eq!(command.as_deref(), Some("cargo install buddy-cli"));
        assert_eq!(device.asked().len(), 3);

        // Without the refresh, the second step of the mod would find nothing and say that all is well.
        device.put("cargo", &device.renews("0.9.0"));
        device.put("claude", "echo 'no network'; exit 1");
        let (text, command) = device.run(BOTH);
        assert!(text.starts_with(
            "The mod in Claude Code was not updated. Claude Code says: no network.\n\nThe program buddy is 0.9.0 now."
        ), "{text}");
        assert_eq!(command.as_deref(), Some(MOD_COMMAND));
        assert_eq!(device.asked().len(), 5);
    }

    #[test]
    fn a_program_that_is_missing_is_named() {
        let device = Device::new(false);
        let (text, command) = device.run(BOTH);
        for name in ["cargo", "claude"] {
            let why = format!("The program {name} was not found.");
            assert!(text.contains(&why), "{text}");
        }
        let commands = format!("cargo install buddy-cli\n{MOD_COMMAND}");
        assert_eq!(command, Some(commands));
    }

    #[test]
    fn much_output_holds_nothing_up_and_a_program_that_hangs_is_given_up() {
        let device = Device::new(false);
        let noise = "/usr/bin/head -c 3000000 /dev/zero >&2";
        device.put("cargo", &format!("{noise}\n{}", device.renews("0.9.0")));
        assert_eq!(device.run(&[Part::Program]).1, None);

        let device = Device::new(false);
        device.put("cargo", "exec /bin/sleep 20");
        let start = Instant::now();
        let (text, _) = device.run_within(Duration::from_secs(1), &[Part::Program]);
        assert!(text.contains("cargo took too long."), "{text}");
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn the_mod_is_there_only_if_claude_code_lists_it_for_the_user() {
        let device = Device::new(false);
        assert!(!has_mod(&device.env) && !has_mod(&[]));
        let list = |said: &str| {
            device.put("claude", &format!("/bin/cat <<'END'\n{said}\nEND"));
            has_mod(&device.env)
        };
        let other = r#"{"id":"other@else","version":"1.0.0","scope":"user","enabled":true}"#;
        let own = r#"{"id":"buddy@buddy","version":"0123456789ab","scope":"user","enabled":true}"#;
        assert!(list(&format!("[{other},{own}]")));
        // What is odd about another one does not matter.
        assert!(list(&format!("[7,{{}},{own}]")));
        let [project, local] = ["project", "local"].map(|scope| own.replace("user", scope));
        for said in [
            "[]",
            &format!("[{other}]"),
            &format!("[{project},{local}]"),
            r#"[{"id":"buddy@buddy"}]"#,
            own,
            "No plugins installed.",
            "",
        ] {
            assert!(!list(said), "{said}");
        }
        assert_eq!(device.asked()[0], "claude plugin list --json");
        device.put("claude", &format!("echo '[{own}]'; exit 1"));
        assert!(!has_mod(&device.env));
    }
}
