# Domain model

## Implemented

| Concept | Identity and scope | Invariant |
| --- | --- | --- |
| Device | Random device ID | Writes only its own log. Every event carries the ID, but the file that holds it never syncs. |
| Device name | One per device, chosen by the user | 1 to 32 characters without control characters. Only a label, never an identity. Never taken from the host name. |
| Event | Unique event ID and schema version | Never changes once written. Counts once, however often it is read. |
| Session | Device, host and host session ID | All its events come from one device, in the order of that device's file. |
| Bottle | ID of the event that left it | At most one per session, for its latest needs-you or finished state. |
| Pane | Host and host session ID, on one device | Comes only from this device's own processes, from their environment and from the app they run in: those of the hook or, for Codex in its shared server, [the one Codex process in the session's folder](agent-integration.md#the-pane-of-a-codex-session), or for Hermes in its gateway, [the program that shows the session](agent-integration.md#the-pane-of-a-hermes-session), and is then marked as inferred. In a terminal on a Mac that Buddy cannot jump in, it is only the app. Never syncs, and never part of an event. |
| Session name | Host and host session ID, on one device | What the user calls the session, as [its agent tells it](integration-reference.md#the-name-of-a-session). 1 to 32 characters. Only a label, never an identity. Never syncs, and never part of an event. |
| Buddy | Stable Buddy ID, shared by the devices that hold its hatch | The [earliest valid hatch](decisions/011-identity-from-the-event-logs.md) in all logs. A later hatch changes nothing, and neither does changing projects. Its name is the one of its latest valid rename, else the one it hatched with. Its species is the one of its first valid change of species, else the one it hatched as. Neither changes anything else. Never stored apart from the logs. |
| Progression | The event logs a device holds | XP and level follow from the events alone, under a numbered [rule set](progression.md). Never stored, never an event, and never a permission. It only [unlocks looks](progression.md#what-a-level-unlocks). |
| Journal | The event logs a device holds, and the days of the device that shows it | Counts follow from the events alone. Never stored, never an event. |
| Species | Stable catalog key | Appearance and animations never grant permissions. |
| Form | Buddy ID and the key of the form | The lower of the form of the level and the highest one with an [`evolved`](#the-event-of-an-evolution) event of this Buddy, else `hatchling`. Only the user starts an evolution. Never stored apart from the logs, and never a permission. |

### Events

| Field | Meaning |
| --- | --- |
| `v` | Schema version, currently 1. Readers skip versions they do not know. |
| `id` | Unique event ID |
| `device`, `device_label` | Device ID, and the [name of the device](sync.md#labels) when it wrote the event. Older lines may hold the host name, so a view shows this device's own events under its current name. |
| `at` | Milliseconds since the Unix epoch by the writer's clock |
| `host`, `session` | The agent by its name for `buddy connect`, such as `claude`, and the host's session ID |
| `project` | Last part of the session's working directory |
| `kind` | `working`, `needs_you`, `finished`, `ended`, `opened`, `hatched`, `renamed`, `transformed`, [`evolved`](#the-event-of-an-evolution) or [`used`](#the-tokens-of-a-day). Readers skip kinds they do not know. |
| `bottle` | Only for `opened`, the ID of the event whose bottle was opened |
| `buddy`, `name` | For `hatched`, the new Buddy ID. For `renamed`, `transformed` and `evolved`, the ID of the Buddy that changes. `transformed` and `evolved` have no `name`. The name has 1 to 32 characters without control characters. |
| `species` | Only for `hatched` and `transformed`: `glint`, `sprout`, `ripple`, `ember`, `pebble` or `dragon`. A newer version may write another one, of 1 to 32 lowercase letters. A reader ignores a hatch, a rename or a change of species that breaks these rules. |
| `form` | Only for [`evolved`](#the-event-of-an-evolution), the key of the form |
| `day`, `by`, `models`, `sessions` | Only for [`used`](#the-tokens-of-a-day) |

Host, project, device names and the Buddy's name may come from another device. Where Buddy shows them or the name of a session, also in its JSON output, a `?` stands for each control character and for each character that sets the direction of the text: U+061C, U+200E, U+200F, U+202A to U+202E and U+2066 to U+2069. Other invisible characters stay, such as the U+200D that joins the parts of an emoji. The event keeps the text as it was written, and a Buddy whose name holds direction characters counts, so that all versions agree on who it is.

An opened event carries the host, session and project of its bottle. Its device is the one where the bottle was opened. A hatched, renamed, transformed or evolved event belongs to no session, so its host, session and project are empty. A used event belongs to an agent and to no single session, so its session and project are empty.

### The Buddy

It has one of six species. Five stand for the five elements: glint for metal, sprout for wood, ripple for water, ember for fire and pebble for earth. The dragon belongs to none of them. A species is only a look and changes nothing else.

**A species is never picked by itself.** It is the one that `--species` names at the hatch, else the sprout, until the user [changes it](#another-species). If the logs hold a Buddy of a species that only a newer version knows, it is still the Buddy: it is drawn as a sprout, no second one can be hatched, and `buddy status` says that a newer version may know it. [Versions before the dragon](sync.md#a-species-that-another-device-does-not-know) do not do that yet.

`buddy hatch [NAME] [--species S]` hatches one, by default Levey the sprout. If the views draw [a pet of the user's own](agent-integration.md#your-own-pet), the answers of `buddy hatch` and `buddy status` leave the species out of the name: `Levey has hatched. It is drawn as your own pet dragon.` The species then only stands in for that pet, for example on a device without it. `buddy status` says so in its last line, `Drawn as your own pet dragon, and as the sprout where that cannot be drawn`, and `buddy hatch` if `--species` was given. If [`buddy look`](agent-integration.md#one-look-for-every-view) chose another species for this device, they leave it out as well and say ``Drawn as the dragon, which `buddy look` chose``. If the logs hold a Buddy already, it writes nothing. If [part of the logs cannot be read](#what-cannot-be-read), it fails and writes nothing, because that part may hold one. The same goes for a log that [has lost events](sync.md#a-log-that-lost-something) which the sync repository still holds: an older hatch in them would win once they are back. After hatching it reads the logs again, and says so if an older hatch counts instead.

`buddy rename NAME` gives it another name, on every device that holds the event. The [latest rename](decisions/011-identity-from-the-event-logs.md#later-changes) counts. The species, the ID and the level stay. If it has that name already, or there is no Buddy or part of the logs cannot be read, nothing is written, and in the last two cases the command fails. Afterwards it reads the logs again, and says so if another name counts instead. A `buddy frames` that runs sends the new name after its next look at the logs. The live view of `buddy watch` shows no name.

#### Another species

`buddy species SPECIES` turns the Buddy into another species, on every device that holds the event. The name, the ID and the level stay.

- **It works only once in the life of a Buddy, and from level 10 on.** The species at the hatch is free and does not count, and neither does choosing the one it already has. Before that level and afterwards, the command fails, writes nothing and says why.
- **It asks first,** because it cannot be undone. What it shows before that names the old and the new species, and says so if this device draws something else, such as [a pet of the user's own](agent-integration.md#your-own-pet). `--yes` agrees in advance. Without it and without a terminal, nothing is changed and the command fails.
- Without a species, it prints which one the Buddy is and whether it can still change. `buddy status` has a line about that only while it can.
- **Every view follows,** also those that are open, after its next look at the logs, unless it draws something else than the species of the Buddy.
- **If two devices each change it before they sync,** the [first change counts](decisions/011-identity-from-the-event-logs.md#later-changes) on both, and the other one for nothing. The level is only checked by the command and never by a reader.
- If there is no Buddy, or part of the logs cannot be read, it fails like `buddy rename`. It also fails if this device's log [has lost events](sync.md#a-log-that-lost-something) that the sync repository still holds, because the change may be one of them. If an older hatch arrives during the question, the answer was not meant for that Buddy, and nothing is changed. Afterwards it reads the logs again, and says so if another change counts instead.

`buddy status` prints who it is and writes nothing either. It names every log it [cannot read](#what-cannot-be-read), answers from the rest, and then ends with exit code 1. Without a Buddy, it says how to hatch one, or how to get back what this device's log has lost. If the sync repository holds [another version of this device's log](sync.md#a-copy-that-is-not-what-this-device-sent), it says so, also with a Buddy. For 30 days, it names each other device whose [log was rewritten](sync.md#a-log-that-was-rewritten). `buddy status --json` writes one JSON object to stdout:

| Field | Meaning |
| --- | --- |
| `v` | Version of the answer, currently 1 |
| `buddy` | `null` without a Buddy. Otherwise its `id`, `name`, `species`, `hatched_at` in milliseconds since the Unix epoch, and `hatched_on`, the name of the device. |
| `level`, `xp` | Those of [`buddy level`](progression.md#the-command) |
| `look` | Only if [`buddy look`](agent-integration.md#one-look-for-every-view) chose one that can be read. `kind` is `pet` with the `id` of the folder, `species` with a `species`, or `hatched`. |
| `looks` | What `buddy look` can choose from, for a menu: `species` with their names and `pets` with the IDs of the folders in `pets/`, whether or not each can be drawn. `drawn` is what views draw if they are asked for nothing else, also if nothing was chosen, as `kind` `pet` with an `id` or `species` with a `species`. |
| `forms` | The [forms](evolution.md#the-forms) of a Buddy, for a menu: `all` in the order of the levels, each with `key`, `title`, `milestone`, `level`, `reached` and `evolved`, `ready`, the [evolutions that are ready](evolution.md#ready-and-evolved), `chosen`, the key of the one that [`buddy look --form`](evolution.md#choose-a-form) chose, or `null`, `is_chosen_unknown`, which is `true` if `form.json` names a form that this version does not know, `drawn`, the key of the one that views draw, which is the chosen one or else the one that the Buddy has, and `effects`, which is `false` after [`buddy look --effects off`](evolution.md#choose-a-form), else `true`. `why_not` says in one line why `form.json` does not count, and is `null` if it does or is not there. |
| `usage` | Only if something is known about the [limits of Claude Code](agent-integration.md#the-limits-of-claude-code): the line that `buddy usage` prints |
| `own_pet` | Only if there is something to say about [your own pet](agent-integration.md#your-own-pet): it is drawn, or it cannot be, or `pets/` holds several and none is chosen. So it is absent if `pets/` holds none, and if `buddy look` chose a species. `drawn` is the ID of the one that views draw if they are asked for nothing else, or `null` for a species. `why_not` then says why. It also says why a pet that is drawn has its main sheet and not the one [for its form](evolution.md#a-sheet-for-a-form). Else it is `null`. |
| `lost_events` | Only if this device's log [lacks events](sync.md#a-log-that-lost-something) that the sync repository holds or [differs from the copy there](sync.md#a-copy-that-is-not-what-this-device-sent) in any other way, or may do so, as far as the last sync recorded, and then `true`. So it does not always mean a loss: it is also there if only repeated lines differ, or if only the next sync can tell. It is absent once the log holds again what the repository was last seen to hold, also before the next sync. Read `held_back.kind` to tell these apart. The exit code does not change. |
| `held_back` | Only together with `lost_events`, and says which case it is. `kind` is `lacks` if events are only in the repository, `repeats` if all are here too and only [lines that repeat an event](sync.md#lines-that-only-repeat-an-event) differ, so that nothing is lost, `unknown` if only the next sync can tell, else `differs`. `is_copy_own` tells whether the copy there is the one this device sent last, or is `null` if that is not known. `gone` is the number of events only there, `changed` of those with other content, `moved` of those in another place, and `inserted` of those only here among the others. All are 0 if they are not known, for example because the log changed [after the last sync](sync.md#between-two-syncs). |
| `rewritten_logs` | Only if a [log of another device was rewritten](sync.md#a-log-that-was-rewritten), also longer than 30 days ago. One entry per finding, the oldest first: `device` is the ID, `name` the name in the new log or else the ID, `noticed_at` the time in milliseconds since the Unix epoch, and `gone`, `changed`, `moved` and `inserted` are numbers of events. The exit code does not change. |
| `gaps` | Only if part of the logs cannot be read, and then the exit code is 1. One entry per log: `log` is the name of the file, or `null` for the whole folder, and `reason` says why. `damaged_lines` is their number, if the rest of the file could be read. |
| `data_directory` | The [data directory](architecture.md#data-directory) the answer comes from, as an absolute path, also if it does not exist yet, or `null` if its path is no text. [Without a place for the data](#without-a-place-for-the-data), the command fails without an answer. A program started from the Finder or the Dock lacks a `BUDDY_HOME` that only the shell sets, and reads another one than the hooks write to. A desktop pet shows this instead of working it out itself. |

`buddy watch` and `buddy frames` draw its species unless `--species` or [`buddy look`](agent-integration.md#one-look-for-every-view) names another or [a pet of the user's own](agent-integration.md#your-own-pet) takes its place. [The mod](agent-integration.md#inside-claude-code) follows them.

### The event of an evolution

`buddy evolve` writes an event of the kind `evolved`. [Evolution](evolution.md#once-for-each-buddy) says what follows from it, and [decision 038](decisions/038-an-evolution-is-started-by-the-user.md) why.

| Field | For `evolved` |
| --- | --- |
| `v`, `id`, `device`, `device_label`, `at` | As in [every event](#events). The time decides nothing about the form. |
| `host`, `session`, `project` | Empty, as for a rename, because it belongs to no session |
| `buddy` | The ID of the Buddy that evolves |
| `form` | The key of the [form](evolution.md#the-forms), such as `ascended-2`. It has 1 to 32 lowercase letters, digits and hyphens. |

- **It has no `name`, `species` or `bottle`,** leaves no bottle and earns no [XP](progression.md#what-earns-xp).
- **A reader ignores what it does not need,** as for a rename and a change of species. So an event with a session or with one of these fields, from another program or written by hand, counts all the same.
- **It counts if** its `buddy` is the one of the Buddy that counts and its `form` is one that this version knows. Otherwise it counts for nothing, and is no [gap](#what-cannot-be-read). After an update that knows the form, it counts.
- **It stands for its form and every form below,** and shows none above the level. It [waits for the level](evolution.md#once-for-each-buddy) then.
- **There twice, it counts once,** also under two event IDs and in two logs.
- **The schema version stays 1.** Older versions skip the kind, and their sync takes the line in and sends it on unchanged, as with [the kinds before it](decisions/011-identity-from-the-event-logs.md#versions-that-do-not-know-it). Tried with a build of version 0.6.0: with these events in the logs, `status`, `level`, `line` and `watch` say the same as without them, and its sync brings them to another device.

### The tokens of a day

After `buddy tokens on`, [`buddy tokens`](tokens.md#a-lifetime-of-tokens) writes an event of the kind `used` for each agent and each day that is over. [How it adds up](tokens.md#how-it-adds-up) says what follows from it, and [decision 042](decisions/042-a-lifetime-of-tokens.md) why.

```json
{"v":1, "id":"…", "device":"…", "device_label":"desk", "at":1798848000000,
 "host":"claude", "session":"", "project":"", "kind":"used",
 "day":"2026-12-31", "by":"ccusage 20.1.8",
 "models":{"claude-opus-4-5-20251101":[697,35447,83554,2886968]},
 "sessions":{"9f2c41d07be6a835":[3006666,58210]}}
```

| Field | For `used` |
| --- | --- |
| `v`, `id`, `device`, `device_label`, `at` | As in [every event](#events). The time decides nothing about the count. |
| `host` | The agent, as ccusage calls it. That can be one that Buddy does not listen to. |
| `session`, `project` | Empty |
| `day` | The day in UTC that was counted, in this form only |
| `by` | What counted, with its version. Versions are compared by their three numbers. One that cannot be read counts as the oldest. |
| `models` | For each model, its tokens of input, output, cache writes and cache reads |
| `sessions` | For each session, its tokens on that day, and the second of the day in which it was last active, counted from 1. 0 means that ccusage did not say. Both ends of a second count as the same. |

- **It always holds the whole day,** and never what was added since an earlier one. An event is never changed. A later one may take its place.
- **The tokens of the day are the sum of its sessions.** What they have beyond those of the models belongs to no model and is none of the four parts, such as some tokens of reasoning. For Codex, the total of a session can be less than the sum of its four parts. The day counts by whichever of the two is higher for the whole day, and each of its sessions by the same one.
- **The name of a session is a hash of its ID,** FNV-1a with 64 bits, as 16 hexadecimal digits. Of an ID that is a path, only the last part counts. Two sessions with one name are added and count as one.
- **If the sessions do not add up to the day,** as ccusage says it for some of Qwen Code, or if there are more than 4096, there is a single one that stands for the day: with the hash of the device ID as its name, all tokens of the day, and 0. No other device has that one. A later event with the sessions takes its place if it counts more, or if a newer version counts the same.
- **It leaves no bottle, earns no [XP](progression.md#what-earns-xp) and does not end a [nap](#napping).**
- **The schema version stays 1.** Older versions skip the kind, and their sync takes the line in and sends it on unchanged. Tried with a build of version 0.7.0.

### What cannot be read

Every command that shows what the logs hold says so if it could not read all of them. There is one notion for all, a gap:

- The folder `events/` or a log in it cannot be opened or read, for example for lack of permission.
- The folder `events/`, the data directory or a folder above it is **a link that leads nowhere**, for example to a disk that is not connected. The logs may well be there, so this is not the same as having none.
- A line is damaged: it is no JSON object in UTF-8. That includes a file that holds something else altogether.

These are no gaps, and nothing is said:

- An object of an unknown kind or schema version, which a newer Buddy wrote
- An event that breaks a rule, such as a hatch without a name or with a species that is no word in lowercase letters. It counts for nothing on every device.
- A line that starts like an object and stops before its end, and empty lines. As the last line, it may still be arriving. Anywhere else, [a write was interrupted](#interrupted-writes).
- A log that is not there. The same goes for the folder `events/` and the data directory, as before the first event.

| Command | With a gap |
| --- | --- |
| `buddy status` | Names every log on stderr, with `--json` in `gaps` instead. Exit code 1. |
| `buddy level` | One line on stderr, with `--json` `gaps` instead. Exit code 0. |
| `buddy line` | The line ends in `some logs unread`. Nothing on stderr, exit code 0. If the folder `events/` as a whole cannot be read, an error on stderr, no line and exit code 1. |
| `buddy open`, and `buddy watch` without a terminal | One line on stderr. Stdout and the exit code stay as they are. |
| `buddy watch` | `some logs unread` in the sky above the level, where [there is room for the level](progression.md) and no message. Enter without a bottle says it in every size, and leaving the view writes the line of the other commands. |
| `buddy frames` | `incomplete` in the [state](agent-integration.md#inside-claude-code). The mod shows it as text. |
| `buddy hatch`, `buddy rename`, `buddy species`, `buddy evolve` | Fail and write nothing |
| `buddy tokens` | One line on stderr if it shows [a lifetime](tokens.md#a-lifetime-of-tokens). If it is to store days and the log of this device cannot be read, it stores none, and the exit code is 1. |
| `buddy sync`, `buddy sync restore`, `buddy sync keep` | Fail if this device's own log cannot be opened, also behind a link that leads nowhere. Nothing is sent, and neither this device's log nor the copy of it is replaced then. A log of another device that cannot be read is replaced by the copy that arrives, or [skipped and named](sync.md#a-log-that-is-skipped). Damaged lines [never leave the device](sync.md#the-contract-of-a-transport). |
| `buddy hook` | Never fails and never writes to stdout, as always. Behind a link that leads nowhere, its event is lost, and it says so on stderr. |

**Nothing is ever created in the place that such a link leads to.** Once the disk is back, that would be hidden below it, or be taken for the logs. So every command that has to write there fails and names the link.

A log that could be read before stays as it was known until it can be read again. A running view also notices damage to what it has read already, as long as the log keeps its length and gets a new modification time. [Recovery](recovery.md#a-log-cannot-be-read) says what helps.

### Without a place for the data

Without `BUDDY_HOME`, and on Linux `XDG_DATA_HOME` or on Windows `LOCALAPPDATA`, the [data directory](architecture.md#data-directory) is in the home directory. If the system knows none, there is no place for the data. A home directory that is a relative path counts as none, and so does such a value of the last two variables: it would mean another folder in each place where Buddy is started. Only `BUDDY_HOME` may be relative, because the user sets it for Buddy alone. This is no gap, because no log is missing: nobody can say where the logs would be. **Every command that needs the data directory then fails in the same way.** It writes one line to stderr that says to set `BUDDY_HOME`, nothing to stdout, and ends with exit code 1. An answer such as `nothing waiting` would look like that of a user without a session, and nothing would ever change it.

| Command | Without a place for the data |
| --- | --- |
| `buddy hook` | Says so on stderr and succeeds, as always. Its event is lost. |
| `buddy usage --tee` | Passes everything on first |
| `buddy run test-failures` | Works, because it needs no data. A recipe does not run and ends with exit code 3, because nobody can tell whether it was learned. |
| `buddy skills` | Outside of a git repository, it lists the bundled skills, which need no data either |
| `buddy connect`, `buddy disconnect` | Need no data directory, but the settings of the agent, which are in the home directory too. They say to name the file with `--file`. With that, or with the variable of the agent for its folder, they work. |
| All others | Fail |

### Large lines

**No line is too long to count.** What a newer Buddy adds to an event is kept when the log is sent, whatever its size, and a limit would make versions disagree about what counts. So a line must not cost a view much more memory than its size, because whoever can write to the sync repository chooses what is in it:

- **A view** holds only the fields that an event can have. It checks the others and holds nothing of them, whether they are one long text, a list of a million numbers or a million fields. Of the two fields that hold more than a text, `models` and `sessions`, it holds at most 4096 names with up to five numbers each. One with more, or of another shape, counts as if it held nothing, and the event is then none that this version understands. That limit is for each line: a log of nothing but such events can cost a view about three times as much as one of others.
- **A sync** also needs the names and places of all fields in a line, because it compares and sends them in a fixed order. So does every command that [compares the log here with what was sent](sync.md#between-two-syncs), such as `buddy status` and `buddy hatch` once sync is set up. This list exists for one or two lines at a time. A long value costs nothing more in it, but each field does. What is kept for the comparison of two logs is one text for each event.
- The [limits of a sync](sync.md#the-contract-of-a-transport) hold for a whole log, so for a single line too. They are checked before a log is read. Nothing limits a log that something else than Buddy puts into `events/`.

Measured on a Mac mini, with one line of 31 MiB in this device's log, and for the last column in the copy as well:

| The line holds | `buddy status`, no sync | `buddy status`, with sync | `buddy sync restore` |
| --- | --- | --- | --- |
| One long text | 34 MB | 34 MB | 316 MB, 0.9 s |
| A list of zeros | 34 MB | 65 MB | 316 MB, 3.6 s |
| 3.1 million fields | 34 MB | 291 MB, 0.7 s | 1071 MB, 14 s |
| 3.6 million fields with short names | 34 MB | 317 MB, 0.9 s | 1174 MB, 17 s |

Other lines may cost more. An ordinary event has about ten fields.

### Interrupted writes

A crash, a power cut or a full disk can stop a write in the middle of a line. Whoever adds the next event first closes that line with a line break, and changes nothing else in the log.

- **If only the line break was missing**, the event counts from then on. `buddy hatch`, `buddy rename`, `buddy species SPECIES` and `buddy evolve` close the last line of this device's log before they decide anything, also whether there is a Buddy or the name or the species is the same already.
- **If more was missing**, that one event is lost. It was never recorded, so no command mentions it, neither before the line is closed nor after. The rest of the line stays in the log, does no harm and never leaves the device.

Whether a line is damaged does not depend on what follows it. So adding an event never turns a log that can be read into one with a gap. Once `buddy hatch`, `buddy rename`, `buddy species` or `buddy evolve` has recorded its event, it succeeds. If a log cannot be read any more by then, it says that on stderr, and on stdout that the event is recorded but may not count. It draws no conclusion from what it knew before.

### State

| Kind | Session | Bottle |
| --- | --- | --- |
| `working` | Works | Removed |
| `needs_you` | Waits for the user, and the Buddy waves | Replaced by a needs-you bottle |
| `finished` | Rests | Replaced by a finished bottle |
| `ended` | Over, or its turn was interrupted in an agent that tells it, such as Codex | A needs-you bottle is removed, a finished one stays |
| `opened` | Unchanged, so the Buddy keeps waving | Removed on every device |

**Which bottle comes first** One rule in `src/events.rs` orders every list of bottles and every choice of one. Bottles of sessions that need you come first, the longest wait before the others. Then come the finished ones, the latest first, because you want what has just finished and old ones are stale. If two events have the same time, the lower event ID goes first. The order in which logs are read plays no part.

These limits live in `src/events.rs`:

| Limit | Value | Effect |
| --- | --- | --- |
| Heartbeat | 1 minute | A tool call in a session that already works is recorded again after this long. |
| Stale work | 10 minutes | A working session without an event no longer counts as working. |
| Nap | 10 minutes | Without any event for this long, the Buddy [naps](#napping). |
| Expiry | 12 hours | Bottles disappear and waving stops, also when a session never reported its end. |

### Napping

The Buddy naps while no session waits or works and the last event is at least 10 minutes old. That shows that nothing is happening.

- It comes after waiting and before everything else. Unopened bottles do not keep it awake.
- Any new event in any log wakes it, also an opened bottle or one from another device. Only [the tokens of a day](#the-tokens-of-a-day) do not: that Buddy counts is nothing that happens.
- Before the first event it is awake.
- An event 10 minutes or more ahead of the clock does not end the quiet until then. Otherwise a device with a wrong date would keep the Buddy awake. This is only about the quiet time. A session that the views count as waiting or working keeps the Buddy awake, also one from a device whose [clock is ahead](sync.md#open-questions).

### The journal

The journal counts the finished turns of today and of the seven days before, from all devices. `src/companion/journal.rs` holds its rules.

- It counts every finished turn, also one that [earns no XP](progression.md#rule-set-2), such as a very short one. An end that is reported twice counts once, on the day of the first report.
- A day goes from midnight to midnight where the view runs. The caller supplies these moments. So two devices in different time zones can put the same turn on different days.
- The day of a turn follows from the clock of the device that recorded it. A turn dated tomorrow or later is left out until that day.

| Finished today | Sandcastle |
| --- | --- |
| 0 | None |
| 1 | A mound |
| 3 | A tower |
| 10 | A wall around the tower |
| 30 | Two corner towers |
| 60 | All towers higher |
| 120 | A flag. This is the last stage. |

The first turn shows at once. After that the steps get wider, so that a light day and a heavy one both have something to build.

A past day with 1 to 99 finished turns leaves a scallop, and one with 100 or more a starfish for a big day. A day without any leaves its place empty. There is no streak and no number, and nothing is lost by being away.

## Planned

| Concept | Identity and scope | Invariant |
| --- | --- | --- |
| Skill definition | Source, skill ID and version | Declares inputs, result shape and required capabilities. |
| Learned skill | Buddy ID, source and skill ID, for a [project's skill](skills.md#learning) also the repository on this device, with its worktrees | Only the user teaches one. Learning twice is harmless. Each device confirms it before use. |
| Mastery | Buddy ID, source and skill ID | A successful execution contributes at most once. |
| Execution | Unique execution ID | Only internal accounting retries reuse the ID. A new invocation gets a new ID. |
| Workspace | Device-local reference | Resolve the workspace per request, never from the last active session. |

## Boundaries

The pet owns learned abilities and mastery. The device owns installed implementations, credentials, paths and grants. A learned skill may be unavailable on another machine.

Use stable IDs independent of display names, timestamps and paths. Keep execution results out of the event logs. Project memory and autonomous tasks are future concepts.
