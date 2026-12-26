//! The report as text, within a size that arrives whole.
//!
//! Claude Code cuts the middle out of the result of a tool that has more than about 10,000 characters, and what
//! stood there is lost without the agent knowing which failure it was. So the whole answer has a budget. The
//! names of the tests that failed get their room first, and everything else gets shorter when there is much of it.
//!
//! Agents also cut it themselves, mostly with `tail`. So the end stands on its own: the names in few long lines,
//! and a last line with the counts that says how much is above it. The counts are at the top too, for `head`.

use super::{
    CAUSES, Cause, CompileError, Crash, Cut, Failure, Format, Message, Name, Outcome, Report,
    Runner, counted,
};

/// Bytes of the whole answer. A character has at least one.
pub(super) const BUDGET: usize = 8000;
/// Bytes of the list of names, at most.
const NAMES: usize = 5500;
/// Bytes of one line of that list, unless a single name is longer. Two lines in a row always have more than that
/// together. So the list and all that follows it fit into 20 lines, if the tests are of one binary.
const NAMES_LINE: usize = 800;
/// Kept free for the lines that say what is missing.
const RESERVED: usize = 700;
/// Bytes of the last line besides the counts.
const LAST: usize = 200;
/// A single failure with at most this many lines needs no list of names below it.
const SHORT: usize = 15;
/// Bytes of the options and the name in the command that shows one test, at most.
const COMMAND: usize = 250;

/// What stands between two names in a line.
pub(super) const BETWEEN: &str = " | ";

/// Why tests failed.
struct Why {
    lines: Vec<String>,
    /// Failures that are shown here, with or without a reason.
    shown: usize,
    /// Those of them with a reason. A crash can come before it.
    told: usize,
    /// The line that says how to see the rest, if anything is missing.
    command: Option<String>,
}

/// How much of one failure, crash or error is told.
struct Level {
    /// Lines of all of its messages, and of what else was printed.
    message: usize,
    output: usize,
    /// Characters of one line.
    line: usize,
}

const fn level(message: usize, output: usize, line: usize) -> Level {
    Level {
        message,
        output,
        line,
    }
}

/// From all that the report holds to the least. What else a test printed goes first, because the message says
/// more.
const LEVELS: [Level; 11] = [
    level(super::MESSAGE_LINES, super::OUTPUT_LINES, super::LINE),
    level(20, 5, 300),
    level(12, 5, 300),
    level(12, 3, 200),
    level(8, 3, 200),
    level(8, 1, 200),
    level(5, 0, 200),
    level(5, 0, 120),
    level(3, 0, 120),
    level(3, 0, 80),
    level(2, 0, 80),
];

impl Report {
    /// The report for a person or an agent. Text from the input is never at the start of a line, so it cannot
    /// pass for a line of this report.
    pub fn text(&self) -> String {
        let mut counts = Vec::new();
        if self.result != Outcome::NotCompiled {
            counts.push(self.counts());
            if self.passed == 0 && self.failed == 0 && self.measured == 0 && self.crashed.is_empty()
            {
                counts.push("No test ran".into());
            }
        }
        if self.is_good() {
            return counts.join("\n");
        }
        // The last line holds the counts again.
        let mut room = BUDGET - RESERVED - LAST - size(&counts);
        let mut spend = |lines: &[String]| {
            room = room.saturating_sub(size(lines));
            room
        };
        let room = spend(&counts);

        let held = self.failures.len() + self.more_failures.len();
        let failed = held.saturating_add(self.failures_not_listed);
        let is_alone =
            failed == 1 && self.crashed.is_empty() && self.not_compiled.is_empty() && held == 1;
        let alone = is_alone.then(|| self.details(held, true, room));
        let alone = alone.filter(|why| why.shown == 1 && why.lines.len() <= SHORT);
        let (names, listed) = if alone.is_some() {
            (Vec::new(), held)
        } else {
            self.names(room.min(NAMES))
        };
        let room = spend(&names);
        let is_followed = failed > 0 || !self.crashed.is_empty();
        let errors = self.compiler(if is_followed { room / 2 } else { room });
        let room = spend(&errors);
        let crashes = self.crashes(if failed > 0 { room / 3 * 2 } else { room });
        let room = spend(&crashes);
        let why = alone.unwrap_or_else(|| self.details(listed, false, room));

        let mut lines = errors;
        lines.extend(counts);
        // For whoever sees only the beginning.
        if !names.is_empty() {
            lines.push(match failed - listed {
                0 => "The names of all that failed are at the end".into(),
                _ => format!("The names of {listed} that failed are at the end"),
            });
        }
        lines.extend(why.lines);
        lines.extend(crashes);
        lines.extend(names);
        if listed < failed {
            lines.push(format!(
                "{} more failed and are not listed",
                failed - listed
            ));
        }
        lines.extend(why.command);
        if self.stopped_early {
            lines.push(self.stop());
        }
        lines.push(self.last_line(lines.len(), why.told, listed, failed));
        lines.join("\n")
    }

