# Skills and execution

**Planned for after v0.1.** Nothing here is implemented. [Decision 017](decisions/017-skills-taught-one-by-one.md) proposes the parts about learning and sources, and the [first open question](#open-questions) comes before them. The [roadmap](roadmap.md#after-v01) has the order: first one bundled skill, then learning, sources and callers.

A Buddy skill is a named operation with a stable ID, version, input schema, result schema and required permissions. A host skill written in natural language can explain how to invoke it. [Access to skills](progression.md#level) does not depend on the level. Instructions that require reasoning still need a model or a person.

## First skill

Prefer structured test-failure extraction. Test output is long and mostly noise, so an agent has more to gain from a compact result than from a Git summary. This is an assumption. [Measure it](integration-reference.md#measuring-delegation) before claiming savings. The skill still needs its own specification.

**It reads output and runs nothing.** The agent or the user runs the tests as always, and the skill gets the output:

```sh
cargo test 2>&1 | buddy run test-failures --json
```

So the test command stays under the permission rules of the host, Buddy needs no permission, and the long output never reaches the agent. A skill that took any command from the agent would be a way around those rules.

**It needs no learning.** In its stage, `buddy run test-failures` is a plain command of the program that anybody can type, like `buddy level`. No agent is told about it. Learning begins with the next stage, which offers skills to an agent. From then on, this skill has to be learned like any other. That changes a command people may already use, so its refusal has to name `buddy learn`, and the release has to say it.

**It has to earn its place by structure.** Tools that shorten the output of commands exist already. The result must be something to act on: each failed test with its name, file, line and message, and how many passed, failed and were skipped. A few limits follow:

- A pipe hides whether the command succeeded. So the result says what the output shows, and never more.
- Output without a summary it knows is an error. An agent must not read "no failures" from a run that did not even compile.
- The specification names the test programs and formats it reads, starting with one.
- Names and messages come from the code under test. They are data for the agent, never instructions.

## Reference skill — git-summary

This specification stays as the example of how precise a skill contract must be.

`buddy learn git-summary` enables the bundled implementation. It performs no download. `buddy run git-summary` inspects the current workspace. MCP requests require a matching [local workspace grant](integration-reference.md#mcp-and-workspace-grants). Both routes use the same handler.

Example output for `buddy run git-summary --json`:

```json
{
  "branch": "main",
  "staged": 2,
  "unstaged": 1,
  "untracked": 3,
  "conflicted": 0
}
```

- Count paths. A partially staged file contributes to both staged and unstaged totals. Count a rename once. Count conflicts separately and exclude ignored files.
- Use a null branch for detached HEAD. An unborn branch retains its name.
- Return a typed failure for paths outside a repository, denied access or unavailable skills. Use a nonzero CLI exit status and grant no XP.
- Keep the result compact. Omit paths, diffs, remote URLs and raw logs. Use machine-readable Git output that handles unusual filenames. Avoid shell interpolation, network access and optional index writes.

## Inspection contract

Use the counting semantics of `git status --porcelain=v2 -z --untracked-files=all --find-renames=50% --ignore-submodules=all`. Expand untracked directories into individual files. Override user and repository defaults for untracked mode, rename detection and threshold. Exclude submodule changes and never descend into submodules. Apply the worktree's ignore rules. The command describes expected output, not a safe way to inspect arbitrary repositories.

For both CLI and MCP, use an in-process reader that cannot launch external helpers. Disable filesystem monitors, hooks, external diff drivers, lazy network fetches and external filters. Reject unsupported clean or process filters with `unsupported_repository` before comparing content. Ignore configuration includes outside the authorized scope. If the backend cannot enforce these limits, fail closed. Never fall back to an unrestricted Git subprocess.

Test with harmless sentinel fixtures for fsmonitor, clean and process filters, and a nested submodule. Verify no helper ran, no submodule was inspected and rejected runs earned no XP. Run the same nested untracked files and staged rename fixture with conflicting user settings (`status.showUntrackedFiles=no`, `status.renames=false`) and assert identical counts.

## Planned — learning

A Buddy has a skill only after it was taught that skill. Whatever is present at user or project scope is listed as available, and never runs, appears as a command or reaches an agent by itself.

| Command | What it does |
| --- | --- |
| `buddy skills` | Lists the learned skills, and apart from them those that are only available, each with its source. Runs none. |
| `buddy learn <skill>` | Teaches one and confirms it on this device. Shows what it is, for a [recipe](#planned--what-a-skill-of-your-own-is) the exact command and the repository, and asks. Used again on another device or in another repository, it only confirms. |
| `buddy forget <skill>` | The way back. It also removes the confirmations on this device. |
| `buddy run <skill>` | Runs a skill that is learned and confirmed here. Refuses any other. |

| What | Where it is recorded | Does it travel? |
| --- | --- | --- |
| That the Buddy knows a bundled skill or one of the user's | An event in the log, with the Buddy, the source and the ID of the skill | Yes, like its name |
| That it knows a skill of a project | With the confirmation, for this repository on this device | No. The logs hold only the name of a folder, and that does not tell two repositories apart. |
| The definition of a user's skill | In the data directory | No, like [your own pet](agent-integration.md#your-own-pet) |
| The confirmation, for a recipe the approval of its command | In a file of the device, outside `events/` and outside every repository | Never |

**What arrives by sync switches nothing on.** Whoever can write to the sync repository can write that a skill was learned. So each device asks once before it uses a skill that arrived as learned, also a bundled one. Until then, `buddy skills` lists it as `learned, not confirmed on this device`, `buddy run` refuses it, and the mod registers no tool for it. This follows the rule that nothing received [becomes a command, an argument or a path](integration-reference.md#the-jump).

- Only the IDs of bundled skills and definitions that were approved on this device may appear in the description of a tool. A model reads it, so no text from a synced event may get there.
- In lists and questions, IDs and `about` texts are [cleaned](domain-model.md#events) as names are today.

`buddy learn` needs a terminal and has no `--yes`. That keeps an agent from approving by accident. It is no protection from an agent that may already run any command as the user.

**What would be stored in addition:** in the event log, and so in the sync repository, the source and ID of each learned skill that is bundled or the user's own. The user chooses the ID of their own skill, so it can say something private, and `buddy learn` has to say that it travels. Only on the device: the confirmations, with full paths of repositories and programs.

## Planned — three sources

| Source | Where the definition lives | Before it runs |
| --- | --- | --- |
| Bundled | In the program | Learn it, and confirm it once on each device |
| User | `skills/<id>.json` in the data directory | Learn it, and approve it for each repository on each device |
| Project | `.buddy/skills/<id>.json` in the repository | Learn and approve it for this repository, on each device |

- **An approval holds for the exact bytes of the definition and for one repository** by its canonical path, also for a user's skill. `npm test` runs what the repository says, so approving it in one says nothing about another. Another clone asks again.
- **A changed definition asks again**, and shows the old and the new command. Until then, the skill does not run.
- The file that was checked is the one that runs: read it once, compare the hash, and use what was read.
- **A repository can never approve itself.** Nothing in it is read as an approval, a grant or a wish to be learned.
- Names never hide each other. If a project has a skill with the name of a bundled or a user's one, `buddy run` wants the source too, as in `project:test-failures`.

## Planned — what a skill of your own is

This is the proposal for skills at user and project scope. [Whether it is what is wanted](#open-questions) is open.

Such a skill is a **recipe**: a command the user would run anyway, and one of Buddy's bundled reducers that turns its output into a compact result.

```json
{
  "v": 1,
  "id": "unit-tests",
  "about": "Runs the unit tests and returns the failures",
  "command": ["cargo", "test", "--lib"],
  "reducer": "test-failures",
  "timeout_seconds": 300
}
```

- The command is a list of arguments. No shell reads it, so nothing in it is expanded.
- The program, the first argument, is looked up when the recipe is approved: in `PATH`, or from the root of the repository if it has a slash. The question shows the absolute path, and the approval keeps it. Later, exactly that path runs, whatever `PATH` says by then. If nothing is there any more, it asks again.
- It runs in the root of the repository, without input, and is stopped after its time.
- Reducers are part of Buddy: test failures first, then perhaps compiler errors, or the last lines without repeats. The last one is mere shortening, so it has to show that it is worth anything.
- The result holds the exit code of the command, which a pipe hides. If the reducer does not understand the output, the run failed.

**Approval is consent, not isolation.** The command runs with all rights of the user. So approving one means as much as allowing that command in that repository for good, and the question has to say so.

| Pinned by the approval | Not pinned |
| --- | --- |
| The definition, byte for byte | The code that the command runs. `cargo test` runs whatever is in the repository that day. |
| The path of the program | The program at that path, which an update or a script in the repository can replace |
| The repository | Other programs that the command starts, and the environment |

**Where this shape is too weak:** the agent cannot say which test to run. Free text as an argument would undo the approval, since many programs take options that run something else. A later version could let a definition list the values that are allowed.

**Where it is more than needed:** an agent that can use a shell gets the same with a pipe into a reducer, under the rules of its host and without any approval in Buddy. A recipe adds a name, a slash command, the exit code and one call instead of a line the agent has to know. So build the reducers first, and recipes only if these gains show in the measurement.

## Planned — who calls

Both the user and the main agent can call a learned skill. All ways lead to the handler of `buddy run`, which checks the confirmation or approval each time.

| Who | Inside Claude Code | Elsewhere |
| --- | --- | --- |
| The user | `/pet-run <skill>` of the mod | `buddy run <skill>` |
| The agent by itself | One tool of the mod for all learned skills | `buddy run` in its shell, later perhaps [MCP](integration-reference.md#mcp-and-workspace-grants) |

- **One command and one tool**, with the skill as argument. Each command of its own could collide with others, and each tool costs tokens.
- **The price of one tool is one permission.** If the user allows it for good in Claude Code, that may cover every skill, also those learned later. The confirmation in Buddy is then all that stands between a new skill and the agent. A tool for each skill would keep them apart and cost more tokens. It depends on whether a rule of the host [can match the skill](integration-reference.md#a-tool-inside-claude-code).
- The reference says [what the plugin API offers for this](integration-reference.md#a-tool-inside-claude-code), and what still has to be tried.
- The first skill reads output. A tool has no pipe, so the tool offers recipes, or needs a skill that reads a file. This is why the tool comes with this stage and not with the first skill.
- In Codex, an agent can run `buddy run` as any other command. Whether its sandbox lets Buddy read its data directory, and how the agent learns that a skill exists, has to be checked first.

**Skills and commands of Claude Code itself** are something else. They are texts that a model reads, at user scope in `~/.claude/skills` and at project scope in `.claude/skills`. A recipe is an operation with a fixed result.

- Whether a user can also pick some of them for Buddy is the [first open question](#open-questions). Nothing here rules it out.
- In this proposal, `buddy learn` writes none. It would change files of another program, and such a skill would be there for every session because its file is present.
- A user can write one that tells the agent when to call `buddy run`. The first skill can be tried that way before the mod has a tool.

## Extension policy

The first version accepts only bundled operations. [Recipes](#planned--what-a-skill-of-your-own-is) would be the first step beyond it: a command the user approved word for word for one repository, run with the rights of the user and without a claim of isolation. A definition cannot declare permissions, because Buddy could not enforce them. Before enabling other third-party executables, downstream MCP tools or model-backed workflows, define how each implementation enforces workspace, network, credential and background execution permissions. Reject unsupported restrictions. Declared permissions alone provide no isolation.

Keep approval local to the device. Never execute downloaded content just because a Buddy learned a skill or acquired a cosmetic item. Treat tool output as untrusted data.

## Open questions

**For the owner to decide**

1. **What are "user and project skills"?**
   - *(a) Buddy's own recipes*, as specified here. Each is a new small file with a command and a reducer. It runs without a model and gives a fixed result, but nothing you have today is one.
   - *(b) The skills and commands you already have* in Claude Code, picked one by one for Buddy. Nothing has to be written anew. But they are instructions for a model, so Buddy could only hand them back to the agent, which saves no tokens, or have another model carry them out, which costs some and needs a design of its own.
   - *(c) Both.* Recipes for what runs without a model, and picked skills beside them. That is two kinds with two sets of rules, and it needs an order.
2. **Which test program does the first skill read first?** Each has a format of its own, and the measurement holds only for that one.
3. **One tool for all skills, or one for each?** One costs fewer tokens. One for each lets you allow them one by one.
4. **May a user's skill be approved for all repositories at once?** The proposal says no, and asks once in each. Yes would be less work, and would let an agent run the code of a repository you never looked at.

The [roadmap](roadmap.md#decisions-still-open) asks about the order of the stages and what happens if the first skill saves nothing.

**To be worked out**

- What if the agent needs more than the result holds? Running the tests again costs time, and keeping the whole output puts private text on the disk.
- Where does a project skill belong in a repository with several packages, and in a linked worktree?
- Does a recipe get the whole environment of the session, or only a part? Should it run inside the sandbox of Claude Code where one is on? The [API has an option](integration-reference.md#a-tool-inside-claude-code) for it.
- What stops a recipe that still runs when the session ends?
- Can one tool that lists the learned skills in its description stay up to date in an open session?
- Should `buddy learn` exist inside Claude Code, where the user is but an agent could run the command too?
