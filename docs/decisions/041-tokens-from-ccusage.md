# 041 — Tokens, counted by ccusage

**Status** Accepted. `buddy tokens` is built as decided here. It shows what the agents still keep. [Decision 042](042-a-lifetime-of-tokens.md) says how Buddy remembers what they delete, if the user wants that. Points 2 and 3 hold as long as the user has not turned that on.

Whoever runs several agents wants to see how many tokens they use. The agents note that in the transcripts of their sessions, each in a format of its own, which changes often. [ccusage](https://github.com/ccusage/ccusage) reads those of about twenty agents.

## Who decided

**The owner, on 2027-01-02:** that Buddy may start a program that reads transcripts, and not before the user has asked for it. That Buddy keeps no cost. That tokens earn no XP, as [decision 010](010-xp-from-the-event-logs.md) says already. What the owner decided about keeping and syncing counts is part of [decision 042](042-a-lifetime-of-tokens.md).

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page.

## Decision

1. **`buddy tokens` runs the ccusage that the user has installed**, and shows its counts. Nothing is bundled, downloaded or installed. Without ccusage, everything else in Buddy works as before.
2. **Buddy itself still reads no transcript.** [Decision 024](024-the-limits-of-claude-code.md) reads no file of Claude Code for its limits, and no other part of Buddy opens a transcript. Here, another program reads them, when the user types the command, and Buddy gets counts. No hook, view or sync starts it.
3. **Nothing is kept, and the answer says what it is.** Agents delete old sessions, so it is the total of what is left, and no lifetime.
4. **It works offline.** ccusage would ask for prices and send a ping once a day. `--offline` stops both, and a variable turns off the second one again, so that one change cannot bring it back.
5. **ccusage runs in a folder of Buddy's own, with empty settings.** Its settings can be in the working directory. In a test, a repository that had some with a first day cut the total from 54 to 15 million. The folder also keeps out what else can come from the working directory: a `node` on Windows, where a script starts one from there first, or the file of a version manager.
6. **20.1.0 is the oldest version.** 20.0.35 and 20.0.46 gave the same fields, but counted Qwen Code almost twice and missed the current sessions of Copilot CLI. The format was stable and the counts were not. Later versions are not refused, because the next point guards against a new format.
7. **An answer that does not add up is not shown.** A wrong number looks like a right one. Only what ccusage adds up itself has to fit, and not what it copies from a session. A total may be more than its four parts: Qwen Code, for one, can report tokens of reasoning beside them. Buddy shows these as `other`. And that of a Codex session is whatever the session says. Where that is less than the parts, their sum counts. Refusing it would hide every other count because of one odd session.
8. **The warnings of ccusage are part of the answer.** If it cannot read a history, it leaves that out, and the rest adds up. So its warnings stand beside the numbers, for a person and for a program.
9. **Days are those of UTC**, as for the limits of XP, so that a day is the same on every device.
10. **The command is in the group `agent`**, like `buddy usage`. It is about the agents and not about sessions that wait.

## What was not chosen

- **Reading the transcripts in Buddy.** The rules against counting twice are over a thousand lines for Claude Code alone, and two of ccusage's readers needed 59 fixes in three months.
- **ccusage as a library.** It is on no registry, and crates.io refuses a package with such a dependency. It would also double the size of Buddy and the time to build it, and it is no faster.
- **Bringing its program along.** That is 9 MB for everybody, and `cargo install` could not do it.
- **Starting it with `npx`** if it is not installed. That downloads and runs whatever is newest, without the user having said so.
- **Looking for it beside the `PATH`**, as Buddy does for terminals. The command is typed in a shell, whose `PATH` has it. A program without that `PATH`, such as the desktop pet, does not ask for tokens.
- **Showing the cost.** It is what the API would charge, and not what a subscription costs. ccusage shows it.

## Consequences

- The counts change when ccusage does. Each answer names the version.
- If ccusage ends one day or changes its format, `buddy tokens` says so, and nothing else is affected.
- Settings that a user has made for ccusage do not apply, also those that name more folders with sessions.
- `base::program` now knows with which endings Windows starts a program, and `base::child` ends there, too, what a script has started.
