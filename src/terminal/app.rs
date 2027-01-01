//! The app on a Mac that a session runs in, for a terminal whose panes no variable names. In Terminal and iTerm2, also the
//! tab.
//!
//! It is the first app on the way up from the hook through its parents. The variable `__CFBundleIdentifier` would name
//! an app without a look at the processes, but not always the right one: a terminal that was started from a shell in
//! another one hands on that of the other.

#[cfg(target_os = "macos")]
use std::{
    env,
    process::Command,
    time::{Duration, Instant},
};

use super::pane::Pane;
#[cfg(target_os = "macos")]
use super::tab;
#[cfg(target_os = "macos")]
use super::{
    command::output,
    processes::{processes, way_up},
};

/// How long the look at the processes and the apps may take together. On virtual Macs it took 0.1 to 0.4
/// seconds. The agent waits for its hook, and without an answer the session has no app until its next event.
#[cfg(target_os = "macos")]
const PATIENCE: Duration = Duration::from_secs(1);

/// For the test that adds up the waits of a hook.
#[cfg(all(test, target_os = "macos"))]
pub(super) const LONGEST: Duration = PATIENCE;

/// The app this process runs in. `None` if no parent is an app, as over SSH or in a multiplexer whose server has left
/// the terminal it was started from.
#[cfg(target_os = "macos")]
pub(super) fn own() -> Option<Pane> {
    let parent = rustix::process::getppid()?.as_raw_nonzero().get();
    let deadline = Instant::now() + PATIENCE;
    let run = |command| output(command, deadline);
    let mut ps = processes();
    ps.arg("-A");
    let table = run(ps)?;
    let way = way_up(&table, parent);
    let (at, app) = first_app(&way, |pid| {
        // It could take several questions at once, but then repeats an app for each process that is none.
        let mut ask = Command::new("/usr/bin/lsappinfo");
        ask.args(["info", "-only", "bundleid,name,applicationtype"]);
        ask.arg(format!("#{pid}"));
        run(ask)
    })?;
    let Pane::App { id, .. } = &app else {
        return None;
    };
    let tab = tab::of(id, &way[..=at], &table, |name| env::var(name).ok());
    tab.or(Some(app)).filter(Pane::is_valid)
}

/// What `lsappinfo` says about a process. Nothing at all if that is no app.
struct App<'a> {
    id: Option<&'a str>,
    name: Option<&'a str>,
    kind: Option<&'a str>,
}

impl<'a> App<'a> {
    /// Up to macOS 26, the answer has a line for each value that was asked for, such as `"LSDisplayName"="Wave"`. On
    /// macOS 27, it has the layout for people: a line with the name and the ASN, one with `bundleID="…"`, and `type="…"`
    /// among others in a line. In both, `[ NULL ]` stands for a value that is missing.
    fn read(answer: &'a str) -> Self {
        let lines = || answer.lines().map(str::trim);
        let own = |key: &str| {
            let value = lines().find_map(|line| line.strip_prefix(key)?.strip_prefix('"'))?;
            value.strip_suffix('"')
        };
        // The name comes from the app and may hold anything, so nothing else is looked for in its line.
        let title = |line: &'a str| line.strip_prefix('"')?.rsplit_once("\" ASN:");
        let others = || lines().filter(|line| title(line).is_none());
        let kind = || {
            let value = others().find_map(|line| Some(line.split_once(" type=\"")?.1))?;
            Some(value.split_once('"')?.0)
        };
        Self {
            id: own("\"CFBundleIdentifier\"=").or_else(|| own("bundleID=")),
            name: own("\"LSDisplayName\"=").or_else(|| Some(lines().find_map(title)?.0)),
            kind: own("\"ApplicationType\"=").or_else(kind),
        }
    }
}

