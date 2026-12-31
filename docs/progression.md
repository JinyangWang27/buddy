# Progression

A Buddy grows with what it is for: agents that finish, and a user who comes when one waits. XP and level are implemented. `buddy level` prints them, and the [views](#where-it-shows) show the level. [Rules against farming](#rule-set-2) are part of that. Another device [notices a log that was rewritten](#another-device-as-a-witness). The level also has the name of a [form](#a-form). That decides which effects are around the Buddy in `buddy watch` and on the desktop, and [the user starts each evolution](evolution.md#ready-and-evolved). New looks of the species and [mastery](#planned--mastery) are planned.

XP is not stored anywhere. It is worked out from the [event logs](domain-model.md#events) each time. [Decision 010](decisions/010-xp-from-the-event-logs.md) gives the reasons.

## What earns XP

This is rule set 2. [Rule set 1](#the-earlier-rule-set) had no limits.

| What | Counted when | XP |
| --- | --- | --- |
| Turn finished | A session records `finished`, and its event before that is not `finished` too. So an end that is reported twice earns once. The turn also has to pass the [checks](#rule-set-2). | 10 |
| Request answered | A session records `needs_you`, and its next event is `working` or `finished`. If it is `ended`, nothing is earned. There is a [limit for each day](#rule-set-2). | 15 |
| Bottle opened | An `opened` event names a `finished` or `needs_you` event in the logs, and the turn or the answer that this stands for counted. Each of them counts one bottle, however often and on whichever device it was opened. | 5 |

- `working` events earn nothing. Time and tokens carry no reward.
- There is no penalty for being away.
- An `opened` event is no step of the session it names. It never stands between two events of that session.
- The order of a session's events is their position in the log of its device. The times in them decide only about the length of a turn and the day.
- The [merge rules](decisions/004-event-logs.md#merge-rules) apply. An event that is read twice counts once.

Buddy sees events, not reasons. So the counts are close, but not exact:

- After a refusal, the session goes on as well, so a refused request counts as answered.
- When Codex reviews a request itself, it still counts as answered, although nobody was asked. Codex [does not tell these cases apart](agent-integration.md#known-limits-of-codex).
- Interrupting Codex, CodeBuddy Code or WorkBuddy records `ended`. The turn earns nothing, and neither does a request that was waiting. Interrupting Claude Code, Copilot CLI or Qwen Code records nothing, so a request that was waiting counts as answered with the next prompt.
- Several requests in a row without an event between them count as one answer.
- If something makes a session go on after its turn ended, such as a background subagent that calls a tool, its next `finished` counts as another turn.

### Rule set 2

These checks make XP harder to farm. [Decision 016](decisions/016-honest-xp.md) gives the reasons.

| Rule | Value | What it stops |
| --- | --- | --- |
| A turn counts only if its beginning is in the log | — | A script that only reports ends |
| A turn counts only if it took long enough | 5 seconds | Events fired by a script, and a fast loop of trivial turns. A prompt whose turn ends sooner earns nothing. |
| Only so many turns of a session count in a day | 100 | One session in a loop |
| Only so many turns and answers of a device count in a day | 300 turns and 100 answers | Many sessions in a loop |
| A bottle counts only if the turn or the answer it stands for counted, and at most one bottle for each of them | — | A script that opens everything |

- **A turn begins** with the first `working` or `needs_you` of its session since that last finished or ended. Its length goes from there to its `finished`. So a request can begin a turn: `needs_you` and then `finished` are one turn and one answer.
- **The checks go in this order:** the beginning, the length, the limit of the session, the limit of the device. The first one that a turn fails is the reason that is shown.
- **Only what counts uses up a limit.** A turn that is too short takes nothing from the 100 of its session, and one over the limit of its session takes nothing from the 300 of the device.
- The values were checked against a log of real use. They may change, with a new [rule set number](#what-follows-from-this).
- **The limits stop careless loops that go through the normal hook.** A script that waits five seconds still earns up to 6500 XP per device ID and day: 300 turns, 100 answers and 400 bottles.
- **They do not stop somebody who writes logs or invents devices.** Each made-up device ID, each back-dated day and each fresh `BUDDY_HOME` whose log is then brought along has limits of its own. The [witness](#another-device-as-a-witness) is for logs that are changed after they were sent. New logs that are made up as a whole look honest, and on one's own devices nothing prevents them.
- **The day of a turn** is that of its `finished`, and **the day of an answer** is that of the `working` or `finished` that follows the request. A bottle belongs to the day of its turn or answer, whenever it was opened.
- If several `needs_you` in a row lead to one answer, they stand for the same answer, so only one of their bottles counts. The same goes for an end that was reported twice.
- A day is a UTC day, taken from the time in the event. With local days, two devices in different time zones could get different totals, as they do in the [journal](domain-model.md#the-journal).
- What comes first in the log of the device counts first. So the order in which logs are read plays no part.
- **An event that does not count costs nothing beyond itself.**
- A session belongs to one device. If another device goes on with it, that is a session of its own there, and a turn that began on the one and ended on the other has no beginning.
- The [journal](domain-model.md#the-journal) counts every finished turn, also one that earns nothing.

**What times cost.** A device whose clock jumps can lose a turn or put it on another day, and setting the clock forward gives a fresh limit. All devices still agree, because the time stands in the event. If a turn seems to end before it began, its length is unknown and it counts. Only times of one device are ever compared with each other.

### The earlier rule set

Rule set 1 counted every turn that finished, also without its beginning, every answer, and every opened bottle, without a limit. The XP for each and the levels were the same.

**The rules apply to old events too.** So the total can be lower after the update from rule set 1, and a level may fall once. The events are all still there. The owner decided that on 2026-12-25. The alternative was a point in time where the new rules begin, on which every device would have to agree.

### Examples for tests

| The log of a session | What counts |
| --- | --- |
| `working`, 20 seconds later `finished` | The turn |
| `finished` as its first event | Nothing, `turns_without_start` |
| `working`, 2 seconds later `finished`, and its bottle is opened | Nothing, `turns_too_short` and `bottles` |
| 101 turns of 20 seconds on one day | 100, and one in `turns_over_session_limit` |
| 4 sessions with 76 such turns each on one day | 300, and 4 in `turns_over_device_limit` |
| 101 answers of a device on one day | 100, and one in `answers_over_device_limit` |
| `working`, `needs_you`, `needs_you`, `working`, and both bottles are opened | One answer and one bottle, the other one in `bottles` |
| `working` at 23:59 UTC, `finished` at 00:01 | The turn, for the second day |
| `working`, then `finished` with an earlier time | The turn. Its length is unknown, and its day is that of `finished`. |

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

### What a level unlocks

| Level | What |
| --- | --- |
| 5 | The medium [size of the pet on the desktop](../desktop/README.md#the-size). A new one starts small. |
| 10 | Its large size, and [another species](domain-model.md#another-species) for the Buddy, once |
| 20 | Any size of it between small and large |

All of it is only a look. Access to skills and system permissions remains independent of the level. The sizes belong to one device and can be [unlocked without the level](../desktop/README.md#the-size), for whoever cannot see a small pet well.

#### A form

Seven levels are milestones with a name, and all but the first bring a [form](evolution.md#the-forms). [`buddy level`](#the-command) names both, and [the moment of the level](#where-it-shows) the milestone. That came after 0.6.0 and is in no release yet.

**Of what a form looks like, the effects are there:** the glow, the aura and the particles, in `buddy watch` and on the desktop, and a burst on the desktop when the user evolves the Buddy. A pet of your own can also have [a sheet for a form](evolution.md#a-sheet-for-a-form). The looks of the species are planned. [Evolution](evolution.md) is the specification.

**A level alone brings no new form.** It only makes an evolution [ready](evolution.md#ready-and-evolved), and the user starts it with `buddy evolve`, in the [menu of the desktop pet](evolution.md#on-the-desktop) or with `/pet-evolve` in Claude Code. Growth brings no form. The first table above stays: the sizes unlock by level alone.

| Level | Milestone | Once the user has evolved the Buddy | Planned |
| --- | --- | --- | --- |
| 5 | Growth | Its name. The [medium size](#what-a-level-unlocks) is there already. | — |
| 10 | Evolution | A glow around every pet | The look of today is the evolved one. Until this evolution, a species is an infant. |
| 20 | Awakening | An aura | — |
| 30 | First Ascension | A stronger glow and aura | The ascended look of a species |
| 50 | Second Ascension | Particles | — |
| 75 | Third Ascension | A stronger glow and an aura in two colors, and more particles | — |
| 100 | Legendary Ascension | All of it in gold, and more particles | — |

A pet of your own gets the effects too. The XP, the levels and the rule set stay as they are.

## Where it shows

| View | What it shows |
| --- | --- |
| `buddy watch` | `Lv 6 ▰▱▱▱▱▱▱▱` at the right end of the sky, in panes of at least 40 columns and 10 rows. Smaller ones stay quiet. |
| [Inside Claude Code](agent-integration.md#the-level), above the prompt | The same beside the button |
| Inside Claude Code, with `/pet` | The same and the XP |
| [The pet on the desktop](../desktop/README.md#what-it-does) | The same and the XP, in one line of its menu |

**When a click on the desktop pet earns something,** `+5 XP` rises from the pet. So it does with the [key for the next session](../desktop/README.md#a-key-for-the-next-session), after `Go to session` in its menu, and after `Open all finished` with the sum of all bottles. It is only what the click itself earned, worked out by the rules above. So nothing rises for a turn that was too short, and nothing yet for a session that waits: its bottle earns once you have answered.

The bar has eight steps. A step is filled once it is complete, so a full bar never shows.

**When the level rises** while a view is open, it says `Level 7!` in the place of the level for ten seconds. If that crosses a [milestone](#a-form), it names it, as in `Level 30 · First Ascension`, or says `Level 30!` where the name does not fit. The pet on the desktop says it beside itself, with the [size that it unlocks](#what-a-level-unlocks), if there is one: `Level 5 · Growth · medium size unlocked`. `buddy watch`, the mod and the pet on the desktop also say what is [ready](evolution.md#how-a-user-learns-of-it), as in `Level 30 · First Ascension ready`. Until the user has evolved the Buddy, a still `✦` stays behind the level in `buddy watch` and the mod, and a small star beside the pet on the desktop.

- The first level a view sees is where it starts. Opening a view never celebrates.
- If [part of the logs cannot be read](domain-model.md#what-cannot-be-read) when a view opens, the level is too low at first. The one that is there once they can be read is where the view goes on from, and is no news either. The same goes for damaged lines that are repaired. A level that is reached by chance between the same two looks at the logs is not told then either. If the whole folder could not be read and its logs come back one after the other, only the first look that finds some of them counts for that: nothing tells the others from those of a new device.
- Several levels at once, as after a sync, are one moment with the newest level, and the newest milestone among them.
- A level that was lost, for example with a deleted log, and comes back is no news.
- A level that fell with an update of the rules is no news either. A view has to be started again to use the new program, and then starts from the new level.
- A session that needs you comes first. The Buddy waves and the bottles arrive as always, also during the moment.
- `buddy level` has no such moment. It remembers nothing.

## The command

`buddy level` prints:

```text
Level 6 · Hatchling
1570 XP, 530 more for level 7
2930 more for Evolution at level 10
155 turns finished, 1 request answered, 1 bottle opened
Not counted: 12 turns under 5 seconds, 40 turns over the limit of a session for one day, 9 bottles opened
```

The first line has the title of the [form](evolution.md#the-forms), and the third one the next milestone. From level 100 on, there is none, and its line is missing. If an evolution is ready, a [line about it](evolution.md#where-forms-show-in-commands) comes second: `Ready: Evolution, with buddy evolve`. The last line names only what there is, and it is missing if everything counted.

`buddy level --json` writes one JSON object to stdout:

| Field | Meaning |
| --- | --- |
| `rules` | Number of the rule set, currently 2 |
| `level` | The level |
| `xp` | Total XP |
| `level_xp` | The total at which this level started |
| `next_level_xp` | The total at which the next level starts |
| `form` | The key of the [form](evolution.md#the-forms) that the Buddy has [evolved to](evolution.md#ready-and-evolved), and never one above its level |
| `ready` | The evolutions that are ready, the next one first, each with the `key` and `title` of its form and its `milestone`. Empty if there is none. |
| `next_milestone` | The next milestone: its `name`, its `level` and `xp`, the total at which that starts. `null` from level 100 on. |
| `finished` | Turns finished that counted |
| `answered` | Requests answered that counted |
| `opened` | Bottles opened that counted |
| `not_counted` | What earned nothing, see below |
| `gaps` | Only if part of the logs cannot be read, as in [`buddy status --json`](domain-model.md#the-buddy) |

`not_counted` always has all of these keys, each with a number. A turn is in the first one that applies:

| Key | What it counts |
| --- | --- |
| `turns_without_start` | Turns whose beginning is not in the log |
| `turns_too_short` | Turns under 5 seconds |
| `turns_over_session_limit` | Turns over the limit of their session for one day |
| `turns_over_device_limit` | Turns over the limit of their device for one day |
| `answers_over_device_limit` | Answers over the limit of their device for one day |
| `bottles` | Opened bottles that earned nothing: their turn or answer did not count, or another bottle of it did. The bottle of a request is among them until the request is answered. |

An opened bottle that is in none of the logs is not among them. Its log may still arrive.

The command writes no files and starts no sync. Without any logs, it is level 1 with 0 XP. If [part of the logs cannot be read](domain-model.md#what-cannot-be-read), it answers from the rest and says so.

## What follows from this

- Devices that hold the same logs show the same level. Until a [sync](sync.md) has brought the latest events, they can differ.
- Events from before this feature count too, and by the [same rules](#the-earlier-rule-set).
- A later change of the numbers changes everyone's total when they update. It gets a new rule set number.
- Two devices with different versions of Buddy can show different levels until both are updated.
- If a log is deleted, what it earned is gone. If logs are compacted one day, the counts must be carried forward.

## Honest XP

[Decision 016](decisions/016-honest-xp.md) settles it. It has two parts, and both are implemented: [rule set 2](#rule-set-2) and the [witness](#another-device-as-a-witness). The [signs to try](#what-the-logs-can-tell) are not. A chain of hashes was considered and is [not built](#considered-a-chain-in-each-log).

It guards against two things: XP that is farmed without real work, and logs that were edited by hand. It does not make XP comparable between people. That would take a server, and Buddy has none.

**It detects, and it cannot prevent.** The owner of a device can write whatever they like into its log, or run `buddy hook claude` with a made-up payload. Such an event looks like any other. Level still [gates nothing but looks](#what-a-level-unlocks), so all of this is about a number the user can trust.

### What the logs can tell

| Question | Answer from the logs |
| --- | --- |
| How long did a turn take? | Roughly known, by the clock of its device, from [its beginning](#rule-set-2) to `finished`. Interrupting Claude Code, Copilot CLI or Qwen Code records nothing, so the next turn seems to begin with the abandoned one and can look hours long. A tool call of a background subagent after the end begins a "turn" that nobody asked for. |
| Did the agent do anything in it? | Not known. A prompt and a tool call are both `working`, and a tool call in the first minute after another `working` [leaves no event](domain-model.md#state). |
| Was it a headless run, such as `claude -p` or `codex exec`? | Not known. Its events look the same. |
| Was the user there? | Not known. Even an answered request can be one that [Codex reviewed itself](agent-integration.md#known-limits-of-codex). |
| Who opened a bottle? | Not known. Enter and `A` in `buddy watch`, the button of the mod, the desktop pet and a script that runs `buddy open` write the same event. |

So "a turn counts only if the session did something" cannot be a rule today, and neither can "only if somebody looked".

**Work that a program began counts**, for example your own script with `claude -p`, under the same limits as everything else. Buddy cannot tell such runs apart reliably, and leaving out honest automation is worse than letting a slow loop earn a capped amount.

**Signs to try.** The API types of Claude Code 2.1.357 list three fields in the payloads of hooks that Buddy does not use. None has been tried.

- **`source`** of a prompt: `user` if it was typed in the interactive composer, `sdk` for `-p` and the Agent SDK, `loop_wakeup` and `schedule_wakeup` for repeated and scheduled ones, and `system` for others that a machine made. The types say that it may be missing. "Only `user` counts" would be too strict: `system` includes task notifications and auto-continuation, so the end of the user's own background work would earn nothing. What the desktop app and VS Code send for a typed prompt is not known.
- **`prompt_id`**, the same for a prompt and all events until the next one. It could tell an abandoned turn from the one after it.
- **`agent_id`**, there only if a subagent caused the event. It could keep a subagent from beginning a turn.

None of them is part of rule set 2. If `source` proves reliable, a later rule set may tighten a limit for turns that a program began. It will not set them to zero. The hook would then have to write it into the event, where it travels with sync, and events without it would count as before. For Codex, it has to be checked whether its hooks tell anything like it.

### Another device as a witness

A device that receives the log of another one still has the copy from before. It can check that the new log begins with every event of that copy, with the comparison that is made [before a log is sent](decisions/014-a-sent-log-only-grows.md). It also looks whether each line can still be understood.

- If the log does not begin with them, the device takes it in all the same, as today. Otherwise the devices would disagree for good. It notes whose log changed its past, and when, in [a file outside `events/`](#what-is-stored-in-addition) that never leaves the device.
- `buddy status` names it, with the day and what is different: `The log of laptop no longer begins with the events this device had seen, noticed 3 days ago: 2 events gone, 1 changed`. After 30 days it stays only in `--json`, so that something settled does not come up for good. The exit code stays.
- It sees only what had arrived. An edit of events that were never sent, or before the first sync, is not noticed. Neither is one if the old copy is gone.
- The sender already refuses to send a log that lost or changed sent events. So this is for a log that got around that: a branch that was deleted or written by hand, a remote that went back, an older repository that was set up again, or a build from before 0.1.0. Some of these are [the user's own choice](recovery.md), so the message says what happened, and only names the likely causes.
- It costs one more comparison for each log that changed. The sync reads the old copy anyway. If the new log begins with the same bytes, nothing is parsed for this.

[Sync](sync.md#a-log-that-was-rewritten) says what to do about a finding.

**Decided when it was built**, on 2026-12-26 and on the owner's behalf like the rest:

- **What is told apart.** Four counts: events that are gone, that say something else, that changed places, and new ones among the old ones. An event is the same if its ID is. Without an ID, it is what it says.
- **A line that readers no longer understand has changed**, and so has one that they understand only now. The comparison before a send leaves out the name of the device, and of a field that is there twice it takes the last. But a reader skips a line without a name or with a field twice, so its event would vanish unnoticed. Another name is still no change.
- **Lines that are there more or less often than before are no finding on their own**, although the comparison before a send minds them. Of several lines with the same ID, readers count the first that they understand, and that one is compared. If this version understands none of them, for example because a newer Buddy wrote them, the first is compared.
- **A copy that was damaged on this device** is still compared, but new events among the old ones are not counted then. One of them may be the one that the damaged line held. A copy that was cut off here is only shorter, and one that cannot be read or is gone gives nothing to compare.
- **One rewrite is one finding.** The rewritten log takes the place of the copy, so the next sync compares with that. A second rewrite is another finding, also if it only takes the first one back.
- **The text has one line for each device**, with the latest finding. If there were several in 30 days, it says how many, and that `--json` has them all. Below them come the likely causes and a warning: `buddy sync restore` on the device whose log it is would [make a forgery its own](sync.md#a-log-that-was-rewritten).
- **The log counts more than the finding.** It is taken in first, and only then the finding is noted. If the record cannot be read or written, or Buddy is killed in between, the finding is lost. The other way round, a log that cannot be replaced would be found again with every sync.
- **`buddy sync status` points to `buddy status`** with one line while that names a finding, and its exit code stays. Findings come from syncing, and somebody who only uses the pet and `buddy sync` would never see one otherwise. This was decided on the owner's behalf on 2026-12-26. `buddy sync` and the views do not mention it.
- **There is no command to clear a finding**, because it leaves the text by itself.
- The 30 days go by the clock of the device that shows the finding, as does the time when it was noticed. If that clock was set back since, the finding counts as new.

**The events count all the same.** The witness knows that the past of a log changed, and not which version is true. Holding XP back could punish a fault of the disk or a wrong restore.

**What must not look like an edit.** The comparison goes by what each event says, and leaves out what the device is called. So these cases report nothing, and each needs a test:

- A line that is in the log twice, because a hook and a restore both saved it. It is sent twice as well.
- `buddy sync restore`, which puts all events of the copy first. Two events can [change places](decisions/014-a-sent-log-only-grows.md#limits) around a restore, but only if they were not sent yet. Otherwise the sender holds the log back.
- An interrupted write and a damaged line. Such a line never leaves the device, and deleting it [as Recovery advises](recovery.md#a-log-cannot-be-read) changes nothing here. If its event had been sent before the damage, the sender holds its log back.
- A new device name, which changes every line of the copy
- The first copy, a branch that was deleted and made anew from the same log, and `buddy sync off` and on again
- Two computers with the same `device-id`. Each of them sends only a log that begins with all that the repository holds, so for a third device it only grows. That they are two is something the witness does not notice.

### What it cannot find

- Any edit on a device without sync
- Edits before the first sync, and of events that no other device has received yet
- Events that were added at the end, by hand or by a script. That is what a hook does too. The limits of rule set 2 hold for them, but [not for made-up days and devices](#rule-set-2).
- An edit that was made before another device had its first copy, or while that copy was gone
- Which side changed. If somebody edits the copy in `events/` of the device that receives, the next log that arrives differs from it and is reported too.
- Lines cut off at the end of the log, or a deleted log, on the device itself. The sender does not send such a log, so the witness never sees it. With sync, that shows elsewhere: `buddy sync status` says so after a sync that [held the log back](sync.md#a-log-that-lost-something), and `buddy status --json` has [`lost_events` and `held_back`](domain-model.md#the-buddy). The text of `buddy status` mentions a mere loss only if no Buddy is found, and [any other difference](sync.md#a-copy-that-is-not-what-this-device-sent) always.

### What is stored in addition

Nothing in the event log. Only on the device: `rewritten-logs.json` in the [data directory](architecture.md#data-directory). For each finding, it holds the ID of the device, the name it had in the new log, the time and the four counts, and nothing of any event. It keeps the latest 20 findings of one device and 200 in all. If there are more, the oldest of the device with the most goes first, so no device loses its last finding to the noise of others, unless more than 200 devices have one. A name is cut to 32 characters. `buddy sync off` and another repository leave the file alone.

An entry that is damaged, names no device or says nothing about a change does not count, and is gone after the next finding. The others stay. A file that is no list at all counts as empty and is replaced. **A file that cannot be read**, for example for lack of permission, is never replaced. Until it can be read again, `buddy status` shows no findings and says nothing about that, and new ones are lost. Syncs go on.

### Considered: a chain in each log

**Not built.** Each event would name the events before it by their hash, so that a changed, removed or inserted line shows on the device itself.

- **The witness covers logs that were changed after a sync**, and needs none of this.
- **What the chain adds is a single device and the time before the first sync.** Exactly there, the owner of the device can work out the whole chain again after an edit.
- **It costs something every day:** a fifth more space in each line, a dependency for the hash, and more to read for a hook while an agent waits.
- **It is easy to get wrong.** Hooks write at the same time, so the hash of the one line before is not enough. A restore, a deleted damaged line and an older Buddy on the same device each need a rule of their own, or honest logs look edited.

Look at it again only if the witness shows a gap that matters.

### To be tried

- What `source`, `prompt_id` and `agent_id` hold in the terminal, the desktop app, VS Code and `claude -p`, and whether Codex has anything like them

## Planned — mastery

Nothing in this section is implemented. It comes last, because it needs [skills](skills.md), [honest XP](#honest-xp) and a design of its own for counting an execution once.

- Mastery is tracked per learned skill. Learning a skill twice changes nothing.
- A successful execution counts once, also when it is reported twice or retried.
- A run that failed, was cancelled or was denied counts nothing.
- Only the executor confirms that a skill completed. A hook that sees the same work cannot count it again.

For example, Levey learns a skill that needs a repository. Execution A succeeds, and both the CLI and a host hook observe it. After a restart, it still counts once. Execution B fails outside a repository and counts nothing. Two different executions that complete at the same moment both count.

[Evolution](evolution.md) changes only how a Buddy looks. No level changes what it does.

**Open questions**

- Where is an execution recorded? The [boundaries](domain-model.md#boundaries) keep results out of the event logs. An event that holds only the skill, the execution ID and that it succeeded would travel, and could be farmed like any other.
- Which limits hold for a skill that an agent can call in a loop?
- How is a skill of a project told apart in the logs, which hold no path? Mastery belongs to the source and the ID of a skill, and two projects can have the same ID.
