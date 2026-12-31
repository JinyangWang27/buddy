# 014 — A sent log only grows

**Status** Accepted, extended by [018](018-an-owner-may-replace-the-copy.md): the owner of a log may replace the copy on purpose

A device has one writer for its log, and the [git transport](007-sync-transports.md) replaced the copy of it with every send. So a log that had lost something, for example because the file was deleted, replaced a longer copy that may have been the last one.

**Before a device sends its log, it compares it with the copy the repository holds, and sends only if its log begins with every event of that copy.** `exchange` decides this once for every transport.

- Events are compared one by one, in their order and with all their fields. A text counts for what it says, as for readers, so `"\u0061"` is `"a"`. Other values count as they are written. Only the device's name does not count, because [every copy carries the current one](../sync.md#labels) in all lines. Nor does it count here whether a line of the copy has a name, or a field twice. Readers skip such a line, but Buddy never sends one: what it sends has one name in each line and each field once. If the copy holds one, somebody else wrote it, and the next send puts it right. The [witness](../progression.md#another-device-as-a-witness) does look at that, because it compares what others sent.
- Lines that are no events of this device do not count, on either side. Buddy never sends such lines.
- A last line without a line break does not count in the log of the device, because it may still be on its way. In the copy it counts.
- The same content is no change, and nothing is sent.
- A copy that is there but cannot be read is not replaced either.

If the log lacks something, the copy stays, and `buddy sync` and `buddy sync status` say so. They also say if [the copy is not the one this device sent](../sync.md#a-copy-that-is-not-what-this-device-sent), because then the way back below may be the wrong one. This is no failure of the transport, so the logs of other devices arrive as often as before.

## The way back

`buddy sync restore` puts all events of the copy first, as they are there, and after them those that only this device has, in their order. An event with the same ID on both sides counts once, as the copy has it. IDs are compared as readers compare them, however they are spelled. The log from before is kept in a file of its own. The result extends the copy, so it is sent like any other.

Nobody has to choose which side wins, because every event of both stays. Only of one that was edited, the version of the copy wins, and the other is in the kept file. The user has to ask for it, because this is the one time that a device takes its own log from the repository, and [whoever can write there](../sync.md#open-questions) could have changed it.

This decision had no command that gives up what the repository holds. Who wanted that had to delete the device's branch. Since [decision 018](018-an-owner-may-replace-the-copy.md) there is `buddy sync keep`, and a restore asks first if more differs than missing events or the copy is known to be another one.

**A signal** stops it before the log is replaced, and then the log and the kept file are as they were. Or it comes after that, and then the log is whole again and the next sync sends it. The message says which. Either way, the restore begins no other exchange.

### Events that come meanwhile

Hooks go on recording while the log is rebuilt. A hook must not hang, and no event may get lost.

- **Without a lock**, the copy is fetched, the new log is worked out, written to a draft and flushed to the disk, and the old one is kept aside.
- **Under `log.lock`**, the old log is read again, what was added since goes into the draft, and the draft takes its place. This does not depend on the network, and hardly on the size: 3 ms for 100,000 events (23 MB) on a Mac mini. If the log was edited or cut off meanwhile, it is not replaced, and the command fails. Nothing is flushed here, because that can take long on a busy disk. What was added in this moment is as safe from a power cut as any event a hook has just written.
- An event takes the same lock, shared with other events, and waits up to 200 ms for it. **If it does not get it, for whatever reason, it is written all the same.** Then the hook reads the log again and writes the event once more if it is not there. It looks again after that too, and writes it three more times at most. While the draft takes the place of the log, macOS can say for a moment that there is no log, so opening it is tried again.
- The restore for its part looks into the old log once more after it was replaced, and carries over what it finds.

So whichever of the two comes last finds the event. If both do, it is in the log twice. The hook looks for the ID of the event and not for a replaced file, because Windows has no reliable sign of one.

**An event that is there twice counts once**, where it came first. All folds read the logs through `in_order`, which sees to that, and so does the search for the last state of a session. The comparison before a send goes line by line, so a repeated line is a line like any other. That can hold back a log that lacks nothing, after somebody edited it by hand, and then [Buddy says so](../sync.md#lines-that-only-repeat-an-event). The way back keeps the lines of the copy as they would be sent, and adds no event the copy has. The one exception is an event that readers understand here but not in the copy: its line is added, because it is the only one that counts.

## Still one replaced commit

The push named no commit before, only `--force`. Now it says which commit it replaces, with `--force-with-lease=BRANCH:COMMIT`, and that is the one whose log was compared. If the remote holds another one by then, git refuses, and the next sync compares again.

**Commits that build on each other** would let the server refuse a push that rewrites them. That was not chosen:

- It does not protect the log. A new commit can hold a shorter file. The comparison is needed anyway.
- After `buddy device-name`, every line changes. So the file does not only grow, although the events do.
- Names a device had before would stay in the history for good.
- The history would grow with every event, in the repository and on every device that fetches it.

What it would add is a way to find old states in the repository after a fault in Buddy.

## Limits

- A Buddy from before this decision still replaces the copy, on the device where it runs.
- Events that were never sent exist only on the device. Nothing brings them back.
- If a restore is killed in the moment between replacing the log and its last look into the old one, an event that was written without the lock right before that is lost. One that had the lock is not.
- An event that was written without the lock is lost if the log is replaced four times while it is being written, once after each time it was added. It takes that many restores in a row, and somebody runs each by hand. The hook then says on stderr that the event may be lost, `buddy watch` says it in the view, and any other command fails with that. The entries that `buddy connect` writes drop the stderr of a hook, so there nobody sees it. If the log cannot be read right after the event was written, nobody can tell, and nothing is said.
- Two events can change places in the log if a restore holds the lock for more than the 200 ms that a hook waits, for example on a very slow disk. One hook then writes to the old log after its last reading, another one to the new log, and only then the restore carries over the first event. If both belong to one session, it can look busy or waiting although it has ended. Its next event corrects that. Without one, it stops counting as busy after 10 minutes and as waiting after 12 hours. Nothing is lost, but the order stays, and XP can differ by that one turn or answer. Closing this gap would take another agreement between hooks and the restore, with gaps of its own.
- If the restored log is above 32 MiB, it stays on the device whole, but [can no longer be sent](../sync.md#the-contract-of-a-transport).
- Whoever can write to the repository can still delete or change what is there.
