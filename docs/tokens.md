# Tokens

`buddy tokens` says how many tokens your agents have used in the sessions that they still keep on this device. [ccusage](https://github.com/ccusage/ccusage), a program that you install yourself, does the counting. Buddy finds it, asks it, checks its answer and shows that. [Decision 041](decisions/041-tokens-from-ccusage.md) gives the reasons.

- **It may not be all you ever used.** Agents delete old sessions. Claude Code does so after 30 days, unless you changed that. What is deleted is missing here.
- **Nothing is kept.** Buddy writes no count down, and each call counts anew. So nothing of it syncs either.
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

Counted by ccusage 20.1.8, offline. Agents delete old sessions, so this can be less than all you ever used.
```

- **The four kinds stand apart**, because what is read from a cache is most of any total and says the least about the work.
- **A total can be more than its four parts.** Some agents count tokens, such as those of reasoning, that are none of the four. Then a line below the table says how many.
- **Every day is one in UTC**, as for [XP](progression.md#rule-set-2). So "Today" can begin in the middle of your day. "Last 30 days" has today and the 29 days before.
- **The agents are those that ccusage knows.** Of [those that Buddy listens to](agent-integration.md), these are Claude Code, Codex, GitHub Copilot CLI, Qwen Code and Hermes Agent, and not CodeBuddy Code, WorkBuddy and QwenWork. Others, such as OpenCode or Gemini CLI, show too, under the name that ccusage has for them.
- **There is no price.** ccusage itself shows an estimate.
- **The numbers are as good as ccusage's.** Buddy does not read the sessions, so it cannot check them against those. But if ccusage warns that it could not read something, or may have counted it twice, its warnings stand below the table. It does not tell of every entry that it could not make sense of. `ccusage daily --debug` does.

## When there is no answer

Then the reason is on stderr, nothing is on stdout, and the exit code is 1.

| What is wrong | What Buddy does |
| --- | --- |
| ccusage is not on your `PATH` | Names two ways to install it |
| It is older than 20.1.0, or does not say which version it is | Asks for an update. The last versions before that one gave the same fields, but counted Qwen Code almost twice and missed the newest sessions of Copilot CLI. |
| It fails, for example because it cannot find `node` | Shows the line in which it says why |
| It does not end within 60 seconds | Ends it, with all that it started |
| Its answer is none that Buddy understands, or its numbers do not add up | Shows none of them, because they could be wrong |

If there is no session with tokens, that is an answer: it says so, and the exit code is 0.

## What is read and what leaves the device

**ccusage reads the sessions of your agents**, and these hold your prompts and your code. Buddy gets only the counts, with the days and the names of the agents and the models. It opens none of these files itself.

**Nothing leaves the device.** Buddy has ccusage work offline, with the prices and the model names that it was built with, and turns its telemetry off for this call.

**One file is written**, `ccusage/ccusage.json` in the [data directory](architecture.md#data-directory), and it says nothing. ccusage would otherwise take its settings from the folder that you stand in, and a repository could bring some that leave out days. Your own settings for ccusage do not count here either.

## How ccusage is found and run

- **Only folders of the `PATH` that are absolute count**, and the first one that has it. So a `ccusage` in the folder where you stand never runs by accident, also if the `PATH` has a `.`. Among the absolute ones, your `PATH` decides, as in your shell.
- On Windows, it is `ccusage.exe`, `ccusage.cmd` or `ccusage.bat`. npm also puts a `ccusage` without an ending there, which is for Git Bash and which Windows cannot start.
- **It runs in a folder of Buddy's own**, the one with that file. What ccusage needs to start, such as `node`, can then not come from the folder where you stand either, and no version manager looks there for a file that names another version. For this reason, a relative path in a variable such as `CLAUDE_CONFIG_DIR` leads nowhere.
- It gets the variables of your shell, so it finds the sessions where your agents keep them.
- It is asked for its version first, and then once for everything:

```sh
CCUSAGE_TELEMETRY_DISABLED=1 ccusage daily --by-agent --json --offline --no-cost --timezone UTC --config ccusage.json
```

- Both runs together have 60 seconds. Ctrl-C ends ccusage too.
- Of the answer, Buddy checks that the days add up to the total and the agents to each day, that no day is there twice, and that the models have no more than their agent. Fields that it does not know make no difference.
- For Codex, ccusage takes the total from the session, and that can be less than its parts. Then the sum of the parts counts as the total.

## For programs

`buddy tokens --json` prints one JSON object, with exact numbers:

| Field | Value |
| --- | --- |
| `by` | What counted, such as `ccusage 20.1.8` |
| `today` | The day that it was asked, in UTC |
| `first_day`, `last_day` | The first and the last day with tokens. `null` if there is none. |
| `kept` | The tokens of all sessions that the agents still keep |
| `last_30_days`, `used_today` | Those of the 30 days that end with today, and those of today |
| `agents` | A list with the most used first. Each has `agent`, as ccusage calls it, its tokens, and `models`, a list in which each has `model` and its tokens. |
| `warnings` | A list with what ccusage warns of, one text for each and at most 20. Usually empty. If not, some of the numbers may be too low or too high. |

Tokens are six numbers: `input`, `output`, `cache_write`, `cache_read`, `other`, and `total`, which is the sum of the five before it. ccusage does not say which model the `other` ones belong to, so they are only in the sums and with the agents, and always 0 with a model.
