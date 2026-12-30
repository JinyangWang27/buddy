//! Parses JSON that will be written again. Nothing in it may get lost on the way.

use std::fmt;

use serde::de::{Deserialize, Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value};
use uuid::Uuid;

/// The numbers of a parsed text as they were written. `Value` keeps only what they are worth, and not even
/// that for long ones. The feature `arbitrary_precision` of `serde_json` would still turn `1e2` into `1e+2`.
#[derive(Default)]
pub struct Numbers {
    /// What the texts begin with that stand for the numbers in the value. New each time, so that no text of
    /// the user's begins like this.
    mark: String,
    written: Vec<String>,
}

/// Parses a text in which no object has a repeated key. In the value, a text stands in the place of each
/// number, until `Numbers::restore`.
pub fn parse(text: &str) -> serde_json::Result<(Value, Numbers)> {
    // The errors come from the text as it is, or they would name another place. The first look finds
    // whatever is no JSON, and does not mind how large a number is.
    serde_json::from_str::<IgnoredAny>(text)?;
    if let Err(e) = serde_json::from_str::<Unique>(text)
        && e.is_data()
    {
        return Err(e);
    }
    let mark = format!("number-{}-", Uuid::new_v4());
    let (marked, written) = set_aside(text, &mark);
    let Unique(value) = serde_json::from_str(&marked)?;
    Ok((value, Numbers { mark, written }))
}

/// Puts a text in the place of each number of valid JSON, and returns the numbers.
fn set_aside(text: &str, mark: &str) -> (String, Vec<String>) {
    let (mut marked, mut written) = (String::new(), Vec::new());
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c == '"' || c == '-' || c.is_ascii_digit()) {
        let (before, found) = rest.split_at(start);
        marked.push_str(before);
        let length = if found.starts_with('"') {
            string_length(found)
        } else {
            let is_number = |c: char| c.is_ascii_digit() || "+-.eE".contains(c);
            found.find(|c| !is_number(c)).unwrap_or(found.len())
        };
        let (token, after) = found.split_at(length);
        if token.starts_with('"') {
            marked.push_str(token);
        } else {
            marked.push_str(&format!("\"{mark}{}\"", written.len()));
            written.push(token.into());
        }
        rest = after;
    }
    marked.push_str(rest);
    (marked, written)
}

/// The length of the string at the start of valid JSON, with both quotes.
fn string_length(text: &str) -> usize {
    let mut is_escaped = false;
    let end = text.bytes().skip(1).position(|b| {
        let is_end = b == b'"' && !is_escaped;
        is_escaped = b == b'\\' && !is_escaped;
        is_end
    });
    end.map_or(text.len(), |end| end + 2)
}

impl Numbers {
    /// Puts the numbers back into the text of a value from `parse`, which may have been changed since.
    pub fn restore(&self, text: &str) -> String {
        if self.written.is_empty() {
            return text.into();
        }
        let mark = format!("\"{}", self.mark);
        let mut parts = text.split(&mark);
        let mut restored: String = parts.next().unwrap_or_default().into();
        for part in parts {
            // The place in the list, the closing quote and what follows.
            let number = part.split_once('"').and_then(|(place, rest)| {
                let written = self.written.get(place.parse::<usize>().ok()?)?;
                Some([written.as_str(), rest])
            });
            match number {
                Some(number) => restored.extend(number),
                // Nothing makes such a text.
                None => restored.extend([mark.as_str(), part]),
            }
        }
        restored
    }
}

/// Any JSON value without a repeated key. `Value` alone would silently keep only the last of them.
struct Unique(Value);

impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(UniqueVisitor).map(Self)
    }
}

struct UniqueVisitor;

impl<'de> Visitor<'de> for UniqueVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut list = Vec::new();
        while let Some(Unique(item)) = items.next_element()? {
            list.push(item);
        }
        Ok(list.into())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
        let mut object = Map::new();
        while let Some(key) = entries.next_key::<String>()? {
            if object.contains_key(&key) {
                return Err(A::Error::custom(format!(
                    "the key {key:?} appears twice in one object"
                )));
            }
            let Unique(value) = entries.next_value()?;
            object.insert(key, value);
        }
        Ok(object.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there_and_back(text: &str) -> String {
        let (value, numbers) = parse(text).unwrap();
        numbers.restore(&value.to_string())
    }

    #[test]
    fn numbers_come_back_as_they_were_written_and_texts_are_left_alone() {
        for text in [
            r#"[8.533e+68,5.445618932859895e-120,1e2,1E2,1.10,-0,-0.0,12345678901234567890123,1e400,0]"#,
            r#"{"a1":{"b":-1.50},"2":["3","\\",4,"5\" 6",7,"\\\"",8.0],"":true}"#,
            r#"{"number-0":"number-0","n":9}"#,
            "7.0",
            "{}",
        ] {
            assert_eq!(there_and_back(text), text);
        }
        assert_eq!(there_and_back("[ 1.0 ,\n\t-2e0]"), "[1.0,-2e0]");
    }

    #[test]
    fn numbers_stay_with_their_keys_when_others_go_or_come() {
        let (mut value, numbers) = parse(r#"{"a":1.0,"b":2.0,"c":3.0}"#).unwrap();
        let object = value.as_object_mut().unwrap();
        object.shift_remove("a");
        object.insert("d".into(), 5.into());
        let text = numbers.restore(&value.to_string());
        assert_eq!(text, r#"{"b":2.0,"c":3.0,"d":5}"#);
    }

    #[test]
    fn errors_name_the_place_in_the_text_as_it_is() {
        let error = |text| parse(text).map(|_| ()).unwrap_err();
        for text in [
            "[100000, 01]",
            "[100000, 1.]",
            "[100000, -]",
            "[1, 2",
            "[1e]",
        ] {
            assert!(!error(text).is_data(), "{text}");
        }
        assert_eq!(error("[100000, 01]").column(), 11);
        let repeated = r#"{"a": 100000, "a": 2}"#;
        assert!(error(repeated).is_data());
        assert_eq!(
            error(repeated).column(),
            repeated.find(r#"": 2"#).unwrap() + 1
        );
        assert!(error(r#"{"a": 1e400, "a": 2}"#).is_data());
    }
}
