# Progression

A Buddy grows with what it is for: agents that finish, and a user who comes when one waits. XP and level are implemented. `buddy level` prints them, and the [views](#where-it-shows) show the level. [Rules against farming and edited logs](#planned--honest-xp) and [mastery](#planned--mastery) are planned.

XP is not stored anywhere. It is worked out from the [event logs](domain-model.md#events) each time. [Decision 010](decisions/010-xp-from-the-event-logs.md) gives the reasons.

## What earns XP

This is rule set 1.

| What | Counted when | XP |
| --- | --- | --- |
| Turn finished | A session records `finished`, and its event before that is not `finished` too. So an end that is reported twice earns once. | 10 |
| Request answered | A session records `needs_you`, and its next event is `working` or `finished`. If it is `ended`, nothing is earned. | 15 |
| Bottle opened | An `opened` event names a `finished` or `needs_you` event in the logs. Each bottle counts once, however often and on whichever device it was opened. | 5 |

- `working` events earn nothing. Time and tokens carry no reward.
- There is no penalty for being away.
- An `opened` event is no step of the session it names. It never stands between two events of that session.
- The order of a session's events is their position in the log of its device. Clocks play no part.
- The [merge rules](decisions/004-event-logs.md#merge-rules) apply. An event that is read twice counts once.

Buddy sees events, not reasons. So the counts are close, but not exact:

- After a refusal, the session goes on as well, so a refused request counts as answered.
- When Codex reviews a request itself, it still counts as answered, although nobody was asked. Codex [does not tell these cases apart](agent-integration.md#known-limits-of-codex).
- Interrupting Codex records `ended`. The turn earns nothing, and neither does a request that was waiting. Interrupting Claude Code records nothing, so a request that was waiting counts as answered with the next prompt.
- Several requests in a row without an event between them count as one answer.
- If something makes a session go on after its turn ended, such as a background subagent that calls a tool, its next `finished` counts as another turn.

## Level

A Buddy starts at level 1 with 0 XP. Going from level n to the next one costs 100 × n XP. So level L starts at 50 × L × (L − 1) XP. There is no top level.

| Level | Starts at |
| --- | --- |
| 1 | 0 |
| 2 | 100 |
| 3 | 300 |
| 4 | 600 |
| 5 | 1000 |
| 10 | 4500 |
| 20 | 19000 |

Access to skills and system permissions remains independent of level.

## Where it shows

| View | What it shows |
| --- | --- |
| `buddy watch`, also as a [strip](agent-integration.md#the-strip) | `Lv 6 ▰▱▱▱▱▱▱▱` at the right end of the sky, in panes of at least 40 columns and 10 rows. Smaller ones stay quiet. A strip asks for 8 rows, so it shows the level only if you make it higher. |
| [Inside Claude Code](agent-integration.md#the-level), above the prompt | The same beside the button |
| Inside Claude Code, with `/pet` | The same and the XP |

The bar has eight steps. A step is filled once it is complete, so a full bar never shows.

**When the level rises** while a view is open, it says `Level 7!` in the place of the level for ten seconds.

- The first level a view sees is where it starts. Opening a view never celebrates.
- Several levels at once, as after a sync, are one moment with the newest level.
- A level that was lost, for example with a deleted log, and comes back is no news.
- A session that needs you comes first. The Buddy waves and the bottles arrive as always, also during the moment.
- `buddy level` has no such moment. It remembers nothing.

## The command

`buddy level` prints:

```text
Level 6
1570 XP, 530 more for level 7
155 turns finished, 1 request answered, 1 bottle opened
```

`buddy level --json` writes one JSON object to stdout:

| Field | Meaning |
| --- | --- |
| `rules` | Number of the rule set, currently 1 |
| `level` | The level |
| `xp` | Total XP |
| `level_xp` | The total at which this level started |
| `next_level_xp` | The total at which the next level starts |
| `finished` | Turns finished |
| `answered` | Requests answered |
| `opened` | Bottles opened |
| `gaps` | Only if part of the logs cannot be read, as in [`buddy status --json`](domain-model.md#the-buddy) |

The command writes no files and starts no sync. Without any logs, it is level 1 with 0 XP. If [part of the logs cannot be read](domain-model.md#what-cannot-be-read), it answers from the rest and says so.

## What follows from this

- Devices that hold the same logs show the same level. Until a [sync](sync.md) has brought the latest events, they can differ.
- Events from before this feature count too.
- A later change of the numbers changes everyone's total when they update. It gets a new rule set number.
- Two devices with different versions of Buddy can show different levels until both are updated.
- If a log is deleted, what it earned is gone. If logs are compacted one day, the counts must be carried forward.

## Planned — honest XP

Nothing in this section is implemented. [Decision 016](decisions/016-honest-xp.md) proposes it. The proposed order is rule set 2 and the [witness](#another-device-as-a-witness) first. The [chain](#a-chain-in-each-log) stays undecided until the witness exists.

It guards against two things: XP that is farmed without real work, and logs that were edited by hand. It does not make XP comparable between people. That would take a server, and Buddy has none.

**It detects, and it cannot prevent.** The owner of a device can write whatever they like into its log, or run `buddy hook claude` with a made-up payload. Such an event looks like any other. Level still [gates nothing](#level), so all of this is about a number the user can trust.

### What the logs can tell

| Question | Answer from the logs |
| --- | --- |
| How long did a turn take? | Roughly known, by the clock of its device: from the first event of the session since it last finished or ended, to `finished`. Interrupting Claude Code records nothing, so the next turn seems to begin with the abandoned one and can look hours long. A tool call of a background subagent after the end begins a "turn" that nobody asked for. |
| Did the agent do anything in it? | Not known. A prompt and a tool call are both `working`, and a tool call in the first minute after another `working` [leaves no event](domain-model.md#state). |
| Was it a headless run, such as `claude -p` or `codex exec`? | Not known. Its events look the same. |
| Was the user there? | Not known. Even an answered request can be one that [Codex reviewed itself](agent-integration.md#known-limits-of-codex). |
| Who opened a bottle? | Not known. Enter in `buddy watch`, the button of the mod and a script that runs `buddy open` write the same event. |

So "a turn counts only if the session did something" cannot be a rule today, and neither can "only if somebody looked".

**Signs to try.** The API types of Claude Code 2.1.357 list three fields in the payloads of hooks that Buddy does not use. None has been tried.

- **`source`** of a prompt: `user` if it was typed in the interactive composer, `sdk` for `-p` and the Agent SDK, `loop_wakeup` and `schedule_wakeup` for repeated and scheduled ones, and `system` for others that a machine made. The types say that it may be missing. "Only `user` counts" would be too strict: `system` includes task notifications and auto-continuation, so the end of the user's own background work would earn nothing. What the desktop app and VS Code send for a typed prompt is not known.
- **`prompt_id`**, the same for a prompt and all events until the next one. It could tell an abandoned turn from the one after it.
- **`agent_id`**, there only if a subagent caused the event. It could keep a subagent from beginning a turn.

A rule could use them only if the hook writes them, or what follows from them, into the event. Events without them would count as before. For Codex, it has to be checked whether its hooks tell anything like it.

### Rule set 2

These rules need only the events there are today. The XP for each thing and the levels stay as they are.

| Rule | Starting value | What it stops |
| --- | --- | --- |
| A turn counts only if its beginning is in the log | — | A script that only reports ends |
| A turn counts only if it took long enough | 10 seconds, a guess | A loop of trivial turns. A quick question to an agent earns nothing either. |
| Only so many turns of a session count in a day | 60, a guess | One session in a loop |
| Only so many turns and answers of a device count in a day | 200 turns and 50 answers, both guesses | Many sessions in a loop. Several sessions that ask for every permission can honestly pass 50 answers. |
| A bottle counts only if the turn or the answer it stands for counted, and at most one bottle for each of them | — | A script that opens everything |

- **All numbers are guesses**, to be set on logs of real use before anything is built.
- **The limits stop careless loops that go through the normal hook.** A script that waits ten seconds still earns up to 4000 XP per device ID and day: 200 turns, 50 answers and 250 bottles.
- **They do not stop somebody who writes logs or invents devices.** Each made-up device ID, each back-dated day and each fresh `BUDDY_HOME` whose log is then brought along has limits of its own. The witness and the chain are for logs that are changed later. New logs that are made up as a whole look honest, and on one's own devices nothing prevents them.
- **The day of a turn** is that of its `finished`, and **the day of an answer** is that of the `working` or `finished` that follows the request. A bottle belongs to the day of its turn or answer, whenever it was opened.
- If several `needs_you` in a row lead to one answer, they stand for the same answer, so only one of their bottles counts. The same goes for an end that was reported twice.
- A day is a UTC day, taken from the time in the event. With local days, two devices in different time zones could get different totals, as they do in the [journal](domain-model.md#the-journal).
- What comes first in the log of the device counts first. So the order in which logs are read plays no part.
- **An event that does not count costs nothing beyond itself.** The new rules also apply to old events, so the total can be lower after the update. The [first question](#open-questions-about-honest-xp) below is whether they should.
- The journal goes on counting every finished turn. Today it shares one function with XP, and that has to be split.

**What times cost.** Today, clocks play no part, and [decision 004](decisions/004-event-logs.md#merge-rules) lets them decide only about freshness and expiry. Decision 016 would change that. With these rules, a device whose clock jumps can lose a turn or put it on another day, and setting the clock forward gives a fresh limit. All devices still agree, because the time stands in the event. If a turn seems to end before it began, its length is unknown and it counts. Only times of one device are ever compared with each other.

`buddy level` says what was left out, each event under the first rule that applies:

```text
Level 6
1570 XP, 530 more for level 7
155 turns finished, 1 request answered, 1 bottle opened
Not counted: 12 turns under 10 seconds, 40 turns over the limit of a session for one day
```

With `--json`, `rules` is 2 and an object `not_counted` has a number for each rule.

### Another device as a witness

A device that receives the log of another one still has the copy from before. It can check that the new log begins with every event of that copy, with the comparison that is made [before a log is sent](decisions/014-a-sent-log-only-grows.md). This needs no chain and also finds an edit that rebuilt one.

- If the log does not begin with them, the device takes it in all the same, as today. Otherwise the devices would disagree for good. It notes whose log changed its past, and when, in a file outside `events/` that never leaves the device.
- `buddy status` names it: `The log of laptop no longer begins with the events this device had seen`.
- It sees only what had arrived. An edit of events that were never sent, or before the first sync, is not noticed. Neither is one if the old copy is gone.
- The sender already refuses to send a log that lost or changed sent events. So this is for a log that got around that: a branch that was deleted or written by hand, a remote that went back, or an old version of Buddy. Some of these are [the user's own choice](recovery.md), so the message says what happened and not why.
- It costs one more comparison for each log that changed.

### A chain in each log

**Undecided.** The witness finds more with less, but only with sync. Once it exists, look whether the chain is still worth its cost.

Each new event names the events before it by their hash, in a field `after`. That finds edits on a single device, and before anything was sent.

**What is hashed** is what the event says, not the bytes of its line: the fields in sorted order, its own `after` included and `device_label` left out. `sync` already compares events in this form. 32 hexadecimal digits of a SHA-256 are enough. Buddy has no such function among its direct dependencies, so it would need one.

**Which events are named:** all among the last 100 that no other event there names yet, from the first one with an `after` on. If none there has one, only the last event. 100 events nearly always fit into 64 KiB, and otherwise the hook reads further back. That is nearly always a single one. The obvious design, the hash of the one line before, breaks as soon as two hooks write at once. They share [`log.lock`](decisions/014-a-sent-log-only-grows.md#events-that-come-meanwhile) and may write even without it. Here both name the same event, and the next event names both of them. No hook has to wait longer than today.

**What a check finds:**

| Finding | What it means |
| --- | --- |
| An event names one that is not earlier in the log | That one was removed, changed or moved |
| An event was passed over: a later one names something that stands behind it, but neither that one nor any before it names the event itself | It was inserted, changed or moved |
| Two events have the same ID and say different things | One of them was changed. The first counts, as always. |

**An event without `after` is no finding by itself**, because an older Buddy writes such events. But a newer one names them too, so an inserted line is passed over whether it has an `after` or not.

**Two builds of Buddy on one device** cause no false finding. If the older one writes more than 100 events in a row, the next chained event names only the last of them. The others are not covered then, and neither is the last chained event before them. To be sure of that, the check applies the rule by which a hook chooses names. It calls an event passed over only if the later one had it among its last 50 events, behind one with an `after`. It looks back less far than a hook, so that small differences do not matter.

**What it costs**

- The hook has to know the last 100 events. A tool call already reads the last 64 KiB, which is about 300. A prompt or the end of a turn reads less today. By estimate, reading and hashing them takes well under a millisecond. Measure it before building.
- Each line grows by about 45 bytes, a fifth. So a log reaches the [32 MiB](sync.md#open-questions) at which it can no longer be sent that much earlier.

**Old logs.** Events from before the chain are not covered, except the last one, which the first new event names. They count as they do today. `buddy level --json` says how many events of each log are covered.

### What must not look like an edit

| Case | How the chain takes it |
| --- | --- |
| **A line that is there twice**, because a hook and a restore both saved it | Same ID and same content, so the later one is ignored, as in every fold. |
| **`buddy sync restore`** | The events of the copy come first and those only this device has follow, so every event still comes after those it names. But the last events of the copy may be named by nobody. So the restore ends with an event of a new kind, `joined`. It names what nobody names yet at the end of the copy and at the end of the log from before, and an event that `joined` names does not count as passed over. Older versions skip a kind they do not know. If an event was changed and then came back from the copy, the names fit again. One that was written after the change names the changed form, and that stays a finding. |
| **An interrupted write** | A line that stops too early is no event, and nobody names it. If only the line break was missing, the event counts once the line is closed. The hook that closes it has to name it too, so it must read the last line in the same way. |
| **Two events that changed places** around a restore, which [decision 014](decisions/014-a-sent-log-only-grows.md#limits) accepts | A hook reads the names from the same open file it writes to, so it never mixes the old log with the new one. If an event that was carried over last is named by one before it, `joined` names it as well, and the check then accepts its place. **One case stays open:** a hook without the lock adds its event again after `joined` was written. If another event already names it, the finding stays for good, although nobody edited anything. |
| **A new device name** | `device_label` is not hashed, so the log, its copy and older copies have the same hashes. |
| **A damaged line**, or one the user deleted as [Recovery](recovery.md#a-log-cannot-be-read) advises | An event is missing, and the chain says so. It cannot tell a fault of the disk from an edit. After a restore, the finding is gone if the copy had the event. |

### What is reported

- **A finding is reported, and the events count all the same.** The chain shows that something is missing or changed, and not which of the lines is true. A fault of the disk would cost an honest user XP. And holding it back gains nothing, because whoever edits a log can rebuild the chain.
- `buddy status` has one line for each log with findings, such as `The log of laptop does not fit together in 2 places. Events are missing or were changed.` It never says "forged". The exit code stays, because a finding can stay for good.
- `buddy level` ends with one line that points to `buddy status`. Both have the numbers in `--json`. The views say nothing.

### What it cannot find

- **Everything from before the chain**, so all of every log that exists today
- Events that were added at the end, by hand or by a script. That is what a hook does too. The limits of rule set 2 hold for them, but [not for made-up days and devices](#rule-set-2).
- An edit at the very end: a change to an event that nobody names yet, or a line inserted right before the last one, which looks like two hooks at once. A change to an event that a later one names is found, however near the end it is.
- Lines cut off at the end of the log, or a deleted log. With sync, that shows elsewhere: `buddy sync status` says so after a sync that [held the log back](sync.md#a-log-that-lost-something), and `buddy status --json` has [`lost_events`](domain-model.md#the-buddy). The text of `buddy status` mentions it only if no Buddy is found.
- A chain that was worked out again from the edited line on. On a single device, its owner can always do that. With sync, a witness that had the old events notices.

### What would be stored in addition

- **In the event log, so it travels with sync:** `after`, and `source` or what follows from the other signs, if they are used. `after` says nothing beyond the log itself. `source` tells whoever can read the repository whether a person or a program began a turn.
- **Only on the device:** the file of the witness, with device IDs, times and what was found

### Open questions about honest XP

**For the owner to decide**

1. **May a level fall once with the update, or do events from before rule set 2 keep rule set 1?**
   - *It may fall.* One rule for all events, and nothing more to agree on. Someone who worked with many short turns loses levels they had.
   - *Old events keep rule set 1.* No level falls. But it needs a point where the new rules begin, and every device has to agree on it. A fixed date in the program is the simplest one. What was farmed before stays, and events dated before that day escape the new rules.
2. **How strict should the numbers be?** 10 seconds, 60 turns of a session, 200 turns and 50 answers of a device are guesses. Lower limits stop more loops and cost more honest work. Look first at what each would leave out of your own logs.
3. **Should work that a program began count**, for example your own script with `claude -p`?
   - *Yes.* `source` is not needed, and headless loops earn up to the limits.
   - *No.* It has to be recorded and tried first, and scripts that do real work earn nothing.
4. **Is the chain still wanted once the witness exists?** It adds a single device and the time before the first sync. It costs a fifth more space in each line, a dependency and the cases above.

**To be worked out**

- How does a user accept a finding, so that `buddy status` is quiet again?
- If logs are compacted one day, where does the chain begin again?

## Planned — mastery

Nothing in this section is implemented. It comes last, because it needs [skills](skills.md), [honest XP](#planned--honest-xp) and a design of its own for counting an execution once.

- Mastery is tracked per learned skill. Learning a skill twice changes nothing.
- A successful execution counts once, also when it is reported twice or retried.
- A run that failed, was cancelled or was denied counts nothing.
- Only the executor confirms that a skill completed. A hook that sees the same work cannot count it again.

For example, Levey learns a skill that needs a repository. Execution A succeeds, and both the CLI and a host hook observe it. After a restart, it still counts once. Execution B fails outside a repository and counts nothing. Two different executions that complete at the same moment both count.

Future evolution may change appearance or behavior.

**Open questions**

- Where is an execution recorded? The [boundaries](domain-model.md#boundaries) keep results out of the event logs. An event that holds only the skill, the execution ID and that it succeeded would travel, and could be farmed like any other.
- Which limits hold for a skill that an agent can call in a loop?
- How is a skill of a project told apart in the logs, which hold no path? Mastery belongs to the source and the ID of a skill, and two projects can have the same ID.
