//! The errors that rustc and the linker write, for targets and doctests that do not compile.

use std::collections::BTreeSet;

use super::super::{CAUSES, CompileError, Cut, Message, shown};

/// The error of rustc that starts with the first of these lines.
pub(super) fn compile_error(lines: &[&str]) -> Option<CompileError> {
    let (head, message) = lines.first()?.split_once(": ")?;
    let code = match head.strip_prefix("error")? {
        "" => None,
        code => Some(code.strip_prefix('[')?.strip_suffix(']')?),
    };
    if message.starts_with("aborting due to ") {
        return None;
    }
    Some(CompileError {
        code: code.map(shown),
        message: Message::of(&[message], 1),
        label: if message.starts_with("linking with ") {
            not_found(lines)
        } else {
            label_below(lines).map(Cut::of)
        },
        place: place_below(lines).map(shown),
    })
}

/// The lines of the error that starts with the first of these, without that one.
fn block<'a, 'b>(lines: &'b [&'a str]) -> impl Iterator<Item = &'a str> + use<'a, 'b> {
    let rest = lines[1..].iter().copied();
    rest.take_while(|line| !line.is_empty() && !line.starts_with("error"))
}

/// The place that rustc names below the first of these lines.
pub(super) fn place_below<'a>(lines: &[&'a str]) -> Option<&'a str> {
    block(lines).find_map(|line| line.trim_start().strip_prefix("--> "))
}

/// What rustc writes behind the `^^^` that mark the place.
fn label_below<'a>(lines: &[&'a str]) -> Option<&'a str> {
    block(lines).find_map(|line| {
        let (_, marks) = line.split_once('|')?;
        let start = marks.find('^')?;
        // Nothing but marks may stand before it, or it is a line of code.
        let is_mark = |c: char| " -_|".contains(c);
        let label = marks[start..].trim_start_matches('^');
        // With more marks behind it, the label is somewhere below them.
        let is_label =
            marks[..start].chars().all(is_mark) && !label.trim_start().starts_with(['-', '^', '_']);
        Some(label.trim()).filter(|label| is_label && !label.is_empty())
    })
}

/// What a linker did not find: symbols in the words of ld on macOS, GNU ld and lld, or else a library.
fn not_found(lines: &[&str]) -> Option<Cut> {
    let symbols = block(lines).filter_map(|line| {
        if let Some(symbol) = line.trim().strip_suffix("\", referenced from:") {
            return symbol.strip_prefix('"');
        }
        let (_, symbol) = line
            .split_once("undefined reference to `")
            .or_else(|| line.split_once("undefined symbol: "))?;
        Some(symbol.trim_end_matches('\''))
    });
    let symbols: BTreeSet<_> = symbols.collect();
    if symbols.is_empty() {
        let is_library = |line: &&str| {
            line.contains("ld")
                && ["library '", "cannot find -l", "unable to find library"]
                    .iter()
                    .any(|text| line.contains(text))
        };
        return block(lines)
            .find(is_library)
            .map(|line| Cut::of(line.trim()));
    }
    let names: Vec<_> = symbols.iter().take(CAUSES).copied().collect();
    let more = match symbols.len() - names.len() {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Some(Cut::of(&format!("undefined: {}{more}", names.join(", "))))
}