/// The first app on the way that has a place in the Dock. `None` also if an answer is missing, if that app has no ID, or
/// if another one comes before it that may be the terminal itself, hidden from the Dock. One further up would only be
/// where that was started from. With it comes where on the way it is.
fn first_app(way: &[i32], mut ask: impl FnMut(i32) -> Option<String>) -> Option<(usize, Pane)> {
    let mut hidden = Vec::new();
    for (at, pid) in way.iter().enumerate() {
        let answer = ask(*pid)?;
        let App { id, name, kind } = App::read(&answer);
        match kind {
            // A helper of an app has the ID of that app and more, such as `com.microsoft.VSCode.helper`.
            Some("Foreground") => {
                let id = id?;
                let helps = |other: &String| {
                    let rest = other.strip_prefix(id);
                    rest.is_some_and(|rest| rest.starts_with('.'))
                };
                if !hidden.iter().all(helps) {
                    return None;
                }
                let (id, name) = (id.into(), name?.into());
                return Some((at, Pane::App { id, name }));
            }
            Some("UIElement") => hidden.push(id?.to_string()),
            // `BackgroundOnly`, which never has a window, or no app at all.
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "\"CFBundleIdentifier\"=\"dev.commandline.waveterm\"\n\"LSDisplayName\"=\"Wave\"\n\"ApplicationType\"=\"Foreground\"\n";
    /// The same on macOS 27.
    const APP_27: &str = "\"Wave\" ASN:0x0-0xf00f: (in front) \n    bundleID=\"dev.commandline.waveterm\"\n    bundle path=[ NULL ] \n    executable path=[ NULL ] \n !cgsConnection !signalled type=\"Foreground\" flavor=[ NULL ]  Version=[ NULL ]  Arch=!!none \n";

    #[test]
    fn the_nearest_app_with_a_place_in_the_dock_counts() {
        nearest_app_counts(APP);
        nearest_app_counts(APP_27);
        // The name comes from the app.
        let odd = "A\" ASN: type=\"UIElement";
        for app in [APP, APP_27] {
            let app = app.replace("Wave", odd);
            assert_eq!(App::read(&app).name, Some(odd));
            assert_eq!(App::read(&app).kind, Some("Foreground"));
        }
    }

    fn nearest_app_counts(app: &str) {
        let other = app.replace("Wave", "Other");
        let find = |answers: &[&str]| {
            let way: Vec<i32> = (0..answers.len() as i32).collect();
            let (at, found) = first_app(&way, |pid| Some(answers[pid as usize].into()))?;
            assert!(answers[at].contains("Foreground"));
            let Pane::App { id, name } = found else {
                panic!("{found:?}")
            };
            Some((id, name))
        };
        let wave = Some(("dev.commandline.waveterm".into(), "Wave".into()));
        assert_eq!(find(&["", "\n", app]), wave);
        assert_eq!(find(&["", app, &other]), wave);
        assert_eq!(find(&["", ""]), None);
        let helper = app
            .replace("waveterm", "waveterm.helper")
            .replace("Foreground", "UIElement");
        assert_eq!(find(&[&helper, app]), wave);
        assert_eq!(
            find(&[&other.replace("Foreground", "BackgroundOnly"), app]),
            wave
        );
        // A terminal that its user has hidden from the Dock, started from another one.
        for id in ["com.googlecode.iterm2", "dev.commandline.waveterminal"] {
            let hidden = app
                .replace("dev.commandline.waveterm", id)
                .replace("Foreground", "UIElement");
            assert_eq!(find(&[&hidden, app]), None, "{id}");
        }
        // An app without an ID, started from another one.
        let nameless = app.replace("\"dev.commandline.waveterm\"", "[ NULL ] ");
        assert_eq!(find(&[&nameless, app]), None);
        assert_eq!(find(&["\"ApplicationType\"=\"Foreground\"", app]), None);
        assert_eq!(find(&[" pid=5 type=\"Foreground\"", app]), None);
        // No answer is not the same as an answer that says nothing.
        assert_eq!(first_app(&[5], |_| None), None);
    }
}
