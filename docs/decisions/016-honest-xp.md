# 016 — Honest XP

**Status** Proposed

> Nothing of this is implemented. The [open questions for the owner](../progression.md#open-questions-about-honest-xp) come first.

**Decided by the owner on 2026-12-25:** rule set 2 applies to old events too, without a point in time where it begins. So a level may fall once with the update.

XP should be harder to farm, and an edited log should be noticed. It is not meant to make XP comparable between people, because that would take a server.

## Proposal

- **Rule set 2**, still a pure fold over the logs. A turn needs a beginning and a minimum length, and only so many turns and answers count for a session or a device in one UTC day. `buddy level` says what was not counted.
- **A witness.** A device that receives a log compares it with the copy it had, and reports a log that changed its past. It takes the log in all the same.
- **A chain of hashes** through each log is specified, and stays undecided until the witness exists.
- Findings are reported and never change the total. They tell that something is missing or changed, not which line is true.

The [specification](../progression.md#planned--honest-xp) has the rules and their limits.

## Which accepted decisions it would change

- [Decision 004](004-event-logs.md#merge-rules) lets clocks decide only about freshness and expiry, and in one exception about the Buddy. Here the times in the events would also decide what earns XP. Times of different devices are still never compared, and every device still gets the same total.
- [Decision 010](010-xp-from-the-event-logs.md) stays: a fold, and nothing stored. It foresees a new number for new rules.

## What it cannot do

Whoever writes logs by hand can invent devices and days, and each has limits of its own. The rules stop careless loops. On one's own devices, nothing prevents the rest, and level still gates nothing.
