use std::collections::BTreeMap;
use std::fs;

use serde_json::{Value, json};
use tempfile::{TempDir, tempdir};

use crate::witness::Rewrite;

use super::checksum::PRINTS;
use super::lines::is_understood;
use super::merge::Merge;
use super::settle::Look;
use super::*;

pub(super) const OTHER: &str = "00000000-0000-4000-8000-00000000000b";

/// A copy that no transport can read.
const TORN: &str = "torn";

/// Holds copies in memory, as any transport would elsewhere.
#[derive(Default)]
struct Fake {
    copies: BTreeMap<String, Vec<u8>>,
    /// The devices whose logs were read.
    read: Vec<String>,
    sent: usize,
    /// Whether it can tell copies apart. Its marks are the copies themselves.
    has_marks: bool,
    /// Whether a send fails in the middle.
    is_cut_off: bool,
    /// Whether nothing can even be asked.
    is_out_of_reach: bool,
    /// Whether that begins with a send that fails.
    is_lost_then: bool,
    /// Whether a send that fails has arrived.
    arrives: bool,
}

impl Transport for Fake {
    fn refused(&mut self, device: &str) -> io::Result<Option<Vec<u8>>> {
        Ok(self.copies.get(device).cloned())
    }

    fn devices(&mut self) -> io::Result<Vec<String>> {
        if self.is_out_of_reach {
            return Err(io::Error::other("out of reach"));
        }
        Ok(self.copies.keys().cloned().collect())
    }

    fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal> {
        self.read.push(device.into());
        if self.copies[device] == TORN.as_bytes() {
            return Err(Refusal::there(TORN));
        }
        Ok(self.copies[device].clone())
    }

    fn mark(&mut self, device: &str) -> io::Result<Option<String>> {
        let copy = self.copies.get(device).filter(|_| self.has_marks);
        Ok(copy.map(|copy| String::from_utf8_lossy(copy).into()))
    }

    fn send(
        &mut self,
        device: &str,
        log: &[u8],
        announce: &mut dyn FnMut(String) -> io::Result<()>,
    ) -> io::Result<bool> {
        if self.has_marks && self.copies.get(device).is_none_or(|copy| copy != log) {
            announce(String::from_utf8_lossy(log).into())?;
        }
        if self.is_cut_off {
            self.is_out_of_reach |= self.is_lost_then;
            if self.arrives {
                self.copies.insert(device.into(), log.into());
            }
            return Err(io::Error::other("cut off"));
        }
        let old = self.copies.insert(device.into(), log.into());
        let is_new = old.as_deref() != Some(log);
        self.sent += usize::from(is_new);
        Ok(is_new)
    }
}

/// An exchange that nothing stops.
fn exchange(store: &Store, transport: &mut dyn Transport) -> io::Result<(Incoming, Outgoing)> {
    let mut incoming = Incoming::default();
    let go_on = AtomicBool::new(false);
    let mut status = Status::default();
    let outgoing = super::exchange(store, transport, &go_on, &mut incoming, &mut status)?;
    Ok((incoming, outgoing))
}

pub(super) fn held(
    gone: usize,
    changed: usize,
    inserted: usize,
    is_copy_own: Option<bool>,
) -> Outgoing {
    let difference = Rewrite {
        gone,
        changed,
        inserted,
        ..Rewrite::default()
    };
    Outgoing::HeldBack(HeldBack {
        difference,
        is_copy_own,
        kind: Kind::of(Some(difference)),
    })
}

fn store() -> (TempDir, Store) {
    let dir = tempdir().unwrap();
    let store = Store::at(dir.path().join("home"));
    (dir, store)
}

pub(super) fn line(device: &str, id: &str) -> String {
    json!({"v": 1, "id": id, "device": device, "device_label": "old-host.local"}).to_string() + "\n"
}

pub(super) fn log(dir: &TempDir, device: &str) -> Option<String> {
    fs::read_to_string(dir.path().join(format!("home/events/{device}.jsonl"))).ok()
}

