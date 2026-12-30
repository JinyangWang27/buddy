//! Asks GitHub for the newest release, and fetches its files.
//!
//! It runs the `curl` of the system, which macOS and Windows bring and which nearly every Linux has. So the app needs no
//! library for a few requests, and none of its own certificates. The question is for the page `/releases/latest`, which
//! leads to the newest release. Unlike GitHub's API, that has no limit for each address, which a whole office shares.

use std::env;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::Version;
use crate::{process, text};

const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
/// Of a question, with all that it is led to. Then of a file.
const PATIENCE: [Duration; 2] = [Duration::from_secs(30), Duration::from_secs(20 * 60)];

/// Where the releases are.
pub struct Releases {
    address: String,
}

/// What curl brought back.
struct Reply {
    /// Of the last page, after all that led to it.
    status: u16,
    address: String,
}

impl Releases {
    /// Those on GitHub, or in a test at another address that answers the same.
    pub fn at(other: Option<String>) -> Self {
        Self {
            address: other.unwrap_or_else(|| RELEASES.into()),
        }
    }

    /// The page that leads to the newest release, for the user to read.
    pub fn page(&self) -> String {
        format!("{}/latest", self.address)
    }

    /// The newest release. An error says why it is not known.
    pub fn newest(&self) -> Result<Version, String> {
        let reply = self.ask(&["--head"], &self.page())?;
        // By the end of the address alone, so that it still works should the repository get another name.
        let version = reply
            .address
            .rsplit_once("/tag/v")
            .and_then(|(_, version)| version.parse().ok());
        match (reply.status, version) {
            (200, Some(version)) => Ok(version),
            (200, None) => Err("GitHub names no newest release".into()),
            (status, _) => Err(format!("GitHub answered with {status}")),
        }
    }

    /// Whether its files are there. A release is made first, and gets all its files at once when they are built. One of
    /// them, the npm package, is the same for every system.
    pub fn is_complete(&self, version: Version) -> Result<bool, String> {
        let file = self.file(version, &format!("buddy-pet-{version}.tgz"));
        // Its first byte, because where GitHub keeps its files, only a download is let in.
        let reply = self.ask(&["--range", "0-0"], &file)?;
        match reply.status {
            200 | 206 => Ok(true),
            404 => Ok(false),
            status => Err(format!("GitHub answered with {status}")),
        }
    }

    /// Fetches a file of a release into a folder, and gives its place there.
    pub fn fetch(&self, version: Version, name: &str, folder: &Path) -> Result<PathBuf, String> {
        let file = folder.join(name);
        let mut command = self.curl();
        // Given up once it stands still for half a minute.
        command.args(["--speed-limit", "1", "--speed-time", "30", "--output"]);
        command.arg(&file).arg(self.file(version, name));
        match run(command, PATIENCE[1])?.status {
            200 => Ok(file),
            status => Err(format!(
                "{name} could not be fetched: GitHub answered with {status}"
            )),
        }
    }

    fn file(&self, version: Version, name: &str) -> String {
        format!("{}/download/v{version}/{name}", self.address)
    }

    /// Asks for a page, and drops what it holds.
    fn ask(&self, how: &[&str], address: &str) -> Result<Reply, String> {
        let mut command = self.curl();
        command.args(how).arg("--output");
        command.arg(if cfg!(windows) { "NUL" } else { "/dev/null" });
        command.arg(address);
        run(command, PATIENCE[0])
    }

    fn curl(&self) -> Command {
        let mut command = Command::new(curl());
        // First, so that nothing counts that the user has set for their own curl, such as a cookie to send along.
        command.arg("--disable");
        command.args([
            "--silent",
            "--show-error",
            "--location",
            "--connect-timeout",
            "15",
        ]);
        command.args(["--write-out", "%{http_code} %{url_effective}"]);
        // Also for what it is led to.
        let is_safe = self.address.starts_with("https:");
        command.args(["--proto", if is_safe { "=https" } else { "=http,https" }]);
        command
    }
}

/// On macOS and Windows, that of the system and no other.
fn curl() -> PathBuf {
    if cfg!(target_os = "macos") {
        "/usr/bin/curl".into()
    } else if cfg!(windows) {
        let system = env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        Path::new(&system).join(r"System32\curl.exe")
    } else {
        "curl".into()
    }
}

