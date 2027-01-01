//! Reads the logs of every device, again and again, and tells what of them cannot be read.

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
#[cfg(not(unix))]
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::base::files::dead_link;
use crate::events::{Event, Logs};

use super::Store;
use super::log::{complete, open_present};

/// Follows every log in `events/`, reading only what was added.
pub struct Reader {
    dir: PathBuf,
    files: BTreeMap<String, Position>,
    logs: Logs,
    gaps: Vec<Gap>,
    missed: Missed,
    has_regained: bool,
}

/// What was there and has not been read since the reader began. It stays noted while a log or the folder is gone, because
/// a repair may take it away first, as when a sync brings a log back that somebody has moved away.
#[derive(Default)]
struct Missed {
    /// The folder could not be read, and no log has been seen in it since.
    all: bool,
    /// How many lines of a log are missing. Of one that could not be read at all, that is every one.
    lines: BTreeMap<String, u64>,
}

impl Missed {
    /// Takes how much of a log is missing now, and tells whether that is less than before.
    fn regains(&mut self, log: &str, missing: u64) -> bool {
        let before = self.lines.remove(log);
        if missing > 0 {
            self.lines.insert(log.into(), missing);
        }
        before.is_some_and(|before| missing < before)
    }
}

/// A part of the history that is there but could not be read. Everything that shows what the logs hold says
/// so, because it may show too little.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Gap {
    /// The name of the file, or `None` for all of them.
    log: Option<String>,
    /// Only if the file could be read, but not all of its lines.
    #[serde(skip_serializing_if = "Option::is_none")]
    damaged_lines: Option<u64>,
    reason: String,
}

impl Gap {
    /// Whether the folder of the logs could not be read, so that nothing is known.
    pub fn is_of_all_logs(&self) -> bool {
        self.log.is_none()
    }

    /// Whether nothing could be read of the log of this device. With only some lines damaged, the rest is known.
    pub fn is_of_whole_log(&self, device: &str) -> bool {
        self.damaged_lines.is_none()
            && (self.log.as_deref()).is_some_and(|log| log.strip_suffix(".jsonl") == Some(device))
    }
}

impl Display for Gap {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        let all = if self.damaged_lines.is_some() {
            "all of "
        } else {
            ""
        };
        match &self.log {
            // Escaped, because a sync tool may have chosen the name.
            Some(log) => write!(f, "cannot read {all}the event log {log:?}: {}", self.reason),
            None => write!(f, "cannot read the event logs: {}", self.reason),
        }
    }
}

/// Says on stderr that an answer may lack something, for commands that do not tell what.
pub fn tell_gaps(command: &str, gaps: &[Gap]) {
    if !gaps.is_empty() {
        // Nothing helps if stderr is closed.
        let _ = writeln!(
            io::stderr(),
            "buddy {command}: part of the event logs cannot be read, so this may be incomplete. \
             `buddy status` says more"
        );
    }
}

impl Store {
    pub fn reader(&self) -> Reader {
        Reader {
            dir: self.events(),
            files: BTreeMap::new(),
            logs: Logs::new(),
            gaps: Vec::new(),
            missed: Missed::default(),
            has_regained: false,
        }
    }
}

#[derive(Default)]
struct Position {
    file: Option<(u64, u64)>,
    offset: u64,
    /// Complete lines before `offset`.
    lines: u64,
    /// How many of them are damaged, and the number of the first one.
    damaged: Option<(u64, u64)>,
    /// The same with the last line, if that is damaged already.
    shown: Option<(u64, u64)>,
    /// The length and the time of the last change, right before the file was read.
    stamp: Option<(u64, Option<SystemTime>)>,
}

impl Reader {
    pub fn logs(&self) -> &Logs {
        &self.logs
    }

    /// What the last `poll` could not read.
    pub fn gaps(&self) -> &[Gap] {
        &self.gaps
    }

    /// Whether the last `poll` read something that had been there before and was a gap: a log that this reader could not
    /// read until then, or damaged lines. To whoever follows the logs, that did not happen just now, and neither did
    /// what else this one look brings, because nothing tells the two apart. What happened while a log could not be read
    /// that had been read before is news like any other.
    pub fn has_regained(&self) -> bool {
        self.has_regained
    }