#[test]
fn an_exchange_takes_in_only_what_belongs_to_each_other_device() {
    let (dir, store) = store();
    let own = store.device().unwrap();
    store
        .replace_log(&own, line(&own, "1").as_bytes(), |_| {})
        .unwrap();
    let good = line(OTHER, "2");
    // On many disks, a name in capitals would lead to this device's own log.
    let capitals = own.to_uppercase();
    let mut fake = Fake::default();
    for (device, log) in [
        (own.as_str(), line(&own, "forged")),
        (&capitals, line(&capitals, "forged")),
        ("../../escape", line("../../escape", "3")),
        ("copy", line("copy", "4")),
        (
            OTHER,
            format!("{}{good}nonsense\n{{\"device\"", line(&own, "5")),
        ),
    ] {
        fake.copies.insert(device.into(), log.into());
    }
    let incoming = |changed| Incoming {
        received: 1,
        changed,
        refused: Vec::new(),
        pending: Some(Vec::new()),
    };
    let expected = (incoming(1), held(1, 0, 0, None));
    assert_eq!(exchange(&store, &mut fake).unwrap(), expected);
    // No other log was even read. The own one was only compared, and is still there.
    assert_eq!(fake.read, [OTHER, &own]);
    assert_eq!(fake.copies[&own], line(&own, "forged").as_bytes());
    assert_eq!(log(&dir, &own), Some(line(&own, "1")));
    assert_eq!(log(&dir, OTHER), Some(good.clone()));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    let events = dir.path().join("home/events");
    assert_eq!(fs::read_dir(events).unwrap().count(), 2);

    fake.copies.remove(&own);
    let expected = (incoming(0), Outgoing::Sent);
    assert_eq!(exchange(&store, &mut fake).unwrap(), expected);
    let expected = (incoming(0), Outgoing::Unchanged);
    assert_eq!(exchange(&store, &mut fake).unwrap(), expected);
    assert_eq!(fake.sent, 1);

    // Neither a log that is gone nor one without events costs what arrived.
    fake.copies.insert(OTHER.into(), b"nonsense\n".into());
    let (incoming, _) = exchange(&store, &mut fake).unwrap();
    assert_eq!((incoming.received, incoming.refused.len()), (0, 1));
    fake.copies.remove(OTHER);
    exchange(&store, &mut fake).unwrap();
    assert_eq!(log(&dir, OTHER), Some(good));
}

/// The whole log after a loss.
pub(super) fn merged(copy: &str, log: &str) -> String {
    let mut text = incoming_copy(copy.as_bytes(), OTHER);
    text.extend(Merge::new(copy.as_bytes(), OTHER).keep(log.as_bytes()));
    String::from_utf8(text).unwrap()
}

#[test]
fn a_log_that_arrived_was_kept_whatever_the_send_said() {
    let (dir, store) = store();
    let events = dir.path().join("home/events");
    fs::create_dir_all(&events).unwrap();
    fs::write(events.join(format!("{OTHER}.jsonl")), event("1")).unwrap();
    let mut fake = Fake {
        has_marks: true,
        is_cut_off: true,
        ..Fake::default()
    };
    fake.copies.insert(OTHER.into(), event("2").into());
    let mut status = Status::load(&store);
    let look = Look::take(&store, &mut fake, &mut status, OTHER).unwrap();
    let go_on = AtomicBool::new(false);
    let replace = |fake: &mut Fake| settle::replace(&store, fake, &look, &go_on);
    assert_eq!(replace(&mut fake).unwrap_err().to_string(), "cut off");
    fake.arrives = true;
    replace(&mut fake).unwrap();
    assert_eq!(fake.copies[OTHER], look.log);
    let status = Status::load(&store);
    assert!(status.held.is_none() && status.on_its_way.is_none());
}

/// An event that readers count.
pub(super) fn event(id: &str) -> String {
    let event = json!({
        "v": 1, "id": id, "device": OTHER, "device_label": "desk", "at": 1, "host": "claude",
        "session": "s", "project": "web", "kind": "working",
    });
    format!("{event}\n")
}