fn run(command: Command, patience: Duration) -> Result<Reply, String> {
    let finished = process::run(command, patience).map_err(|e| match e.kind() {
        ErrorKind::NotFound => "curl is not installed, and the pet needs it for that".into(),
        ErrorKind::TimedOut => "GitHub took too long to answer".into(),
        _ => format!("curl did not start: {e}"),
    })?;
    let said = String::from_utf8_lossy(&finished.stdout);
    let reply = said.split_once(' ').and_then(|(status, address)| {
        Some(Reply {
            status: status.parse().ok()?,
            address: address.into(),
        })
    });
    match (finished.code, reply) {
        (Some(0), Some(reply)) => Ok(reply),
        _ => {
            // As in "curl: (6) Could not resolve host: github.com".
            let why = String::from_utf8_lossy(&finished.stderr).replace('\n', " ");
            let why = why.split_once(") ").map_or(why.as_str(), |(_, why)| why);
            let why = text::clean(why, text::LONGEST_LINE);
            Err(format!("GitHub cannot be reached: {why}"))
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    /// A stand-in for GitHub: `/latest` leads to this page, and the files of all releases are in a folder.
    pub fn serve(newest: &'static str, files: &Path) -> Releases {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/releases", listener.local_addr().unwrap());
        let (own, files) = (address.clone(), files.to_path_buf());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().unwrap().unwrap();
                while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                let path = first.split(' ').nth(1).unwrap();
                let path = path.strip_prefix("/releases/").unwrap();
                let (status, more, body) = match path {
                    "latest" => ("302 Found", format!("Location: {own}{newest}\r\n"), vec![]),
                    "broken" => ("503 Service Unavailable", String::new(), vec![]),
                    path if path.starts_with("tag/") => ("200 OK", String::new(), vec![]),
                    path => {
                        match fs::read(files.join(path.strip_prefix("download/").unwrap_or("-"))) {
                            Ok(content) => ("200 OK", String::new(), content),
                            Err(_) => ("404 Not Found", String::new(), vec![]),
                        }
                    }
                };
                let length = body.len();
                let head = format!("Content-Length: {length}\r\nConnection: close");
                let _ = write!(stream, "HTTP/1.1 {status}\r\n{more}{head}\r\n\r\n");
                let _ = stream.write_all(&body);
            }
        });
        Releases::at(Some(address))
    }

    #[test]
    fn the_newest_release_is_where_its_page_leads() {
        let serve = |newest| serve(newest, Path::new("/no/such/folder"));
        let releases = serve("/tag/v0.7.0");
        let newest = releases.newest().unwrap();
        assert_eq!(newest.to_string(), "0.7.0");
        // A pre-release or another kind of tag is none that the pet knows.
        for other in ["/tag/v0.8.0-beta", "/tag/nightly"] {
            assert_eq!(
                serve(other).newest(),
                Err("GitHub names no newest release".into())
            );
        }
        assert_eq!(
            serve("/broken").newest(),
            Err("GitHub answered with 503".into())
        );
        assert_eq!(
            serve("/gone").newest(),
            Err("GitHub answered with 404".into())
        );
    }

    #[test]
    fn a_release_may_have_no_files_yet() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("v0.7.0")).unwrap();
        fs::write(dir.path().join("v0.7.0/buddy-pet-0.7.0.tgz"), "content").unwrap();
        let releases = serve("/tag/v0.7.0", dir.path());
        let [new, newer] = ["0.7.0", "0.8.0"].map(|version| version.parse().unwrap());
        assert_eq!(releases.is_complete(new), Ok(true));
        assert_eq!(releases.is_complete(newer), Ok(false));
        let file = releases
            .fetch(new, "buddy-pet-0.7.0.tgz", dir.path())
            .unwrap();
        assert_eq!(fs::read(file).unwrap(), b"content");
        let why = releases.fetch(newer, "x.tgz", dir.path()).unwrap_err();
        assert_eq!(why, "x.tgz could not be fetched: GitHub answered with 404");
    }

    #[test]
    fn without_a_network_the_reason_is_told() {
        // A port that nobody listens on.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let releases = Releases::at(Some(format!("http://127.0.0.1:{port}/releases")));
        let why = releases.newest().unwrap_err();
        assert!(
            why.starts_with("GitHub cannot be reached: ") && !why.contains("curl"),
            "{why}"
        );
    }
}
