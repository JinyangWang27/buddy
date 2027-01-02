//! Reads the fields that an event can have from a line of a log, and holds nothing of the others.
//!
//! Lines arrive from other devices, and whoever writes one chooses what is in it. `serde` alone would first build a
//! tree of all fields that an event does not name, because it reads an event as a flattened enum. That can take
//! more than thirty times the memory of the line.

use std::borrow::Cow;
use std::fmt;

use serde::de::value::{BorrowedStrDeserializer, MapDeserializer};
use serde::de::{
    Deserialize, DeserializeOwned, DeserializeSeed, Deserializer, IntoDeserializer, MapAccess,
    SeqAccess, Visitor,
};
use serde::forward_to_deserialize_any;

use super::tokens::MOST_NAMED;

/// Every field that all events have, as it is written.
const COMMON: [&str; 8] = [
    "v",
    "id",
    "device",
    "device_label",
    "at",
    "host",
    "session",
    "project",
];
/// The kind, and the fields that only some kinds have. `serde` collects these before it knows the kind.
const OF_KIND: [&str; 10] = [
    "kind", "bottle", "buddy", "name", "species", "form", "day", "by", "models", "sessions",
];
/// Those of them that hold an object with a short list of numbers under each name. The others hold a text.
const LISTS: [&str; 2] = ["models", "sessions"];
/// Most numbers that are held of such a list. One more than any has, so that too many are still too many.
const MOST_NUMBERS: usize = 5;

/// Reads one line. `T` sees only the fields above. The others must still be good JSON.
pub(super) fn read<T: DeserializeOwned>(line: &[u8]) -> serde_json::Result<T> {
    let mut source = serde_json::Deserializer::from_slice(line);
    let event = T::deserialize(Line(&mut source))?;
    source.end()?;
    Ok(event)
}

struct Line<D>(D);

impl<'de, D: Deserializer<'de>> Deserializer<'de> for Line<D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, D::Error> {
        self.0.deserialize_map(Sieve(visitor))
    }

    forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf option unit
        unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
}

struct Sieve<V>(V);

impl<'de, V: Visitor<'de>> Visitor<'de> for Sieve<V> {
    type Value = V::Value;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.0.expecting(f)
    }

    fn visit_map<A: MapAccess<'de>>(self, fields: A) -> Result<V::Value, A::Error> {
        self.0.visit_map(Fields {
            all: fields,
            of_kind: [0; OF_KIND.len()],
            comes: None,
        })
    }
}

/// The fields that an event can have, among all that are there.
struct Fields<A> {
    all: A,
    /// How often each field in `OF_KIND` was there.
    of_kind: [u8; OF_KIND.len()],
    /// What to hold of the value that comes next, if it belongs to one of them.
    comes: Option<Hold>,
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for Fields<A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, A::Error> {
        while let Some(Name(name)) = self.all.next_key()? {
            let place = OF_KIND.iter().position(|of_kind| name == Some(of_kind));
            self.comes = place.map(|place| {
                if LISTS.contains(&OF_KIND[place]) {
                    Hold::Lists
                } else {
                    Hold::Text
                }
            });
            // Twice is already wrong where the field counts, and nothing is held of more.
            let is_wanted = place.is_none_or(|place| {
                self.of_kind[place] += 1;
                let is_wanted = self.of_kind[place] <= 2;
                self.of_kind[place] = self.of_kind[place].min(2);
                is_wanted
            });
            if let Some(name) = name.filter(|_| is_wanted) {
                return seed
                    .deserialize(BorrowedStrDeserializer::new(name))
                    .map(Some);
            }
            self.all.next_value::<Scan>()?;
        }
        Ok(None)
    }

    fn next_value_seed<S: DeserializeSeed<'de>>(&mut self, seed: S) -> Result<S::Value, A::Error> {
        if let Some(hold) = self.comes {
            return match self.all.next_value_seed(hold)? {
                Scan::Text(Cow::Borrowed(text)) => {
                    seed.deserialize(BorrowedStrDeserializer::new(text))
                }
                Scan::Text(Cow::Owned(text)) => seed.deserialize(text.into_deserializer()),
                Scan::Number(number) => seed.deserialize(number.into_deserializer()),
                Scan::Lists(lists) => seed.deserialize(MapDeserializer::new(lists.into_iter())),
                Scan::List(_) | Scan::Other => seed.deserialize(().into_deserializer()),
            };
        }
        // Right away in its type, so nothing but a text or a number gets through.
        self.all.next_value_seed(seed)
    }
}

