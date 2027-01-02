# 042 — A lifetime of tokens

**Status** Accepted. Built as decided here, except for what stands under [later](#left-for-later).

Agents delete old sessions, Claude Code after 30 days. So `buddy tokens`, as [decision 041](041-tokens-from-ccusage.md) built it, shows what is left and no lifetime. ccusage has no memory either. Something has to write the counts down while the sessions are there, and the devices of one user have to agree on the sum.

## Who decided

**The owner, on 2027-01-02:** that Buddy may keep the counts of each day once the user has turned that on, that they go into the event log and so sync, that no cost is kept, and that tokens earn no XP, as [decision 010](010-xp-from-the-event-logs.md) says. For the rules of counting: that equal totals alone never make two histories one, that the version of ccusage and the completeness of the transcripts are told apart when devices are merged, and that the warning of ccusage and the choice of the highest total must not contradict each other. That known limits of the estimate are written down rather than worked around, and that it stays simple and deterministic.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page.

## Decision

1. **Off until `buddy tokens on`**, which says first what is read, stored and synced, and asks. `buddy tokens off` stops it and leaves what is stored.
2. **One event of the kind `used` for each agent and finished day in UTC**, in the log of the device that counted. It holds [the whole count of that day](../domain-model.md#the-tokens-of-a-day) and never a difference, so each event means something by itself, and one that is missing or there twice spoils no other.
3. **A total of the day, and inside it a number for each session.** The total of a day stays right when a session is forked and its original is deleted, and a ledger by session does not: the shared part would stand there under both names. The number for each session is only there to find what two devices share on that day.
4. **Of one device's records of a day, the one of the newest ccusage counts, and of those the highest.** A day is recorded again only if the new count would win by that rule, and only while every session of the record is still there and reaches as far as before. A record without its sessions names none that could be missing. So one that counts more takes its place, and also one of a newer version that counts the same and does know the sessions, but never one that counts less.
5. **While ccusage warns that it may count usage of an agent twice, no recorded day of that agent is raised.** A new day is still recorded, because one orphaned fork would otherwise stop an agent for good. ccusage is asked once for all days and then once for each, and a transcript can go in between. So a warning with either answer counts.
6. **The days of all devices are added, and only a session that several of them have counts once.** Of its copies, the most complete one counts, which is the one that was last active later on that day. Between equally complete ones, the newest ccusage counts, and then the highest number. A copy of which ccusage does not say when it was last active comes after the others, and among such copies the highest number counts.
7. **The event ID decides between what is equal in everything else,** and for two copies of a session the ID of the device. So neither the order of the events nor of the logs matters, nor copies of either.
8. **Nothing wakes up for it.** The event belongs to no session. It earns nothing, leaves no bottle and does not end a nap.
9. **The rules are in `events::tokens`**, where they need no clock, no file and no ccusage. `agent::tokens` asks ccusage and writes.
10. **`buddy tokens off` is final.** Whoever stores a day or turns storing on or off looks at the switch and writes under one lock, `tokens.lock`. While ccusage is asked for a day, nobody holds it, and what was recorded meanwhile is read again before the day is written. Only `buddy tokens on` holds it while ccusage counts. So an `off` that comes meanwhile waits and has the last word, and a second `on` is refused.

## Why these rules

**They never ask for opposite things.** An earlier draft had a record under a warning "only go down", while reading took the highest count of a version. A lower count of the same version would then have been written and never counted. Now there is one order, and both sides use it: a lower count can only come from a newer version, which wins by being newer, and the warning only ever stops a higher one. A test goes through every combination.

**A version says how something was counted, and not how much was there.** The newest version used to win between devices too. But a device with the newest ccusage can hold a copy of a session from noon, while the session went on elsewhere until night. So each session also says how far into the day it reached, and that is compared first. A device with itself needs no such comparison, because it records a day again only if it still finds all of it.

**Equal totals prove nothing.** Taking two days with the same total for one helped in a case that cannot be told from chance: where a home folder was copied, and ccusage gave the part that two forks share to another session on each device. Without that rule, such histories come out up to 9.5 % too high instead of 4.9 %, and up to 14.6 % instead of 1.1 % if the sessions go on for weeks on both. Real usage is never dropped for a coincidence in return.

**Can a correction be told from deleted transcripts?** Mostly. Deleting takes whole sessions or their end away. If every session of the record is there and reaches as far as before, and a newer version counts less, that is a correction. Simply taking the latest answer lost 21 to 32 % in the simulation.

## How far off it can be

Measured with the real ccusage 20.1.8 on made-up histories of Claude Code: 75 days, transcripts deleted after 30, four histories for each share of forks, which was none, one in twenty or one in five of the sessions.

| Case | Off by |
| --- | --- |
| Each device has sessions of its own, also with one off for four weeks | 0 % |
| The home folder moves to a new device | 0 to +9.5 % |
| It is copied, and each session goes on on one device | 0 to +7.1 % |
| It is copied, and the same sessions go on on both | −0.8 to +6.9 % |
| The same, and nine sessions in ten go on for weeks | −5.1 to +14.6 % |
| Single sessions move between two devices, or along three | 0 to +1.7 % |
| One session moves in the middle of a day, to a device with a newer ccusage | 0 to +1.9 %. If the version came before the completeness: −6.7 to −3.2 % |
| Older transcripts come back from a disk | −1.3 to 0 % |
| ccusage counts 94 % too much until an update on day 45 | +19 to +28 % |
| The same fault, on the old one of two devices that share their history | +7 to +26 % |
| The parents of Codex forks are deleted after 30 days | 0 %. Without rule 5: +14 to +23 % |

**What is too high without a fault comes from forks alone.** Without any, nothing was too high. In each of the runs, the sum was the same in 20 random orders with some events there twice, and from only the records that count.

[What stays an estimate](../tokens.md#what-stays-an-estimate) lists the limits for users.

## What was not chosen

- **A record for each session.** See point 3. It was up to 37 % too high.
- **The latest answer counts.** See above.
- **A window of days after which a record is final.** With seven days, a session of Hermes Agent that goes on for weeks lost a third of its tokens, and the tokens of deleted Codex parents still came in. A day stays open as long as all its sessions are there.
- **Comparing devices by the highest number alone.** That needs no time for each session. But a fault of an old ccusage on one device would then stay for good: 25 to 60 % too high in the simulation, where the two devices share their history, instead of 7 to 26 %.
- **Scaling an old overcount down by a guess.**
- **A file of its own for the counts.** It would need its own sync, its own merge and its own recovery. The log has all three.
- **The ID of the session in the event.** It would fill the log and say more than is needed. The event has a fixed 64-bit hash of it. That hides nothing from somebody who knows the ID, and the hooks of a connected agent write it into the same log.

## Consequences

- **Older versions skip the kind**, and their sync takes the line in and sends it on unchanged. Tried with a build of 0.7.0.
- **`events::line_fields` hands on objects with short lists of numbers**, for two fields and within limits. Until now, every field of a single kind was a text.
- **The logs grow** by about 2 KB a day with 20 sessions, which is less than 1 MiB a year.
- **A lifetime needs a shorter log one day**, because [sync refuses one above 32 MiB](../sync.md#the-contract-of-a-transport). Nothing in the event stands in the way: of each device, agent and day, only the record that counts has to stay, unchanged and with its ID, and the sum is the same. [Decision 014](014-a-sent-log-only-grows.md) does stand in the way, as for every kind, and needs a decision of its own.
- **A day can be asked for in vain on each call:** one that ccusage now counts higher although one of its sessions is gone. That costs one run of ccusage, as long as some of the day is left.
- **A count can fall** after an update of ccusage. Each event names the version that counted.
- **Nothing is stored while the log may lack events** that the sync repository still holds, as for a hatch. Otherwise a day whose sessions are half gone could be recorded anew by a newer ccusage.

## Left for later

- **Storing by itself, once a day.** Until then, a day is only stored if the user types `buddy tokens` before the agents delete its sessions. That will need its own decision, because then something other than a command starts ccusage.
- **A line in the menu of the desktop pet.**
