# 017 — Skills from three sources, taught one by one

**Status** Proposed

> Nothing of this is implemented. The [open questions for the owner](../skills.md#open-questions) come first.

**Decided by the owner on 2026-12-25:**

- Skills of the user and of a project are Buddy's own recipes. Buddy does not read, list or learn the skills and commands of the host.
- If the first skill saves nothing when it is measured, the stage with learning, sources and callers waits.

A Buddy should do work for the main agent and save tokens. The user and the agent can both call a skill. Skills can be bundled, the user's own or a project's, but Buddy must not pick them up because they are there.

## Proposal

- **Nothing is active by being present.** The user teaches each skill with `buddy learn`.
- **Learning travels, permission does not.** Each device confirms a skill before it runs or is offered to an agent, also a bundled one that arrived by sync.
- **A skill of the user or a project is a recipe:** a fixed command and a bundled reducer for its output. An approval holds for the exact definition, one repository and one device.
- One handler serves the command line, the slash command and the tool of the agent.
- Savings are measured before they are claimed.

The [specification](../skills.md) has the details.

## Which decisions it would change

- [Decision 003](003-deterministic-runtime.md), itself still proposed, starts with bundled deterministic operations. A recipe runs a command of somebody else, whose result and effects Buddy does not control. Only the reducer stays deterministic. Decision 003 also names two interfaces, and the tool inside Claude Code would be a third.
- [Decision 004](004-event-logs.md#what-never-leaves-the-device) stays: grants and full paths never leave the device. The IDs of learned skills would be new in the logs.

## What it cannot do

An approval is consent and no isolation. An approved command runs with all rights of the user, and the code it runs can change without a new question.
