//! Why this device's log is not sent, and what to tell the user about that.

use serde::{Deserialize, Serialize};

use crate::witness::Rewrite;

/// Why this device's log is not sent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldBack {
    /// How the log here differs from the copy. All zero if that is not known, or if only lines that are there
    /// twice make the difference.
    pub difference: Rewrite,
    /// Whether the copy is still the one that this device had its log compared with or sent last. `None` if
    /// nothing tells, for example because the last sync was that of an earlier version.
    pub is_copy_own: Option<bool>,
    pub kind: Kind,
}

/// What is known about a log that does not begin with the copy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Events are missing here, and nothing says that anything else differs.
    Lacks,
    /// The two disagree about an event that both should know. A log that only lost some never does.
    Differs,
    /// The log here has every event of the copy as it is there, and the two only differ in lines that repeat an
    /// event. No reader counts those, so nothing is lost on either side.
    Repeats,
    /// Only a sync can tell, and until then there is no count and no cause to name.
    #[default]
    Unknown,
}

impl Kind {
    /// What `rewritten` found out about a log that does not extend the copy.
    pub(super) fn of(difference: Option<Rewrite>) -> Self {
        let Some(difference) = difference else {
            return Self::Repeats;
        };
        let only_gone = Rewrite {
            gone: difference.gone,
            ..Rewrite::default()
        };
        match difference == only_gone {
            true => Self::Lacks,
            false => Self::Differs,
        }
    }
}

impl HeldBack {
    pub(super) fn unknown(is_copy_own: Option<bool>) -> Self {
        Self {
            difference: Rewrite::default(),
            is_copy_own,
            kind: Kind::Unknown,
        }
    }

    /// Whether events are missing here and nothing speaks for another reason than a loss on this device.
    pub fn is_loss(self) -> bool {
        self.is_copy_own != Some(false) && self.kind == Kind::Lacks
    }

    /// Whether the other side may hold an event that is not here. Lines that only repeat one hide none.
    pub fn may_hide_events(self) -> bool {
        self.kind != Kind::Repeats
    }

    /// Whether the user should know although nothing seems to be missing. Somebody may have written the copy who
    /// has no business there, and what differs does not mend itself.
    pub fn is_notable(self) -> bool {
        self.is_copy_own == Some(false) || matches!(self.kind, Kind::Differs | Kind::Repeats)
    }

    /// What is wrong and what to do, in one line. `own` is the ID of this device, if it still has one. Whoever
    /// may have changed the copy must not be helped by it.
    pub fn text(self, own: Option<&str>) -> String {
        const PAGES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/docs");
        // A restore would look for the log of a new device.
        let Some(own) = own else {
            return format!(
                "the ID of this device is gone, because the file device-id is missing or cannot be read. So \
                 nothing tells which log in the sync repository is its own. What helps: \
                 {PAGES}/recovery.md#the-id-of-this-device-is-gone"
            );
        };
        if self.is_loss() {
            let (events, them) = match self.difference.gone {
                0 => ("events".into(), "them"),
                1 => ("1 event".into(), "it"),
                count => (format!("{count} events"), "them"),
            };
            return format!(
                "the repository holds {events} of this device that its log here lacks. Take {them} back with \
                 `buddy sync restore`"
            );
        }
        if self.kind == Kind::Unknown && self.is_copy_own != Some(false) {
            return "the log here may lack events that the sync repository holds, or differ from them. `buddy sync` \
                    compares the two and says what helps"
                .into();
        }
        if self.kind == Kind::Repeats && self.is_copy_own != Some(false) {
            return "the log here has every event of the repository's copy, but some are not there equally often. \
                    Each counts once, so nothing is lost. `buddy sync restore` takes over the lines of the copy, \
                    `buddy sync keep` replaces them, and then this log can be sent again"
                .into();
        }
        let counts = self.counts();
        if self.is_copy_own == Some(true) {
            return format!(
                "the log here was changed since this device sent it{counts}. `buddy sync restore` puts back what \
                 the repository holds, `buddy sync keep` sends the log as it is here. Both show the difference \
                 and ask first"
            );
        }
        // Without a mark, an edit here may be all there is to it.
        let (what, or_edited) = match self.is_copy_own {
            Some(_) => ("is not the one that was sent from here last", ""),
            None => ("differs from the log here", ", the log here was edited"),
        };
        format!(
            "the repository's copy of this device's log {what}{counts}. Possible causes: this data directory came \
             from a backup, a second computer uses the same device ID{or_edited}, or somebody changed the branch \
             device/{own}. `buddy sync restore` takes over the repository's version, `buddy sync keep` replaces it \
             with the log here. Both show the difference and ask first. Which one is right: \
             {PAGES}/sync.md#a-copy-that-is-not-what-this-device-sent"
        )
    }

    /// For example `: 1 event with other content, 2 only there`.
    pub(super) fn counts(self) -> String {
        if self.kind == Kind::Repeats {
            return ": the same events, but some not equally often".into();
        }
        let Rewrite {
            gone,
            changed,
            moved,
            inserted,
        } = self.difference;
        let counts = [
            (changed, "with other content"),
            (moved, "in another place"),
            (gone, "only there"),
            (inserted, "only here among the others"),
        ];
        let counts = counts.into_iter().filter(|(count, _)| *count > 0);
        let mut text = String::new();
        for (i, (count, what)) in counts.enumerate() {
            text += &match (i, count) {
                (0, 1) => format!(": 1 event {what}"),
                (0, _) => format!(": {count} events {what}"),
                _ => format!(", {count} {what}"),
            };
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::super::Outgoing;
    use super::super::tests::{OTHER, held};

    #[test]
    fn each_reason_has_its_text_and_only_a_loss_is_sent_to_the_restore_at_once() {
        let text = |outgoing: Outgoing| match outgoing {
            Outgoing::HeldBack(why) => why.text(Some(OTHER)),
            _ => panic!("{outgoing:?}"),
        };
        for is_copy_own in [Some(true), None] {
            let said = text(held(2, 0, 0, is_copy_own));
            assert_eq!(
                said,
                "the repository holds 2 events of this device that its log here lacks. Take them back with \
                 `buddy sync restore`"
            );
        }
        assert!(
            text(held(1, 0, 0, None))
                .contains("holds 1 event of this device that its log here lacks. Take it")
        );
        let edited = text(held(0, 1, 0, Some(true)));
        assert!(edited.starts_with(
            "the log here was changed since this device sent it: 1 event with other content. "
        ));
        for (why, start) in [
            (
                held(2, 0, 0, Some(false)),
                "the repository's copy of this device's log is not the one that was sent from here last: 2 events \
                 only there. Possible causes: ",
            ),
            (
                held(1, 2, 3, None),
                "the repository's copy of this device's log differs from the log here: 2 events with other content, \
                 1 only there, 3 only here among the others. Possible causes: ",
            ),
            (
                held(0, 0, 0, Some(false)),
                "the repository's copy of this device's log is not the one that was sent from here last. ",
            ),
        ] {
            let said = text(why);
            assert!(said.starts_with(start), "{said}");
            assert!(
                said.contains("`buddy sync keep`")
                    && said.contains(&format!("changed the branch device/{OTHER}. "))
            );
            assert_eq!(said.lines().count(), 1);
        }
    }
}