    /// For whoever sees only the end: what the first line says, and what is above.
    fn last_line(&self, above: usize, told: usize, listed: usize, failed: usize) -> String {
        let targets = self
            .not_compiled
            .len()
            .saturating_add(self.not_compiled_not_listed);
        let mut text = if self.result == Outcome::NotCompiled {
            let errors = self.errors.len().saturating_add(self.errors_not_listed);
            format!(
                "NOT COMPILED: {}, {}",
                counted(targets, "target"),
                counted(errors, "error")
            )
        } else {
            format!("FAILED: {}", self.counts())
        };
        if targets > 0 && self.result != Outcome::NotCompiled {
            text += &format!(", {} not compiled", counted(targets, "target"));
        }
        text += &format!(". Above this: {}", counted(above, "line"));
        let all = |n: usize| {
            if n == failed {
                "all".into()
            } else {
                format!("{n} of {failed}")
            }
        };
        match failed {
            0 => {}
            1 if (told, listed) == (1, 1) => text += ", with its name and why it failed",
            1 if listed == 1 => text += ", with its name, but not why it failed",
            _ if told == 0 => {
                text += &format!(
                    ", with the names of {}, but not why they failed",
                    all(listed)
                );
            }
            _ => {
                text += &format!(
                    ", with the names of {} and why {} failed",
                    all(listed),
                    all(told)
                )
            }
        }
        text
    }

    /// Why there may be more tests than this tells of.
    fn stop(&self) -> String {
        match self
            .pytest
            .as_ref()
            .and_then(|pytest| pytest.stopped.as_deref())
        {
            Some(why) => {
                format!("pytest stopped before the end, so others may not have run. It says: {why}")
            }
            None => "Cargo stopped at the first binary that failed, so others may not have run. \
                     `cargo test --no-fail-fast` runs them all"
                .into(),
        }
    }

    fn counts(&self) -> String {
        if let Some(pytest) = &self.pytest {
            let mut text = format!("{} passed, {} failed", self.passed, self.failed);
            if pytest.errors > 0 {
                let errors = usize::try_from(pytest.errors).unwrap_or(usize::MAX);
                text += &format!(", {}", counted(errors, "error"));
            }
            text += &format!(", {} skipped", self.ignored);
            for (n, what) in [
                (self.filtered_out, "deselected"),
                (pytest.xfailed, "xfailed"),
                (pytest.xpassed, "xpassed"),
                (pytest.subtests_passed, "subtests passed"),
                (self.crashed.len() as u64, "crashed"),
            ] {
                if n > 0 {
                    text += &format!(", {n} {what}");
                }
            }
            if let Some(coverage) = pytest.coverage {
                text += &format!(", coverage {}%", coverage.total);
                match coverage.required {
                    Some(required) if coverage.is_too_low => {
                        text += &format!(" (TOO LOW, required: {required}%)");
                    }
                    Some(required) => text += &format!(" (required: {required}%)"),
                    None => {}
                }
            }
            return text;
        }
        let mut text = format!(
            "{} passed, {} failed, {} ignored",
            self.passed, self.failed, self.ignored
        );
        for (n, what) in [
            (self.measured, "measured"),
            (self.filtered_out, "filtered out"),
        ] {
            if n > 0 {
                text += &format!(", {n} {what}");
            }
        }
        let binaries = match self.binaries {
            1 => "1 test binary".into(),
            n => format!("{n} test binaries"),
        };
        text += &match (self.binaries, self.doctests) {
            (0, 0) => String::new(),
            (0, _) => " in".to_owned(),
            (_, 0) => format!(" in {binaries}"),
            _ => format!(" in {binaries} and"),
        };
        if self.doctests > 0 {
            text += &format!(" the doctests of {}", counted(self.doctests, "crate"));
        }
        if !self.crashed.is_empty() {
            let crashed = self.crashed.len().saturating_add(self.crashed_not_listed);
            text += &format!(", {crashed} crashed");
        }
        text
    }