    /// Catches up like `poll`, and fails if anything that is there could not be read. The rest is known
    /// then all the same.
    pub fn read(&mut self) -> io::Result<()> {
        self.poll();
        match &self.gaps[..] {
            [] => Ok(()),
            [gap] => Err(io::Error::other(gap.to_string())),
            [gap, rest @ ..] => {
                let more = rest.len();
                let text = format!("{gap} (and {more} more, see `buddy status`)");
                Err(io::Error::other(text))
            }
        }
    }

    /// Catches up with the directory. Returns whether the events changed. What cannot be read now is tried
    /// again on the next poll, and until then what was known of it stays.
    pub fn poll(&mut self) -> bool {
        self.gaps.clear();
        self.has_regained = false;
        let list = || fs::read_dir(&self.dir).and_then(Iterator::collect::<io::Result<Vec<_>>>);
        let entries = list().or_else(|e| match e.kind() {
            // Not there yet, unless it is behind a link that leads nowhere. Without one, a disk may just have
            // come back.
            ErrorKind::NotFound => dead_link(&self.dir).map_or_else(list, Err),
            _ => Err(e),
        });
        let paths = match entries {
            Ok(entries) => entries.into_iter().map(|e| e.path()).collect(),
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            // Keep what is known until the directory can be read again.
            Err(e) => {
                self.gaps.push(Gap {
                    log: None,
                    damaged_lines: None,
                    reason: e.to_string(),
                });
                self.missed.all |= self.files.is_empty();
                return false;
            }
        };
        let mut found = BTreeMap::new();
        for path in paths {
            if let Some(name) = log_name(&path) {
                found.insert(name, path);
            }
        }
        let before = self.logs.len();
        self.logs.retain(|name, _| found.contains_key(name));
        self.files.retain(|name, _| found.contains_key(name));
        let mut changed = self.logs.len() != before;
        let is_empty = found.is_empty();
        for (name, path) in found {
            let was_read = self.files.get(&name).is_some_and(|log| log.stamp.is_some());
            let result = self.catch_up(&name, &path);
            let (damaged_lines, reason) = match result {
                Ok(Caught { is_new, damaged }) => {
                    changed |= is_new;
                    let missing = damaged.map_or(0, |(count, _)| count);
                    self.has_regained |= self.missed.regains(&name, missing) || self.missed.all;
                    let Some((count, first)) = damaged else {
                        continue;
                    };
                    let reason = match count {
                        1 => format!("line {first} is damaged"),
                        _ => format!("{count} lines are damaged, the first is line {first}"),
                    };
                    (Some(count), reason)
                }
                // Removed since the directory was listed.
                Err(e) if e.kind() == ErrorKind::NotFound && is_gone(&path) => {
                    changed |= self.logs.remove(&name).is_some();
                    self.files.remove(&name);
                    continue;
                }
                Err(e) => {
                    if !was_read {
                        self.missed.regains(&name, u64::MAX);
                    }
                    (None, e.to_string())
                }
            };
            self.gaps.push(Gap {
                log: Some(format!("{name}.jsonl")),
                damaged_lines,
                reason,
            });
        }
        // What was in the folder has been read now, or is noted for each log.
        self.missed.all &= is_empty;
        changed
    }

