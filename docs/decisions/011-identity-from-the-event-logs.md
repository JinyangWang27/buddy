# 011 — Identity from the event logs

**Status** Accepted

A Buddy should have a name, a species and an ID that stay the same in every process and on every device of its user. [Sync](../sync.md) left open how a second device adopts an existing Buddy instead of hatching its own.

## The earliest hatch

`buddy hatch` adds one event of the kind `hatched` to the log of the device, with a new Buddy ID, a name and a species. Nothing else is stored. The Buddy is the earliest valid `hatched` event in all logs, by its time, and by the lower event ID if two times are equal.

- The logs sync, so a second device adopts the Buddy by syncing. There is no command for it.
- The result does not depend on the order in which files are read. Devices that hold the same logs have the same Buddy.
- Two devices that hatched before their first sync agree after it, on the earlier Buddy. The later hatch stays in its log and counts for nothing.
- If the logs already hold a Buddy, `buddy hatch` writes nothing and says who is there.
- A hatch earns no [XP](010-xp-from-the-event-logs.md) and is no event of a session. XP belongs to the logs, not to one Buddy ID, so nothing is lost when two devices agree on one.

The time of an event otherwise never orders events of [different devices](004-event-logs.md#merge-rules). Here it does, because a hatch has no other order. It only has to choose the same one everywhere. A device whose clock is wrong can win with the later hatch, and all devices still agree.

## Checked when read

A log can come from another device, so what `buddy hatch` accepts proves nothing about it. Every reader checks the event: the ID must be a UUID in lowercase, the name must have 1 to 32 characters without control characters and no space around it, and the species must have 1 to 32 lowercase letters. At first it had to be [one of the five](#later-changes). Otherwise the event does not count, and the next valid one does. The name never becomes a path or a command.

## Versions that do not know it

The schema version stays 1. A Buddy from before this change skips a line of a kind it does not know, in every command. It was tried with a build of the version before: with a hatch in the logs, `buddy level`, `buddy watch`, `buddy frames` and `buddy open` work as without it. Its sync takes the line in from others and sends it on unchanged. After an update the Buddy is there.

A sixth species was different, see [below](#later-changes).

## Alternatives

**A file with the identity**, synced beside the logs, would have two writers. Two devices could replace each other's file.

**A command to adopt a Buddy** by its ID would ask the user to do what the logs already allow.

**The lowest Buddy ID** would need no clock. It was not chosen, because a device that joins later could then replace a Buddy that has been there for months.

## Consequences

- A device that hatched its own Buddy before its first sync can see it replaced by an earlier one.
- Whoever can write to the logs can replace the Buddy with an earlier hatch. They can already [open any bottle](../sync.md#open-questions).
- Compacting logs one day must keep the hatch that counts. Deleting its log takes the Buddy away.
- Compacting must also keep the rename and the change of species that count.

## Later changes

**A sixth species, the dragon.** Until then a reader skipped a hatch of a species that it did not know, and could choose a later one. So devices with different versions could disagree on who the Buddy is, and a second one could be hatched.

- **Now an unknown species counts.** It is drawn as a sprout, its key is shown as it was written, and `buddy status` says that a newer version may know it. It must have 1 to 32 lowercase letters, so that a hatch from another device cannot bring in anything else. This rule must stay, or devices would disagree on who the Buddy is.
- **A hatch from elsewhere with an unknown species can now win** as the earliest one, as one with a known species always could.
- **That helps with the next species, not with this one.** Versions before the dragon keep the old rule. Tried with a build of the version before: with a dragon in the logs, it says that there is no Buddy yet and hatches a second one. Its sync takes the dragon in and changes nothing about it. After an update, the dragon is the Buddy on both devices, because it hatched first. The second Buddy and its names count for nothing.
- **A new schema version for such a hatch** would not have helped, because old versions skip that too.

**Renaming.** `buddy rename` adds an event of the kind `renamed` with the Buddy ID and the new name. The hatch stays as it is. Of the valid renames of the Buddy that counts, the latest by its time gives the name, and the higher event ID if two times are equal. Without one, it is the name it hatched with.

- **The latest and not the earliest,** because a name is meant to be changed. Two devices that rename before they sync agree after it, whatever the order in which they read the logs.
- **A rename belongs to one Buddy ID.** If that Buddy loses to an earlier hatch, its new name is lost with it.
- **Checked when read,** by the same rules as the name in a hatch. An invalid rename counts for nothing, and the one before it does.
- **The new event is never older than the name it replaces.** Its time is that of the clock, or a millisecond after the rename that counts so far if that is later. Otherwise a device whose clock runs ahead could give a name that no other device can change until that time has come. So the `at` of a rename can lie ahead of the clock that wrote it. Nothing else uses it.
- **Two devices that do not know of each other's rename** can still have clocks that differ. Then the one whose clock is ahead wins, also if it was renamed first.
- **Versions that do not know it** skip the line and go on showing the name before. Tried with a build of the version before: with a rename in the logs, `status`, `level`, `watch`, `frames`, `open` and `hatch` work as without it.

**Another species.** Until then, the species was final. `buddy species` adds an event of the kind `transformed` with the Buddy ID and the new species. The hatch stays as it is. A Buddy can change its species only once in its life, and from level 10 on. The user picks the new one, and what it hatched as costs nothing.

- **The first one counts and not the latest,** by its time, and by the lower event ID if two times are equal. That is the opposite of a rename, because a second change is not allowed. So the rule "only once" holds in the logs themselves: whoever reads them counts one change and needs no number of those that were made. Two devices that each use the change before they sync agree after it, on the earlier one. The later one stays in its log and counts for nothing.
- **Only the command checks the level, and no reader does.** The level follows from the logs that a device holds, and another device's may arrive late. The rules for XP can change with a version too. If readers asked for level 10, two devices could show different species for the same Buddy, and a Buddy could fall back to its first species after an update. The cost: whoever writes to the logs by hand can change the species earlier. They can [earn any level](../progression.md#rule-set-2) that way as well.
- **So a level that is too low on one device can be a sync that is missing.** The command says which level it sees.
- **It belongs to one Buddy ID,** like a rename. If that Buddy loses to an earlier hatch, its change is lost with it, and the other one still has its own.
- **Checked when read,** by the same rules as the species in a hatch. An invalid change counts for nothing and uses nothing up. One to a species that only a newer version knows counts, or devices would disagree.
- **The command asks first,** because nothing can take the change back. It holds no lock during the question, and looks at the logs again after the answer. If another Buddy counts by then, nothing is changed.
- **It refuses while this device's log lacks events** that the sync repository holds, as `buddy hatch` does. The first change may be one of them, and would count again once it is back. A rename needs no such check, because there the latest counts.
- **Versions that do not know it** skip the line and go on showing the species before. They still agree on who the Buddy is, which a dragon that hatches does not achieve with versions before it. Tried with a build of version 0.2.0: with a change to a dragon in the logs, `status`, `level`, `watch`, `frames`, `open`, `hatch` and `rename` work as without it.
- **One change for every five levels** was considered. Then the latest change would have to count, like a rename, and devices could use more changes than were earned.
- **A second hatch** would have given another ID, and the name would have been lost. **`buddy look`** stays what it is: free, and for one device.