    /// Every test that failed and is held by name, those told in full first.
    fn failed_names(&self) -> impl Iterator<Item = &Name> {
        let told = self.failures.iter().map(|failure| &failure.name);
        told.chain(&self.more_failures)
    }

    /// The names of the tests that failed, under their binaries, and how many of them found room. Several share a
    /// line, so that few lines from the end hold all of them, and each line can be found by the word `FAILED`.
    fn names(&self, room: usize) -> (Vec<String>, usize) {
        let title = |n: usize| {
            if n == self.failures.len() + self.more_failures.len() && self.failures_not_listed == 0
            {
                "All that failed:".to_owned()
            } else {
                format!("The first {n} that failed:")
            }
        };
        let mut left = room.saturating_sub(title(usize::MAX).len() + 1);
        let mut lines: Vec<String> = Vec::new();
        let mut last_binary = None;
        let mut listed = 0;
        for name in self.failed_names() {
            // pytest has no binaries, and its names hold the file.
            let is_new = last_binary.replace(name.binary()) != Some(name.binary());
            let is_new = is_new && self.format == Format::Cargo;
            let more = format!("{BETWEEN}{}", name.label());
            let line = lines
                .last_mut()
                .filter(|line| !is_new && line.len() + more.len() <= NAMES_LINE);
            let mut new = Vec::from_iter(is_new.then(|| heading(name.binary())));
            if line.is_none() {
                new.push(format!("  FAILED {}", name.label()));
            }
            let needed = if line.is_some() {
                more.len()
            } else {
                size(&new)
            };
            let Some(rest) = left.checked_sub(needed) else {
                break;
            };
            left = rest;
            match line {
                Some(line) => *line += &more,
                None => lines.extend(new),
            }
            listed += 1;
        }
        if listed > 0 {
            lines.insert(0, title(listed));
        }
        (lines, listed)
    }

    /// What did not compile, and why.
    fn compiler(&self, room: usize) -> Vec<String> {
        if self.not_compiled.is_empty() {
            return Vec::new();
        }
        let mut targets = String::new();
        let mut told = 0;
        for target in &self.not_compiled {
            let comma = if told > 0 { ", " } else { "" };
            if targets.len() + comma.len() + target.len() > room / 2 {
                break;
            }
            targets += comma;
            targets += target;
            told += 1;
        }
        let more = (self.not_compiled.len() - told).saturating_add(self.not_compiled_not_listed);
        let mut lines = vec![match (told, more) {
            (0, _) => format!("Did not compile: {}", counted(more, "target")),
            (_, 0) => format!("Did not compile: {targets}"),
            _ => format!("Did not compile: {targets} and {more} more"),
        }];
        let count = self.errors.len().saturating_add(self.errors_not_listed);
        lines.push(match count {
            0 => "No error of the compiler was recognized".into(),
            1 => "1 error, without its code and help".into(),
            _ => format!("{count} errors, without their code and help"),
        });
        // One line says how many are not shown.
        let room = room.saturating_sub(size(&lines) + 50);
        let shared = share(&self.errors, room, |_, error, level| error.text(level));
        lines.extend(shared.iter().flat_map(|part| part.lines.iter().cloned()));
        let more = (self.errors.len() - shared.len()).saturating_add(self.errors_not_listed);
        if more > 0 {
            lines.push(format!("{} not shown", counted(more, "more error")));
        }
        lines
    }

    fn crashes(&self, room: usize) -> Vec<String> {
        let shared = share(&self.crashed, room, |before, crash, level| {
            let binary = (crash.binary.as_deref(), crash.rerun.as_deref());
            let is_new = before
                .is_none_or(|crash| (crash.binary.as_deref(), crash.rerun.as_deref()) != binary);
            let is_new = is_new && self.format == Format::Cargo;
            let mut lines = Vec::from_iter(is_new.then(|| heading(binary)));
            lines.extend(crash.text(level, self.format));
            lines
        });
        let mut lines: Vec<_> = shared
            .iter()
            .flat_map(|part| part.lines.iter().cloned())
            .collect();
        let more = (self.crashed.len() - shared.len()).saturating_add(self.crashed_not_listed);
        if more > 0 {
            lines.push(format!("{more} more crashed and are not listed"));
        }
        lines
    }

