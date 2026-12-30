//! The text of a settings file, as the object whose hooks `entries` changes, and back again.

use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::{Map, Value};

use crate::json::{self, Numbers};
use crate::yaml;

/// The language of a settings file.
#[derive(Clone, Copy)]
pub enum Format {
    Json,
    /// Of such a file, Buddy only takes the hooks, and changes only them.
    Yaml,
}

/// The file as it was.
pub struct Document<'a> {
    format: Format,
    /// `None` if there is no file.
    text: Option<&'a str>,
    numbers: Numbers,
}

impl<'a> Document<'a> {
    /// Also gives what it says. An error tells why Buddy leaves the file alone.
    pub fn parse(
        format: Format,
        text: Option<&'a str>,
    ) -> Result<(Self, Map<String, Value>), String> {
        let (settings, numbers) = match (format, text) {
            (_, None) => (Map::new(), Numbers::default()),
            (Format::Yaml, Some(text)) => (yaml::parse(text)?, Numbers::default()),
            (Format::Json, Some(text)) => match json::parse(text) {
                Ok((Value::Object(settings), numbers)) => (settings, numbers),
                Ok(_) => return Err("it does not hold a JSON object".into()),
                // Valid JSON, but a repeated key would get lost.
                Err(e) if e.is_data() => return Err(e.to_string()),
                Err(e) => return Err(format!("it is not valid JSON ({e})")),
            },
        };
        let document = Self {
            format,
            text,
            numbers,
        };
        Ok((document, settings))
    }

    /// The text that says this instead.
    pub fn with(&self, settings: &Map<String, Value>) -> Result<String, String> {
        match self.format {
            Format::Json => self.json(settings).map_err(|e| e.to_string()),
            Format::Yaml => yaml::replace(self.text.unwrap_or_default(), settings),
        }
    }

    /// What else changes in the text once Buddy writes these settings, which are those of the text.
    pub fn loses(&self, settings: &Map<String, Value>) -> Option<&'static str> {
        let is_same = self.text.is_none() || self.with(settings).ok().as_deref() == self.text;
        match self.format {
            _ if is_same => None,
            Format::Json => Some("Line breaks and spaces in the file will change."),
            Format::Yaml => {
                Some("Within `hooks`, line breaks and spaces will change, and comments will go.")
            }
        }
    }

    /// With the numbers, the indentation and the last line break of the text.
    fn json(&self, settings: &Map<String, Value>) -> serde_json::Result<String> {
        let like = self.text.unwrap_or("\n");
        let indent = like.lines().find_map(|line| {
            let (indent, rest) = line.split_at(line.len() - line.trim_start().len());
            (!indent.is_empty() && !rest.is_empty()).then_some(indent)
        });
        let formatter = PrettyFormatter::with_indent(indent.unwrap_or("  ").as_bytes());
        let mut text = Vec::new();
        settings.serialize(&mut Serializer::with_formatter(&mut text, formatter))?;
        let text = String::from_utf8(text).map_err(serde::ser::Error::custom)?;
        let mut text = self.numbers.restore(&text);
        if like.ends_with('\n') {
            text.push('\n');
        }
        Ok(text)
    }
}
