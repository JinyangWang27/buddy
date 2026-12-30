//! What a recipe is, what an approval of one holds, and when the two fit. A recipe is a command that the user
//! would run anyway and a bundled reducer for its output. Nothing here reads a file or starts anything.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::base::text::clean;

/// Bytes of a definition. A person has to read all of it.
pub const LONGEST: u64 = 8 * 1024;
const LONGEST_ID: usize = 40;
const LONGEST_ABOUT: usize = 200;
const MOST_ARGUMENTS: usize = 100;
/// The time limit in seconds if the definition names none, and the longest it can name.
const PATIENCE: u32 = 600;
const LONGEST_PATIENCE: u32 = 3600;
const VERSION: u32 = 1;

/// A bundled skill that makes a short answer from the output of a program.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub enum Reducer {
    #[serde(rename = "test-failures")]
    TestFailures,
}

impl Reducer {
    pub const ALL: [Self; 1] = [Self::TestFailures];

    pub fn id(self) -> &'static str {
        match self {
            Self::TestFailures => "test-failures",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Self::TestFailures => {
                "picks the failures out of the output of `cargo test` or `pytest`"
            }
        }
    }

    pub fn of(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|reducer| reducer.id() == id)
    }
}

/// The definition, as it stands in the file. A key that is not known is an error, because it may be one that a
/// person reads as a limit and that has no effect.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    v: u32,
    id: String,
    #[serde(default)]
    about: String,
    command: Vec<String>,
    reducer: Reducer,
    timeout_seconds: Option<u32>,
}

#[derive(Debug, PartialEq)]
pub struct Recipe {
    pub about: String,
    /// The program and its arguments.
    pub command: Vec<String>,
    pub reducer: Reducer,
    pub patience: Duration,
}

impl Recipe {
    pub fn time_limit(&self) -> String {
        match self.patience.as_secs() {
            1 => "1 second".into(),
            n => format!("{n} seconds"),
        }
    }
}

/// Whether this can be the ID of a recipe: a plain word that is no option, no path and no command of a shell.
pub fn is_id(text: &str) -> bool {
    let is_plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    text.len() <= LONGEST_ID
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.bytes().all(is_plain)
}

/// Reads the definition from the file for this ID. The error is cleaned, and yet it can repeat words of the file,
/// so it is only for a person who is about to look at it.
pub fn parse(id: &str, definition: &str) -> Result<Recipe, String> {
    // Without this, a list of the values would do too, in which nobody sees what each of them means.
    if !definition.trim_start().starts_with('{') {
        return Err("it is no JSON object".into());
    }
    let definition: Definition =
        serde_json::from_str(definition).map_err(|e| clean(&e.to_string()))?;
    let Definition {
        v,
        id: own,
        about,
        command,
        reducer,
        timeout_seconds,
    } = definition;
    if v != VERSION {
        return Err(format!("its version is {v}, and only {VERSION} is known"));
    }
    if own != id {
        return Err(format!("it names itself {}, not {id}", quoted(&own)));
    }
    if Reducer::of(id).is_some() {
        return Err("its name is that of a bundled skill".into());
    }
    if about.chars().count() > LONGEST_ABOUT {
        return Err(format!("`about` is longer than {LONGEST_ABOUT} characters"));
    }
    if command.first().is_none_or(String::is_empty) {
        return Err("`command` names no program".into());
    }
    if command.len() > MOST_ARGUMENTS {
        return Err(format!("`command` has more than {MOST_ARGUMENTS} parts"));
    }
    if command.iter().any(|part| part.contains('\0')) {
        return Err("`command` holds a null character, which no program can get".into());
    }
    let seconds = timeout_seconds.unwrap_or(PATIENCE);
    if !(1..=LONGEST_PATIENCE).contains(&seconds) {
        return Err(format!(
            "`timeout_seconds` is not from 1 to {LONGEST_PATIENCE}"
        ));
    }
    Ok(Recipe {
        about,
        command,
        reducer,
        patience: Duration::from_secs(seconds.into()),
    })
}

/// A text in quotes that shows every character for what it is: all but printable ASCII is written as its number,
/// also letters that only look like others and spaces of other kinds.
pub fn quoted(text: &str) -> String {
    let mut shown = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => shown.extend(['\\', c]),
            ' '..='~' => shown.push(c),
            _ => shown.extend(c.escape_unicode()),
        }
    }
    shown + "\""
}

/// Cuts the middle out of a text that takes more than so many columns, and says how much is gone. Everything but
/// ASCII counts as two columns, which is the most that a character takes.
pub fn shortened(text: &str, columns: usize) -> String {
    let width = |c: char| if c.is_ascii() { 1 } else { 2 };
    if text.chars().map(width).sum::<usize>() <= columns {
        return text.into();
    }
    let half = |characters: &mut dyn Iterator<Item = char>| {
        let mut left = columns / 2;
        let mut part = Vec::new();
        for c in characters {
            let Some(rest) = left.checked_sub(width(c)) else {
                break;
            };
            left = rest;
            part.push(c);
        }
        part
    };
    let start = half(&mut text.chars());
    let end = half(&mut text.chars().rev());
    let gone = text.chars().count() - start.len() - end.len();
    let start: String = start.into_iter().collect();
    let end: String = end.into_iter().rev().collect();
    format!("{start} [{gone} characters left out] {end}")
}