/// The name of a field, if an event can have it.
struct Name(Option<&'static str>);

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Text;

        impl Visitor<'_> for Text {
            type Value = Name;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("the name of a field")
            }

            fn visit_str<E>(self, text: &str) -> Result<Name, E> {
                Ok(Name(
                    COMMON.into_iter().chain(OF_KIND).find(|name| *name == text),
                ))
            }
        }

        deserializer.deserialize_str(Text)
    }
}

/// What a value is, without what a list or an object holds, unless `Hold` asks for it. A text is only copied if it is
/// spelled in another way than it reads.
///
/// `IgnoredAny` would be faster for the fields that no event has, but does not mind texts that are no UTF-8, numbers
/// that are too large and any depth. Older versions do, and all have to agree on what counts.
enum Scan<'de> {
    Text(Cow<'de, str>),
    /// The place of a kind in the list counts as its name, as in every version so far.
    Number(u64),
    List(Vec<u64>),
    Lists(Vec<(String, Vec<u64>)>),
    Other,
}

impl<'de> Deserialize<'de> for Scan<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Hold::Text.deserialize(deserializer)
    }
}

/// How much to hold of a value. Whatever is more than that, or of another shape, is `Scan::Other`.
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    /// A text or a number.
    Text,
    /// Also a list of at most `MOST_NUMBERS` numbers.
    List,
    /// Also an object with at most `MOST_NAMED` such lists.
    Lists,
}

impl<'de> DeserializeSeed<'de> for Hold {
    type Value = Scan<'de>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Scan<'de>, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Hold {
    type Value = Scan<'de>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("any value")
    }

    fn visit_borrowed_str<E>(self, text: &'de str) -> Result<Scan<'de>, E> {
        Ok(Scan::Text(text.into()))
    }

    fn visit_str<E>(self, text: &str) -> Result<Scan<'de>, E> {
        Ok(Scan::Text(text.to_owned().into()))
    }