/// The reason why `extends` may leave out the name.
#[test]
fn what_is_sent_can_be_understood_and_replaces_a_copy_that_cannot() {
    let (dir, store) = store();
    fs::create_dir_all(dir.path().join("home")).unwrap();
    fs::write(dir.path().join("home/device-id"), OTHER).unwrap();
    let whole = event("1");
    let hidden = [
        whole.replace(r#""device_label":"desk","#, ""),
        whole.replace(r#""at":1"#, r#""at":1,"at":1"#),
    ];
    for hidden in &hidden {
        for (log, copy) in [(&whole, hidden), (hidden, &whole), (hidden, hidden)] {
            store.replace_log(OTHER, log.as_bytes(), |_| {}).unwrap();
            let mut fake = Fake::default();
            fake.copies.insert(OTHER.into(), copy.as_bytes().into());
            let (_, outgoing) = exchange(&store, &mut fake).unwrap();
            assert_eq!(outgoing, Outgoing::Sent);
            assert!(is_understood(&fake.copies[OTHER]), "{log}{copy}");
        }
    }
}

#[test]
fn a_log_that_cannot_be_replaced_is_not_reported() {
    let (dir, store) = store();
    let mut fake = Fake::default();
    fake.copies.insert(OTHER.into(), line(OTHER, "1").into());
    exchange(&store, &mut fake).unwrap();
    fake.copies.insert(OTHER.into(), line(OTHER, "2").into());
    // The draft has no place.
    let draft = dir.path().join(format!("home/events/.{OTHER}.new"));
    fs::create_dir(&draft).unwrap();
    let (incoming, _) = exchange(&store, &mut fake).unwrap();
    assert_eq!(incoming.refused.len(), 1);
    assert_eq!(witness::findings(&store), []);
    fs::remove_dir(&draft).unwrap();
    exchange(&store, &mut fake).unwrap();
    assert_eq!(witness::findings(&store).len(), 1);
}

#[test]
fn a_copy_that_cannot_be_read_is_not_replaced() {
    struct Broken;
    impl Transport for Broken {
        fn refused(&mut self, _: &str) -> io::Result<Option<Vec<u8>>> {
            unreachable!()
        }

        fn devices(&mut self) -> io::Result<Vec<String>> {
            Ok(vec![OTHER.into()])
        }
        fn receive(&mut self, _: &str) -> Result<Vec<u8>, Refusal> {
            Err(Refusal::there("it is torn"))
        }
        fn mark(&mut self, _: &str) -> io::Result<Option<String>> {
            Ok(None)
        }
        fn send(
            &mut self,
            _: &str,
            _: &[u8],
            _: &mut dyn FnMut(String) -> io::Result<()>,
        ) -> io::Result<bool> {
            panic!("sent")
        }
    }
    let (dir, store) = store();
    fs::create_dir_all(dir.path().join("home")).unwrap();
    fs::write(dir.path().join("home/device-id"), OTHER).unwrap();
    store
        .replace_log(OTHER, line(OTHER, "1").as_bytes(), |_| {})
        .unwrap();
    let error = exchange(&store, &mut Broken).unwrap_err().to_string();
    assert!(
        error.contains("cannot be read: it is torn. `buddy sync keep`"),
        "{error}"
    );
}

#[test]
fn a_fault_is_remembered_until_the_next_turn_of_its_device_is_over() {
    const GONE: &str = "00000000-0000-4000-8000-000000000001";
    const GOOD: &str = "00000000-0000-4000-8000-000000000002";
    const BAD: &str = "00000000-0000-4000-8000-000000000003";
    const LATE: &str = "00000000-0000-4000-8000-000000000004";
    const LAST: &str = "00000000-0000-4000-8000-000000000005";
    /// A signal comes while the log of `LATE` is read.
    struct Stopped<'a>(&'a AtomicBool);
    impl Transport for Stopped<'_> {
        fn refused(&mut self, _: &str) -> io::Result<Option<Vec<u8>>> {
            unreachable!()
        }

        fn devices(&mut self) -> io::Result<Vec<String>> {
            Ok([GOOD, BAD, LATE, LAST].map(Into::into).into())
        }
        fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal> {
            self.0.store(device == LATE, Ordering::Relaxed);
            match device {
                GOOD => Ok(line(GOOD, "1").into()),
                _ => Err(Refusal::here("new")),
            }
        }
        fn mark(&mut self, _: &str) -> io::Result<Option<String>> {
            Ok(None)
        }
        fn send(
            &mut self,
            _: &str,
            _: &[u8],
            _: &mut dyn FnMut(String) -> io::Result<()>,
        ) -> io::Result<bool> {
            panic!("sent")
        }
    }
    let kept_out = |faults: &[(&str, &str)]| Status {
        kept_out: faults
            .iter()
            .map(|(device, reason)| ((*device).into(), (*reason).into()))
            .collect(),
        ..Status::default()
    };
    let old = [GONE, GOOD, BAD, LATE, LAST].map(|device| (device, "old"));
    let mut status = kept_out(&old);
    // The other side was never reached.
    status.keep_out(&Incoming::default());
    assert_eq!(status, kept_out(&old));

    let (_dir, store) = store();
    let (cancelled, mut incoming) = (AtomicBool::new(false), Incoming::default());
    let mut transport = Stopped(&cancelled);
    let result = super::exchange(
        &store,
        &mut transport,
        &cancelled,
        &mut incoming,
        &mut Status::default(),
    );
    assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
    assert_eq!((incoming.received, incoming.refused.len()), (1, 1));
    status.keep_out(&incoming);
    let expected = [(LATE, "old"), (LAST, "old"), (BAD, "new")];
    assert_eq!(status, kept_out(&expected));
}

