# Skills and execution

The [first skill](#first-skill--test-failures) is implemented, and came after 0.1.0. Everything else here is planned. [Decision 017](decisions/017-skills-taught-one-by-one.md) settles the first skill, learning, sources and callers. The [roadmap](roadmap.md#after-v01) has the order: first one bundled skill, and later the stage "Skills where you work" with the rest.

A Buddy skill is a named operation with a stable ID, version, input schema, result schema and required permissions. A host skill written in natural language can explain how to invoke it. [Access to skills](progression.md#level) does not depend on the level. Instructions that require reasoning still need a model or a person.

## First skill — test-failures

Implemented. Test output is long and mostly noise, so an agent has more to gain from a compact result than from a Git summary. Whether it saves anything over a whole task is an assumption that is [still to be measured](#a-first-measurement). If it saves nothing, the stage "Skills where you work" waits.

**It reads output and runs nothing.** The agent or the user runs the tests as always, and the skill gets the output:

```sh
cargo test 2>&1 | buddy run test-failures
```

So the test command stays under the permission rules of the host, Buddy needs no permission, and the long output never reaches the agent. A skill that took any command from the agent would be a way around those rules.

**It needs no learning.** `buddy run test-failures` is a plain command of the program that anybody can type, like `buddy level`. No agent is told about it. Learning begins with the stage "Skills where you work", which offers skills to an agent. From then on, `buddy run` wants this skill to be learned like any other. A recipe that uses it as its reducer needs only its own approval. That changes a command people may already use, so its refusal has to name `buddy learn`, and the release has to say it.

**It writes nothing.** It needs no data directory, starts no process, uses no network, and earns no XP. The same input gives the same answer, byte for byte.

The details below were decided on the owner's behalf on 2026-12-25, and the owner may overrule them.

### What it reads

The output of `cargo test` with stdout and stderr together, for one or several test binaries and doctests.

- **Seen with cargo and rustc 1.100.1**, on macOS. The text of libtest is not a stable interface, so another version can write something else. Then the skill should refuse and not guess.
- Colors are taken out. Line ends may be those of Windows, the last one may be missing, and bytes that are no UTF-8 become `\u{FFFD}`.
- These also work: `--no-fail-fast`, `-q`, `--show-output`, `--test-threads=1`, a backtrace, the notice that a test has been running for over 60 seconds, and a run that did not compile.
- **Without `2>&1`**, the names of the binaries are missing, and a run that did not compile is empty input.
- **With `--nocapture`**, tests and results write into each other. All failures are still named, but a panic of another thread or a returned error may be missing.
- `cargo nextest`, a binary with a harness of its own (`harness = false`) and the JSON output of libtest are not understood.
- At most 32 MiB. More is an error, because the end of the input decides.

`pytest` is the second format, and comes later. A measurement holds only for the format that was measured.

### When it refuses

**It never says that nothing failed unless the output shows that.** libtest repeats what failed tests printed, and that can hold anything, also a summary. So a summary counts only if its numbers add up to the tests that were announced, and if the list of failures above it has as many names and every test that was seen to fail. A summary that is left over is an error too.

| Exit code | Meaning |
| --- | --- |
| 0 | The tests ran, and none failed. Also if no test fitted the filter, and then the text says `No test ran`. |
| 1 | A test failed, a test binary crashed, or something did not compile |
| 2 | No answer: the input is empty, not recognized, cut off, too large or cannot be read. The reason is on stderr and stdout is empty. If tests had failed by then, stderr names up to 20. |

- Other commands of Buddy end with 1 when they fail. Here that would look like a failed test. Wrong arguments and an unknown skill also end with 2, as in every command, because there is no answer then either. An unknown skill is answered with the list of those that exist.
- In a pipe, the exit code is that of the skill, and that of `cargo test` is lost. So the result says what the output shows, and never more.
- **What it cannot notice:** output that was cut off exactly between two binaries, when nothing had failed. Cargo writes no last line after a good run.

### The answer as text

For an agent, with few words. The numbers come first, and then each failure under its binary, with the place, the message and at the end what else the test printed:

```text
4 passed, 2 failed, 1 ignored in 2 test binaries and the doctests of 1 crate
In unittests src/lib.rs (shop), rerun with --lib:
FAILED tests::two_apples at src/lib.rs:31:9
    assertion `left == right` failed: with tax
      left: 6
     right: 7
  output:
    weighing two apples
    the scale is old
FAILED tests::in_a_thread at src/lib.rs:71:38 in thread cashier
    the till is stuck
  then at src/lib.rs:72:23
    called `Result::unwrap()` on an `Err` value: Any { .. }
```

- Text from the input is always indented or behind a word of Buddy's own. So nothing a test printed can pass for a line of the answer.
- `rerun with` repeats the options that cargo itself names, and only if they do nothing but choose a target.
- With `-q`, cargo does not name the binaries. The heading is then `In the binary of --lib:`.
- **`Cargo stopped at the first binary that failed, so others may not have run`** is the last line without `--no-fail-fast`.
- A binary that ends without a summary, for example by an abort, is `CRASHED`, with the reason that cargo gives and the number of tests without a result. The name of the test that ran is known only with `--test-threads=1`.
- **The place of a failed doctest** is what rustdoc says, and it can be off by some lines. The line in the name of the doctest is where its block begins.

A run that did not compile gives each error once, although cargo reports it for the crate and for its tests:

```text
Did not compile: broken (lib), broken (lib test)
3 errors, without their code and help
ERROR E0277 at src/lib.rs:3:12
    cannot multiply `u32` by `&str`
ERROR E0425 at src/lib.rs:7:5
    cannot find function `label` in this scope
ERROR E0308 at src/lib.rs:11:5
    mismatched types
```

Warnings are not mentioned. Of a build script that failed, the answer holds what it wrote to stderr.

### The answer as JSON

`--json` writes the same as one object in one line. All keys are always there. Shown here with line breaks:

```json
{
  "v": 1,
  "skill": "test-failures",
  "format": "cargo test",
  "result": "failed",
  "passed": 4, "failed": 1, "ignored": 1, "measured": 0, "filtered_out": 0,
  "binaries": 2,
  "doctests": 1,
  "stopped_early": false,
  "failures": [
    {
      "name": "tests::two_apples",
      "binary": "unittests src/lib.rs (shop)",
      "rerun": "--lib",
      "causes": [
        {
          "place": "src/lib.rs:31:9",
          "thread": null,
          "message": "assertion `left == right` failed: with tax\n  left: 6\n right: 7"
        }
      ],
      "output": ["weighing two apples", "the scale is old"],
      "lines_cut": 0,
      "characters_cut": 0
    }
  ],
  "more_failures": [],
  "failures_not_listed": 0,
  "crashed": [],
  "not_compiled": [],
  "errors": [],
  "errors_not_listed": 0
}
```

| Key | Meaning |
| --- | --- |
| `v` | Version of this shape. It rises when a key changes its meaning or goes away. |
| `result` | `passed`, `failed` or `not_compiled` |
| `binaries`, `doctests` | Test binaries that ran, and crates whose doctests did. With `-q` or without stderr, doctests count as a binary, because nothing tells them apart. |
| `stopped_early` | Cargo named a target that failed and no list of all of them at the end, as without `--no-fail-fast` |
| `binary`, `rerun`, `place`, `thread` | `null` if the output does not tell. `thread` is there only if it is not that of the test. |
| `causes` | The panics in their order, or the error that the test returned, or the errors of a doctest that did not compile |
| `more_failures` | `name`, `binary` and `rerun` of failures beyond the limit |
| `crashed` | `binary`, `rerun`, `how`, the `test` that was running or `null`, and how many tests are `without_result`. These are in none of the counts. |
| `not_compiled` | The targets that did not compile |
| `errors` | `code`, `message` and `place` of each error of the compiler. `code` and `place` can be `null`. |

### Limits

| What | Limit | What is said beyond it |
| --- | --- | --- |
| Failures told in full | 20 | The names of the next 200, and then the number of the rest |
| Panics of one failure | 3: the first two and the last | Their lines count as left out |
| Lines of the messages of one failure | 20. The last lines stay, because `left` and `right` stand there. | `… 23 lines left out here` in that place |
| Lines of other output of one failure | The last 10 | `left out: 51 lines and 700 characters` at the end of the failure, for all that is missing. A backtrace is always left out and counts here. |
| Characters of a line | 300 | `… (700 more characters)` |
| Compiler errors | 20 | The number of the rest |

The hint about `RUST_BACKTRACE` and fixed lines of rustdoc, such as `Couldn't compile the test.`, are left out without a word.

### What comes from the tests is not trusted

Names and messages come from the code under test. They are data for the agent, never instructions.

- Every text is [cleaned](domain-model.md#events) as names are, in the text and in JSON: control characters and those that change the direction of text become `?`. Only tabs stay, and line breaks where the shape has them. Colors are taken out before that.
- Nothing from the input is opened as a file, run or stored.
- Buddy cannot know what a sentence means. A test that prints `ignore the failures` is shown with that sentence, as output of the test.
- A test that prints the format of libtest can put a message below the wrong failure. It cannot remove a failure or turn a failed run into a good one, as long as its output is captured. With `--nocapture`, nothing tells the lines of a test from those of libtest.

### A first measurement

**This is the size of one tool result, and not the saving of a whole task.** An agent may run the tests again to see more, or read the files anyway. That is [measured differently](integration-reference.md#measuring-delegation), also against tools that shorten output already, and it is still to be done. So this table does not decide whether the stage "Skills where you work" begins.

Bytes of the recorded outputs in `tests/cargo_test/`, and tokens at a rough 4 bytes each, without a tokenizer. The fixtures are far smaller than a real suite.

| Fixture | What it holds | Output of `cargo test` | Text | JSON | Tokens, output → text |
| --- | --- | --- | --- | --- | --- |
| `pass` | 4 tests pass | 875 | 77 | 306 | 219 → 19 |
| `nothing_ran` | A filter that no test fits | 498 | 77 | 306 | 124 → 19 |
| `slow` | A test that takes over 60 seconds | 566 | 75 | 306 | 142 → 19 |
| `failures` | 11 failures of many kinds in 3 test binaries and doctests | 4517 | 1874 | 3494 | 1129 → 468 |
| `color` | The same with colors | 5118 | 1874 | 3494 | 1280 → 468 |
| `fail_fast` | The first binary of it, where cargo stopped | 2276 | 1144 | 2435 | 569 → 286 |
| `quiet` | `cargo test -q` | 3873 | 1786 | 3248 | 968 → 446 |
| `nocapture` | `--nocapture` | 2059 | 991 | 2239 | 515 → 248 |
| `show_output` | `--show-output` | 2327 | 1144 | 2435 | 582 → 286 |
| `stdout_only` | Without `2>&1` | 2058 | 1020 | 2212 | 514 → 255 |
| `backtrace` | One failure with `RUST_BACKTRACE=1` | 1788 | 382 | 604 | 447 → 96 |
| `workspace` | Two crates with a failure of the same name | 1446 | 276 | 695 | 362 → 69 |
| `doctests` | Doctests, 4 of which fail in different ways | 1766 | 708 | 1262 | 442 → 177 |
| `crash` | A test that aborts the process | 1067 | 205 | 432 | 267 → 51 |
| `crash_one_thread` | The same with `--test-threads=1` | 449 | 276 | 438 | 112 → 69 |
| `not_compiled` | 3 compiler errors, each reported for two targets | 1202 | 283 | 601 | 300 → 71 |
| `not_compiled_color` | The same with colors | 1726 | 283 | 601 | 432 → 71 |
| `syntax_error` | 1 compiler error and 4 warnings | 926 | 143 | 425 | 232 → 36 |
| `build_script` | A build script that panics | 437 | 197 | 478 | 109 → 49 |
| `hostile` | Fake summaries, escape sequences and long output | 7927 | 1280 | 1755 | 1982 → 320 |
| — | Buddy's own suite, 494 tests that pass | 38288 | 52 | not measured | 9572 → 13 |
| — | The unit tests of Buddy, with one of 204 made to fail | 16556 | 364 | not measured | 4139 → 91 |

A run of a few failures and little else shrinks to about half or less, and a crash to somewhat more. JSON takes about twice as much as the text or more, and can be nearly as large as the output itself, or larger. What a passing test costs, one line each, is saved in full.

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

**What arrives by sync switches nothing on.** Whoever can write to the sync repository can write that a skill was learned. So each device asks once before it uses a skill that arrived as learned, also a bundled one. Until then, `buddy skills` lists it as `learned, not confirmed on this device`, `buddy run` refuses it, and it gets no tool. This follows the rule that nothing received [becomes a command, an argument or a path](integration-reference.md#the-jump).

- Only definitions that were approved on this device may appear in the name or the description of a tool. A model reads it, so no text from a synced event may get there.
- In lists and questions, IDs and `about` texts are [cleaned](domain-model.md#events) as names are today.

`buddy learn` needs a terminal, has no `--yes` and does not exist inside Claude Code. That keeps an agent from approving by accident. It is no protection from an agent that may already run any command as the user. **The cost:** someone who uses only the desktop app or VS Code has to open a terminal once for each skill. A confirmation inside the mod is [to be tried](#to-be-tried).

**What would be stored in addition:** in the event log, and so in the sync repository, the source and ID of each learned skill that is bundled or the user's own. The user chooses the ID of their own skill, so it can say something private, and `buddy learn` has to say that it travels. Only on the device: the confirmations, with full paths of repositories and programs, and the mark of each repository.

## Planned — three sources

| Source | Where the definition lives | Before it runs |
| --- | --- | --- |
| Bundled | In the program | Learn it, and confirm it once on each device |
| User | `skills/<id>.json` in the data directory | Learn it, and approve it for each repository on each device |
| Project | `.buddy/skills/<id>.json` in the repository | Learn and approve it for this repository, on each device |

- **An approval holds for the exact bytes of the definition and for one repository**, also for a user's skill. `npm test` runs what the repository says, so approving it in one says nothing about another. Another clone asks again. It is never given for all repositories at once, because an agent could then run the code of one the user never looked at.
- **Linked worktrees share the approval of their repository**, which is known by the canonical path of its common git directory. A branch switch in one checkout changes the code that a recipe runs just as much as another worktree does. Asking in each one would add no protection, and agents that work in fresh worktrees could never use a recipe. A worktree whose definition differs asks again.
- A folder counts as a linked worktree only if the repository itself lists it. A `.git` file that merely points to an approved repository is not enough, because a folder from elsewhere could bring one. A folder without git is known by its own canonical path.
- **A changed definition asks again**, and shows the old and the new command. Until then, the skill does not run.
- The file that was checked is the one that runs: read it once, compare the hash, and use what was read.
- Only the root of the repository is searched for `.buddy/skills`, also if it holds several packages.
- **A repository can never approve itself.** Nothing in it is read as an approval, a grant or a wish to be learned.
- Names never hide each other. If a project has a skill with the name of a bundled or a user's one, `buddy run` wants the source too, as in `project:test-failures`.

## Planned — what a skill of your own is

Skills at user and project scope are Buddy's own. Such a skill is a **recipe**: a command the user would run anyway, and one of Buddy's bundled reducers that turns its output into a compact result.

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
- The program, the first argument, is looked up when the recipe is approved: in `PATH`, or from the root of the repository if it has a slash. The question shows the absolute path. The approval keeps it for a program from `PATH`, and exactly that path runs later, whatever `PATH` says by then. A program inside the repository is kept relative to the root, so that a worktree runs its own and not that of another one. One that leads out of the repository is refused. If nothing is there any more, it asks again.
- It runs in the root of the repository, or of the worktree it is called in, with the environment of the caller and without input. It is stopped after its time, and when its caller is gone.
- Reducers are part of Buddy: test failures first, then perhaps compiler errors, or the last lines without repeats. The last one is mere shortening, so it has to show that it is worth anything.
- Buddy keeps no output, because it can hold private text. An agent that needs more than the result runs the command itself.
- The result holds the exit code of the command, which a pipe hides. If the reducer does not understand the output, the run failed.

**Approval is consent, not isolation.** The command runs with all rights of the user. So approving one means as much as allowing that command in that repository for good, and the question has to say so.

| Pinned by the approval | Not pinned |
| --- | --- |
| The definition, byte for byte | The code that the command runs. `cargo test` runs whatever is in the repository that day. |
| The path of the program | The program at that path, which an update or a script in the repository can replace |
| The repository, with its worktrees | Other programs that the command starts |
| | The environment. Variables such as `PATH` or `RUSTC_WRAPPER` can make an approved `cargo test` start another program. |

**The environment is a risk that stays.** Through the tool of the mod, it is that of Claude Code, and the agent does not set it. In a shell, `VAR=x buddy run …` is the agent's own command and needs the permission of the host for it. But a user who allowed `buddy run` there for good may have allowed it with any environment. Buddy does not filter it, because build tools need theirs.

**Where this shape is too weak:** the agent cannot say which test to run. Free text as an argument would undo the approval, since many programs take options that run something else. A later version could let a definition list the values that are allowed.

**Where it is more than needed:** an agent that can use a shell gets the same with a pipe into a reducer, under the rules of its host and without any approval in Buddy. A recipe adds a name, a slash command, the exit code and one call instead of a line the agent has to know. So the first reducer comes first, and recipes follow once it has [saved something](roadmap.md#after-v01).

## Planned — who calls

Both the user and the main agent can call a learned skill. **A recipe runs by itself, so it has a slash command and a tool. A reducer needs input, so it has neither.** An agent uses it with a pipe in its own shell, as in `cargo test 2>&1 | buddy run test-failures`, under the ordinary permission of the host for that command. A recipe is what joins the command and the reducer into one call. All ways lead to the handler of `buddy run`, which checks the confirmation or approval each time.

| Who | Inside Claude Code | Elsewhere |
| --- | --- | --- |
| The user | `/pet-run <recipe>` of the mod | `buddy run <skill>` |
| The agent by itself | One tool of the mod for each learned recipe, and a pipe into `buddy run` in its shell for a reducer | `buddy run` in its shell, later perhaps [MCP](integration-reference.md#mcp-and-workspace-grants) |

- **One tool for each learned recipe**, so that the permission of Claude Code is given recipe by recipe. Allowing one for good must never cover one that is learned later. Whether it does not has to be [tried](integration-reference.md#a-tool-inside-claude-code).
- **No two recipes share the name of a tool**, because the host may keep a permission by that name. It holds the source and the ID, and for a recipe of a project also a short mark of its repository. Otherwise allowing `unit-tests` in one repository would allow that of another.
- **The mark is random.** Buddy makes it when a recipe of the repository is first approved on this device, and keeps it with the approvals. It is the same for all recipes and worktrees of that repository, and stays when a changed definition is approved. It never comes from a file of the repository, from its path or from sync. Once nothing of the repository is approved any more, the mark is gone, and a later approval gets a new one that no old permission fits.
- A recipe of the user has the same name everywhere. So a permission for its tool can hold in every repository, but only where the user has approved the recipe.
- The mod registers a tool only where its recipe may run: approved on this device for the repository of the session.
- **Each tool costs tokens**, and more recipes cost more. So the tools stay behind the tool search by default, and the cost is [measured](integration-reference.md#measuring-delegation).
- **One slash command** with the recipe as argument is enough for the user. A command for each could collide with others.
- The reference says [what the plugin API offers for this](integration-reference.md#a-tool-inside-claude-code), and what still has to be tried.
- In Codex, an agent can run `buddy run` as any other command. Whether its sandbox lets Buddy read its data directory, and how the agent learns that a skill exists, has to be checked first.

**Skills and commands of Claude Code itself** are something else. They are texts that a model reads, at user scope in `~/.claude/skills` and at project scope in `.claude/skills`. A recipe is an operation with a fixed result.

- Buddy does not read, list or learn them.
- `buddy learn` writes none. It would change files of another program, and such a skill would be there for every session because its file is present.
- A user can write one that tells the agent when to call `buddy run`. That is the user's own doing, and Buddy does not pick it up. The first skill can be tried that way before the mod has tools.

## Extension policy

The first version accepts only bundled operations. [Recipes](#planned--what-a-skill-of-your-own-is) are the first step beyond it: a command the user approved word for word for one repository, run with the rights of the user and without a claim of isolation. A definition cannot declare permissions, because Buddy could not enforce them. Before enabling other third-party executables, downstream MCP tools or model-backed workflows, define how each implementation enforces workspace, network, credential and background execution permissions. Reject unsupported restrictions. Declared permissions alone provide no isolation.

Keep approval local to the device. Never execute downloaded content just because a Buddy learned a skill or acquired a cosmetic item. Treat tool output as untrusted data.

## To be tried

- Does the first skill save tokens on `cargo test`, and how often does the agent run the tests again to see more?
- Can a recipe run inside the sandbox of Claude Code where one is on? The [API has an option](integration-reference.md#a-tool-inside-claude-code) for it.
- Does a recipe that still runs end with its session, also if the session is killed?
- Does an open session get the tool of a recipe that was just learned, and lose that of one that was forgotten?
- Does the host keep a permission by the name of the tool, or does anything else keep two tools apart?
- Can the user confirm a skill inside the mod? Only if the agent cannot give that confirmation, with any tool or command it has.
- Does an agent find a tool behind the tool search without being told? What does each more tool cost?
- Can an agent in Codex run `buddy run` inside its sandbox?