    fn visit_u64<E>(self, number: u64) -> Result<Scan<'de>, E> {
        Ok(Scan::Number(number))
    }

    fn visit_i64<E>(self, _: i64) -> Result<Scan<'de>, E> {
        Ok(Scan::Other)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Scan<'de>, E> {
        Ok(Scan::Other)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Scan<'de>, E> {
        Ok(Scan::Other)
    }

    fn visit_unit<E>(self) -> Result<Scan<'de>, E> {
        Ok(Scan::Other)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Scan<'de>, A::Error> {
        let mut held = (self == Self::List).then(Vec::new);
        // To the end in any case, because all of it must be good JSON.
        while let Some(item) = items.next_element::<Scan>()? {
            match (&mut held, item) {
                (Some(list), Scan::Number(number)) if list.len() < MOST_NUMBERS => {
                    list.push(number);
                }
                (held, _) => *held = None,
            }
        }
        Ok(held.map_or(Scan::Other, Scan::List))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Scan<'de>, A::Error> {
        let mut held = (self == Self::Lists).then(Vec::new);
        while let Some(name) = fields.next_key::<Scan>()? {
            let hold = if held.is_some() {
                Self::List
            } else {
                Self::Text
            };
            match (&mut held, name, fields.next_value_seed(hold)?) {
                (Some(lists), Scan::Text(name), Scan::List(list)) if lists.len() < MOST_NAMED => {
                    lists.push((name.into_owned(), list));
                }
                (held, ..) => *held = None,
            }
        }
        Ok(held.map_or(Scan::Other, Scan::Lists))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde::de::IgnoredAny;

    use super::*;
    use crate::events::{Event, Kind, SCHEMA};

    fn events() -> Vec<String> {
        let kinds = [
            Kind::Working,
            Kind::NeedsYou,
            Kind::Finished,
            Kind::Ended,
            Kind::Opened { bottle: "1".into() },
            Kind::Hatched {
                buddy: "b".into(),
                name: "Momo".into(),
                species: "ember".into(),
            },
            Kind::Renamed {
                buddy: "b".into(),
                name: "Kiki".into(),
            },
            Kind::Transformed {
                buddy: "b".into(),
                species: "dragon".into(),
            },
            Kind::Evolved {
                buddy: "b".into(),
                form: "ascended-2".into(),
            },
            Kind::Used {
                day: "2026-12-31".into(),
                by: "ccusage 20.1.8".into(),
                models: [("opus".into(), [1, 2, 3, 4])].into(),
                sessions: [("9f2c".into(), [11, 86_400].into())].into(),
            },
        ];
        let event = |kind| Event {
            schema: SCHEMA,
            id: "1".into(),
            device: "a".into(),
            device_label: "desk".into(),
            at: 7,
            host: "claude".into(),
            session: "s".into(),
            project: "web".into(),
            kind,
        };
        let line = |kind| serde_json::to_string(&event(kind)).unwrap();
        kinds.into_iter().map(line).collect()
    }

    #[test]
    fn it_knows_every_field_that_an_event_is_written_with() {
        for line in events() {
            let fields: BTreeMap<String, IgnoredAny> = serde_json::from_str(&line).unwrap();
            for name in COMMON {
                assert!(fields.contains_key(name), "{name}: {line}");
            }
            for name in fields.keys().map(String::as_str) {
                assert!(COMMON.contains(&name) || OF_KIND.contains(&name), "{name}");
            }
        }
    }

    /// What `serde` makes of a line by itself, with its tree, is what every version so far has counted.
    #[test]
    fn it_understands_exactly_the_lines_that_serde_does() {
        let check = |line: &[u8]| {
            let plain = serde_json::from_slice::<Event>(line).ok();
            let text = String::from_utf8_lossy(line);
            assert_eq!(read::<Event>(line).ok(), plain, "{text}");
            let is_object = serde_json::from_slice::<BTreeMap<String, IgnoredAny>>(line);
            let is_damaged = match is_object {
                Ok(_) => str::from_utf8(line).is_err(),
                Err(e) if e.is_eof() && line.starts_with(b"{") => {
                    str::from_utf8(line).is_err_and(|e| e.error_len().is_some())
                }
                Err(_) => true,
            };
            assert_eq!(
                Event::is_damaged(line),
                is_damaged && !line.is_empty(),
                "{text}"
            );
            plain.is_some()
        };
        let deep = |depth| "[".repeat(depth) + &"]".repeat(depth);
        let mut values: Vec<Vec<u8>> = [
            "null",
            "true",
            "0",
            "1",
            "4",
            "7",
            "-0",
            "-1",
            "1.0",
            "1e999",
            "18446744073709551615",
            "18446744073709551616",
            "4294967296",
            r#""""#,
            r#""working""#,
            r#""opened""#,
            r#""w\u006frking""#,
            r#""\ud800""#,
            "[]",
            "[0,[1]]",
            "{}",
            r#"{"a":1,"a":{}}"#,
            r#"{"working":null}"#,
            "[1e999]",
            r#"["\ud800"]"#,
            r#"{"a":[1,2]}"#,
            r#"{"a":[1,2],"a":[3,4]}"#,
            r#"{"a":[1,2,3,4],"\u0062":[0,0,0,0]}"#,
            r#"{"a":[1,2,3,4,5]}"#,
            r#"{"a":[1,2,3,4,5,6]}"#,
            r#"{"a":[1,-2]}"#,
            r#"{"a":[1,"2"]}"#,
            r#"{"a":[1,[2]]}"#,
            r#"{"a":[1,2],"b":3}"#,
            r#"{"a":1e999}"#,
            r#"{"a":"\ud800"}"#,
            r#"{"\ud800":0}"#,
            "[1,]",
            "x",
            "",
        ]
        .map(Into::into)
        .to_vec();
        values.push(b"\"\xff\"".to_vec());
        values.push(b"[\"\xff\"]".to_vec());
        values.extend([125, 126, 127, 128, 129].map(|depth| deep(depth).into_bytes()));
        let names = COMMON.into_iter().chain(OF_KIND);
        let names: Vec<&str> = names.chain(["x", "", r"\u0069d", r"\ud800"]).collect();
        let (mut understood, mut checked) = (0, 0);
        for line in events() {
            let mut count = |line: &[u8]| {
                checked += 1;
                understood += usize::from(check(line));
            };
            let open = line.strip_suffix('}').unwrap();
            for name in &names {
                for value in &values {
                    let field = [format!("\"{name}\":").as_bytes(), value].concat();
                    // One more at the end or in front, two more, and the same instead of the one that is there.
                    count(&[open.as_bytes(), b",", &field, b"}"].concat());
                    count(&[&b"{"[..], &field, b",", &line.as_bytes()[1..]].concat());
                    count(&[open.as_bytes(), b",", &field, b",", &field, b"}\n"].concat());
                    let was = format!("\"{name}\":");
                    if let Some((before, after)) = line.split_once(&was) {
                        let rest = after.find([',', '}']).unwrap();
                        let after = &after.as_bytes()[rest..];
                        count(&[before.as_bytes(), &field, after].concat());
                    }
                }
                // Without it.
                let without = line.replacen(&format!("\"{name}\":"), "\"x\":", 1);
                count(without.as_bytes());
            }
            for end in 0..line.len() {
                count(&line.as_bytes()[..end]);
            }
            for text in [
                format!("[{line}]"),
                format!("{line}{line}"),
                format!(" {line} "),
            ] {
                count(text.as_bytes());
            }
        }
        for text in [
            r#"[1,"1","a","desk",7,"claude","s","web","working"]"#,
            "[]",
            "{}",
            "1",
            "",
        ] {
            check(text.as_bytes());
        }
        assert!(
            understood > 1000 && checked > 2 * understood,
            "{understood} of {checked}"
        );
    }

    /// Holds all that it is given, as `serde` does before it knows the kind.
    struct Given(Vec<(String, serde_json::Value)>);

    impl<'de> Deserialize<'de> for Given {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct All;

            impl<'de> Visitor<'de> for All {
                type Value = Given;

                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("fields")
                }

                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Given, A::Error> {
                    let mut given = Vec::new();
                    while let Some(field) = map.next_entry()? {
                        given.push(field);
                    }
                    Ok(Given(given))
                }
            }

            deserializer.deserialize_map(All)
        }
    }

    #[test]
    fn nothing_that_is_large_for_no_reason_is_handed_on() {
        let list = format!("[{}0]", "0,".repeat(100_000));
        let mut line = r#"{"v":1,"id":"1""#.to_string();
        line += &format!(r#","x":{list},"name":{list},"bottle":{{"a":{list}}}"#);
        // More than any day has, each of a good shape.
        let many: Vec<_> = (0..=MOST_NAMED).map(|n| format!(r#""{n}":[1]"#)).collect();
        line += &format!(r#","models":{{{}}}"#, many.join(","));
        line += &format!(r#","sessions":{{{}}}"#, many[1..].join(","));
        line += &format!(r#","sessions":{{"a":{list}}}"#);
        for n in 0..10_000 {
            line += &format!(r#","{n}":{n},"kind":"working""#);
        }
        line += "}";
        let Given(given) = read(line.as_bytes()).unwrap();
        let lists = given
            .iter()
            .find(|(name, value)| name == "sessions" && !value.is_null());
        assert_eq!(lists.unwrap().1.as_object().unwrap().len(), MOST_NAMED);
        let given: Vec<_> = given
            .iter()
            .filter(|(_, value)| !value.is_object())
            .map(|(name, value)| (name.as_str(), value.to_string()))
            .collect();
        let wanted = [
            ("v", "1"),
            ("id", "\"1\""),
            ("name", "null"),
            ("bottle", "null"),
            ("models", "null"),
            ("sessions", "null"),
            ("kind", "\"working\""),
            ("kind", "\"working\""),
        ];
        assert_eq!(given, wanted.map(|(name, value)| (name, value.to_string())));
    }
}
