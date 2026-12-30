//! The lines of a log as a sync sees them: whose they are, what they say, and what may leave or enter this device.

use std::borrow::{Borrow, Cow};
use std::collections::BTreeMap;
use std::io::{self, Write};

use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};

use crate::events::Event;

/// A copy should end with a line break. If it does not, its last line still counts.
pub(super) fn whole_lines(copy: &[u8]) -> Cow<'_, [u8]> {
    match copy.last() {
        Some(&last) if last != b'\n' => [copy, b"\n"].concat().into(),
        _ => copy.into(),
    }
}

/// A value in JSON. A text is what it says, however it is spelled, because readers take it that way too.
/// Anything else is as it was written.
type Value = Result<String, String>;

/// What an event says, or its ID, as one text. Whoever writes a line can give it very many fields, and a tree of
/// them would take many times the memory. Two are the same only if all names and values are.
pub(super) type Content = Vec<u8>;

pub(super) fn value(raw: &RawValue) -> Value {
    serde_json::from_str(raw.get()).map_err(|_| raw.get().into())
}

/// What an event says, without the name its device had.
pub(super) fn content(fields: &Fields) -> Content {
    let mut content = Vec::new();
    for (Name(name), raw) in fields.iter().filter(|(name, _)| name.0 != "device_label") {
        add_field(&mut content, name, raw);
    }
    content.shrink_to_fit();
    content
}

fn add_field(content: &mut Content, name: &str, raw: &RawValue) {
    let (kind, text) = match value(raw) {
        Ok(text) => (b't', text),
        Err(written) => (b'r', written),
    };
    // With the lengths, no field can pass for the end of another one.
    let _ = write!(content, "{} {} ", name.len(), text.len());
    content.push(kind);
    content.extend_from_slice(name.as_bytes());
    content.extend_from_slice(text.as_bytes());
}

/// What tells an event from all others: its ID, or everything it says if it has none.
pub(super) fn key(fields: &Fields) -> Content {
    match fields.get("id") {
        Some(id) => {
            let mut key = Vec::new();
            add_field(&mut key, "id", id);
            key
        }
        None => content(fields),
    }
}

/// Whether readers of this version count a line. Without a name of the device or with a field that is there
/// twice, they do not, although `content` is the same.
pub(super) fn is_understood(line: &[u8]) -> bool {
    Event::parse(line).is_some()
}

/// The same once the line was sent. That mends it if only the name of the device is missing, or if a field is there
/// twice.
pub(super) fn is_sent_understood(line: &[u8], own: &str) -> bool {
    outgoing_copy(line, own, "-").is_ok_and(|line| is_understood(&line))
}

/// What the device calls itself in the last event of its log. Empty if that does not tell.
pub(super) fn last_name(log: &[u8], device: &str) -> String {
    let line = log.split_inclusive(|&b| b == b'\n').next_back();
    let fields = line.and_then(|line| lines_of(line, device).next());
    let label = fields.and_then(|(_, mut fields)| fields.remove("device_label"));
    label
        .and_then(|label| value(label).ok())
        .unwrap_or_default()
}

/// The fields of a line in a fixed order, each value as it was written. Of a repeated field, the last
/// one counts.
pub(super) type Fields<'a> = BTreeMap<Name<'a>, &'a RawValue>;

/// The name of a field. It is only copied if it is spelled in another way than it reads.
#[derive(PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Name<'a>(#[serde(borrow)] pub(super) Cow<'a, str>);

impl Borrow<str> for Name<'_> {
    fn borrow(&self) -> &str {
        &self.0
    }
}

/// The complete lines of a log that are JSON objects written by `device`, as they are and parsed.
pub(super) fn lines_of<'a>(
    log: &'a [u8],
    device: &'a str,
) -> impl Iterator<Item = (&'a [u8], Fields<'a>)> {
    let is_own = move |fields: &Fields| {
        let written = fields.get("device").map(|value| value.get());
        written
            .and_then(|text| serde_json::from_str::<String>(text).ok())
            .as_deref()
            == Some(device)
    };
    log.split_inclusive(|&b| b == b'\n')
        .filter(|line| line.ends_with(b"\n"))
        .filter_map(|line| Some((line, serde_json::from_slice::<Fields>(line).ok()?)))
        .filter(move |(_, fields)| is_own(fields))
}

/// What may leave this device: its own events, all under its current name. Older lines may hold the
/// host name. All other fields keep their values to the letter, also those this version does not know.
pub(super) fn outgoing_copy(log: &[u8], device: &str, name: &str) -> io::Result<Vec<u8>> {
    let name = to_raw_value(name)?;
    let mut copy = Vec::new();
    for (_, mut fields) in lines_of(log, device) {
        fields.insert(Name("device_label".into()), &name);
        serde_json::to_writer(&mut copy, &fields)?;
        copy.push(b'\n');
    }
    Ok(copy)
}