#[test]
fn an_exchange_tells_how_many_events_the_other_side_holds() {
    /// Meanwhile, a hook adds these to the log.
    struct Slow<'a>(&'a Store, Fake, Vec<String>);
    impl Transport for Slow<'_> {
        fn refused(&mut self, _: &str) -> io::Result<Option<Vec<u8>>> {
            unreachable!()
        }

        fn devices(&mut self) -> io::Result<Vec<String>> {
            let own = self.0.device()?;
            let mut log = self.0.read_log(&own)?;
            log.extend(self.2.drain(..).flat_map(String::into_bytes));
            self.0.replace_log(&own, &log, |_| {})?;
            self.1.devices()
        }
        fn receive(&mut self, device: &str) -> Result<Vec<u8>, Refusal> {
            self.1.receive(device)
        }
        fn mark(&mut self, device: &str) -> io::Result<Option<String>> {
            self.1.mark(device)
        }
        fn send(
            &mut self,
            device: &str,
            log: &[u8],
            announce: &mut dyn FnMut(String) -> io::Result<()>,
        ) -> io::Result<bool> {
            self.1.send(device, log, announce)
        }
    }
    let (dir, store) = store();
    let own = store.device().unwrap();
    let [one, two] = ["1", "2"].map(|id| line(&own, id));
    let mut slow = Slow(&store, Fake::default(), Vec::new());
    let mut status = Status::default();
    let mut exchange = |late: &[&str]| {
        slow.2 = late.iter().map(|text| (*text).into()).collect();
        let go_on = AtomicBool::new(false);
        let mut incoming = Incoming::default();
        let outgoing =
            super::exchange(&store, &mut slow, &go_on, &mut incoming, &mut status).unwrap();
        (outgoing, status.sent)
    };
    assert_eq!(exchange(&[]), (Outgoing::Empty, 0));
    // Neither a damaged line nor one that is still arriving is sent.
    let sent = exchange(&[&one, "damaged\n", &two, "damaged\n{\"device"]);
    assert_eq!(sent, (Outgoing::Sent, 2));
    assert_eq!(exchange(&[]), (Outgoing::Unchanged, 2));
    fs::remove_file(dir.path().join(format!("home/events/{own}.jsonl"))).unwrap();
    assert_eq!(exchange(&[&one]), (held(1, 0, 0, None), 2));
}

#[test]
fn who_wrote_the_copy_is_known_from_its_mark_and_never_guessed() {
    let (dir, store) = store();
    fs::create_dir_all(dir.path().join("home")).unwrap();
    fs::write(dir.path().join("home/device-id"), OTHER).unwrap();
    let [one, two, three] = ["1", "2", "3"].map(|id| {
        let label = store.device_name(OTHER);
        line(OTHER, id).replace("old-host.local", &label)
    });
    let put = |log: &str| store.replace_log(OTHER, log.as_bytes(), |_| {}).unwrap();
    let sync = |fake: &mut Fake, status: &mut Status| {
        let go_on = AtomicBool::new(false);
        super::exchange(&store, fake, &go_on, &mut Incoming::default(), status)
    };
    let (mut fake, mut status) = (Fake::default(), Status::default());
    fake.has_marks = true;
    let copy = |text: &str| -> Vec<u8> { outgoing_copy(text.as_bytes(), OTHER, "x").unwrap() };
    put(&format!("{one}{two}"));
    assert_eq!(sync(&mut fake, &mut status).unwrap(), Outgoing::Sent);
    assert_eq!((status.sent, status.sending.is_none()), (2, true));
    // A loss, and an edit here.
    put(&two);
    assert_eq!(
        sync(&mut fake, &mut status).unwrap(),
        held(1, 0, 0, Some(true))
    );
    put(&format!("{one}{three}{two}"));
    assert_eq!(
        sync(&mut fake, &mut status).unwrap(),
        held(0, 0, 1, Some(true))
    );
    // Somebody added an event, took one out or changed one.
    put(&format!("{one}{two}"));
    for (forged, expected) in [
        (format!("{one}{two}{three}"), held(1, 0, 0, Some(false))),
        (two.clone(), held(0, 0, 1, Some(false))),
        (two.replace("}", ",\"at\":7}"), held(0, 1, 1, Some(false))),
    ] {
        fake.copies.insert(OTHER.into(), copy(&forged));
        assert_eq!(sync(&mut fake, &mut status).unwrap(), expected, "{forged}");
    }
    // What is no event there says nothing about the rest.
    let damaged = format!("garbage\n{two}");
    fake.copies.insert(OTHER.into(), damaged.into());
    let found = sync(&mut fake, &mut status).unwrap();
    assert_eq!(found, held(0, 0, 1, Some(false)));

    // The send seems to fail, but the copy arrives.
    fake.copies.insert(OTHER.into(), copy(&one));
    fake.is_cut_off = true;
    assert!(sync(&mut fake, &mut status).is_err());
    assert_eq!(Status::load(&store).sending, status.sending);
    fake.is_cut_off = false;
    let arrived = status.sending.clone().unwrap();
    fake.copies.insert(OTHER.into(), arrived.into());
    put(&one);
    assert_eq!(
        sync(&mut fake, &mut status).unwrap(),
        held(1, 0, 0, Some(true))
    );

    // An event only here is among the others also if one of them moved.
    put(&format!("{two}{three}{one}"));
    fake.copies
        .insert(OTHER.into(), copy(&format!("{one}{two}")));
    let found = sync(&mut fake, &mut status).unwrap();
    let Outgoing::HeldBack(why) = found else {
        panic!("{found:?}");
    };
    assert_eq!((why.difference.moved, why.difference.inserted), (1, 1));
    put(&one);
    fake.copies
        .insert(OTHER.into(), copy(&format!("{one}{two}")));

    // Nothing is known after an update or another setup, nor from a transport without marks.
    let mut fresh = Status::default();
    assert_eq!(sync(&mut fake, &mut fresh).unwrap(), held(1, 0, 0, None));
    fake.has_marks = false;
    assert_eq!(sync(&mut fake, &mut status).unwrap(), held(1, 0, 0, None));
    put(&format!("{one}{two}{three}"));
    assert_eq!(sync(&mut fake, &mut status).unwrap(), Outgoing::Sent);
    assert_eq!((status.sent, status.mark), (3, None));
}