    /// Why the tests failed, of those that are listed.
    fn details(&self, listed: usize, is_alone: bool, room: usize) -> Why {
        let names: Vec<_> = self.failed_names().take(listed).collect();
        let failures = &self.failures[..listed.min(self.failures.len())];
        let is_one_binary = names
            .windows(2)
            .all(|pair| pair[0].binary() == pair[1].binary());
        let shared = share(failures, room, |before, failure, level| {
            let binary = failure.name.binary();
            let is_new = before.is_none_or(|before| before.name.binary() != binary);
            let heading = match binary {
                _ if self.format == Format::Pytest => None,
                _ if is_alone => Some(heading(binary)),
                _ if is_one_binary || !is_new => None,
                // The options stand above the names, at the end.
                (Some(label), _) => Some(heading((Some(label), None))),
                _ => Some(heading(binary)),
            };
            let mut lines = Vec::from_iter(heading);
            lines.extend(failure.text(level));
            lines
        });
        let mut lines: Vec<_> = shared
            .iter()
            .flat_map(|part| part.lines.iter().cloned())
            .collect();
        let more = names.len() - shared.len();
        if more > 0 {
            lines.push(format!(
                "{more} more failed, of which only the names are below"
            ));
        }
        let is_cut = |at: usize| {
            let part = shared.iter().find(|part| part.at == at);
            part.is_none_or(|part| {
                part.is_short || failures[at].lines_cut > 0 || failures[at].characters_cut > 0
            })
        };
        let first = (0..names.len()).find(|at| is_cut(*at));
        let command = first.map(|first| {
            let (how, tool) = match &self.runner {
                Runner::Pipe => ("run it without the pipe", None),
                #[cfg(unix)]
                Runner::Recipe(tool) => ("run only that one", Some(tool.as_deref())),
            };
            let usual = match self.format {
                Format::Cargo => "cargo test",
                Format::Pytest => "pytest",
            };
            let command = match tool {
                // Its own command does not say what runs a test, as with a script.
                Some(None) => None,
                Some(Some(tool)) => names[first].command(self.format, tool),
                None => names[first].command(self.format, usual),
            };
            match (command, self.format) {
                (Some(command), _) => format!("To see all of a test, {how}, as with: {command}"),
                (None, Format::Pytest) => {
                    format!("To see all of a test, {how}: {usual} and its name in quotes")
                }
                (None, Format::Cargo) => {
                    format!("To see all of a test, {how}: {usual} -- --exact and its name")
                }
            }
        });
        Why {
            shown: shared.len(),
            told: shared
                .iter()
                .filter(|part| failures[part.at].is_explained_by(&part.lines))
                .count(),
            lines,
            command,
        }
    }
}

/// One item within its share.
struct Part {
    at: usize,
    lines: Vec<String>,
    /// Whether less is told of it than the report holds.
    is_short: bool,
}

/// Divides the room among the items. Each gets its shortest form, as long as there is room for that. The rest
/// is divided equally, and what one does not need goes to the others. `render` gets the item before too.
fn share<T>(
    items: &[T],
    mut room: usize,
    render: impl Fn(Option<&T>, &T, &Level) -> Vec<String>,
) -> Vec<Part> {
    let mut chosen: Vec<(usize, Vec<Vec<String>>)> = Vec::new();
    for (at, item) in items.iter().enumerate() {
        let before = chosen.last().map(|(at, _)| &items[*at]);
        let mut forms = Vec::new();
        let mut least = usize::MAX;
        for level in &LEVELS {
            let lines = render(before, item, level);
            if size(&lines) < least {
                least = size(&lines);
                forms.push(lines);
            }
        }
        if let Some(rest) = room.checked_sub(least) {
            room = rest;
            chosen.push((at, forms));
        }
    }
    let mut order: Vec<_> = (0..chosen.len()).collect();
    order.sort_by_key(|n| size(&chosen[*n].1[0]));
    let mut picked = vec![0; chosen.len()];
    for (done, n) in order.iter().enumerate() {
        let forms = &chosen[*n].1;
        let least = forms.last().map_or(0, |lines| size(lines));
        let fair = least + room / (chosen.len() - done);
        let form = forms.iter().position(|lines| size(lines) <= fair);
        picked[*n] = form.unwrap_or(forms.len() - 1);
        room -= size(&forms[picked[*n]]) - least;
    }
    let parts = chosen.into_iter().zip(picked);
    parts
        .map(|((at, mut forms), form)| Part {
            at,
            lines: forms.swap_remove(form),
            is_short: form > 0,
        })
        .collect()
}

