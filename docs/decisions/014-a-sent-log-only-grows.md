# 014 — A sent log only grows

**Status** Accepted

A device has one writer for its log, and the [git transport](007-sync-transports.md) replaced the copy of it with every send. So a log that had lost something, for example because the file was deleted, replaced a longer copy that may have been the last one.

**Before a device sends its log, it compares it with the copy the repository holds, and sends only if its log begins with every event of that copy.** `exchange` decides this once for every transport.

- Events are compared one by one, in their order and with all their fields, as they are written. Only the device's name does not count, because [every copy carries the current one](../sync.md#labels) in all lines.
- Lines that are no events of this device do not count, on either side. Buddy never sends such lines.
- A last line without a line break does not count in the log of the device, because it may still be on its way. In the copy it counts.
- The same content is no change, and nothing is sent.
- A copy that is there but cannot be read is not replaced either.

If the log lacks something, the copy stays, and `buddy sync` and `buddy sync status` say so. This is no failure of the transport, so the logs of other devices arrive as often as before.

## The way back

`buddy sync restore` puts all events of the copy first, as they are there, and after them those that only this device has, in their order. An event with the same ID on both sides counts once, as the copy has it. The log from before is kept in a file of its own. The result extends the copy, so it is sent like any other.

Nobody has to choose which side wins, because every event of both stays. Only of one that was edited, the version of the copy wins, and the other is in the kept file. The user has to ask for it, because this is the one time that a device takes its own log from the repository, and [whoever can write there](../sync.md#open-questions) could have changed it.

There is no command that gives up what the repository holds. Who wants that deletes the device's branch in the repository.

While the log is rebuilt, a hook that records an event waits for it. Both use `log.lock`, which events share among themselves.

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
- Whoever can write to the repository can still delete or change what is there.
