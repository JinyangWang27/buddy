# 016 — Honest XP

**Status** Accepted

> Rule set 2 and the witness are implemented. It extends [decision 004](004-event-logs.md#merge-rules).

XP should be harder to farm, and an edited log should be noticed. It is not meant to make XP comparable between people, because that would take a server.

## Who decided

**The owner, on 2026-12-25:** rule set 2 applies to old events too, without a point in time where it begins. So a level may fall once with the update.

**On the owner's behalf on 2026-12-25, and the owner may overrule it:** everything else on this page. The details in the specification, such as the 30 days for which a finding is shown, were decided in the same way.

## Decision

- **Rule set 2**, still a pure fold over the logs. A turn needs a beginning and at least 5 seconds. In one UTC day, 100 turns of a session count, and 300 turns and 100 answers of a device. The values were checked against a log of real use, and may change with a new rule set number. `buddy level` says what was not counted.
- **Work that a program began counts**, under the same limits. Buddy cannot tell it apart reliably: the field `source` in the payload of Claude Code may be missing and is untried, and its value `system` covers the user's own background work. Leaving out honest automation is worse than letting a slow loop earn a capped amount. If `source` proves reliable, it may later tighten a limit for such turns, and never set them to zero.
- **A witness.** A device that receives a log compares it with the copy it had, and reports a log that changed its past. It takes the log in all the same, and the total stays.
- **No chain of hashes** through each log. The witness covers what is changed after a sync. What a chain would add is a single device and the time before the first sync, where the owner of the device can rebuild it anyway. The [specification](../progression.md#considered-a-chain-in-each-log) has the costs.
- **Rule set 2 comes early and the witness later.** Both have to be there before mastery, which adds something worth farming.

The [specification](../progression.md#honest-xp) has the rules and their limits.

## What it changes

- [Decision 004](004-event-logs.md#merge-rules) lets clocks decide only about freshness and expiry, with one exception for the Buddy. **Now the times in the events also decide which turns and answers count.** Only times of one device are compared with each other, and all devices still get the same total.
- [Decision 010](010-xp-from-the-event-logs.md) stays: a fold, and nothing stored. It foresees a new number for new rules.

## What it cannot do

Whoever writes logs by hand can invent devices and days, and each has limits of its own. The rules stop careless loops. On one's own devices, nothing prevents the rest, and level still gates nothing but looks: [one change of species](011-identity-from-the-event-logs.md#later-changes) and the [size of the pet on the desktop](033-sizes-by-level.md).