/// The user's consent to one definition in one repository on this device.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    /// The canonical path of the common git directory, which all worktrees share.
    pub repository: String,
    pub id: String,
    /// The definition as it was shown, whole. So it can be compared byte for byte, and shown again beside a new
    /// one.
    pub definition: String,
    /// The program that was found through `PATH`. `None` if the definition names it by its path in the repository.
    pub program: Option<Found>,
}

/// A program outside the repository.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Found {
    /// The absolute path that is started. Some programs look at the name under which they are.
    pub path: String,
    /// The file to which that path led, through all links.
    pub leads_to: String,
}

/// All approvals of this device.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Approvals {
    v: u32,
    approvals: Vec<Approval>,
}

impl Default for Approvals {
    fn default() -> Self {
        Self {
            v: VERSION,
            approvals: Vec::new(),
        }
    }
}

impl Approvals {
    /// A file that is not understood holds no approval, and nothing may take its place unseen either.
    pub fn parse(content: Option<&[u8]>) -> Result<Self, String> {
        let Some(content) = content else {
            return Ok(Self::default());
        };
        let approvals: Self = serde_json::from_slice(content).map_err(|e| e.to_string())?;
        if approvals.v != VERSION {
            return Err(format!("its version is {}", approvals.v));
        }
        Ok(approvals)
    }

    pub fn of(&self, repository: &str, id: &str) -> Option<&Approval> {
        let mut all = self.approvals.iter();
        all.find(|approval| approval.repository == repository && approval.id == id)
    }

    pub fn in_repository<'a>(&'a self, repository: &'a str) -> impl Iterator<Item = &'a Approval> {
        let all = self.approvals.iter();
        all.filter(move |approval| approval.repository == repository)
    }

    /// Takes the place of an earlier approval for the same recipe.
    pub fn add(&mut self, approval: Approval) {
        self.remove(&approval.repository, &approval.id);
        self.approvals.push(approval);
    }

    /// Returns whether there was one.
    pub fn remove(&mut self, repository: &str, id: &str) -> bool {
        let before = self.approvals.len();
        self.approvals
            .retain(|approval| approval.repository != repository || approval.id != id);
        self.approvals.len() < before
    }
}