/// Every state that a sync can leave, and every change of the log until the next one. Then that sync says
/// what was true.
#[test]
fn between_two_syncs_nothing_untrue_is_said_about_the_log() {
    const CHANGES: [&str; 15] = [
        "nothing",
        "event added",
        "last of the copy put at the end",
        "unreadable event added readably",
        "last line gone",
        "first line gone",
        "gone and added",
        "line repeated",
        "repeats gone",
        "edited",
        "swapped",
        "as the copy",
        "emptied",
        "ID gone",
        "new ID",
    ];
    // Nothing (.), lacks (L), differs (D), repeats (R) or unknown (?), then the number of events that differ
    // if it is named, and ! if the copy is not from here.
    const TABLE: [(&str, &str); 34] = [
        ("sent", ". . . . L L ? R . ? ? . L ? ."),
        ("sent with a repeat", ". . . . L R ? R R ? R . L ? ."),
        ("lacks", "L1 ? . L L L L L L1 L L . L ? ."),
        ("lacks two", "L2 L L L L L L L L2 L2 L2 . L ? ."),
        ("lacks all", "L3 L L L L3 L3 L L3 L3 L3 L3 . L3 ? ."),
        ("set up again, failed", "L2 L L L L L L L L2 L2 L2 . L ? ."),
        ("other prints", ". . . . ? ? . . . . . . ? ? ."),
        ("differs", "D1 ? ? ? L L ? ? D1 ? ? . L ? ."),
        ("repeats here", "R R R ? L . ? R . ? . . L ? ."),
        (
            "repeats there, with a repeat",
            "R R R ? L L ? . R ? ? . L ? .",
        ),
        (
            "foreign, more",
            "L1! ?! . L! L! L! L! L! L1! L! L! . L! ? .",
        ),
        (
            "foreign, other",
            "D1! ?! ?! ?! L! L! ?! ?! D1! ?! ?! . L! ? .",
        ),
        (
            "foreign, no name",
            "D1! ?! ?! ?! L! L! ?! ?! D1! ?! ?! . L! ? .",
        ),
        (
            "foreign, repeats",
            "R! R! R! ?! L! L! ?! . R! ?! ?! . L! ? .",
        ),
        ("failed before", ". . . . L L ? R . ? ? . L ? ."),
        ("failed before, lacks", "L1 ? . L L L L L L1 L L . L ? ."),
        ("failed after, not arrived", ". . . . ? ? ? ? . ? ? ? L ? ."),
        ("failed after, arrived", ". . . . ? ? ? ? . ? ? . L ? ."),
        ("failed after a repair", ". . . . ? ? ? ? . ? ? ? L ? ."),
        (
            "branch deleted, failed after",
            ". . . . ? ? ? ? . ? ? ? ? ? .",
        ),
        ("restored", ". . . . L L ? R . ? ? . L ? ."),
        ("no record", ". . . . . . . . . . . . . . ."),
        ("old", ". . . . ? ? . . . . . . ? ? ?"),
        ("old, with a repeat", ". . . . ? ? . . ? . . . ? ? ?"),
        ("old, lacks", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ?"),
        ("kept", ". . . . L L ? R . ? ? . L ? ."),
        (
            "kept, failed",
            "L2! L! L! L! L! L! L! L! L2! L! L! . L! ? .",
        ),
        ("kept, not known", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ."),
        ("kept, arrived", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ."),
        ("kept from torn", ". . . . L L ? R . ? ? . L ? ."),
        ("kept from torn, failed", ". . . . L L ? R . ? ? L L ? ."),
        ("kept from torn, not known", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ."),
        ("kept from torn, arrived", "? ? ? ? ? ? ? ? ? ? ? ? ? ? ."),
        (
            "kept from torn at first, not known",
            "? ? ? ? ? ? ? ? ? ? ? ? ? ? .",
        ),
    ];
    let [one, two, three, late, forged] =
        ["1", "2", "3", "late", "forged"].map(|id| line(OTHER, id));
    let whole = format!("{one}{two}{three}");
    let edit = |log: &str| log.replacen("}", ",\"at\":7}", 1);
    let mut table = Vec::new();
    for (state, _) in TABLE {
        let mut row = Vec::new();
        for change in CHANGES {
            let (dir, store) = store();
            let home = dir.path().join("home");
            fs::create_dir_all(&home).unwrap();
            fs::write(home.join("device-id"), OTHER).unwrap();
            store.set_sync_setup(b"{}").unwrap();
            let put = |log: &str| {
                store.replace_log(OTHER, log.as_bytes(), |_| {}).unwrap();
            };
            let mut fake = Fake {
                has_marks: true,
                ..Fake::default()
            };
            let sync = |fake: &mut Fake| {
                let (go_on, mut status) = (AtomicBool::new(false), Status::load(&store));
                let result =
                    super::exchange(&store, fake, &go_on, &mut Incoming::default(), &mut status);
                status.save(&store).unwrap();
                result
            };
            let copy = |log: &str| outgoing_copy(log.as_bytes(), OTHER, "x").unwrap();
            let forge = |fake: &mut Fake, log: &str| {
                fake.copies.insert(OTHER.into(), copy(log));
            };
            let old_record = |is_held_back: bool| {
                let record = json!({"sent": 3, "is_held_back": is_held_back});
                store
                    .set_sync_status(record.to_string().as_bytes())
                    .unwrap();
            };
            let twice = format!("{one}{whole}");
            put(if state.contains("with a repeat") {
                &twice
            } else {
                &whole
            });
            if state != "no record" && !state.contains("at first") {
                assert_eq!(sync(&mut fake).unwrap(), Outgoing::Sent);
            }
            match state {
                "sent" | "sent with a repeat" | "no record" => {}
                "lacks" | "failed before, lacks" | "restored" | "old, lacks" => {
                    put(&format!("{one}{two}"));
                    sync(&mut fake).unwrap();
                }
                "lacks two" | "set up again, failed" => {
                    put(&one);
                    sync(&mut fake).unwrap();
                }
                "lacks all" => {
                    fs::write(home.join(format!("events/{OTHER}.jsonl")), "").unwrap();
                    sync(&mut fake).unwrap();
                }
                // Another build worked them out in another way.
                "other prints" => {
                    let record = store.sync_status().unwrap().unwrap();
                    let mut record: Value = serde_json::from_slice(&record).unwrap();
                    record["prints"] = json!(PRINTS + 1);
                    record["seen"]["events"]["digest"] = json!(7);
                    store
                        .set_sync_status(record.to_string().as_bytes())
                        .unwrap();
                }
                "differs" => {
                    put(&edit(&whole));
                    sync(&mut fake).unwrap();
                }
                "repeats here" => {
                    put(&twice);
                    sync(&mut fake).unwrap();
                }
                "repeats there, with a repeat" => {
                    put(&whole);
                    sync(&mut fake).unwrap();
                }
                "foreign, more" => {
                    forge(&mut fake, &format!("{whole}{forged}"));
                    sync(&mut fake).unwrap();
                }
                "foreign, other" => {
                    forge(&mut fake, &edit(&whole));
                    sync(&mut fake).unwrap();
                }
                // It says the same as the one here, but readers skip it.
                "foreign, no name" => {
                    let start = event("0");
                    put(&format!("{start}{whole}"));
                    let nameless = start.replace("\"device_label\":\"desk\",", "");
                    assert_ne!(nameless, start);
                    let there = [nameless.into_bytes(), copy(&twice)].concat();
                    fake.copies.insert(OTHER.into(), there);
                    sync(&mut fake).unwrap();
                }
                "foreign, repeats" => {
                    forge(&mut fake, &twice);
                    sync(&mut fake).unwrap();
                }
                "failed after, not arrived" | "failed after, arrived" => {
                    put(&format!("{whole}{late}"));
                    fake.is_cut_off = true;
                    assert!(sync(&mut fake).is_err());
                    fake.is_cut_off = false;
                    if state.ends_with(", arrived") {
                        forge(&mut fake, &format!("{whole}{late}"));
                    }
                }
                "failed after a repair" => {
                    put(&one);
                    sync(&mut fake).unwrap();
                    put(&format!("{whole}{late}"));
                    fake.is_cut_off = true;
                    assert!(sync(&mut fake).is_err());
                    fake.is_cut_off = false;
                }
                "branch deleted, failed after" => {
                    put(&format!("{one}{two}"));
                    sync(&mut fake).unwrap();
                    fake.copies.clear();
                    fake.is_cut_off = true;
                    assert!(sync(&mut fake).is_err());
                    fake.is_cut_off = false;
                }
                // Somebody else wrote the copy, or the log here was edited, and the user keeps the log here.
                state if state.starts_with("kept") => {
                    if state == "kept" {
                        put(&edit(&whole));
                    } else if state.contains("torn") {
                        fake.copies.insert(OTHER.into(), TORN.into());
                    } else {
                        forge(&mut fake, &format!("{one}{forged}{two}{three}{late}"));
                    }
                    let (is_done, is_lost) = (
                        !state.contains(", "),
                        state.ends_with("not known") || state.ends_with("arrived"),
                    );
                    let mut status = Status::load(&store);
                    let look = Look::take(&store, &mut fake, &mut status, OTHER).unwrap();
                    assert_eq!(look.why.is_none(), state.contains("torn"));
                    status.save(&store).unwrap();
                    let before = held_back(&store);
                    fake.is_cut_off = !is_done;
                    fake.is_lost_then = is_lost;
                    let go_on = AtomicBool::new(false);
                    let result = settle::replace(&store, &mut fake, &look, &go_on);
                    assert_eq!(result.is_ok(), is_done);
                    if let Err(e) = result {
                        let said = e.to_string().contains("The next `buddy sync` tells");
                        assert_eq!(said, is_lost, "{e}");
                    }
                    // One that surely failed leaves nothing behind.
                    if !is_done && !is_lost {
                        assert_eq!(held_back(&store), before);
                    }
                    fake.is_cut_off = false;
                    fake.is_out_of_reach = false;
                    if state.ends_with("arrived") {
                        fake.copies.insert(OTHER.into(), look.log);
                    }
                }
                "failed before" => {}
                "old" => old_record(false),
                "old, with a repeat" => {
                    let record = json!({"sent": 4});
                    store
                        .set_sync_status(record.to_string().as_bytes())
                        .unwrap();
                }
                _ => panic!("{state}"),
            }
            match state {
                // As `restore` leaves it.
                "restored" => {
                    // The copy gained an event since.
                    let more = format!("{whole}{forged}");
                    forge(&mut fake, &more);
                    put(&more);
                    let mut status = Status::load(&store);
                    let mark = String::from_utf8(copy(&more)).unwrap();
                    status.took_over(&copy(&more), Some(mark), OTHER);
                    status.save(&store).unwrap();
                }
                "old, lacks" => old_record(true),
                "failed before" | "failed before, lacks" | "set up again, failed" => {
                    if state.starts_with("set up") {
                        let status = Status::load(&store).without_attempts();
                        status.save(&store).unwrap();
                    }
                    fake.is_out_of_reach = true;
                    assert!(sync(&mut fake).is_err());
                    fake.is_out_of_reach = false;
                }
                _ => {}
            }

            let log = String::from_utf8(store.read_log(OTHER).unwrap()).unwrap();
            let lines: Vec<&str> = log.split_inclusive('\n').collect();
            let first = lines.first().copied().unwrap_or_default();
            let rest = lines.get(1..).unwrap_or_default().concat();
            let start = lines[..lines.len().saturating_sub(1)].concat();
            let there = fake.copies.get(OTHER).cloned().unwrap_or_default();
            match change {
                "nothing" => {}
                "event added" => put(&format!("{log}{}", line(OTHER, "new"))),
                // `line` writes none that readers understand.
                "unreadable event added readably" => put(&format!("{log}{}", event("1"))),
                "last of the copy put at the end" => {
                    let there = std::str::from_utf8(&there).unwrap();
                    let last = there.split_inclusive('\n').next_back().unwrap_or_default();
                    put(&format!("{log}{last}"));
                }
                "last line gone" => put(&start),
                "first line gone" => put(&rest),
                "gone and added" => {
                    put(&format!("{}{}", start, line(OTHER, "new")));
                }
                "line repeated" => put(&format!("{}{log}", first)),
                "repeats gone" => put(&log.replace(&format!("{one}{one}"), &one)),
                "edited" => put(&log.replace("\"2\"", "\"2\",\"more\":1")),
                "swapped" => put(&format!("{}{}", rest, first)),
                "as the copy" => put(std::str::from_utf8(&there).unwrap()),
                "emptied" => fs::write(home.join(format!("events/{OTHER}.jsonl")), "").unwrap(),
                "ID gone" => fs::remove_file(home.join("device-id")).unwrap(),
                "new ID" => {
                    fs::write(home.join("device-id"), OTHER.replace("0b", "0c")).unwrap();
                }
                _ => panic!("{change}"),
            }
            let said = held_back(&store);
            // The commands of sync say the same as `buddy status`, `hatch`, `rename` and `species`, which ask that
            // function.
            let agrees = |said: Option<HeldBack>, place: &str| {
                let (text, is_well) = report(&store, "x", 0);
                let has_failed = Status::load(&store).failures > 0;
                assert_eq!(is_well, said.is_none() && !has_failed, "{place}: {text}");
                let why = said.map(|why| why.text(store.known_device().as_deref()));
                let line = why.map(|why| format!(": {why}."));
                assert!(
                    line.is_none_or(|line| text.contains(&line)),
                    "{place}: {text}"
                );
            };
            agrees(said, &format!("{state}, {change}"));
            row.push(said.map_or(".".into(), |why| {
                let Rewrite {
                    gone,
                    changed,
                    moved,
                    inserted,
                } = why.difference;
                let kind = match why.kind {
                    Kind::Lacks => "L",
                    Kind::Differs => "D",
                    Kind::Repeats => "R",
                    Kind::Unknown => "?",
                };
                let count = Some(gone + changed + moved + inserted).filter(|&count| count > 0);
                let count = count.map(|count| count.to_string()).unwrap_or_default();
                let foreign = if why.is_copy_own == Some(false) {
                    "!"
                } else {
                    ""
                };
                format!("{kind}{count}{foreign}")
            }));
            if change == "ID gone" {
                continue;
            }

            // No sync can compare such a copy, so it changes nothing about what is known.
            if fake
                .copies
                .get(OTHER)
                .is_some_and(|copy| copy == TORN.as_bytes())
                && change != "new ID"
            {
                assert!(sync(&mut fake).is_err());
                assert_eq!(held_back(&store), said, "{state}, {change}");
                if state.ends_with("not known") {
                    assert_eq!(said, Some(HeldBack::unknown(None)));
                }
                // Somebody mends the branch.
                forge(&mut fake, &whole);
            }
            let truth = match sync(&mut fake).unwrap() {
                Outgoing::HeldBack(why) => Some(why),
                _ => None,
            };
            let place = format!("{state}, {change}: {said:?}, but {truth:?}");
            // After it, all of them know as much as the sync that has just told it.
            assert_eq!(held_back(&store), truth, "{place}");
            agrees(truth, &place);
            // Only a record that cannot tell may doubt a log that will be sent.
            let is_unsure = state.starts_with("old")
                || state.contains("failed after")
                || state.starts_with("kept")
                    && (state.ends_with("not known") || state.ends_with("arrived"));
            assert!(truth.is_some() || said.is_none() || is_unsure, "{place}");
            let Some(said) = said else {
                // Without any record, or only an old one, silence says nothing.
                let is_known =
                    !matches!(state, "no record" | "other prints") && !state.starts_with("old");
                assert!(truth.is_none() || !is_known, "{place}");
                continue;
            };
            if said.kind == Kind::Unknown {
                assert_eq!(said.difference, Rewrite::default(), "{place}");
                continue;
            }
            let truth = truth.expect(&place);
            match said.kind {
                // Something else may differ too, but that much is certain.
                Kind::Lacks if said.difference == Rewrite::default() => {
                    assert!(truth.difference.gone > 0, "{place}");
                }
                _ => assert_eq!(
                    (said.kind, said.difference),
                    (truth.kind, truth.difference),
                    "{place}"
                ),
            }
            assert!(
                said.is_copy_own
                    .is_none_or(|own| truth.is_copy_own == Some(own)),
                "{place}"
            );
        }
        table.push((state, row.join(" ")));
    }
    let expected =
        TABLE.map(|(state, row)| (state, row.split_whitespace().collect::<Vec<_>>().join(" ")));
    assert_eq!(table, expected, "{table:#?}");
}

#[test]
fn logs_that_are_too_large_or_too_many_are_refused() {
    let (dir, store) = store();
    let mut fake = Fake::default();
    let mut large = line(OTHER, "1").into_bytes();
    large.resize(LARGEST_LOG as usize + 1, b'\n');
    fake.copies.insert(OTHER.into(), large);
    let (incoming, outgoing) = exchange(&store, &mut fake).unwrap();
    assert_eq!(incoming.refused.len(), 1);
    assert_eq!(outgoing, Outgoing::Empty);
    assert_eq!(log(&dir, OTHER), None);

    fake.copies.clear();
    fake.read.clear();
    for n in 0..=MOST_DEVICES {
        let device = format!("00000000-0000-4000-8000-{n:012}");
        fake.copies
            .insert(device.clone(), line(&device, "1").into());
    }
    assert!(exchange(&store, &mut fake).is_err());
    assert!(fake.read.is_empty());
    assert!(!dir.path().join("home/events").exists());
    fake.copies.pop_last();
    let (incoming, _) = exchange(&store, &mut fake).unwrap();
    assert_eq!(incoming.received, MOST_DEVICES);
}

#[test]
fn a_log_too_large_to_send_still_lets_others_in() {
    let (dir, store) = store();
    let own = store.device().unwrap();
    let padding = "x".repeat(LARGEST_LOG as usize);
    let large = json!({"device": own, "padding": padding}).to_string() + "\n";
    store.replace_log(&own, large.as_bytes(), |_| {}).unwrap();
    let mut fake = Fake::default();
    fake.copies.insert(OTHER.into(), line(OTHER, "1").into());
    assert!(exchange(&store, &mut fake).is_err());
    assert_eq!(fake.sent, 0);
    assert!(log(&dir, OTHER).is_some());
}
