# Review of the architecture

**The milestone that followed is done** since 2026-12-31. [What was done](refactoring.md#what-was-done) also lists the faults of this page that are still open.

This page describes the code of 0.6.0, at the commit `13a580f`, on 2026-12-30. It is a snapshot, and the code will leave it behind: nobody keeps it up to date. What follows from it is in [the milestone](refactoring.md), and why in [decision 036](decisions/036-modules-by-what-they-are-for.md). How the code is now is in [Architecture](architecture.md).

## How it was made

- A scan read every `crate::` path in `src/` outside the tests, and made a graph of which module uses which. The same was done for the two crates in `desktop/`.
- Five audits read the code, each one area: the running views, the terminals, the Buddy and its look, the agents, and the desktop pet.
- The claims on this page were checked against the code. What was only concluded from reading, and never seen to happen, is marked as **not confirmed**.

Buddy was not built or run for it, and nothing was changed.

## The numbers

| What | Count |
| --- | --- |
| Lines of Rust | About 37,000 in `src/` and 13,000 in `desktop/`, tests in these folders included |
| Top-level modules of the CLI | 56, all declared side by side in `src/main.rs` |
| Cycles among them | Two: one of 7 (`app`, `cmux`, `console`, `ghostty`, `pane`, `rex`, `tab`) and one of 2 (`nap`, `pet`) |
| Most used | `store` and `events` by 18 modules each, `stdio` by 13, `pane` by 12, `names` by 8 |
| Files of `src/` with unit tests | 62. The tests in `tests/` start the real binary, so they do not care where a module is. |
| App of the desktop pet | 17 modules with `main`, 13 of them in one cycle, and no unit test |
| Core of the desktop pet | 23 modules, one cycle of 2 (`resize`, `settings`) |

```mermaid
flowchart LR
    subgraph seven[The cycle of seven]
        pane <--> rex
        pane <--> cmux
        pane <--> ghostty
        pane <--> console
        pane <--> tab
        app --> pane
        app <--> tab
    end
    subgraph two[The cycle of two]
        pet <--> nap
    end
```

## What is sound and stays

The rules are mostly in the right place, and most exist once. What is wrong is where things live and who may reach them. So this is no case for a rewrite.

- **The logs and what is read from them.** `Reader` keeps what it knew during a gap. `State`, `Progress`, `Rises` and `Buddy::find` hold each rule once.
- **Which pet is drawn** is decided in one function, `choice::decide`. `Receiving` decides once for both views when to sync.
- **`open::open` and `open_finished`** are shared by `buddy watch` and `buddy open`.
- **`Pane` is one enum on every system**, so each can read any record. The command runner `run` keeps its deadline. The ways in which `ghostty`, `console` and `tab` find a window are sound.
- **An agent is an enum and a struct**, as [decision 022](decisions/022-one-file-per-agent.md) says. `config_file` and `json` know no agent, and `entries` changes parsed settings without touching a file.
- **`store` holds bytes** for files that a feature owns, and does not judge them. A sprite sheet has one parser. `beach` is a pure renderer.
- **The core of the desktop pet** holds rules with tests and needs no window. Its views are sent in one place that puts several changes together. What differs between systems is behind one list of functions.
- **The CLI alone owns [the switch of the desktop pet](integration-reference.md#the-switch-of-the-desktop-pet).**

Three near copies stay on purpose:

- **A child process with a deadline** is written four times, in `pane`, `git`, `child` and the desktop. Git needs its input, its errors and a process group, `child` gives `buddy run` both outputs of a command in one pipe and ends all that it started, and the desktop is a workspace of its own.
- **The walk up the process tree** has three sources, `ps`, `/proc` and the Windows API, with different rules for where it stops.
- **The commands that read the logs once** need three or four lines each. What they do about a gap differs, and [is specified so](domain-model.md#what-cannot-be-read).

## A flat list, and edges by accident

**All 56 modules are neighbors.** The compiler lets each one use all others. That `kitty` belongs to `images`, or `witness` to the sync, is written only in the [table of modules](architecture.md). The table also has a layer for each module, but nothing checks it, and the code does not follow it everywhere: `agent` is called infrastructure and uses `entries`, which is called application. `identity` is domain and uses `species`, which is presentation.

**Some modules use another only for something that landed there:**

| Edge | What it is for |
| --- | --- |
| `watch` → `hatch` | One constant, `DEFAULT_NAME` |
| `recipe`, `recipes`, `test_failures`, `usage` and `sync::record` → `events` | Only the text helpers `clean` or `ago`. `identity`, `witness` and `hatch` take such helpers from there too. |
| `git` → `store` | `new_id`, beside its setup |
| `background` → `store` | The path of the data directory |
| `store` → `journal`, `clock` | `store/local_time.rs`, which only `watch` needs |
| `nap` → `pet` | One constant, `VISIBLE` |

**Time and IDs come from the data directory.** `store::now` is used in ten files and `store::new_id` in four, although neither has to do with a file. The milliseconds of a day are defined three times, in `events`, `progression` and `journal`.

**What it costs.** Nobody can tell from the code what a module is for others and what is its own business. A change in `events` or `store` seems to concern a third of the program. The edges by accident also make the graph useless as a warning, because one more does not stand out.

**What the milestone does:** it puts the modules into groups with one direction between them, and a test keeps that. See [phase 1](refactoring.md#phase-1--the-safety-net) and [phase 2](refactoring.md#phase-2--the-base).

## The two running views

`watch` and `frames` are two loops over the same logs. Both take over a new [look](agent-integration.md#one-look-for-every-view), start a sync, look at the logs, and fold them again if something is new.

- **That order is written twice.** So is what follows from it: the state, the progress, the species and the name.
- **The rule that hides the caller's own finished bottle is written twice** too, in `frames` and in `open`, with the same lines.
- **`watch.rs` holds five things in one file of almost 1000 lines:** the loop with its keys, the guard that restores a terminal, the images, the places of bottles and boats, and the report without a terminal. Only the first has to be there.
- **`frames.rs` mixes the format of the stream with the loop** that sends it, and has no unit tests. The tests of the binary check what it sends, but not the exact bytes of each type of line.
- **One copy has drifted.** The animation of `frames` starts over after a day, and that of `watch` does not, which is among the [known debts](roadmap.md#known-debts).

Much of what differs is meant to: how each ends, how long it sleeps, and that `frames` sends a notice at a certain point. So one loop for both would be wrong.

**What it costs.** Whoever changes what happens when news arrives has to find both places, and keep the order the same in both.

**What the milestone does:** a plain struct takes over what both do with the logs, and the two files are split. See [phase 7](refactoring.md#phase-7--the-views).

## The terminals

`pane` holds the type that is recorded, the shape of each field, the commands' runner and the dispatch of the jump. So each terminal uses `pane` for the type and the runner, and `pane` uses each terminal for the jump. **To take the type out would not be enough:** its check of the shape asks `tab`, and `app` and `tab` use each other apart from `pane`, for the table of processes and the walk upwards.

`store` needs only the type and its check, and gets the whole jump with it. The hook adds two ways to find a pane on its own, `console::own` and `app::own`.

**What a new terminal costs today:**

| Place | If it is forgotten |
| --- | --- |
| `is_valid`, `terminal` and `focus` in `pane`, `app` in `raise` | The compiler says so |
| `TERMINALS` with a function that reads the variables, or a fallback in `pane` or in `hook` | No pane is recorded |
| `VARIABLES` in `pane` | Only the search for a Codex session misses it. Nothing else fails. |
| The order of raise and jump, in `open::go` | It gets the order of most terminals, which can be wrong for it |
| The texts after a failed jump, in `open.rs` of the desktop core | The user reads only `The jump failed` |
| The lists of variables in `tests/hook.rs` and `tests/codex_pane.rs` | A test can pick up the terminal it runs in |

Parts for one system are also marked in four ways: a whole module, a module that may have unused code, single functions, and code that is compiled for the tests of every Unix.

**What the milestone does:** three small modules without any dependency on a terminal end both ties, and the jump gets a file of its own. The enum with its matches stays, since the compiler already finds most places. A new pin covers `VARIABLES`. See [phase 3](refactoring.md#phase-3--the-terminals).

## Who the Buddy is, and how it looks

Two things are called the pet: [the Buddy](domain-model.md#the-buddy), whose name, species and level follow from the logs on every device, and [what this device draws](decisions/021-one-look-per-device.md). The code does not keep them apart everywhere.

- **`species.rs` holds both.** The names of the species are in the logs, and their pixels are art. So `identity` depends on the art.
- **`hatch.rs` holds the commands that change the Buddy, and `buddy status`,** which reads the look, the sync, the limits and the witness. The edges from `hatch` to `usage` and `witness` come only from there.
- **`pet.rs` holds three things:** the moods, the format of a sheet, and how a pet plays.
- **The last step of what is drawn is put together in each view.** `decide` answers once, but "a pet of the user's own, else a species" is worked out again in `watch`, in `frames` and in `status`. No difference between them was found.
- **There is a trap.** The two views take the pet out of `Choice`. From then on, an empty `own` no longer means that a species is drawn.
- **One word has several meanings.** `species::Look` is pixel art and `DeviceLook` a choice, beside the command `buddy look`.

**What it costs.** Today little is wrong for the user. But a stage that changes how a Buddy looks with its level would have to touch the identity, both views and the status, and would meet the trap.

**What the milestone does:** it makes two groups with a small seam of two types, and `status` gets its own file. See [phase 4](refactoring.md#phase-4--who-the-buddy-is-and-how-it-looks).

## The agents

[Decision 022](decisions/022-one-file-per-agent.md) holds for what a payload means: each agent is one file, and the rest knows it only through its adapter. It holds less well for how settings are written.

- **Copilot's layout is known outside its place.** What "a file of hooks" is stands in `connect`, by the name of the file, and again in `entries`, by its keys. The two rules are different, and neither names the other.
- **`hook.rs` does the reading and the recording.** It reads stdin and picks an adapter. It also decides whether a report is news, notes a waiting plan, writes the event, asks for a sync, and records name and pane. The order of these matters, and is explained in comments.
- **Nothing adds up the waits of a hook.** They have to stay below the timeout of each entry. The sum is in a comment and in [Architecture](architecture.md#data-directory), and no test checks it.

**What a new agent costs today,** if its hooks have a layout that Buddy knows:

| Place | What |
| --- | --- |
| `src/agent/NAME.rs` | The adapter |
| `src/agent.rs` | The module, the variant, the match, and the list of names in a test |
| `npm/src/agents.js`, `npm/package.json` | The same agent once more, for the installer. A test compares the table with the adapters. |
| `tests/first_steps.sh`, `tests/connect.rs`, `tests/hook.rs`, `tests/payloads/` | The lists of agents, and the recording. Nothing fails if the agent is left out of the list `HOSTS`. |
| The README and the pages about agents | How to connect it, its entries, its limits |

An agent with another format of settings also touches `entries` and `connect`.

**A trap for any move:** `npm/tests/parts.test.js` reads the Rust files directly under `src/agent/` with regular expressions. An adapter in a deeper folder, or one whose fields a helper fills in, would break it.

**What the milestone does:** the rules of a layout come together, and the recording of one report gets a file of its own. The adapters stay where they are. See [phase 6](refactoring.md#phase-6--the-agents).

## The desktop pet

**The core is sound.** Its one cycle is small: `resize` needs the type `Size`, and `settings` the bounds of a size. `stream.rs` holds four things: the types of the messages, the texts, the state of the stream, and the reading of lines with the pauses between two starts.

**The app is one knot.** It was split into files by what they do, but 13 of its modules still reach each other in a circle. There are four reasons:

- **`Shared` holds the state of every feature.** Behind one lock are 39 public fields, and any module may change any of them. That only `update` changes the step of an update is a comment. `Shared` also needs types of `desk` and `update`, so it is no leaf.
- **No one place shows a change.** The page, the window and the menu at the icon are told apart from each other. The page collects changes by itself, while parts of the menu are set by each feature. So `change_size` has to know that it must tell all three.
- **The menu at the icon is a view and also carries out what is chosen in it.** So every feature needs the menu, and the menu needs every feature.
- **The code for each system calls back into the features**, for a key or a click on a notification.

**Rules without a test.** Several rules in the app need no window: which of several texts shows, whether the window should be there, when a click is a double click, how often `buddy status` is asked, and what the arguments of a start mean. The app has no unit test, so only the tests of the whole pet reach them. Those try a drag and a jump on a real desktop only on Windows, and the menu only there and, for the update, on a Mac.

**What it costs.** A new feature of the pet touches the shared state, the menu and the page, and forgets one of them easily. An error shows only on a real desktop.

**What the milestone does:** the rules move into the core and get tests, the state becomes a leaf, and one place shows every change. See [phase 8](refactoring.md#phase-8--the-desktop-pet).

## Between the three programs

The CLI, the desktop pet and the [mod](agent-integration.md#inside-claude-code) share no code. For the desktop pet, that [was decided](decisions/020-the-pet-on-the-desktop.md#a-view-like-buddy-watch), and the mod is TypeScript. What binds them is the format of [the stream](integration-reference.md#the-stream), of [`buddy open`](integration-reference.md#open-from-a-program) and of `buddy status --json`. Each reader checks it in its own way:

| Reader | How it is checked today | What is missing |
| --- | --- | --- |
| The core of the desktop pet | `desktop/core/tests/frames.rs` runs the real `buddy` | It passes without running anything if `BUDDY_BIN` is not set. Several types of messages, and most results of a jump, are only tried with lines written by hand. |
| The mod | `claude-mod/tests/recorded.ts`, recorded with a script | Somebody has to remember to run it. No check of the mod runs in CI. |

**What it costs.** The recording of the mod is out of date already. A field that is renamed in the CLI could reach a release, and only a user of the mod would see it.

**What the milestone does:** one folder of recorded lines, written by the tests of the CLI and read by both others. See [phase 1](refactoring.md#the-contract-fixtures).

## Faults seen on the way

None of these is fixed by a move. Each gets a `fix:` of its own, with a test, or a decision that it is meant so. Only the two that are about the checks themselves, the stale recording and the tests that pass without running, are mended by [phase 1](refactoring.md#phase-1--the-safety-net).

### Confirmed in the code

- **The recording of the mod is stale.** `recorded.ts` holds no `still` message and no field `here`, which the CLI always writes. Nothing in CI notices.
- **One value of alpha counts in one place and not in the other.** The CLI and the icon take a pixel as drawn from 16 on. In the desktop pet it takes the mouse only above 16, although `hit.rs` calls it the same threshold as in the CLI. A test there expects it so.
- **A double click** on the desktop pet is 400 ms, "as in the mod", where it is 500 ms.
- **The two readers of the stream have different limits.** The longest line is 512 KiB for the desktop core and 1 MiB for the mod. The mod refuses a level whose XP is outside its bounds, and the core takes it.
- **The animation of `watch` does not start over**, as that of `frames` does. It is among the [known debts](roadmap.md#known-debts).
- **Without a home directory, each command does something else.** `line`, `level` and `status` fail, `open` answers `nothing`, and `watch` without a terminal prints its line about the beach. The [domain model](domain-model.md#the-buddy) says it for `status`, and no page for the others.
- **The names of sessions are read with a limit**, and the waiting plans and the panes without one.
- **Six adapters refuse Windows with the same sentence**, that their entries are for a Unix shell. For five of them, [Architecture](architecture.md#windows) gives another reason: nobody has tried it.
- **`desktop/core/tests/frames.rs` passes without running anything** when `BUDDY_BIN` is not set. It says so, but the run is green.

### To confirm with a test first

These were read from the code and never seen. A test has to show each one before anything is changed.

- **A level that rises for no reason, not confirmed.** If the logs cannot be read when a view starts, it begins with level 1. Once they can be read again, it may announce the real level as a rise.
- **A lost change of the settings, not confirmed.** When the stream starts again, the desktop app reads the settings file before it takes the lock. A change from the menu in between may be lost in memory until the file is read the next time.
- **An end without the last messages, not confirmed.** `watch` can wait 500 ms for the rest of an answer of the terminal, and the guard gives it 400 ms after a signal. So the guard may end the process first, and the messages on leaving would be missing.
