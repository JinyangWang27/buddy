# Tokens

`buddy tokens` says how many tokens your agents have used in the sessions that they still keep on this device. [ccusage](https://github.com/ccusage/ccusage), a program that you install yourself, does the counting. Buddy finds it, asks it, checks its answer and shows that. [Decision 041](decisions/041-tokens-from-ccusage.md) gives the reasons.

- **It may not be all you ever used.** Agents delete old sessions. Claude Code does so after 30 days, unless you changed that. What is deleted is missing here, unless you [have Buddy store it](#a-lifetime-of-tokens).
- **Nothing is stored unless you say so.** Until [`buddy tokens on`](#a-lifetime-of-tokens), Buddy writes no count down, and each call counts anew.
- **It runs only when you type it.** No hook, no view and no sync starts ccusage.
- **Tokens earn nothing.** [XP](progression.md) does not depend on them.

## Set it up

Install ccusage 20.1.0 or later:

```sh
npm install -g ccusage
```

`brew install ccusage` works too. Running it with `npx` or `bunx` does not install it, so Buddy does not find it then. Buddy installs nothing by itself.

## What it shows

```console
$ buddy tokens
Tokens in the sessions that your agents still keep, 2026-12-27 to 2027-01-02 (UTC)

                                input   output cache write cache read    total
Claude Code                      9.5K   507.1K        1.2M      41.1M    42.8M
  claude-opus-4-5-20251101       4.8K   261.4K      643.7K      20.7M    21.7M
  claude-sonnet-4-5-20250929     2.6K   139.7K      353.8K      11.2M    11.7M
  claude-haiku-4-5-20251001      2.2K   106.1K      234.0K       9.1M     9.5M
Codex                          279.1K   118.1K           0       7.0M     7.4M
  gpt-5.5                      279.1K   118.1K           0       7.0M     7.4M

All                            288.6K   625.2K        1.2M      48.1M    50.3M
Last 30 days                   288.6K   625.2K        1.2M      48.1M    50.3M
Today                           59.5K    95.3K      179.3K       7.6M     7.9M

Counted by ccusage 20.1.8, offline. Agents delete old sessions, so this can be less than all you ever used. `buddy tokens on` stores each day.
```

- **The four kinds stand apart**, because what is read from a cache is most of any total and says the least about the work.
- **A total can be more than its four parts.** Some agents count tokens, such as those of reasoning, that are none of the four. Then a line below the table says how many.
- **Every day is one in UTC**, as for [XP](progression.md#rule-set-2). So "Today" can begin in the middle of your day. "Last 30 days" has today and the 29 days before.
- **The agents are those that ccusage knows.** Of [those that Buddy listens to](agent-integration.md), these are Claude Code, Codex, GitHub Copilot CLI, Qwen Code and Hermes Agent, and not CodeBuddy Code, WorkBuddy and QwenWork. Others, such as OpenCode or Gemini CLI, show too, under the name that ccusage has for them.
- **There is no price.** ccusage itself shows an estimate.
- **The numbers are as good as ccusage's.** Buddy does not read the sessions, so it cannot check them against those. But if ccusage warns that it could not read something, or may have counted it twice, its warnings stand below the table. It does not tell of every entry that it could not make sense of. `ccusage daily --debug` does.

## A lifetime of tokens

`buddy tokens on` has Buddy store the tokens of each day, so that the total stays when your agents delete their sessions. It is off until then. It first says what is read, stored and synced, and asks. `--yes` agrees in advance. Then it stores every day that your agents still have and that is over, in UTC.

From then on, `buddy tokens` shows all that is stored, of all your devices, and today as this device has it:

```console
$ buddy tokens
Tokens on all your devices, 2026-07-14 to 2027-01-02 (UTC)

                                input   output cache write cache read    total
Claude Code                     61.2K     3.4M        8.1M     283.5M   295.1M
  claude-opus-4-5-20251101      61.2K     3.4M        8.1M     283.5M   295.1M

All                             61.2K     3.4M        8.1M     283.5M   295.1M
Last 30 days                     9.5K   507.1K        1.2M      41.1M    42.8M
Today                             640    35.3K       79.3K       2.6M     2.7M

Stored until 2027-01-01. Today is that of this device alone. Counted by ccusage 20.1.8, offline.
```

- **Nothing runs by itself.** Days are stored when you type `buddy tokens`. So do that before your agents delete their sessions, for Claude Code at least every four weeks.
- **`buddy tokens off` stops it** on this device. What is stored stays, and `buddy tokens` again shows what your agents still keep, with one line about what is stored. Nothing more is stored once the command has ended, also if another `buddy tokens` is still at work.
- **With [sync](sync.md), the days of your devices add up.** Turn it on on each device that is to store its own. A device on which it is off still takes in the days of the others.
- **Each day takes one more run of ccusage,** once. With 2.5 GB of sessions, that is about half a second for each, so the first time can take a minute or two. If you stop it, or if ccusage cannot answer for a day, the next call goes on.
- **Nothing is stored while the log of this device [may have lost something](sync.md#a-log-that-lost-something)** that the sync repository still holds, or while that log cannot be read. `buddy tokens` then says what helps.

### How it adds up

Each device records for itself, for every agent and every day that is over, one count of the whole day. Three rules say which counts make the total:

1. **Of one device's records of a day, that of the newest ccusage counts, and of those the highest.** A day is recorded again only if the new count would win by this rule, and only while ccusage still finds all of it: every session of the record, and none that now ends earlier. So a newer ccusage can correct a day also downward, and deleted sessions never lower one. Where ccusage does not say when a session was last active, nobody can tell whether it is whole, and the day only ever rises. The same goes for a day that is [stored without its sessions](#what-stays-an-estimate), until a newer ccusage tells them apart and counts at least as much.
2. **While ccusage warns that it may count usage of an agent twice, no recorded day of that agent is raised.** That holds also if it warns only when it is asked about that one day. Its words for that are "may be counted twice". They are about Codex, where the tokens of a session move to the day of its fork if only the fork is left.
3. **The days of all devices are added, and only a session that several devices have counts once.** Equal numbers alone never make two days the same. Of the copies of a session, the one that reaches furthest into the day counts, because it is the most complete one. Only between equally complete ones does the newest ccusage decide, and then the highest number. ccusage does not say of every agent how far a session reaches, for Hermes Agent for example. Such a copy counts after one that has a time, and among them the highest number counts.

Records are only ever added and never changed. The total is the same in whichever order they arrive, and if some arrive twice. [Decision 042](decisions/042-a-lifetime-of-tokens.md) gives the reasons.

### What stays an estimate

A total over months and devices cannot be exact once the sessions are gone. These limits are known, and no further rule tries to hide them:

| What happens | What the total does |
| --- | --- |
| Each device has sessions of its own, also if one is off for weeks | Nothing is off |
| Your home folder moves or is copied to another device, and you never fork a session | At most 1 % too low, and up to 5 % if most sessions go on for weeks on both at once: of one that both use on one day, only one part counts. |
| The same, and you fork sessions | Up to 10 % too high, and up to 15 % if most sessions go on for weeks on both. ccusage counts what two forks share for one of them, and that can be another one on each device. |
| ccusage counts too much until an update | The days whose sessions are still there are corrected, and older ones keep the error. So does every day with a session of which ccusage does not say when it was last active, as for Hermes Agent. |
| An update of ccusage counts less | The total can fall |
| The parent of a Codex session is gone when its day is first recorded | Its tokens count twice on that day, also if another device has the right count |
| You delete files of subagents by hand | The next version of ccusage counts less, and that looks like a correction |
| The data directory of Buddy is copied to another computer | Both count as one device, so of each day only one count is left. [Sync notices that](sync.md#a-copy-that-is-not-what-this-device-sent). |
| You do not type `buddy tokens` for longer than your agents keep their sessions | The days between are missing |

- **The percentages come from a simulation**: 75 days on two or three devices, made-up sessions that are deleted after 30 days, and the real ccusage. Real use can be worse.
- **On a day that devices share in part, the split by model is an estimate too.** Nobody notes which session used which model, so each number gets smaller by the same factor.
- **ccusage gives some sessions of Qwen Code as a whole on their last day.** On such a day, the day is stored without its sessions. Two devices that share one then both count it, until a newer ccusage has told the sessions apart on both. If that one counts less, the day keeps the higher count without its sessions, because nobody can tell a correction from deleted sessions there.

## When there is no answer

Then the reason is on stderr, nothing is on stdout, and the exit code is 1. If days are stored, they are still shown on stdout, without today.

| What is wrong | What Buddy does |
| --- | --- |
| ccusage is not on your `PATH` | Names two ways to install it |
| It is older than 20.1.0, or does not say which version it is | Asks for an update. The last versions before that one gave the same fields, but counted Qwen Code almost twice and missed the newest sessions of Copilot CLI. |
| It fails, for example because it cannot find `node` | Shows the line in which it says why |
| It does not end within 60 seconds | Ends it, with all that it started |
| Its answer is none that Buddy understands, or its numbers do not add up | Shows none of them, because they could be wrong |

If there is no session with tokens, that is an answer: it says so, and the exit code is 0.

## What is read and what leaves the device

**ccusage reads the sessions of your agents**, and these hold your prompts and your code. Buddy gets only the counts, with the days, the names of the agents and the models, and for a day that it stores the ID of each session and when that was last active. It opens none of these files itself.

**Nothing leaves the device through ccusage.** Buddy has it work offline, with the prices and the model names that it was built with, and turns its telemetry off for this call.

**After `buddy tokens on`, each day goes into the [event log](domain-model.md#the-tokens-of-a-day) of this device.** If you have set up [sync](sync.md), a copy of that log goes to your repository. So whoever can read the repository sees how many tokens you used on each day with which agent and model, in how many sessions, and when each was last active. There is no price and no prompt in it. Each session has a hash of its ID there, which is short and no secret: the events of your [connected agents](agent-integration.md#what-is-stored) hold the ID itself with the name of the project, so the two can be matched. What was sent stays in the repository, also after `buddy tokens off`.

**One other file is written in any case**, `ccusage/ccusage.json` in the [data directory](architecture.md#data-directory), and it says nothing. ccusage would otherwise take its settings from the folder that you stand in, and a repository could bring some that leave out days. Your own settings for ccusage do not count here either.

## How ccusage is found and run

- **Only folders of the `PATH` that are absolute count**, and the first one that has it. So a `ccusage` in the folder where you stand never runs by accident, also if the `PATH` has a `.`. Among the absolute ones, your `PATH` decides, as in your shell.
- On Windows, it is `ccusage.exe`, `ccusage.cmd` or `ccusage.bat`. npm also puts a `ccusage` without an ending there, which is for Git Bash and which Windows cannot start.
- **It runs in a folder of Buddy's own**, the one with that file. What ccusage needs to start, such as `node`, can then not come from the folder where you stand either, and no version manager looks there for a file that names another version. For this reason, a relative path in a variable such as `CLAUDE_CONFIG_DIR` leads nowhere.
- It gets the variables of your shell, so it finds the sessions where your agents keep them.
- It is asked for its version first, and then once for everything:

```sh
CCUSAGE_TELEMETRY_DISABLED=1 ccusage daily --by-agent --json --offline --no-cost --timezone UTC --config ccusage.json
```

- For each [day that is to be stored](#a-lifetime-of-tokens), it is asked once more, with `--sections daily,session` and that day as `--since` and `--until`.
- Both runs together have 60 seconds, and so has each run for a day. Ctrl-C ends ccusage too.
- Of the answer, Buddy checks that the days add up to the total and the agents to each day, that no day is there twice, and that the models have no more than their agent. Fields that it does not know make no difference.
- For Codex, ccusage takes the total from the session, and that can be less than its parts. Then the sum of the parts counts as the total.

## For programs

`buddy tokens --json` prints one JSON object, with exact numbers:

| Field | Value |
| --- | --- |
| `by` | What counted, such as `ccusage 20.1.8` |
| `today` | The day that it was asked, in UTC |
| `storing` | Whether this device stores its days |
| `lifetime` | `null` if no day is stored. Else the sums of [all that is stored](#a-lifetime-of-tokens), with today if this device stores its days: `stored_until`, the last day that is stored, or `null`, `all`, the tokens of all days, and `first_day`, `last_day`, `last_30_days`, `used_today` and `agents` as below. |
| `first_day`, `last_day` | The first and the last day with tokens. `null` if there is none. |
| `kept` | The tokens of all sessions that the agents still keep |
| `last_30_days`, `used_today` | Those of the 30 days that end with today, and those of today |
| `agents` | A list with the most used first. Each has `agent`, as ccusage calls it, its tokens, and `models`, a list in which each has `model` and its tokens. |
| `warnings` | A list with what ccusage warns of, one text for each and at most 20. Usually empty. If not, some of the numbers may be too low or too high. |

If ccusage gave no answer and days are stored, only `today`, `storing` and `lifetime` are there, and the exit code is 1.

Tokens are six numbers: `input`, `output`, `cache_write`, `cache_read`, `other`, and `total`, which is the sum of the five before it. ccusage does not say which model the `other` ones belong to, so they are only in the sums and with the agents, and always 0 with a model.
