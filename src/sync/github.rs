//! The user's account on GitHub, asked through `gh`, GitHub's own program. So Buddy needs no login of its own.

use std::env;
use std::io::{self, ErrorKind};
use std::process::{Command, Stdio};

use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::git::{DEFAULT_COMMIT, OF_A_SESSION};

const HOST: &str = "github.com";
/// How `gh` ends if it has no login.
const NO_LOGIN: i32 = 4;
/// Longest part of a complaint that is shown, in characters.
const SHOWN: usize = 400;
/// Begins the name of every branch that holds a log.
const DEVICE: &str = "device/";

/// Whether there is an account to ask, or what the user has to do first.
pub enum Access {
    Open(Account),
    NoProgram,
    /// Holds the variable with a login that `gh` would use here, but a sync would not.
    SignedOut(Option<&'static str>),
}

pub struct Account {
    pub login: String,
}

pub struct Repository {
    /// With its owner, as in `you/buddy-events`.
    pub name: String,
    pub is_private: bool,
}

/// What a repository holds, as its branches tell.
#[derive(Debug, PartialEq)]
pub enum Content {
    Nothing,
    /// Event logs of this many devices.
    Logs(usize),
    Other,
}

/// Finds out who is signed in.
pub fn access() -> io::Result<Access> {
    #[derive(Deserialize)]
    struct User {
        login: String,
    }
    // Those of an enterprise are for other hosts.
    const LOGINS: [&str; 2] = ["GH_TOKEN", "GITHUB_TOKEN"];
    let answer = match api(&["user"]) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Access::NoProgram),
        answer => answer?,
    };
    if answer.code == Some(NO_LOGIN) || answer.status() == Some(401) {
        let is_set = |name: &&str| env::var_os(name).is_some_and(|value| !value.is_empty());
        return Ok(Access::SignedOut(LOGINS.into_iter().find(is_set)));
    }
    let User { login } = answer.read()?;
    match is_name(&login) {
        true => Ok(Access::Open(Account { login })),
        false => Err(not_understood()),
    }
}

impl Account {
    /// The repository of this name, if the account has one. GitHub also leads to one that has moved, which then has
    /// another name.
    pub fn find(&self, name: &str) -> io::Result<Option<Repository>> {
        let answer = api(&[&format!("repos/{}/{name}", self.login)])?;
        if answer.status() == Some(404) {
            return Ok(None);
        }
        answer.repository().map(Some)
    }

    /// Makes an empty private repository.
    pub fn create(&self, name: &str, description: &str) -> io::Result<Repository> {
        let (name, description) = (format!("name={name}"), format!("description={description}"));
        let fields = ["-f", &name, "-f", &description, "-F", "private=true"];
        let answer = api(&[&["--method", "POST", "user/repos"][..], &fields].concat())?;
        // `gh` leaves out the part of the answer that says so.
        if answer.status() == Some(422) {
            return Err(io::Error::other(
                "GitHub refused to make the repository. Probably there is one of that name already. If another \
                 device made it just now, run `buddy sync setup` again. Otherwise the login of gh may not see your \
                 private repositories, and `gh auth refresh -s repo` changes that",
            ));
        }
        answer.repository()
    }
}

impl Repository {
    pub fn content(&self) -> io::Result<Content> {
        #[derive(Deserialize)]
        struct Branch {
            name: String,
            commit: Commit,
        }
        #[derive(Deserialize)]
        struct Commit {
            sha: String,
        }
        let answer = api(&[&format!("repos/{}/branches?per_page=100", self.name)])?;
        // Some questions about an empty repository are answered with a conflict.
        if answer.status() == Some(409) {
            return Ok(Content::Nothing);
        }
        let branches: Vec<Branch> = answer.read()?;
        let is_log = |branch: &&Branch| branch.name.starts_with(DEVICE);
        Ok(match branches.iter().filter(is_log).count() {
            // The first log did not follow yet, or somebody deleted all of them.
            0 if branches
                .iter()
                .all(|branch| branch.commit.sha == DEFAULT_COMMIT) =>
            {
                Content::Nothing
            }
            0 => Content::Other,
            count => Content::Logs(count),
        })
    }

    /// The address for git, of the kind that the user chose in `gh`.
    pub fn address(&self) -> io::Result<String> {
        let protocol = run(&["config", "get", "git_protocol", "--host", HOST])?;
        Ok(match protocol.output.trim_ascii() {
            b"ssh" => format!("git@{HOST}:{}.git", self.name),
            _ => format!("https://{HOST}/{}.git", self.name),
        })
    }
}

/// What to try if git cannot reach a repository on GitHub, or `None` if the address leads elsewhere.
pub fn way_in(address: &str) -> Option<&'static str> {
    if address.starts_with("https://github.com/") {
        return Some(
            "If git cannot sign in to GitHub yet, `gh auth setup-git` lets it use the login of `gh`",
        );
    }
    address
        .starts_with("git@github.com:")
        .then_some("`ssh -T git@github.com` shows whether GitHub knows the ssh key of this device")
}