/// What two witnesses say about one run: the reducer about the output, and the exit code of the command. Good news
/// needs both. The error says how they contradict each other.
pub fn verdict(is_good: bool, code: i32) -> Result<bool, String> {
    match (is_good, code) {
        (true, 0) => Ok(true),
        (false, 1..) | (false, ..0) => Ok(false),
        (true, _) => Err(format!(
            "the output tells of no failure, but the command ended with the exit code {code}. So nothing says that \
             all is well"
        )),
        (false, 0) => Err(
            "the output tells of a failure, but the command ended with the exit code 0. One of the two is wrong"
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str =
        r#"{"v":1,"id":"unit-tests","command":["cargo","test"],"reducer":"test-failures"}"#;

    #[test]
    fn a_definition_holds_a_command_and_a_time_limit() {
        let recipe = parse("unit-tests", GOOD).unwrap();
        assert_eq!(recipe.command, ["cargo", "test"]);
        assert_eq!(
            (recipe.about.as_str(), recipe.patience.as_secs()),
            ("", 600)
        );
        let limited = |seconds: &str| {
            let end = format!(r#","timeout_seconds":{seconds}}}"#);
            parse("unit-tests", &GOOD.replace('}', &end)).map(|recipe| recipe.patience.as_secs())
        };
        assert_eq!((limited("1"), limited("3600")), (Ok(1), Ok(3600)));
        for bad in ["0", "3601", "-1", "1.5", "\"9\"", "99999999999"] {
            assert!(limited(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn whatever_is_not_exactly_a_definition_is_refused() {
        let with = |old: &str, new: &str| {
            assert!(GOOD.contains(old), "{old}");
            GOOD.replace(old, new)
        };
        let many = vec!["\"a\""; MOST_ARGUMENTS + 1].join(",");
        let long = format!(r#""v":1,"about":"{}""#, "é".repeat(LONGEST_ABOUT + 1));
        for (text, reason) in [
            (String::new(), "no JSON object"),
            ("[]".into(), "no JSON object"),
            (
                r#"[1,"unit-tests","",["cargo"],"test-failures",null]"#.into(),
                "no JSON object",
            ),
            ("{".into(), "EOF"),
            (format!("{GOOD} x"), "trailing"),
            (format!("\u{feff}{GOOD}"), "no JSON object"),
            (with("\"v\":1", "\"v\":2"), "its version is 2"),
            (with("\"v\":1,", ""), "missing field `v`"),
            (with("\"v\":1", "\"v\":1,\"env\":{}"), "unknown field `env`"),
            (with("\"v\":1", "\"v\":1,\"V\":1"), "unknown field `V`"),
            (with("\"v\":1", "\"v\":1,\"v\":1"), "duplicate field `v`"),
            (
                with("\"v\":1", "\"v\":1,\"\\u001b[2J\":1"),
                "unknown field `?[2J`",
            ),
            (
                with("\"unit-tests\"", "\"other\""),
                "it names itself \"other\"",
            ),
            (
                with("[\"cargo\",\"test\"]", "\"cargo test\""),
                "expected a sequence",
            ),
            (with("[\"cargo\",\"test\"]", "[]"), "names no program"),
            (with("\"cargo\",", "\"\","), "names no program"),
            (with("\"test\"]", "\"a\\u0000b\"]"), "null character"),
            (with("\"test\"]", "1]"), "expected a string"),
            (with("\"cargo\",\"test\"", &many), "more than 100 parts"),
            (with("\"test-failures\"", "\"sh\""), "unknown variant `sh`"),
            (with("\"v\":1", &long), "longer than 200"),
        ] {
            let error = parse("unit-tests", &text).unwrap_err();
            assert!(error.contains(reason), "{text}: {error}");
        }
        let shadow = GOOD.replace("unit-tests", "test-failures");
        let error = parse("test-failures", &shadow).unwrap_err();
        assert!(error.contains("bundled"), "{error}");
    }

    #[test]
    fn an_id_is_a_plain_word() {
        for good in ["a", "unit-tests", "e2e", &"a".repeat(40)] {
            assert!(is_id(good), "{good}");
        }
        let long = "a".repeat(41);
        for bad in [
            "", "-", "--json", "-a", "1a", "a/b", "..", ".", "a.b", "a b", "A", "a_b", "a;b", "é",
            "a\n", "a:b", "a\\b", &long,
        ] {
            assert!(!is_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_quoted_text_hides_nothing() {
        for (text, shown) in [
            ("", r#""""#),
            ("a b", r#""a b""#),
            ("--lib", r#""--lib""#),
            ("a\" \"b", r#""a\" \"b""#),
            (r"\n", r#""\\n""#),
            ("a\n\u{1b}[2J", r#""a\u{a}\u{1b}[2J""#),
            // A letter that looks like another, a space without a width, and a change of direction.
            ("c\u{430}rgo", r#""c\u{430}rgo""#),
            ("a\u{200b}\u{202e}", r#""a\u{200b}\u{202e}""#),
        ] {
            assert_eq!(quoted(text), shown);
        }
    }

    #[test]
    fn a_shortened_text_says_how_much_is_gone() {
        assert_eq!(shortened("abcdef", 6), "abcdef");
        assert_eq!(shortened("abcdefg", 6), "abc [1 characters left out] efg");
        assert_eq!(shortened("aééééé", 6), "aé [3 characters left out] é");
    }

    #[test]
    fn an_approval_is_for_one_repository_and_one_recipe() {
        let approval = |repository: &str, id: &str, definition: &str| Approval {
            repository: repository.into(),
            id: id.into(),
            definition: definition.into(),
            program: None,
        };
        let mut all = Approvals::default();
        all.add(approval("/a/.git", "x", "1"));
        all.add(approval("/b/.git", "x", "2"));
        all.add(approval("/a/.git", "y", "3"));
        all.add(approval("/a/.git", "x", "4"));
        let text = serde_json::to_vec(&all).unwrap();
        let mut all = Approvals::parse(Some(&text)).unwrap();
        let of = |all: &Approvals, repository: &str, id: &str| {
            all.of(repository, id).map(|known| known.definition.clone())
        };
        assert_eq!(of(&all, "/a/.git", "x").as_deref(), Some("4"));
        assert_eq!(of(&all, "/b/.git", "x").as_deref(), Some("2"));
        assert_eq!(of(&all, "/b/.git", "y"), None);
        assert_eq!(all.in_repository("/a/.git").count(), 2);
        assert!(all.remove("/a/.git", "x") && !all.remove("/a/.git", "x"));
        assert_eq!(of(&all, "/a/.git", "x"), None);
        assert_eq!(of(&all, "/b/.git", "x").as_deref(), Some("2"));
        assert_eq!(of(&all, "/a/.git", "y").as_deref(), Some("3"));
    }

    #[test]
    fn a_file_of_approvals_that_is_not_understood_is_an_error() {
        assert!(Approvals::parse(None).unwrap().approvals.is_empty());
        for bad in [
            "",
            "{}",
            "[]",
            r#"{"v":2,"approvals":[]}"#,
            r#"{"v":1,"approvals":[{}]}"#,
        ] {
            assert!(Approvals::parse(Some(bad.as_bytes())).is_err(), "{bad}");
        }
    }

    #[test]
    fn good_news_needs_both_witnesses() {
        assert_eq!(verdict(true, 0), Ok(true));
        for code in [1, 2, 101, 255, -1] {
            assert_eq!(verdict(false, code), Ok(false));
            assert!(verdict(true, code).unwrap_err().contains("no failure"));
        }
        assert!(verdict(false, 0).unwrap_err().contains("exit code 0"));
    }
}
