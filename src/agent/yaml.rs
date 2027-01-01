//! Changes the hooks in a YAML file and nothing else in it. The rest stays as it was written, with its comments,
//! because only the lines of `hooks` are replaced. What does not fit that is refused, never guessed.

use std::fmt::Write;
use std::ops::Range;

use serde_json::{Map, Value};
use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::scanner::TScalarStyle;
use yaml_rust2::{Yaml, YamlLoader, yaml::Hash};

const HOOKS: &str = "hooks";

/// The hooks of a file, as an object with nothing but them. It is empty if there are none.
pub fn parse(text: &str) -> Result<Map<String, Value>, String> {
    let hooks = match root(text)?.get(&Yaml::String(HOOKS.into())) {
        // An empty one says as much as none.
        None | Some(Yaml::Null) => return Ok(Map::new()),
        Some(hooks) => to_json(hooks)?,
    };
    if section(text).is_some_and(|lines| !is_read_alike(&text[lines])) {
        return Err("its `hooks` have a value that Buddy does not understand".into());
    }
    Ok(Map::from_iter([(HOOKS.into(), hooks)]))
}

/// The text with these hooks in the place of its own.
pub fn replace(text: &str, settings: &Map<String, Value>) -> Result<String, String> {
    let hooks = settings.get(HOOKS);
    let new = hooks.map(|hooks| {
        let mut new = String::new();
        write_field(&mut new, 0, HOOKS, hooks);
        new
    });
    let new = new.unwrap_or_default();
    let replaced = match section(text) {
        Some(lines) => [&text[..lines.start], &new, &text[lines.end..]].concat(),
        None if new.is_empty() || text.is_empty() || text.ends_with('\n') => [text, &new].concat(),
        None => [text, "\n", &new].concat(),
    };
    // Looking for the lines is simple, and YAML is not. So both texts are read again and compared.
    let cannot = || "Buddy cannot change its `hooks` without changing more".to_string();
    let (mut before, mut after) = (root(text)?, root(&replaced).map_err(|_| cannot())?);
    let key = Yaml::String(HOOKS.into());
    before.remove(&key);
    let written = after.remove(&key).map(|hooks| to_json(&hooks)).transpose();
    if before != after || written.map_err(|_| cannot())?.as_ref() != hooks {
        return Err(cannot());
    }
    Ok(replaced)
}

/// The one document of the file, which has to be a mapping.
fn root(text: &str) -> Result<Hash, String> {
    let mut documents =
        YamlLoader::load_from_str(text).map_err(|e| format!("it is not valid YAML ({e})"))?;
    match (documents.pop(), documents.is_empty()) {
        // Nothing but comments.
        (None | Some(Yaml::Null), true) => Ok(Hash::new()),
        (Some(Yaml::Hash(root)), true) => Ok(root),
        _ => Err("it does not hold one YAML mapping".into()),
    }
}

fn to_json(yaml: &Yaml) -> Result<Value, String> {
    Ok(match yaml {
        Yaml::Null => Value::Null,
        Yaml::Boolean(value) => (*value).into(),
        Yaml::Integer(value) => (*value).into(),
        Yaml::String(value) => value.as_str().into(),
        Yaml::Array(items) => items.iter().map(to_json).collect::<Result<_, _>>()?,
        Yaml::Hash(fields) => {
            let field = |(key, value): (&Yaml, &Yaml)| match key {
                // This one would merge another mapping into this.
                Yaml::String(key) if key != "<<" => Ok((key.clone(), to_json(value)?)),
                _ => Err("its `hooks` have a key that Buddy does not understand".to_string()),
            };
            Value::Object(fields.iter().map(field).collect::<Result<_, _>>()?)
        }
        Yaml::Real(_) | Yaml::Alias(_) | Yaml::BadValue => {
            return Err("its `hooks` have a value that Buddy does not understand".into());
        }
    })
}

