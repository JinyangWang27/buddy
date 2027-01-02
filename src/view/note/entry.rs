//! What a note looks like in the Markdown file. `docs/notes.md` describes it.

use crate::view::clock::Moment;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// What every heading starts with. Files.md begins a day with each such line.
const HEADING: &str = "#### ";

/// The text of a note as it is written: without the space around it, with plain line breaks, and with a `?` for each
/// other control character but a tab, so that a terminal can show it.
pub fn plain(text: &str) -> String {
    text.trim()
        .replace("\r\n", "\n")
        .replace(|c: char| c.is_control() && c != '\n' && c != '\t', "?")
}

/// What to add to a file that ends with `end`, for a text from `plain`. `origin` is the last line, which names the session
/// or the folder that it was taken for. All of it is one item of a list, so no line of the text begins another entry.
pub fn entry(text: &str, origin: Option<&str>, now: Moment, end: &[u8]) -> String {
    let mut entry = String::new();
    if !end.is_empty() && !end.ends_with(b"\n") {
        entry.push('\n');
    }
    let heading = heading(now);
    if last_heading(end) != Some(&heading) {
        entry.push_str(&heading);
        entry.push('\n');
    }
    let minutes = now.time.minutes();
    entry.push_str(&format!("- [ ] `{:02}:{:02}` ", minutes / 60, minutes % 60));
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 && !line.is_empty() {
            entry.push_str("  ");
        }
        entry.push_str(line);
        entry.push('\n');
    }
    if let Some(origin) = origin {
        entry.push_str(&format!("  {origin}\n"));
    }
    entry
}

fn heading(now: Moment) -> String {
    let (month, weekday) = (MONTHS[now.month], WEEKDAYS[now.weekday]);
    format!("{HEADING}{} {month}, {weekday}", now.day)
}

/// The last heading with a day. Another one that the user wrote is none.
fn last_heading(end: &[u8]) -> Option<&str> {
    end.rsplit(|&b| b == b'\n')
        .filter_map(|line| Some(str::from_utf8(line).ok()?.trim_end()))
        .find(|line| is_day(line))
}

fn is_day(line: &str) -> bool {
    let parts = line
        .strip_prefix(HEADING)
        .and_then(|day| day.split_once(", "))
        .and_then(|(date, weekday)| Some((date.split_once(' ')?, weekday)));
    parts.is_some_and(|((day, month), weekday)| {
        day.parse::<u8>().is_ok() && MONTHS.contains(&month) && WEEKDAYS.contains(&weekday)
    })
}

#[cfg(test)]
mod tests {
    use crate::view::clock::TimeOfDay;

    use super::*;

    const TODAY: &str = "#### 31 December, Thursday\n";

    fn at(day: u8, month: usize, weekday: usize, time: &str) -> Moment {
        Moment {
            day,
            month,
            weekday,
            time: TimeOfDay::parse(time).unwrap(),
        }
    }

    fn new_year_eve() -> Moment {
        at(31, 11, 3, "14:05")
    }

    /// The entry of a text as it was given, at the end of a file that has the heading of the day.
    fn below(text: &str) -> String {
        entry(&plain(text), None, new_year_eve(), TODAY.as_bytes())
    }

    #[test]
    fn a_text_is_one_item_whatever_is_in_it() {
        for (text, expected) in [
            ("check it", "- [ ] `14:05` check it\n"),
            (" \n\t check it \r\n\n", "- [ ] `14:05` check it\n"),
            ("a\r\nb\nc", "- [ ] `14:05` a\n  b\n  c\n"),
            (
                "It has two meanings:\n\n- in the hook\n  - deeper",
                "- [ ] `14:05` It has two meanings:\n\n  - in the hook\n    - deeper\n",
            ),
            (
                "a\n#### 1 May, Friday\n- [ ] b\n- [x] c",
                "- [ ] `14:05` a\n  #### 1 May, Friday\n  - [ ] b\n  - [x] c\n",
            ),
            ("#### x", "- [ ] `14:05` #### x\n"),
            ("- [ ] x", "- [ ] `14:05` - [ ] x\n"),
            ("-x is broken", "- [ ] `14:05` -x is broken\n"),
            ("a\u{1b}[2J\0b\rc\td\u{85}", "- [ ] `14:05` a?[2J?b?c\td\n"),
            (
                "**bold** `code` 日本",
                "- [ ] `14:05` **bold** `code` 日本\n",
            ),
        ] {
            assert_eq!(below(text), expected, "{text:?}");
        }
    }

    #[test]
    fn what_it_is_for_is_the_last_line() {
        let said = entry(
            "a\nb",
            Some("from web · login"),
            new_year_eve(),
            TODAY.as_bytes(),
        );
        assert_eq!(said, "- [ ] `14:05` a\n  b\n  from web · login\n");
    }

    #[test]
    fn the_day_is_told_once() {
        let item = "- [ ] `14:05` a\n";
        let with = format!("{TODAY}{item}");
        for (end, expected) in [
            ("", with.clone()),
            ("text\n", with.clone()),
            // A line break is missing, with and without the heading.
            ("text", format!("\n{with}")),
            ("#### 31 December, Thursday", format!("\n{item}")),
            ("#### 31 December, Thursday\n- [ ] b", format!("\n{item}")),
            (TODAY, item.into()),
            ("#### 31 December, Thursday\r\n- [ ] b\r\n", item.into()),
            // Another day came later, or none that is one.
            (
                "#### 31 December, Thursday\n#### 30 December, Wednesday\n",
                with.clone(),
            ),
            ("#### 31 December, Thursday\n#### Ideas\n", item.into()),
            (
                "#### 31 December, Thursday\n#### 3 Ideas, etc\n",
                item.into(),
            ),
            // What only looks like it belongs to a text.
            ("  #### 31 December, Thursday\n", with.clone()),
            ("### 31 December, Thursday\n", with.clone()),
            ("#### 30 December, Wednesday\n", with.clone()),
        ] {
            assert_eq!(
                entry("a", None, new_year_eve(), end.as_bytes()),
                expected,
                "{end:?}"
            );
        }
        // What is no text at all is no heading either.
        let end = [b"\xff\xfe\n", TODAY.as_bytes(), b"\xff\n"].concat();
        assert_eq!(entry("a", None, new_year_eve(), &end), item);
    }

    #[test]
    fn a_day_and_a_time_are_written_in_english_with_24_hours() {
        for (now, expected) in [
            (
                at(1, 0, 4, "0:07"),
                "#### 1 January, Friday\n- [ ] `00:07` a\n",
            ),
            (
                at(28, 1, 6, "23:59"),
                "#### 28 February, Sunday\n- [ ] `23:59` a\n",
            ),
        ] {
            assert_eq!(entry("a", None, now, b""), expected);
            // Its own heading is known again.
            let twice = entry("a", None, now, expected.as_bytes());
            assert!(
                expected.ends_with(&twice) && !twice.starts_with('#'),
                "{twice}"
            );
        }
    }
}
