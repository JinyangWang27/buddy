# 022 — One file for each agent program

**Status** Accepted.

Buddy turned the hooks of Claude Code and Codex into the same few [events](../domain-model.md#events) from the start, and the pet, the bubbles and the sync know nothing else. But what is particular to one agent was in four places: the translation in `hook`, the entries and texts in `connect`, the search for a pane in `codex`, and the name `claude` in `open` and `frames`. There were two lists of agents. With two agents that was bearable. A third would have touched all of it.

## Decision

**All that is particular to an agent is in its own file, `src/agent/NAME.rs`, as one value of the type `Adapter`.** The rest of Buddy knows an agent only by the enum `Agent` and through its adapter. How hooks are laid out in a settings file is in `src/agent/entries.rs`: Copilot CLI and Hermes Agent have one each, all others share that of Claude Code, and an adapter names which one it uses. It also names [the format of the file](#an-agent-whose-settings-are-yaml).

| Part of an adapter | What it says |
| --- | --- |
| `name`, `title` | The argument of `buddy hook`, which is also in the logs and never changes, and what users call the agent |
| `read` | What a payload means: a session, a kind of event, a folder, or nothing. Each agent has a type of its own for the fields Buddy reads, so no format leaks into another. Only agents that took over the hooks of Claude Code [share one](#agents-that-took-over-the-hooks-of-claude-code). |
| `is_recorded` | Whether there is a recording of it. If not, `buddy connect` says [that nobody has tried it](#an-agent-that-nobody-could-record). |
| `tells_when_it_waits` | Whether the pet can wave for it. If not, `buddy connect` says so before it asks. |
| `pane` | Whether the hook's own variables name the pane, or a search has to find it |
| `settings` | The file with its hooks, its format and how hooks are laid out in it, the entries, whether Buddy can connect it on Windows, and what to tell the user before and after |

- **An enum and a struct, no trait and no plugins of Buddy.** Buddy supports a short list of agents, and each is compiled in. Leaving out a part of an adapter does not compile. A plugin system would have to load code of others, and nobody needs that.
- **An ability that is missing is declared, not discovered.** An agent that cannot say that it waits may be connected all the same, but its user learns that at once and not after a missed question.
- **Each agent has a recording of a real session** in [`tests/payloads/`](../../tests/payloads/README.md), except [one that nobody could record](#an-agent-that-nobody-could-record). The tests connect the agent, pass on only what the new entries ask for, and compare what lands in the log. If an agent changes its format, recording again shows it. A payload that was written by hand never stands among them.

## The first one that was added

GitHub Copilot CLI showed what a recording is for. Its documentation names the events. That the hooks of a subagent come with a session ID of their own, that a plan waits without a notification, and that Copilot also runs the hooks that a project has for Claude Code, was only seen in the real program. It needed two things outside of its own file: a second way to lay out hooks in `entries`, and in `Report` that a session may be one that nobody knows. A real model later showed a third: Copilot runs other tools while a plan waits, so `Report` also says whether it is about a plan.

## Agents that took over the hooks of Claude Code

Qwen Code and CodeBuddy Code have the events, the fields and the settings of Claude Code under other names of files. What such payloads mean is once in `src/agent/like_claude.rs`. The next agent like that is a file with its name, its settings and its entries, and `read` only holds what it does differently. An agent whose payloads merely look similar, as those of Codex and Copilot CLI, keeps a type of its own.

## An agent whose settings are YAML

Hermes Agent has hooks like the others, but in `config.yaml`, where its user keeps all other settings too, with comments. A JSON file is read as a whole and written anew. Done to this one, that would cost every comment.

**So Buddy replaces only the lines of `hooks`, and then checks itself.** It finds the lines in a simple way: from `hooks:` at the start of a line to the next line that starts with anything but a space or a comment. That is wrong for some YAML that a person could write. So it reads the text before and after with a real parser. If anything but `hooks` differs, or `hooks` is not what it should be, it refuses the file and changes nothing. A mistake in finding the lines can cost a connection, but never a setting.

- **The parser is `yaml-rust2`,** without its optional features. It is written in Rust alone, and Buddy only reads with it. `serde_yaml`, which more programs use, is no longer maintained.
- **Buddy writes the few lines itself.** `hooks` holds only maps, lists, texts, numbers and yes or no. What the parser reads there and Buddy could not write again, such as a number with a fraction, is refused. So is what [the two versions of YAML](../integration-reference.md#a-settings-file-in-yaml) could take for different things: Hermes reads 1.1, where `yes` means `true`, and the parser reads 1.2, where it is a text. The comparison above cannot find that, because it knows only the one parser. Within `hooks`, Buddy therefore names what it accepts, and not what it refuses.
- **Comments within `hooks` go.** To keep them, Buddy would need an editor for YAML, and those in Rust are young. The preview says it, and the backup has them.

The formats are in `src/agent/document.rs`, and what an entry is stays in `src/agent/entries.rs`. So the preview, the question, the backup and `disconnect` are the same for both.

**Not chosen:** `hermes config set`, because it needs Hermes on the `PATH`, and Buddy could not show beforehand what it changes. Neither was a plugin for Hermes, which would have to be updated with Buddy and does nothing that its hooks do not.

## An agent that runs its hooks elsewhere

Codex may run the hooks of all sessions in one background server, and Hermes from version 1.1 on always does. The variables of such a hook name the terminal that happened to start the server. So `pane` in the adapter names a search, which gets the report, and both searches share the look at other processes in `src/agent/processes.rs`. Whom to look for is up to each agent: Codex tells the folder of a session, and Hermes notes which session a terminal shows.

Hermes does not even tell the folder. Its adapter finds that while it reads a prompt, because the project is part of the event. Every later event comes without a folder, and `record` then keeps the project that the session has on record. That counts more than what is found at a later prompt too, because the session may go on from another folder.

**What Hermes does not note is not guessed.** Its notes lag behind: they do not follow `/resume` and `/branch`. So the absence of a note says nothing, and the event is recorded all the same, with the project `unknown` and without a pane. An event is only left out on proof, which is that a script runs and asks. A review with the real program found that an earlier version of this took the absence for proof, and lost a session that waited.

**Not chosen:** reading the folder from Hermes' own database, `state.db`. It has the folders of all sessions, also those of the desktop app, but Buddy would need a reader for SQLite, and depend on tables that Hermes changes as it likes.

## An agent that nobody could record

A desktop app such as WorkBuddy needs an account and a screen, so it cannot be recorded here. Leaving it out would leave out those who do not use a terminal. So an adapter may come without a recording, on four conditions:

- Its maker or its users have written down where its hooks are and which events run, and the docs link that.
- `is_recorded` is `false`. Then `buddy connect` says before it asks that nobody has tried it, and that the pet may not wave.
- If parts of it run without the app, those are tried, and the tests play a recording of them to its entries.
- [Tried live](../tried-live.md) lists it as not tried.

The first one who has the app can record it with entries that write their input to a file. Then the recording joins the others, and `is_recorded` becomes `true`. No payload in `tests/payloads/` is written by hand to stand in for one.

## An agent that takes a plugin instead of hooks

Not every agent has hooks in a settings file. [Pi](https://pi.dev/docs/latest/extensions) and [opencode](https://opencode.ai/docs/plugins/) load a TypeScript file from a folder, and call it when something happens. That fits, in two steps that nothing needs yet:

1. Buddy brings a small file for that agent. It passes the few fields that `read` expects to `buddy hook NAME` on stdin, as a hook does. So the translation stays in Rust and is tested the same way.
2. `settings` becomes a choice between entries in a file that belongs to the user, as now, and a file that belongs to Buddy alone, which `buddy connect` writes as a whole and `buddy disconnect` deletes. The preview, the question and the backup stay.

By its documentation, version 1.12.0, Pi has events for the start of a run, for its end after all retries, for a dialog that an extension opens, and for the end of a session. It [does not ask before every tool call](https://pi.dev/docs/latest/security), so a pet would wave only for such dialogs.

## What was not chosen

- **A trait with one type per agent.** It would do the same with more words. There is no second implementation to put in its place, and the tests run the real binary.
- **One type for the payloads of all agents,** as before. Every field had to be optional and to say whose it is.
- **A description of agents in a configuration file.** Finding the pane and the texts for the user need code, and a wrong description would lose events without a word.