    fn catch_up(&mut self, name: &str, path: &Path) -> io::Result<Caught> {
        let mut file = open_present(OpenOptions::new().read(true), path)?;
        let meta = file.metadata()?;
        let events = self.logs.entry(name.into()).or_default();
        let position = self.files.entry(name.into()).or_default();
        let file_id = identity(&meta);
        let is_same_file = position.file == file_id && meta.len() >= position.offset;
        let stamp = (meta.len(), meta.modified().ok());
        if is_same_file && position.stamp == Some(stamp) {
            return Ok(Caught {
                is_new: false,
                damaged: position.shown,
            });
        }
        // What was read may have changed in place, so all of it is read again
        // - after any change to a damaged log, which may be its repair
        // - after a change that keeps the length. Buddy only ever makes a log longer or replaces it. If something
        //   else touches the file, that costs one reading and is no news.
        // Two changes are missed, because finding them would take reading everything after every event: one that
        // keeps the modification time too, as may happen within two seconds on a FAT disk, and one before the old
        // end of an undamaged log that also gets longer before the next look.
        let keeps_length = position
            .stamp
            .is_some_and(|(length, _)| length == meta.len());
        let goes_on = is_same_file && position.damaged.is_none() && !keeps_length;
        let mut next = Position {
            file: file_id,
            ..Position::default()
        };
        if goes_on {
            (next.offset, next.lines) = (position.offset, position.lines);
        }
        let mut added = Vec::new();
        if meta.len() != next.offset {
            file.seek(SeekFrom::Start(next.offset))?;
            file.read_to_end(&mut added)?;
        }
        // Nothing fails from here on. Until then, what was known has to stay.
        let mut fresh = Vec::new();
        // The last line may still be on its way, so stop at the last line break.
        let (whole, rest) = added.split_at(complete(&added));
        next.offset += whole.len() as u64;
        for line in whole.split_inclusive(|&b| b == b'\n') {
            next.lines += 1;
            if let Some(event) = Event::parse(line) {
                fresh.push(event);
            } else if Event::is_damaged(line) {
                note_damage(&mut next.damaged, next.lines);
            }
        }
        let mut damaged = next.damaged;
        // Whatever else follows, this will never be an event. The next look reads it again.
        if Event::is_damaged(rest) {
            note_damage(&mut damaged, next.lines + 1);
        }
        (next.shown, next.stamp) = (damaged, Some(stamp));
        *position = next;
        let is_new = if goes_on {
            !fresh.is_empty()
        } else {
            // The same again after a second reading is no news.
            *events != fresh
        };
        if goes_on {
            events.append(&mut fresh);
        } else {
            *events = fresh;
        }
        Ok(Caught { is_new, damaged })
    }
}

/// What a look at one log found.
struct Caught {
    is_new: bool,
    /// As `shown` in `Position`.
    damaged: Option<(u64, u64)>,
}

fn note_damage(damaged: &mut Option<(u64, u64)>, line: u64) {
    let (count, first) = damaged.unwrap_or((0, line));
    *damaged = Some((count + 1, first));
}

/// Whether nothing is there, not even a link that leads nowhere, and no such link is on the way.
fn is_gone(path: &Path) -> bool {
    fs::symlink_metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound)
        && dead_link(path).is_none()
}

/// The name of a log without its extension. Hidden files are unfinished transfers.
fn log_name(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy();
    let name = name.strip_suffix(".jsonl")?;
    (!name.starts_with('.')).then(|| name.to_string())
}

