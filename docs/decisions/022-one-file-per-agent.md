# 022 — One file for each agent program

**Status** Accepted.

Buddy turned the hooks of Claude Code and Codex into the same few [events](../domain-model.md#events) from the start, and the pet, the bubbles and the sync know nothing else. But what is particular to one agent was in four places: the translation in `hook`, the entries and texts in `connect`, the search for a pane in `codex`, and the name `claude` in `open` and `frames`. There were two lists of agents. With two agents that was bearable. A third would have touched all of it.

## Decision

**All that is particular to an agent is in its own file, `src/agent/NAME.rs`, as one value of the type `Adapter`.** The rest of Buddy knows an agent only by the enum `Agent` and through its adapter. How hooks are laid out in a settings file is in `entries`: Claude Code, Codex and Qwen Code share one layout, Copilot CLI has another, and an adapter names which one it uses.

| Part of an adapter | What it says |
| --- | --- |
| `name`, `title` | The argument of `buddy hook`, which is also in the logs and never changes, and what users call the agent |
| `read` | What a payload means: a session, a kind of event, a folder, or nothing. Each agent has a type of its own for the fields Buddy reads, so no format leaks into another. Only agents that took over the hooks of Claude Code [share one](#agents-that-took-over-the-hooks-of-claude-code). |
| `tells_when_it_waits` | Whether the pet can wave for it. If not, `buddy connect` says so before it asks. |
| `pane` | Whether the hook's own variables name the pane, or a search has to find it |
| `settings` | The file with its hooks and how hooks are laid out in it, the entries, whether Buddy can connect it on Windows, and what to tell the user before and after |

- **An enum and a struct, no trait and no plugins of Buddy.** Buddy supports a short list of agents, and each is compiled in. Leaving out a part of an adapter does not compile. A plugin system would have to load code of others, and nobody needs that.
- **An ability that is missing is declared, not discovered.** An agent that cannot say that it waits may be connected all the same, but its user learns that at once and not after a missed question.
- **Each agent has a recording of a real session** in [`tests/payloads/`](../../tests/payloads/README.md). The tests connect the agent, pass on only what the new entries ask for, and compare what lands in the log. If an agent changes its format, recording again shows it. A payload that was written by hand never stands among them.

## The first one that was added

GitHub Copilot CLI showed what a recording is for. Its documentation names the events. That the hooks of a subagent come with a session ID of their own, that a plan waits without a notification, and that Copilot also runs the hooks that a project has for Claude Code, was only seen in the real program. It needed two things outside of its own file: a second way to lay out hooks in `entries`, and in `Report` that a session may be one that nobody knows. A real model later showed a third: Copilot runs other tools while a plan waits, so `Report` also says whether it is about a plan.

## Agents that took over the hooks of Claude Code

Qwen Code has the events, the fields and the settings of Claude Code under other names of files, and others do the same. What such payloads mean is once in `src/agent/like_claude.rs`. The next agent like that is a file with its name, its settings and its entries, and `read` only holds what it does differently. An agent whose payloads merely look similar, as those of Codex and Copilot CLI, keeps a type of its own.

## An agent that takes a plugin instead of hooks

Not every agent has hooks in a settings file. [Pi](https://pi.dev/docs/latest/extensions) and [opencode](https://opencode.ai/docs/plugins/) load a TypeScript file from a folder, and call it when something happens. That fits, in two steps that nothing needs yet:

1. Buddy brings a small file for that agent. It passes the few fields that `read` expects to `buddy hook NAME` on stdin, as a hook does. So the translation stays in Rust and is tested the same way.
2. `settings` becomes a choice between entries in a file that belongs to the user, as now, and a file that belongs to Buddy alone, which `buddy connect` writes as a whole and `buddy disconnect` deletes. The preview, the question and the backup stay.

By its documentation, version 1.12.0, Pi has events for the start of a run, for its end after all retries, for a dialog that an extension opens, and for the end of a session. It [does not ask before every tool call](https://pi.dev/docs/latest/security), so a pet would wave only for such dialogs.

## What was not chosen

- **A trait with one type per agent.** It would do the same with more words. There is no second implementation to put in its place, and the tests run the real binary.
- **One type for the payloads of all agents,** as before. Every field had to be optional and to say whose it is.
- **A description of agents in a configuration file.** Finding the pane and the texts for the user need code, and a wrong description would lose events without a word.