/// Whether everybody takes the values in this text for the same. Hermes reads YAML 1.1, where `yes` says what `true`
/// does, and `010` is an eight. The parser here reads 1.2, so Buddy would write something else for them.
fn is_read_alike(text: &str) -> bool {
    let mut parser = Parser::new_from_str(text);
    loop {
        match parser.next_token() {
            Ok((Event::Scalar(value, TScalarStyle::Plain, ..), _)) if is_ambiguous(&value) => {
                return false;
            }
            Ok((Event::StreamEnd, _)) => return true,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
}

/// Whether this text, without quotes, could be a number, a time or a truth value in one version of YAML and not in the
/// other. It may be more than is so, because whoever is refused loses nothing.
fn is_ambiguous(value: &str) -> bool {
    let is_word = ["yes", "no", "on", "off", "null"].contains(&&*value.to_ascii_lowercase())
        // This one both know. `Null` is a text for the parser here.
        && value != "null";
    let digits = value.strip_prefix('-').unwrap_or(value);
    let is_integer = digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0') && !digits.is_empty());
    let like_a_number = |c: char| c.is_ascii_hexdigit() || "+-.:_oxTZtz ".contains(c);
    let is_number = value.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c))
        && value.chars().all(like_a_number);
    is_word || is_number && !is_integer
}

/// The lines of `hooks`, up to the next line that belongs to something else. Comments and empty lines before that
/// belong to what follows.
fn section(text: &str) -> Option<Range<usize>> {
    let mut lines = text.split_inclusive('\n').scan(0, |at, line| {
        let start = *at;
        *at += line.len();
        Some((start, line))
    });
    let is_hooks = |line: &str| {
        line.strip_prefix(HOOKS)
            .is_some_and(|rest| rest.trim_start_matches(' ').starts_with(':'))
    };
    let (start, first) = lines.find(|(_, line)| is_hooks(line))?;
    let mut end = start + first.len();
    for (at, line) in lines {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with(' ') {
            break;
        }
        end = at + line.len();
    }
    Some(start..end)
}

/// Writes `key: value` and a line break, or more lines, each with that many spaces before it and the first without.
fn write_field(out: &mut String, indent: usize, key: &str, value: &Value) {
    let _ = write!(out, "{}:", scalar(key));
    match value {
        Value::Object(fields) if !fields.is_empty() => {
            out.push('\n');
            for (key, value) in fields {
                let _ = write!(out, "{:1$}", "", indent + 2);
                write_field(out, indent + 2, key, value);
            }
        }
        Value::Array(items) if !items.is_empty() => {
            out.push('\n');
            for item in items {
                let _ = write!(out, "{:1$}- ", "", indent + 2);
                let Some(fields) = item.as_object().filter(|fields| !fields.is_empty()) else {
                    // JSON on one line is YAML too.
                    let _ = writeln!(out, "{item}");
                    continue;
                };
                for (i, (key, value)) in fields.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(out, "{:1$}", "", indent + 4);
                    }
                    write_field(out, indent + 4, key, value);
                }
            }
        }
        Value::String(text) => {
            let _ = writeln!(out, " {}", scalar(text));
        }
        _ => {
            let _ = writeln!(out, " {value}");
        }
    }
}