/// Tells a replaced file from one that grew.
#[cfg(unix)]
fn identity(meta: &Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(not(unix))]
fn identity(meta: &Metadata) -> Option<(u64, u64)> {
    let created = meta.created().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((created.as_secs(), created.subsec_nanos().into()))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use crate::events::{Kind, State};

    use super::super::tests::{NOW, event, line, store};
    use super::*;

    fn bottles(reader: &Reader) -> Vec<String> {
        let state = State::fold(reader.logs());
        state.bottles(NOW).iter().map(|b| b.id.clone()).collect()
    }

    #[test]
    fn a_log_from_another_device_just_works_in_either_order() {
        let ask = event("a", "1", Kind::NeedsYou);
        let done = event("b", "2", Kind::Finished);
        let bottle = "1".to_string();
        let opened = event("b", "3", Kind::Opened { bottle });
        for order in [[&ask, &done, &opened], [&done, &opened, &ask]] {
            let (_dir, store) = store();
            let mut reader = store.reader();
            assert!(!reader.poll());
            for event in order {
                store.append(event).unwrap();
                assert!(reader.poll());
            }
            assert!(!reader.poll());
            assert_eq!(bottles(&reader), ["2"]);
            assert!(State::fold(reader.logs()).needs_you(NOW));
        }
    }

    #[test]
    fn malformed_lines_are_skipped_and_partial_ones_wait() {
        let (_dir, store) = store();
        fs::create_dir_all(store.events()).unwrap();
        let ask = line(&event("a", "1", Kind::NeedsYou));
        let (start, end) = ask.split_at(40);
        let garbage = format!("not json\n\n{{\"v\":1}}\n{start}");
        fs::write(store.log("a"), garbage).unwrap();
        let mut reader = store.reader();
        reader.poll();
        assert!(bottles(&reader).is_empty());
        let mut file = OpenOptions::new()
            .append(true)
            .open(store.log("a"))
            .unwrap();
        file.write_all(end.as_bytes()).unwrap();
        assert!(reader.poll());
        assert_eq!(bottles(&reader), ["1"]);
    }

    #[cfg(unix)]
    #[test]
    fn what_was_known_of_a_log_stays_when_it_cannot_be_read_again() {
        let ask = line(&event("a", "1", Kind::NeedsYou));
        for damage in ["", "x\n"] {
            let (_dir, store) = store();
            fs::create_dir_all(store.events()).unwrap();
            fs::write(store.log("a"), format!("{ask}{damage}")).unwrap();
            let mut reader = store.reader();
            reader.poll();
            assert_eq!(bottles(&reader), ["1"]);
            // It opens, but reading it fails.
            fs::remove_file(store.log("a")).unwrap();
            fs::create_dir(store.log("a")).unwrap();
            assert!(!reader.poll());
            assert_eq!(
                (bottles(&reader), reader.gaps().len()),
                (vec!["1".into()], 1)
            );
            // News from another log does not cost it either.
            store.append(&event("b", "2", Kind::Finished)).unwrap();
            assert!(reader.poll());
            assert_eq!(bottles(&reader), ["1", "2"]);
            fs::remove_dir(store.log("a")).unwrap();
            fs::write(store.log("a"), &ask).unwrap();
            assert!(!reader.poll());
            assert_eq!((bottles(&reader).len(), reader.gaps().len()), (2, 0));
        }
    }

    /// Whether each look regained something, after what happens before it.
    #[test]
    fn only_what_was_never_read_before_is_regained() {
        let (_dir, store) = store();
        let ask = line(&event("a", "1", Kind::NeedsYou));
        let done = line(&event("a", "2", Kind::Finished));
        let look = |reader: &mut Reader| {
            let is_new = reader.poll();
            (is_new, reader.gaps().len(), reader.has_regained())
        };
        // The folder is a file at first.
        fs::create_dir_all(&store.home).unwrap();
        fs::write(store.events(), "").unwrap();
        let mut reader = store.reader();
        assert_eq!(look(&mut reader), (false, 1, false));
        assert_eq!(look(&mut reader), (false, 1, false));
        // Once it is one, a log in it opens and cannot be read.
        fs::remove_file(store.events()).unwrap();
        fs::create_dir_all(store.log("a")).unwrap();
        assert_eq!(look(&mut reader), (false, 1, false));
        // A log that just appears is no gap that closes.
        store.append(&event("b", "3", Kind::Finished)).unwrap();
        assert_eq!(look(&mut reader), (true, 1, false));
        fs::remove_dir(store.log("a")).unwrap();
        fs::write(store.log("a"), &ask).unwrap();
        assert_eq!(look(&mut reader), (true, 0, true));
        assert_eq!(look(&mut reader), (false, 0, false));
        // What was known of it is there while it cannot be read again, so only what is new comes after that.
        fs::remove_file(store.log("a")).unwrap();
        fs::create_dir(store.log("a")).unwrap();
        assert_eq!(look(&mut reader), (false, 1, false));
        fs::remove_dir(store.log("a")).unwrap();
        fs::write(store.log("a"), format!("{ask}{done}")).unwrap();
        assert_eq!(look(&mut reader), (true, 0, false));
        // One of two damaged lines is repaired, and then the other.
        let damaged = [format!("x\nx\n{ask}"), format!("{done}x\n{ask}")];
        for (text, seen) in damaged.iter().zip([(true, 1, false), (true, 1, true)]) {
            fs::write(store.log("a"), text).unwrap();
            assert_eq!(look(&mut reader), seen);
        }
        fs::write(store.log("a"), format!("{done}{ask}")).unwrap();
        assert_eq!(look(&mut reader), (false, 0, true));
    }

    /// As when somebody moves a log or a dead link away, and a sync brings the logs back.
    #[cfg(unix)]
    #[test]
    fn what_a_gap_held_back_is_regained_also_if_it_was_gone_for_a_while() {
        use std::os::unix::fs::symlink;
        let ask = line(&event("a", "1", Kind::NeedsYou));
        let hide: [fn(&Store); 4] = [
            // The folder, and a log, behind a link that leads nowhere.
            |store| symlink(store.home.join("nowhere"), store.events()).unwrap(),
            |store| {
                fs::create_dir(store.events()).unwrap();
                symlink(store.home.join("nowhere"), store.log("a")).unwrap();
            },
            // One that opens and cannot be read, which any user can make.
            |store| fs::create_dir_all(store.log("a")).unwrap(),
            |store| {
                fs::create_dir(store.events()).unwrap();
                fs::write(store.log("a"), "garbage\n").unwrap();
            },
        ];
        for (nth, hide) in hide.into_iter().enumerate() {
            let (_dir, store) = store();
            fs::create_dir_all(&store.home).unwrap();
            hide(&store);
            let mut reader = store.reader();
            reader.poll();
            assert_eq!(reader.gaps().len(), 1, "{nth}");
            let events = store.events();
            fs::rename(&events, store.home.join("away")).unwrap();
            for _ in 0..2 {
                reader.poll();
                assert!(reader.gaps().is_empty() && !reader.has_regained(), "{nth}");
            }
            fs::create_dir(&events).unwrap();
            // An empty folder says nothing yet.
            assert!(!reader.poll() && !reader.has_regained(), "{nth}");
            fs::write(store.log("a"), &ask).unwrap();
            assert!(reader.poll() && reader.has_regained(), "{nth}");
            assert!(!reader.poll() && !reader.has_regained(), "{nth}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_reader_keeps_what_it_knows_while_a_disk_is_away() {
        let (dir, store) = store();
        let (disk, away) = (dir.path().join("disk"), dir.path().join("away"));
        fs::create_dir(&disk).unwrap();
        fs::create_dir_all(&store.home).unwrap();
        std::os::unix::fs::symlink(&disk, store.events()).unwrap();
        fs::write(store.log("a"), line(&event("a", "1", Kind::Working))).unwrap();
        let mut reader = store.reader();
        assert!(reader.poll() && reader.gaps().is_empty());
        fs::rename(&disk, &away).unwrap();
        assert!(!reader.poll());
        assert_eq!((reader.logs()["a"].len(), reader.gaps().len()), (1, 1));
        assert!(reader.gaps()[0].is_of_all_logs());
        // As when the disk goes right after the folder was listed.
        assert!(!is_gone(&store.log("a")));
        fs::rename(&away, &disk).unwrap();
        assert!(!reader.poll() && reader.gaps().is_empty());
        // Without the link, there is nothing.
        fs::remove_file(store.events()).unwrap();
        assert!(is_gone(&store.log("a")));
        assert!(reader.poll() && reader.gaps().is_empty());
        assert!(reader.logs().is_empty());
    }

    #[test]
    fn a_damaged_log_is_read_again_only_when_it_has_changed() {
        let good = line(&event("a", "1", Kind::NeedsYou));
        let other = line(&event("a", "2", Kind::Finished));
        // Damaged with a complete line, with an unfinished one after it, and with only a last line.
        for tail in ["\n", "\n{\"v\":1,", "\n[", ""] {
            let (_dir, store) = store();
            fs::create_dir_all(store.events()).unwrap();
            let path = store.log("a");
            let write = |text: &str, seconds| {
                fs::write(&path, text).unwrap();
                let file = OpenOptions::new().append(true).open(&path).unwrap();
                file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
                    .unwrap();
            };
            let ids = |reader: &Reader| -> Vec<String> {
                let events = reader.logs()["a"].iter();
                events.map(|event| event.id.clone()).collect()
            };
            let torn = other.trim_end().replacen('{', "x", 1);
            write(&format!("{good}{torn}{tail}"), 1);
            let mut reader = store.reader();
            assert!(reader.poll());
            let gaps = reader.gaps().to_vec();
            assert_eq!(gaps.len(), 1, "{tail:?}");
            // What is written behind the back of the reader shows whether it reads. It must not.
            let repaired = format!("{good}{}{tail}", other.trim_end());
            write(&repaired, 1);
            for _ in 0..3 {
                assert!(!reader.poll(), "{tail:?}");
                assert_eq!((reader.gaps(), ids(&reader)), (&gaps[..], vec!["1".into()]));
            }
            // The same length, but another time.
            write(&repaired, 2);
            let is_whole = !tail.is_empty();
            assert_eq!(reader.poll(), is_whole, "{tail:?}");
            assert_eq!(ids(&reader).len(), if is_whole { 2 } else { 1 });
            assert_eq!(reader.gaps().len(), usize::from(tail == "\n["));
            // Read again, but nothing new.
            write(&format!("{good}x\n"), 3);
            reader.poll();
            write(&format!("{good}x\n"), 4);
            assert!(!reader.poll());
            assert_eq!((reader.gaps().len(), ids(&reader).len()), (1, 1));
            // An event that follows counts, and the damage stays.
            write(&format!("{good}x\n{other}"), 5);
            assert!(reader.poll());
            assert_eq!((reader.gaps().len(), ids(&reader).len()), (1, 2));
        }
    }

    #[test]
    fn a_healthy_log_is_read_again_when_it_changed_but_kept_its_length() {
        let (_dir, store) = store();
        fs::create_dir_all(store.events()).unwrap();
        let path = store.log("a");
        let write = |text: &str, seconds| {
            fs::write(&path, text).unwrap();
            let file = OpenOptions::new().append(true).open(&path).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
                .unwrap();
        };
        let first = line(&event("a", "1", Kind::NeedsYou));
        let second = line(&event("a", "2", Kind::Finished));
        // Also with a last line that is still on its way.
        for tail in ["", "{\"v\":1,"] {
            let whole = format!("{first}{second}{tail}");
            let torn = format!("{first}{}{tail}", second.replacen('{', "x", 1));
            let known = |reader: &Reader| (reader.logs()["a"].len(), reader.gaps().len());
            write(&whole, 1);
            let mut reader = store.reader();
            assert!(reader.poll());
            assert_eq!(known(&reader), (2, 0));

            // Something touched it, such as a backup. That is no news.
            write(&whole, 2);
            assert!(!reader.poll());
            assert_eq!(known(&reader), (2, 0));

            // What is written behind the back of the reader shows that it reads only once for that.
            write(&torn, 2);
            assert!(!reader.poll());
            assert_eq!(known(&reader), (2, 0));

            // Damaged in place. A reader that starts now sees the same.
            write(&torn, 3);
            assert!(reader.poll());
            assert_eq!(known(&reader), (1, 1));
            let mut fresh = store.reader();
            fresh.poll();
            assert_eq!(reader.gaps(), fresh.gaps());

            write(&whole, 4);
            assert!(reader.poll());
            assert_eq!(known(&reader), (2, 0));
        }
    }

    #[test]
    fn shrunk_replaced_and_removed_files_are_noticed() {
        let (_dir, store) = store();
        let ask = event("a", "1", Kind::NeedsYou);
        let work = event("a", "2", Kind::Working);
        store.append(&ask).unwrap();
        store.append(&work).unwrap();
        let mut reader = store.reader();
        reader.poll();
        assert!(bottles(&reader).is_empty());

        fs::write(store.log("a"), line(&ask)).unwrap();
        assert!(reader.poll());
        assert_eq!(bottles(&reader), ["1"]);

        let transfer = store.events().join(".a.tmp");
        let done = event("a", "3", Kind::Finished);
        fs::write(&transfer, line(&ask) + &line(&work) + &line(&done)).unwrap();
        fs::rename(&transfer, store.log("a")).unwrap();
        assert!(reader.poll());
        assert_eq!(bottles(&reader), ["3"]);

        fs::remove_file(store.log("a")).unwrap();
        assert!(reader.poll());
        assert!(bottles(&reader).is_empty());
    }

    #[test]
    fn an_unfinished_line_does_not_swallow_the_next_event() {
        let (_dir, store) = store();
        fs::create_dir_all(store.events()).unwrap();
        fs::write(store.log("a"), "{\"v\":1,").unwrap();
        store.append(&event("a", "1", Kind::NeedsYou)).unwrap();
        let mut reader = store.reader();
        reader.poll();
        assert_eq!(bottles(&reader), ["1"]);
    }
}
