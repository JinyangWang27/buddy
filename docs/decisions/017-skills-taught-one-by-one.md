# 017 — Skills from three sources, taught one by one

**Status** Accepted

> Nothing of this is implemented yet. It extends [decision 003](003-deterministic-runtime.md).

A Buddy should do work for the main agent and save tokens. The user and the agent can both call a skill. Skills can be bundled, the user's own or a project's, but Buddy must not pick them up because they are there.

## Who decided

**The owner, on 2026-12-25:**

- Skills of the user and of a project are Buddy's own recipes. Buddy does not read, list or learn the skills and commands of the host.
- If the first skill saves nothing when it is measured, the stage with learning, sources and callers waits.

**On the owner's behalf on 2026-12-25, and the owner may overrule it:** everything else on this page.

## Decision

- **The first skill reads `cargo test`.** Buddy's own repository gives a real suite to measure on, and fixtures are at hand. `pytest` is the second format. A measurement holds only for its format.
- **Nothing is active by being present.** The user teaches each skill with `buddy learn`.
- **Learning travels, permission does not.** Each device confirms a skill before it runs or is offered to an agent, also a bundled one that arrived by sync.
- **A recipe is a fixed command and a bundled reducer for its output.** An approval holds for the exact definition, one repository and one device. It is never given for all repositories at once, because an agent could then run code the user never looked at.
- **Each learned skill has a tool of its own**, so that the permission of the host is given skill by skill and does not cover a skill that is learned later. The tools stay behind the tool search by default, and what they cost is measured.
- One handler serves the command line, the slash command and the tools of the agent.
- Savings are measured before they are claimed.

The [specification](../skills.md) has the details.

## What it changes

- [Decision 003](003-deterministic-runtime.md) starts with bundled deterministic operations. **A recipe goes beyond that: it runs a command of the user**, whose result and effects Buddy does not control. Only the reducer stays deterministic. Decision 003 also names two interfaces, and the tools inside Claude Code are a third.
- [Decision 004](004-event-logs.md#what-never-leaves-the-device) stays: grants and full paths never leave the device. The IDs of learned skills are new in the logs.

## What it cannot do

An approval is consent and no isolation. An approved command runs with all rights of the user, and the code it runs can change without a new question.