/// A text as YAML, without quotes if nobody can take it for anything else.
fn scalar(text: &str) -> String {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "/._- ".contains(c);
    let is_word = text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')
        && text.len() > 5
        && !text.ends_with(' ')
        && text.chars().all(is_plain);
    // Words such as `yes`, `null` and `false` are something else to some readers. All of them are short.
    if is_word || text == HOOKS {
        text.into()
    } else {
        Value::from(text).to_string()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn object(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn only_the_lines_of_the_hooks_change() {
        let own = object(
            json!({"hooks": {"pre_llm_call": [{"command": "/bin/buddy hook hermes", "timeout": 5}]}}),
        );
        let written =
            "hooks:\n  pre_llm_call:\n    - command: /bin/buddy hook hermes\n      timeout: 5\n";
        for (before, after) in [
            ("", written.to_string()),
            ("# Mine\n", format!("# Mine\n{written}")),
            (
                "model:  {a: 1} # Mine",
                format!("model:  {{a: 1}} # Mine\n{written}"),
            ),
            ("hooks: {}\n", written.into()),
            ("a: 1\nhooks:\nb: 2\n", format!("a: 1\n{written}b: 2\n")),
            (
                "a: 'x' # one\nhooks:\n  post_llm_call:\n  - command: say done\n\n# About b\nb: |\n  hooks:\n",
                format!("a: 'x' # one\n{written}\n# About b\nb: |\n  hooks:\n"),
            ),
        ] {
            assert_eq!(replace(before, &own).unwrap(), after, "{before}");
            assert_eq!(parse(&after).unwrap(), own, "{after}");
        }
        let none = Map::new();
        assert_eq!(
            replace(&format!("a: 1\n{written}\n# b\nb: 2\n"), &none).unwrap(),
            "a: 1\n\n# b\nb: 2\n"
        );
        assert_eq!(replace(written, &none).unwrap(), "");
    }

    #[test]
    fn whatever_the_hooks_hold_comes_back() {
        let hooks = json!({"hooks": {
            "pre_tool_call": [
                {"matcher": "a|b", "command": "say \"it's\"\n: #é", "timeout": 5},
                {"command": "yes", "more": {"deep": [1, [true, null], {}], "none": {}}},
            ],
            "": [],
            "output_spill": {"enabled": false, "max": -1, "no": "no", "text": ["1", "~", "- a", " a ", "0x1f"]},
        }});
        let hooks = object(hooks);
        let text = replace("a: 1\n", &hooks).unwrap();
        assert_eq!(parse(&text).unwrap(), hooks, "{text}");
        assert_eq!(replace(&text, &hooks).unwrap(), text);
    }

    #[test]
    fn what_buddy_cannot_change_alone_is_refused() {
        let own = object(json!({"hooks": {"on_session_end": []}}));
        for text in [
            // No mapping, more than one, or none that ends where the text does.
            "- a\n",
            "a: 1\n---\nb: 2\n",
            "{a: 1}\n",
            "a: 1\n...\n",
            // The key is not at the start of a line, or is written in another way.
            "\"hooks\":\n  a: []\n",
            "? hooks\n: a: []\n",
            // Something else needs them.
            "hooks: &all\n  a: []\nb: *all\n",
            "a: [\n",
            "a: 1\na: 2\n",
        ] {
            assert!(replace(text, &own).is_err(), "{text}");
        }
        for text in [
            "hooks: {a: 1.5}\n",
            "hooks: {1: []}\n",
            "b: &b {}\nhooks:\n  <<: *b\n",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    /// What another version of YAML reads in another way would come back as something else.
    #[test]
    fn a_value_that_hermes_may_read_in_another_way_is_refused() {
        for value in [
            "yes",
            "No",
            "ON",
            "off",
            "Null",
            "010",
            "0o10",
            "0x1F",
            "+5",
            "1_000",
            "1:30",
            "2026-12-31",
            "2026-12-31T10:00:00Z",
            "-.5",
        ] {
            for text in [
                format!("hooks:\n  a: {value}\n"),
                format!("hooks: {{a: [{value}]}}\n"),
            ] {
                assert!(parse(&text).is_err(), "{text}");
            }
            for text in [
                format!("hooks:\n  a: '{value}'\n"),
                format!("b: {value}\nhooks:\n  a: 1\n"),
            ] {
                assert!(parse(&text).is_ok(), "{text}");
            }
        }
        for value in ["0", "-5", "60", "true", "null", "~", "5s", "note", "yes b"] {
            let text = format!("hooks: {{a: {value}}}\n");
            assert!(parse(&text).is_ok(), "{text}");
        }
    }
}