/// What is taken in: only events of the device the log belongs to.
pub(super) fn incoming_copy(log: &[u8], device: &str) -> Vec<u8> {
    lines_of(log, device)
        .flat_map(|(line, _)| line)
        .copied()
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::tests::{OTHER, event, line};
    use super::*;

    #[test]
    fn the_outgoing_copy_holds_own_complete_lines_under_the_current_name() {
        let newer = json!({"v": 9, "device": OTHER, "later": {"b": [1], "a": null}}).to_string();
        let text = format!(
            "{}garbage\n[\"{OTHER}\"]\n\n{}{newer}\n{}",
            line(OTHER, "1"),
            line("someone-else", "2"),
            line(OTHER, "3").trim_end()
        );
        let copy = outgoing_copy(text.as_bytes(), OTHER, "Büro \"1\"").unwrap();
        let copy = String::from_utf8(copy).unwrap();
        assert!(copy.ends_with('\n') && !copy.contains("old-host"), "{copy}");
        let lines: Vec<Value> = copy
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let expected = [
            json!({"v": 1, "id": "1", "device": OTHER, "device_label": "Büro \"1\""}),
            json!({"v": 9, "device": OTHER, "device_label": "Büro \"1\"", "later": {"b": [1], "a": null}}),
        ];
        assert_eq!(lines, expected);
    }

    #[test]
    fn values_this_version_does_not_know_leave_to_the_letter() {
        let text = [
            r#"{"z":18446744073709551617,"device_label":"host.a","y":0.10000000000000000000000001,"#,
            r#""device":"DEVICE","x":{"b": [1.0, 1E400],"a":"\u00e9\/"},"w":1,"w":2,"#,
            r#""device_label":"host.b"}"#,
            "\n",
        ];
        let expected = [
            r#"{"device":"DEVICE","device_label":"desk","w":2,"x":{"b": [1.0, 1E400],"a":"\u00e9\/"},"#,
            r#""y":0.10000000000000000000000001,"z":18446744073709551617}"#,
            "\n",
        ];
        let [text, expected] =
            [text.concat(), expected.concat()].map(|text| text.replace("DEVICE", OTHER));
        let copy = outgoing_copy(text.as_bytes(), OTHER, "desk").unwrap();
        assert_eq!(String::from_utf8(copy).unwrap(), expected);
        assert_eq!(incoming_copy(text.as_bytes(), OTHER), text.as_bytes());
    }

    #[test]
    fn what_is_compared_tells_all_fields_apart_and_stays_small() {
        // As pairs, which is what the text has to be as good as.
        let pairs = |fields: &Fields| -> Vec<(String, super::Value)> {
            let fields = fields.iter().filter(|(name, _)| name.0 != "device_label");
            fields
                .map(|(Name(name), raw)| (name.to_string(), value(raw)))
                .collect()
        };
        let mut lines = vec![String::new()];
        for name in ["a", "a1", "", r"\u0061", "1 1 ta", "device_label"] {
            for value in [
                "1",
                "11",
                "\"1\"",
                "\"\"",
                r#""\u0031""#,
                r#""\ud800""#,
                "\"1 1 ta\"",
                "[1]",
                "null",
            ] {
                lines.push(format!("\"{name}\":{value}"));
            }
        }
        lines.extend([
            r#""a":"1","b":"2""#.into(),
            r#""b":"2","a":"1""#.into(),
            r#""a":"11 1 tb2""#.into(),
            r#""a":"1","a":"2""#.into(),
            r#""a":"2""#.into(),
        ]);
        let lines = lines.iter().map(|line| format!("{{{line}}}"));
        let lines: Vec<String> = lines.collect();
        let parsed: Vec<Fields> = lines
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let mut same = 0;
        for (one, first) in parsed.iter().zip(&lines) {
            for (other, second) in parsed.iter().zip(&lines) {
                let is_same = pairs(one) == pairs(other);
                same += usize::from(is_same);
                assert_eq!(content(one) == content(other), is_same, "{first} {second}");
            }
        }
        // Some are the same as another one, and most are not.
        assert!(
            same > lines.len() && same < lines.len() * lines.len() / 2,
            "{same}"
        );
        let fields: String = (0..10_000).map(|n| format!(",\"{n}\":0")).collect();
        let line = event("1").replace("}\n", &(fields + "}"));
        let fields: Fields = serde_json::from_str(&line).unwrap();
        let content = content(&fields);
        assert!(
            content.capacity() < 2 * line.len(),
            "{}",
            content.capacity()
        );
        assert!(
            fields
                .keys()
                .all(|Name(name)| matches!(name, Cow::Borrowed(_)))
        );
    }

    #[test]
    fn the_name_of_a_device_is_the_one_in_its_last_event() {
        let [one, two] = ["1", "2"].map(|id| line(OTHER, id));
        let log = one + &two.replace("old-host.local", "desk");
        assert_eq!(last_name(log.as_bytes(), OTHER), "desk");
        assert_eq!(last_name(b"nonsense\n", OTHER), "");
    }
}
