# 017 — Skills from three sources, taught one by one

**Status** Accepted

> The first skill and [recipes of a repository in the terminal](../skills.md#recipes-in-the-terminal) are implemented, and the rest is not. It extends [decision 003](003-deterministic-runtime.md).

A Buddy should do work for the main agent. The first aim was to save tokens. Since the measurement of 2026-12-26, the claim is [a short answer that an agent can trust](../skills.md#whole-tasks), and tokens are only reported. The user and the agent can both call a skill. Skills can be bundled, the user's own or a project's, but Buddy must not pick them up because they are there.

## Who decided

**The owner, on 2026-12-25:**

- Skills of the user and of a project are Buddy's own recipes. Buddy does not read, list or learn the skills and commands of the host.
- If the first skill saves nothing when it is measured, the stage with learning, sources and callers waits. It [was measured](../skills.md#whole-tasks) on 2026-12-26. After that, the owner decided on the same day that the stage starts, [in slices](../roadmap.md#the-slices-of-skills-where-you-work) that are each measured before the next.

**On the owner's behalf on 2026-12-25, and the owner may overrule it:** everything else on this page, and the details in the specification. Three of them have [a cost worth knowing](#what-was-traded).

## Decision

- **The first skill reads `cargo test`.** Buddy's own repository gives a real suite to measure on, and fixtures are at hand. `pytest` is the second format, and [implemented](../skills.md#the-output-of-pytest) as a part of the same skill. A measurement holds only for its format.
- **Nothing is active by being present.** The user teaches each skill with `buddy learn`.
- **Learning travels, permission does not.** Each device confirms a skill before it runs or is offered to an agent, also a bundled one that arrived by sync.
- **A recipe is a fixed command and a bundled reducer for its output.** An approval holds for the exact definition, one repository and one device. It is never given for all repositories at once, because an agent could then run code the user never looked at.
- **Only a skill that runs by itself gets a tool, and that means a recipe.** A reducer needs input, so an agent uses it with a pipe in its own shell, under the permission of the host for that command.
- **Each learned recipe has a tool of its own**, so that the permission of the host is given one by one and does not cover what is learned later. The name of the tool for a recipe of a project carries a random mark of the repository, made on this device, so that two repositories never share a permission. The tools stay behind the tool search by default, and what they cost is measured.
- One handler serves the command line, the slash command and the tools of the agent.
- What a skill brings is measured before it is claimed.

The [specification](../skills.md) has the details.

## What was traded

- **A recipe gets the environment of its caller.** Through the mod, that is the environment of Claude Code, which the agent does not set. In a shell, the agent can set variables in its own command. A user who allowed `buddy run` for good may have allowed that too, and variables such as `PATH` or `RUSTC_WRAPPER` can make an approved `cargo test` start another program. Filtering was not chosen, because build tools need their environment.
- **Linked worktrees share the approval of their repository.** A branch switch changes the code that a recipe runs just as much, so asking in each worktree would add friction and no protection. Agents that work in fresh worktrees could otherwise never use a recipe. The definition stays pinned byte for byte, so a worktree with another one asks again.
- **`buddy learn` works only in a terminal.** That shuts out someone who uses only the desktop app or VS Code. A confirmation inside the mod is to be tried, on the condition that the agent must not be able to give it.

## What it changes

- [Decision 003](003-deterministic-runtime.md) starts with bundled deterministic operations. It was accepted together with this one. **A recipe goes beyond that: it runs a command of the user**, whose result and effects Buddy does not control. Only the reducer stays deterministic. Decision 003 also names two interfaces, and the tools inside Claude Code are a third.
- [Decision 004](004-event-logs.md#what-never-leaves-the-device) stays: grants and full paths never leave the device. The IDs of learned skills are new in the logs.

## What it cannot do

An approval is consent and no isolation. An approved command runs with all rights of the user, and the code it runs can change without a new question.