/// Bytes of these lines, with the end of each.
fn size(lines: &[String]) -> usize {
    lines.iter().map(|line| line.len() + 1).sum()
}

/// The line above the failures of one binary, from its name and the options that run it again.
fn heading(binary: (Option<&str>, Option<&str>)) -> String {
    match binary {
        (Some(binary), Some(rerun)) => format!("In {binary}, rerun with {rerun}:"),
        (Some(binary), None) => format!("In {binary}:"),
        (None, Some(rerun)) => format!("In the binary of {rerun}:"),
        (None, None) => "In a binary that cargo did not name:".into(),
    }
}

fn indented(line: &impl ToString) -> String {
    format!("    {}", line.to_string()).trim_end().to_owned()
}

/// The last of these lines, and how many are gone.
fn end_of(output: &[Cut], level: &Level) -> (Vec<Cut>, usize) {
    let gone = output.len().saturating_sub(level.output);
    let kept = output[gone..].iter().map(|line| line.within(level.line));
    (kept.collect(), gone)
}

impl Name {
    fn binary(&self) -> (Option<&str>, Option<&str>) {
        (self.binary.as_deref(), self.rerun.as_deref())
    }

    /// The command that runs only this test, or all doctests of its crate. rustdoc splits a name at its spaces, so
    /// no command runs a single doctest. The name comes from the input and somebody may copy the command into a
    /// shell, so it is only given for a name that is harmless there.
    fn command(&self, format: Format, tool: &str) -> Option<String> {
        if format == Format::Pytest {
            return self.pytest_command(tool);
        }
        let rerun = self.rerun.as_deref();
        if rerun.is_some_and(|options| options.split(' ').any(|option| option == "--doc")) {
            return rerun.map(|options| format!("{tool} {options}"));
        }
        let is_harmless = |c: char| c.is_ascii_alphanumeric() || "_:".contains(c);
        let options = rerun.map_or(String::new(), |options| format!(" {options}"));
        let is_told =
            self.name.chars().all(is_harmless) && self.name.len() + options.len() <= COMMAND;
        is_told.then(|| format!("{tool}{options} -- --exact {}", self.name))
    }
}

impl Name {
    /// The name, and when it failed if that was not in the test itself.
    pub(super) fn label(&self) -> String {
        match &self.phase {
            Some(phase) => format!("{} ({phase})", self.name),
            None => self.name.clone(),
        }
    }

    /// The command that runs only this test. Its parameters can hold anything, also what a shell reads in quotes or
    /// what was shortened. Then the command runs the test with all of its parameters.
    fn pytest_command(&self, tool: &str) -> Option<String> {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "_:/.-".contains(c);
        let is_harmless = |c: char| is_plain(c) || "[] ,=+@%".contains(c);
        let (test, parameters) = match self.name.find('[') {
            Some(at) => self.name.split_at(at),
            None => (self.name.as_str(), ""),
        };
        let is_test = test.chars().all(is_plain) && !test.starts_with('-') && !test.is_empty();
        if !is_test || test.len() > COMMAND {
            return None;
        }
        let is_whole = parameters.chars().all(is_harmless)
            && (parameters.is_empty() || parameters.ends_with(']'))
            && self.name.len() <= COMMAND;
        Some(match parameters {
            "" => format!("{tool} {test}"),
            _ if is_whole => format!("{tool} '{}'", self.name),
            _ => format!("{tool} {test}"),
        })
    }
}

impl CompileError {
    fn text(&self, level: &Level) -> Vec<String> {
        let code = self.code.iter().map(|code| format!(" {code}"));
        let place = self.place.iter().map(|place| format!(" at {place}"));
        let mut lines = vec![format!("ERROR{}", code.chain(place).collect::<String>())];
        let (message, _) = self.message.within(level.message, level.line);
        lines.extend(message.lines().iter().map(indented));
        if let (Some(label), Some(last)) = (&self.label, lines.last_mut()) {
            *last += &format!(": {}", label.within(level.line));
        }
        lines
    }
}

