//! What the menu tells, in the lines at its top. What they say comes from the stream and from `buddy status` alone,
//! and is decided here. The app only puts the texts into the menu, whichever they are, so a further line is one more
//! entry in `LINES`.

use crate::status::Status;
use crate::stream::{Level, State, Stream};

/// All that a line may tell about.
pub struct Facts<'a> {
    pub stream: &'a Stream,
    pub status: &'a Asked,
}

/// What `buddy status` has said.
#[derive(Debug, Default)]
pub enum Asked {
    #[default]
    NotYet,
    NoAnswer,
    Answer(Box<Status>),
}

impl Asked {
    pub fn answer(&self) -> Option<&Status> {
        match self {
            Self::Answer(status) => Some(status),
            Self::NotYet | Self::NoAnswer => None,
        }
    }
}

/// `None` if there is nothing to tell. The menu then has no such line.
type Line = fn(&Facts) -> Option<String>;

/// From the top.
const LINES: &[Line] = &[name, level, sessions, drawn, why_not, data_directory];

pub fn lines(facts: &Facts) -> Vec<String> {
    LINES.iter().filter_map(|line| line(facts)).collect()
}

/// The name of the Buddy, also before the stream has sent it.
pub fn known_name(facts: &Facts) -> Option<String> {
    let of_status = || facts.status.answer()?.name.clone();
    facts.stream.name().or_else(of_status)
}

fn name(facts: &Facts) -> Option<String> {
    known_name(facts).or_else(|| Some("Buddy".into()))
}

fn level(facts: &Facts) -> Option<String> {
    let level = facts.stream.level.as_ref();
    Some(level.map_or_else(|| "Level: not known yet".into(), Level::text))
}

/// What a stream that ended has said about the sessions counts no more.
fn sessions(facts: &Facts) -> Option<String> {
    let state = facts.stream.state.as_ref();
    let state = state.filter(|_| facts.stream.is_live());
    Some(state.map_or_else(|| "Sessions: not known now".into(), State::counts))
}

fn drawn(facts: &Facts) -> Option<String> {
    Some(match facts.status {
        Asked::NotYet => "Starting…".into(),
        Asked::NoAnswer => "buddy status gave no answer".into(),
        Asked::Answer(status) => status.drawn_text(),
    })
}

/// With several pets of the user's own and none chosen, `buddy status` tells how to choose.
fn why_not(facts: &Facts) -> Option<String> {
    facts.status.answer()?.why_not.clone()
}

fn data_directory(facts: &Facts) -> Option<String> {
    let status = facts.status.answer();
    Some(match status.map(|status| &status.data_directory) {
        Some(Some(directory)) => format!("Data directory: {}", directory.display()),
        Some(None) => "Data directory: update buddy to see it".into(),
        None => "Data directory: not known yet".into(),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::status;
    use crate::stream::Fault;

    fn told(stream: &Stream, status: &Asked) -> Vec<String> {
        lines(&Facts { stream, status })
    }

    #[test]
    fn the_lines_follow_the_stream_and_the_status() {
        let mut stream = Stream::new(1, Instant::now());
        assert_eq!(
            told(&stream, &Asked::NotYet),
            [
                "Buddy",
                "Level: not known yet",
                "Sessions: not known now",
                "Starting…",
                "Data directory: not known yet",
            ]
        );
        let answer = br#"{"v":1,"buddy":{"name":"Levey","species":"sprout"},"own_pet":{"drawn":null,"why_not":"choose one"},"data_directory":"/data"}"#;
        let status = Asked::Answer(status::parse(answer).unwrap().into());
        assert_eq!(told(&stream, &status)[0], "Levey");
        for line in [
            r#"{"v":1,"type":"frame","width":1,"height":1,"pixels":"AAAAAA=="}"#,
            r#"{"v":1,"type":"buddy","name":"Momo"}"#,
            r#"{"v":1,"type":"level","level":1,"xp":15,"level_xp":0,"next_level_xp":100,"rose":false}"#,
            r#"{"v":1,"type":"state","waiting":1,"working":0,"bottles":[]}"#,
        ] {
            stream.take(line.as_bytes());
        }
        let level = "Lv 1 ▰▱▱▱▱▱▱▱ · 15 XP, 85 more for level 2";
        assert_eq!(
            told(&stream, &status),
            [
                "Momo",
                level,
                "1 waiting",
                "Drawn as the sprout",
                "choose one",
                "Data directory: /data",
            ]
        );
        // What the stream said about the level holds until the next one starts, but who waits does not.
        stream.end(Fault::Ended(None));
        let lines = told(&stream, &Asked::NoAnswer);
        assert_eq!(lines[1..3], [level, "Sessions: not known now"]);
        assert_eq!(lines[3], "buddy status gave no answer");
    }
}
