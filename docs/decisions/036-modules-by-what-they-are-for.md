# 036 — Modules by what they are for

**Status** Accepted, and carried out on 2026-12-31. The groups, the table of who may use whom and the recorded lines are built as decided here. What was corrected on the way is in [the plan](../refactoring.md) and concerns the order of the steps and the place of single files, not this decision. How the code is now is in [Architecture](../architecture.md#the-groups).

Before, the program had grown by one file for each thing it learned, and all of them lay side by side: 56 modules at the top level, where each could use every other. Seven of them used each other in a circle, and two more did too. The [review](../architecture-review.md) has the evidence. The rules in these files were mostly sound, and most existed once. What was missing was a line between what a part offers and what is its own business, and a direction in which one part may use another.

## Who decided

**The owner, on 2026-12-30:** that the architecture is reviewed, and that a milestone of refactoring comes of it, with these goals:

- Better cohesion and less coupling, without needless cycles and without rules that exist twice.
- Clear ownership and clear boundaries.
- Pragmatic and idiomatic Rust, without abstraction for what may come and without needless crates.
- Everything that Buddy can do stays, all of it stays compatible with what users have, and the CLI is still distributed on its own.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page.

## Decision

1. **One package, one binary, no new crate.** `buddy-cli` is published on its own. The boundaries come from modules: a group is one module at the top level, with a file that is its front, such as `src/terminal.rs` beside `src/terminal/`. `store` and `sync` have that form already.
2. **A group is what the code is for, not its layer.** The layer of a file stays a column in the [tables of modules](../architecture.md#the-modules).
3. **Groups use each other in one direction**, by [the table below](#who-may-use-whom). A test keeps it.
4. **The front of a group says what others may use.** When a file moves into a group, what only the group needs becomes private to it. Nobody goes through the whole program for that.
5. **No new trait and no framework.** The three traits stay: `Transport`, `Change` and `Protocol`. Terminals stay an enum with matches, and agents an enum and a struct, as in [decision 022](022-one-file-per-agent.md). The desktop pet gets plain functions and a rule about who owns what.
6. **The three programs are held together by recorded lines.** The tests of the CLI write and compare them, and the tests of the desktop pet and of the mod read them.
7. **A refactoring changes nothing that a user or a program can observe.** A fault that is found on the way gets a `fix:` of its own, with a test. Where a test for the behavior is missing, it is added before the code moves.

### The groups

| Group | What it owns |
| --- | --- |
| `base` | What any program needs: files, output, text, names, time and IDs, other programs. It knows nothing of Buddy. |
| `events` | The events, their order, and the state that follows from them |
| `terminal` | Which pane a session is in, and the jump to it |
| `companion` | Who the Buddy is and how far it has come. Only from the logs, without files or drawing. |
| `store` | The data directory |
| `sync` | The exchange with other devices |
| `skills` | Recipes and the bundled skill |
| `appearance` | What is drawn on this device: the choice, the art, the sheets, the moods |
| `agent` | One adapter for each agent program, the hook, and `buddy connect` |
| `view` | What shows the sessions, and takes the user to one |

Beside them stay `main`, and the commands that read from several groups: `hatch`, `status` and `level`.

### Who may use whom

| Group | May use |
| --- | --- |
| `base` | Nothing of the program |
| `events` | `base` |
| `terminal` | `base` |
| `companion` | `base`, `events` |
| `store` | `base`, `events`, and of `terminal` only the type `Pane` |
| `sync` | `base`, `events`, `store` |
| `skills` | `base`, `store` |
| `appearance` | `base`, `events`, `companion`, `store` |
| `agent` | `base`, `events`, `store`, `terminal`, `sync` |
| `view` | All of the above |
| `hatch`, `status`, `level`, `main` | Everything |

Only `main` and the commands beside the groups may use `view`. Only `main` uses those commands, except that `status` may use `hatch`, and never the reverse.

## What was not chosen

- **A workspace of several crates.** The compiler would then keep the boundaries. But crates.io takes a package only if all it needs is there too, so each crate would have to be published, with a name and a version, for code that nobody else uses.
- **Folders by layer**, such as `domain/` and `infrastructure/`. A change to one terminal or one agent would touch several folders, and files that have nothing to do with each other would be neighbors.
- **Traits for terminals and adapters.** Buddy knows all of them when it is compiled, and nothing is plugged in. With an enum, the compiler names the places that a new one has to fill. Most differ in what they need, so a trait would have methods that do nothing for some.
- **An event bus in the desktop pet, or a channel for all that happens in it.** The system already has one queue, that of the main thread. The pointer, a drag and the menu need an answer at once, on that thread. A channel would be a second order of things beside it.
- **A shared crate for the formats between the programs.** The mod is TypeScript and could not use it. It would also tie the CLI to the workspace of the desktop pet, and would hide a change of the format: both sides would change together, while users have an older one of the two.
- **One large rewrite.** Nobody could review it, it would collide with all other work, and a fault in it would be hard to find. Small moves can each be checked by the tests that exist.
- **Every command in one folder.** A command would then be far from the only code that it is about. `buddy connect` belongs to the agents, and `buddy look` to the look.

## Consequences

- Most paths in `src/` changed. A branch from before has to be rebased, and `git log --follow` is needed to see the history of a file.
- No path, file, option or answer changes for users.
- Whoever adds a module has to say which group it belongs to, or the test fails.
- A group that needs another one against the table needs a change of this decision, not an exception. The test knows none.
- The boundaries inside a group are only as good as its front. The test does not look there.
- The test reads the text of the files and not what the compiler makes of it. It refuses the forms that would hide a path from it, and it cannot see a use that names no path.
- The CLI and the desktop pet still each have some code that looks alike, because they share none.