impl Crash {
    fn text(&self, level: &Level, format: Format) -> Vec<String> {
        let mut lines = vec![format!("CRASHED {}", self.how)];
        if let Some(test) = &self.test {
            lines.push(format!("    while it ran {test}"));
        }
        match self.without_result {
            Some(0) => {}
            Some(n) => {
                let n = usize::try_from(n).unwrap_or(usize::MAX);
                lines.push(format!("    {} without a result", counted(n, "test")));
            }
            None => lines.push("    how many tests have no result is not known".into()),
        }
        let (output, gone) = end_of(&self.output, level);
        if !output.is_empty() {
            lines.push(match format {
                Format::Cargo => "  last output:".into(),
                Format::Pytest => "  what was running, the innermost first:".into(),
            });
            lines.extend(output.iter().map(indented));
        }
        if self.lines_cut + gone > 0 {
            lines.push(format!(
                "  left out: {}",
                counted(self.lines_cut + gone, "line")
            ));
        }
        lines
    }
}

impl Failure {
    /// Whether these lines say why it failed. Without a panic or an error, what else was printed is all there is,
    /// such as the word of rustdoc that a doctest should have panicked.
    fn is_explained_by(&self, lines: &[String]) -> bool {
        let is_text = |line: &String| line.starts_with("    ");
        !self.reason_lost && (!self.causes.is_empty() || lines.iter().any(is_text))
    }

    fn text(&self, level: &Level) -> Vec<String> {
        let place = |cause: &Cause| {
            let place = cause.place.iter().map(|place| format!(" at {place}"));
            let thread = cause
                .thread
                .iter()
                .map(|thread| format!(" in thread {thread}"));
            place.chain(thread).collect::<String>()
        };
        let mut lines = vec![format!("FAILED {}", self.name.label())];
        let mut lines_cut = self.lines_cut;
        let mut characters_cut = 0;
        let mut left = level.message;
        for (i, cause) in self.causes.iter().enumerate() {
            if i == 0 {
                lines[0] += &place(cause);
            } else {
                lines.push(format!("  then{}", place(cause)));
            }
            let limit = share_of(left, level.message, self.causes.len(), i);
            let (message, gone) = cause.message.within(limit, level.line);
            left = left.saturating_sub(message.lines().len());
            lines_cut += gone;
            characters_cut += message.characters_cut();
            lines.extend(message.lines().iter().map(indented));
        }
        if self.reason_lost {
            lines.push("    the binary crashed before it printed why".into());
        }
        let (output, gone) = end_of(&self.output, level);
        lines_cut += gone;
        characters_cut += output.iter().map(|line| line.more).sum::<usize>();
        if !output.is_empty() {
            lines.push("  output:".into());
            lines.extend(output.iter().map(indented));
        }
        let cut = [(lines_cut, "line"), (characters_cut, "character")];
        let cut: Vec<_> = cut
            .iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, what)| counted(*n, what))
            .collect();
        if !cut.is_empty() {
            lines.push(format!("  left out: {}", cut.join(" and ")));
        }
        lines
    }
}

/// Lines for one of several messages, of those that are left. Every one that follows gets room for a few.
pub(super) fn share_of(left: usize, all: usize, count: usize, at: usize) -> usize {
    let few = 4.min(all / count.clamp(1, CAUSES));
    left.saturating_sub(few * (count - 1 - at)).max(1)
}

impl Message {
    /// The same with at most this many lines, and how many more are gone.
    fn within(&self, limit: usize, line: usize) -> (Message, usize) {
        let kept = |lines: &[Cut]| lines.iter().map(|text| text.within(line)).collect();
        if self.lines().len() <= limit {
            let same = Message {
                start: kept(&self.start),
                left_out: self.left_out,
                end: kept(&self.end),
            };
            return (same, 0);
        }
        let (start, end) = super::start_and_end(limit);
        // Without a hole, all lines are in `start`.
        let ends = if self.left_out == 0 {
            &self.start
        } else {
            &self.end
        };
        let gone = self.start.len() + self.end.len() - start - end;
        let message = Message {
            start: kept(&self.start[..start]),
            left_out: self.left_out + gone,
            end: kept(&ends[ends.len() - end..]),
        };
        (message, gone)
    }

    fn characters_cut(&self) -> usize {
        self.start
            .iter()
            .chain(&self.end)
            .map(|line| line.more)
            .sum()
    }
}
