//! What the tests need of a settings file in YAML.

use serde_json::{Map, Value};
use yaml_rust2::{Yaml, YamlLoader};

/// The one mapping of a text, or an empty one.
pub fn read(text: &str) -> Value {
    match YamlLoader::load_from_str(text).unwrap().as_slice() {
        [] => Value::Object(Map::new()),
        [root] => value(root),
        _ => panic!("more than one document"),
    }
}

fn value(yaml: &Yaml) -> Value {
    match yaml {
        Yaml::Hash(fields) => fields
            .iter()
            .map(|(key, field)| (key.as_str().unwrap().to_string(), value(field)))
            .collect(),
        Yaml::Array(items) => items.iter().map(value).collect(),
        Yaml::Integer(number) => (*number).into(),
        Yaml::Boolean(is) => (*is).into(),
        Yaml::String(text) => text.as_str().into(),
        other => panic!("{other:?} is in no test"),
    }
}