/// How a run of `gh` ended.
struct Answer {
    code: Option<i32>,
    output: Vec<u8>,
    complaint: String,
}

impl Answer {
    /// The HTTP status of a failure, which `gh` puts at the end of its first line: `gh: Not Found (HTTP 404)`.
    fn status(&self) -> Option<u16> {
        let (_, status) = self.complaint.lines().next()?.rsplit_once("(HTTP ")?;
        status.strip_suffix(')')?.parse().ok()
    }

    fn read<T: DeserializeOwned>(&self) -> io::Result<T> {
        if self.code != Some(0) {
            // It may come from the network, so nothing in it may reach the terminal as a command.
            let clean = |c: char| if c.is_control() { ' ' } else { c };
            let said: String = self
                .complaint
                .trim()
                .chars()
                .map(clean)
                .take(SHOWN)
                .collect();
            let said = said.strip_prefix("gh: ").unwrap_or(&said);
            return Err(io::Error::other(format!("gh failed: {said}")));
        }
        serde_json::from_slice(&self.output).map_err(|_| not_understood())
    }

    fn repository(&self) -> io::Result<Repository> {
        #[derive(Deserialize)]
        struct Fields {
            full_name: String,
            visibility: String,
        }
        let Fields {
            full_name,
            visibility,
        } = self.read()?;
        // It becomes a part of an address.
        let is_sound = full_name
            .split_once('/')
            .is_some_and(|(owner, name)| is_name(owner) && is_name(name));
        if !is_sound {
            return Err(not_understood());
        }
        Ok(Repository {
            name: full_name,
            // Not `private`, which is also true for one that a whole company sees.
            is_private: visibility == "private",
        })
    }
}

fn is_name(text: &str) -> bool {
    let is_allowed = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    !text.is_empty() && text.chars().all(is_allowed)
}

fn not_understood() -> io::Error {
    io::Error::other("the answer of gh was not understood")
}

fn api(args: &[&str]) -> io::Result<Answer> {
    run(&[&["api", "--hostname", HOST], args].concat())
}

/// Runs `gh` with the login of the device, as a sync does with git. Fails only if it could not be started. It has no
/// time limit, because a person waits for it, and it may have to ask that person to unlock the login.
fn run(args: &[&str]) -> io::Result<Answer> {
    let mut command = Command::new("gh");
    // The last two put colors into the answer.
    for name in OF_A_SESSION
        .iter()
        .chain(&["GH_FORCE_TTY", "CLICOLOR_FORCE"])
    {
        command.env_remove(name);
    }
    let output = command
        .args(args)
        // Empty, it also overrules `DEBUG`. What that adds would come before the reason of a failure.
        .env("GH_DEBUG", "")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::null())
        .output()?;
    Ok(Answer {
        code: output.status.code(),
        output: output.stdout,
        complaint: String::from_utf8_lossy(&output.stderr).into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(complaint: &str) -> Answer {
        Answer {
            code: Some(1),
            output: Vec::new(),
            complaint: complaint.into(),
        }
    }

    fn answered(json: &str) -> io::Result<Repository> {
        let answer = Answer {
            code: Some(0),
            output: json.into(),
            complaint: String::new(),
        };
        answer.repository()
    }

    #[test]
    fn a_failure_is_known_by_its_status_and_shown_in_one_line() {
        assert_eq!(failed("gh: Not Found (HTTP 404)\n").status(), Some(404));
        let more = failed("gh: Bad credentials (HTTP 401)\nTry (HTTP 404)\x1b[2J\n");
        assert_eq!(more.status(), Some(401));
        let shown = more.repository().err().unwrap().to_string();
        assert_eq!(
            shown,
            "gh failed: Bad credentials (HTTP 401) Try (HTTP 404) [2J"
        );
        assert_eq!(failed("error connecting to api.github.com").status(), None);
        assert_eq!(failed("").status(), None);
    }

    #[test]
    fn neither_a_public_repository_nor_one_for_a_whole_company_is_private() {
        for (visibility, is_private) in [("private", true), ("internal", false), ("public", false)]
        {
            let json = format!(
                r#"{{"full_name":"you/buddy-events","private":true,"visibility":"{visibility}"}}"#
            );
            let repository = answered(&json).unwrap();
            assert_eq!(repository.name, "you/buddy-events");
            assert_eq!(repository.is_private, is_private, "{visibility}");
        }
        // Without a word about it, nothing is assumed.
        assert!(answered(r#"{"full_name":"you/buddy-events","private":true}"#).is_err());
    }

    #[test]
    fn a_name_that_could_change_the_address_is_refused() {
        for name in [
            "you",
            "you/",
            "/a",
            "you/a/b",
            "you/a?b",
            "you@host/a",
            "you/a b",
        ] {
            let json = format!(r#"{{"full_name":"{name}","visibility":"private"}}"#);
            assert!(answered(&json).is_err(), "{name}");
        }
    }
}
