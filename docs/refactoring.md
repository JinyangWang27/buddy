# The refactoring milestone

**Status** Done on 2026-12-31. How the code is now is in [Architecture](architecture.md). Below [what was done](#what-was-done), this page is the plan, with what was corrected on the way. Where the plan says "today", it means the code of 0.6.0, before the milestone.

The milestone put the modules of Buddy into groups by what they are for, and gave the groups one direction in which they may use each other. The [review](architecture-review.md) says what was wrong before, and [decision 036](decisions/036-modules-by-what-they-are-for.md) what was decided and what was not chosen. This page says what went where, in which order, and how one saw that a part was done.

## What was done

- **The modules are in ten groups:** `base`, `events`, `terminal`, `companion`, `store`, `sync`, `skills`, `appearance`, `agent` and `view`. Beside them are `main`, `hatch`, `status` and `level`. [Architecture](architecture.md#the-groups) says what each group is for and which others it may use.
- **[`tests/architecture.rs`](../tests/architecture.rs) holds that**, without exceptions. The cycle of seven and the cycle of two are gone, and a new one fails the test.
- **The core and the app of the desktop pet have no cycle either**, and [the files of the app are in layers](../desktop/README.md#where-a-change-belongs). No test checks that.
- **[Recorded lines](../tests/contract/README.md) hold the CLI, the desktop pet and the mod together.** The tests of the CLI compare them with the real binary, and both others read them.

**What was pinned before code moved,** and stays as a test:

| Kind | For example |
| --- | --- |
| The bytes that others read | The stream, the answers of `buddy open`, `buddy status --json`, `panes.json` |
| What is passed to other programs | The arguments of `ps`, and the commands for the jump to Ghostty, Terminal and iTerm2 |
| Lists that must be complete | The variables that name a pane, and the agents in the tests of `connect` |
| An order, or a limit | A hook asks for a sync before it waits, and its waits end before the timeout of its entry |
| What is drawn | The art of the dragon, and that `status` and both views agree on the pet |
| How a running view keeps up | It receives a sync by itself, and a stream keeps what it knew when a gap comes |

### Faults that are still open

The [review](architecture-review.md#faults-seen-on-the-way) found most of these, and the work on the phases the others. A move mends no fault, so each needs a `fix:` of its own, or a decision that it is meant so. They were compared with the code on 2026-12-31. Each one that is open has an issue, which is named at its end and is the place to go on with it.

**What differs between the programs**

- **A pixel with an alpha of exactly 16** counts as drawn in the CLI and for the icon of the desktop pet, which take 16 and more. For the mouse, `hit.rs` of the desktop pet takes only more than 16. [#124](https://github.com/JinyangWang27/buddy/issues/124)
- **A double click** is two clicks within 400 ms on the desktop pet, and within 500 ms in the mod. [#125](https://github.com/JinyangWang27/buddy/issues/125)
- **The limits of the stream.** The longest line is 512 KiB for the desktop pet and 1 MiB for the mod. The mod refuses a level whose XP is not between its bounds, and the desktop pet takes it. [#126](https://github.com/JinyangWang27/buddy/issues/126)

**The running views**

- **The clock of the animation of `watch`** does not start over, as that of `frames` does after a day. It is among the [known debts](roadmap.md#known-debts). [#127](https://github.com/JinyangWang27/buddy/issues/127)
- **The level after a gap, not seen yet.** If the logs cannot be read when a view starts, it begins with level 1. Once they can be read, it may tell the real level as a new one. [#128](https://github.com/JinyangWang27/buddy/issues/128)
- **The end by the guard, not seen yet.** `watch` can wait 500 ms for the rest of what a terminal answers, and the guard ends it 400 ms after a signal. Then the messages on leaving would be missing. [#129](https://github.com/JinyangWang27/buddy/issues/129)

**Commands and files**

- **Without a home directory and without `BUDDY_HOME`**, `line`, `level` and `status` fail, `open` answers that there is nothing, and `watch` without a terminal prints its line about the beach. [#130](https://github.com/JinyangWang27/buddy/issues/130)
- **`panes.json` and `waiting-plans.json` are read without a limit**, and `session-names.json` with one. [#131](https://github.com/JinyangWang27/buddy/issues/131)
- **On Windows, six agents are refused with the same reason**, that their entries are for a Unix shell. For five of them, [Architecture](architecture.md#windows) says that nobody has tried it. [#132](https://github.com/JinyangWang27/buddy/issues/132)
- **An event that is written without the lock of the log may get lost, seen only in a test.** The hook adds it again up to three times if the log does not hold it, but does not look again after the third time and reports no failure. To lose it that way, the log has to be replaced four times during this one write. Only `buddy sync restore`, which somebody runs by hand, replaces this device's log. A restore that is killed at one moment can lose such an event after a single replacement, which is among the [limits of decision 014](decisions/014-a-sent-log-only-grows.md#limits). [#133](https://github.com/JinyangWang27/buddy/issues/133)

**The desktop pet**

- **A file that it replaces loses its permissions.** `settings.json` and `position.json` get those of any new file, also if somebody had closed them to others. [#134](https://github.com/JinyangWang27/buddy/issues/134)
- **A change of the settings may get lost, not seen yet.** When the stream starts again, the app reads the file before it takes the lock. A change from the menu in between is in the file, but does not count until the file is read again. [#135](https://github.com/JinyangWang27/buddy/issues/135)

**The tests**

- **Three tests that failed on a busy machine are steady since 2026-12-31.** The cause was in the tests each time:
  - `many_events_at_once_survive_a_log_that_is_replaced_again_and_again` did not make the folder of the logs first, and replaced the log more often than an event can outlast.
  - `no_event_is_lost_whenever_it_comes_while_the_log_is_replaced` did not wait for a lock of which a program that another test starts holds a copy until it runs.
  - `another_size_and_another_pet_replace_the_images` waited for the first of the pet's two frames, where a busy machine may draw only the second.
- **Two more tests of the images failed on a busy Mac, not traced yet.** That was before these changes, with the tests of the images eight times at once. In 160 runs after them, neither failed. [#136](https://github.com/JinyangWang27/buddy/issues/136)
  - `a_terminal_that_can_gets_the_pet_as_an_image_and_nothing_stays_behind` failed in 3 of 48 runs, while it waited for the second frame. Probably that frame had come before the first one.
  - `signals_take_the_images_away` failed in 1 of 48 runs, because an image was not taken away. The guard of `watch` gives itself 100 ms to restore the terminal, and that may be too short on a busy machine. Then the fault would be in `watch` and not in the test.
- **`desktop/tests/update.sh` can fail on the runner for macOS.** On 2026-12-30, it did so three times while it waited for the download of the new version. Two of these runs were repeated and passed. [#137](https://github.com/JinyangWang27/buddy/issues/137)
- **`a_jump_goes_to_the_tab_or_the_window_of_the_session` can fail on the runner for Windows.** On 2026-12-31, the first jump of the desktop pet's test took 5.8 s and was answered as failed. The run before it, of the same code, had passed. It is not traced yet. [#138](https://github.com/JinyangWang27/buddy/issues/138)
- **Nothing holds two of the paces:** that `frames` looks at the logs every 250 ms, and that a view checks at most every 500 ms whether a sync is due. With both twice as long, every test passes. [#139](https://github.com/JinyangWang27/buddy/issues/139)
- **Of what a click in the desktop pet's menu calls, in `actions.rs`, only the update is tried**, on a Mac. A test of the core holds which action belongs to each fixed item, but a new one can be left out of its list. Then it can be clicked and does nothing. [#140](https://github.com/JinyangWang27/buddy/issues/140)

**One was fixed on the way.** A jump into Ghostty in Hyprland was reported as failed if its window got the focus in the same moment, although it had arrived.

**Two more issues are open that this list does not hold.** Nobody has started the desktop pet on a real desktop since its parts moved, and [#141](https://github.com/JinyangWang27/buddy/issues/141) says what to try by hand. And the fix for Ghostty counts one more case as arrived that nobody has seen, [#142](https://github.com/JinyangWang27/buddy/issues/142).

## What it must not change

**Nobody who uses Buddy should notice it.** These are contracts, and every one of them stays as documented:

- The commands, their options, their output on stdout and stderr, and their exit codes.
- The [files of the data directory](architecture.md#data-directory), byte for byte where another version reads them.
- [The stream](integration-reference.md#the-stream) of `buddy frames`, the answers of [`buddy open`](integration-reference.md#open-from-a-program), and `buddy status --json`.
- The entries that `buddy connect` writes, and how it treats what others have in the same file.
- The settings of the desktop pet, its menu and its updates.

A fault that is found on the way is not mended in a move. The [review lists those that are known](architecture-review.md#faults-seen-on-the-way), and each gets a `fix:` of its own.

## The target

This is the tree of `src/`:

```
src/
  main.rs            clap and dispatch, nothing else
  hatch.rs           buddy hatch, rename, species
  status.rs          buddy status
  level.rs           buddy level
  base/              what any program needs
    files.rs stdio.rs text.rs names.rs program.rs background.rs child.rs time.rs
  events.rs          events, their order, the fold of the state
    events/line_fields.rs
  terminal.rs        which pane a session is in, and the jump to it
    terminal/{pane,command,processes,tmux,rex,cmux,ghostty,console,tab,app,own,jump,raise}.rs
  store.rs           the data directory
    store/{log,reader,panes}.rs
  companion.rs       who the Buddy is and how far it has come
    companion/{identity,species,progression,journal}.rs
  appearance.rs      what is drawn on this device
    appearance/{choice,mood,art,pet,sheet,nap,alpha,sprite,look,pets}.rs
  sync.rs            the exchange between devices
    sync/{…as now…, transport, git, github, witness}.rs
  skills.rs          recipes and the bundled skill
    skills/{recipe,recipes,run,repository}.rs, skills/test_failures/…
  agent.rs           one adapter for each agent program, the hook, and connect
    agent/{claude,codex,…,like_claude}.rs, agent/codex/pane.rs
    agent/{entries,record,hook,connect,config_file,json,usage}.rs
  view.rs            what shows the sessions and takes the user to one
    view/session.rs                 what watch and frames both know of the logs
    view/watch.rs, view/watch/{guard,gallery,places}.rs
    view/frames.rs, view/frames/{message,figure}.rs
    view/{open,line,desktop,clock,local_time,daylight}.rs
    view/beach.rs, view/beach/…, view/images.rs, view/images/kitty.rs
```

A group has a file beside its folder as its front, as `store` and `sync` have today. There is no `mod.rs`.

### Where every module of today goes

| Today | Target | Note |
| --- | --- | --- |
| `files`, `stdio`, `program`, `child` | `base/` | Unchanged |
| `background` | `base/background.rs` | `start` takes the path of the data directory and not a `Store` |
| `names` | `base/names.rs` | Gets `has_id` from `pane` and `new_id` from `store` |
| `events::{clean, ago, days_ago}` | `base/text.rs` | |
| `store::now` | `base/time.rs` | The domain gets time and IDs from outside, and this is the outside |
| `events`, `line_fields` | `events.rs`, `events/line_fields.rs` | |
| `pane`, `rex`, `cmux`, `ghostty`, `console`, `tab`, `app`, `raise` | `terminal/` | Split as in [phase 3](#phase-3--the-terminals) |
| `store` with `log`, `reader`, `panes` | The same | Gives away `now`, `new_id` and `local_time` |
| `store/local_time`, `clock` | `view/local_time.rs`, `view/clock.rs` | Only the live view uses them |
| `identity`, `progression`, `journal` | `companion/` | `DEFAULT_NAME` moves into `identity`. `journal` follows in phase 7, because `store/local_time` uses it until then. |
| `species` | `companion/species.rs` and `appearance/art.rs` | The names there, the pixels here |
| `choice`, `pet`, `nap`, `sprite` | `appearance/` | `pet` becomes `mood`, `sheet` (the format and the IDs), `pet` (how it plays) and `alpha` (the constant `VISIBLE`, which `nap` and `sheet` share) |
| `look`, `pets` | `appearance/` | Their commands need nothing above |
| `hatch` | `hatch.rs` and `status.rs` | Both beside the groups |
| `level` | `level.rs` | |
| `sync` with its parts | The same | |
| `transport`, `git`, `github`, `witness` | `sync/` | |
| `recipe`, `recipes`, `run`, `repository`, `test_failures` | `skills/` | |
| `agent` with its adapters | The same | The adapters stay directly in `src/agent/`, where a test of the npm package reads them |
| `entries`, `connect`, `config_file`, `json`, `usage` | `agent/` | Also what comes for other formats of settings |
| `hook` | `agent/hook.rs` and `agent/record.rs` | The first reads stdin, picks the adapter and tells errors. The second records one report. |
| `watch`, `frames`, `open`, `line`, `desktop` | `view/` | `watch` and `frames` are split |
| `beach`, `daylight`, `images`, `kitty` | `view/` | `kitty` below `images` |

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

Nothing uses `view` but the last row. Nothing uses the files of the last row but `main`, except that `status` may use `hatch`.

### What the two running views share

`view/session.rs` is a plain struct without a trait. It owns the store, the reader, `Receiving`, the `Wish` and the session that called (`--from`). It gives the folded `State`, the `Progress`, the hatched species and the name to show, and also the logs and the gaps.

It has two methods and not one, because both views do something between them. The first takes over a new choice of `buddy look`. The second catches up: it starts a sync if one is due, looks at the logs, folds them, hides the finished bottle of the caller, and says whether anything is new. The rule for that bottle is a function, `state_for`, which `open` uses too.

| Where | What stays there |
| --- | --- |
| `watch` | The journal and the days, the moment of a new level, the places of bottles and boats, the text on the screen, the sprite |
| `frames` | The device's own name, the switch of the desktop pet, all that was sent last, the figure |
| Both, each on its own | The pace of the loop, `Rises`, the call for the mood, signals, and how it ends when the other side is gone |

The commands that read the logs once, `line`, `level`, `status` and `open`, keep their few lines. What they do about a gap [differs on purpose](domain-model.md#what-cannot-be-read).

### Between identity and appearance

`companion` never uses `appearance`. Two small types cross the line:

- **The facts from the logs:** the hatched species and the level.
- **What a choice draws:** the user's own pet with its ID, or a species.

`Choice` keeps the ID after a view has taken the pixels of the pet. So `status`, `watch` and `frames` can ask the same function. Looks that change with the level would later add a table to `companion` and a lookup to `appearance`. Nothing of that is built in this milestone.

### The desktop pet

**In the core,** `size.rs` gets the type `Size` and its bounds, which ends the cycle of `resize` and `settings`. `stream.rs` becomes `stream/{mod,message,lines}.rs` and `backoff.rs`. Rules of the app that need no window move here and get unit tests. `menu.rs` and `place.rs` stay whole, and so does `settings.rs` apart from `Size`.

**In the app,** the files are in layers, and each uses only those above it: the state, the systems, the views, what shows a change, the features, and the coordination. [The page of the desktop pet](../desktop/README.md#where-a-change-belongs) says which file is in which.

The rule stays that nothing is called on the window, the menu or the page while the lock is held.

### Between the programs

The CLI, the desktop pet and the mod share no code. A folder of [recorded lines](#the-contract-fixtures) holds them together.

## Rules for every pull request

- **Its title** starts with `test:` for tests that come before a move, `refactor:` for a move, or `docs:`.
- **The checks** of [Contributing](../CONTRIBUTING.md) pass, and for `desktop/` [those of the desktop pet](../desktop/README.md#checks) too.
- **Tests first.** Where no test holds what a move could break, it is added before, in the same pull request or an earlier one.
- **No integration test is changed**, only added. A move that needs another expectation in `tests/` has changed something that users see. Unit tests move with their module.
- **The docs move along:** the table of modules in [Architecture](architecture.md), and every page that names a path that moved. Today these are the [domain model](domain-model.md), the [integration reference](integration-reference.md) and the decisions [012](decisions/012-local-time.md), [022](decisions/022-one-file-per-agent.md) and [028](decisions/028-a-repository-through-gh.md).
- **One step at a time.** A commit moves code or changes how it is cut, and says which. A pull request may hold several steps of a phase, each as a commit that builds and passes alone. Then it is merged so that they stay apart. What only a group needs becomes private when it moves in.

## The phases

| Phase | What | Pull requests | Needs | Status |
| --- | --- | --- | --- | --- |
| 0 | The review, decision 036 and this plan | 1 | | Done |
| [1](#phase-1--the-safety-net) | The test of the boundaries and the contract fixtures | 3 | 0 | Done |
| [2](#phase-2--the-base) | `base`, and the edges by accident | 1 | 1 | Done |
| [3](#phase-3--the-terminals) | `terminal` | 1 | 2 | Done |
| [4](#phase-4--who-the-buddy-is-and-how-it-looks) | `companion` and `appearance` | 2 | 2 | Done |
| [5](#phase-5--sync-and-skills) | `sync` and `skills` | 1 | 2 | Done |
| [6](#phase-6--the-agents) | `agent` | 1 | 3 | Done |
| [7](#phase-7--the-views) | `view` | 1 | 3, 4, 6 | Done |
| [8](#phase-8--the-desktop-pet) | The desktop pet: the core, then the app | 4 | 1 | Done |
| [9](#phase-9--the-end) | The end: the docs, and the test without exceptions | 1 | All | Done |

## Phase 1 — The safety net

**Scope** Two things that tell when a later phase goes wrong. No code in `src/` changes.

### The test of the boundaries

`tests/architecture.rs` reads the files in `src/` as text and needs nothing but `std`. Because it reads text, it also sees the code for other systems than the one it runs on.

**What it reads**

1. For each file, the top-level module that it belongs to: the first part of its path below `src/`.
2. In each file, every path that starts with `crate::`, also inside braces as in `use crate::{events, store::Store}`, and every `super::` that reaches the root of the crate, also from a module inside a file. If it names no module there, it takes an item of `main.rs`, which no module may do.
3. Not comments, and not test modules. A module is test code by its mark `#[cfg(test)]`, whatever its name, in the file or as a file of its own.

`main` may use everything, so its paths are not read.

**What it refuses** A scan of text keeps only what it can read. So it fails on what would hide a path from it: another name for the whole crate, a `use super::*` that reaches the root of the crate, `#[path]`, `include!`, `#[macro_use]`, and a module named `tests` without the mark of a test, which is then read as code.

**Its limit** It sees paths and nothing else. A module that only calls methods on a value of another module's type names no path, and has no edge here. Only separate crates would make the compiler keep a boundary, and [those were not chosen](decisions/036-modules-by-what-they-are-for.md#what-was-not-chosen).

**What it holds** The last three points were only for the way there, and went with [phase 9](#phase-9--the-end). Since then, no module may be outside a group, there is no exception, and every cycle fails.

- The table [who may use whom](#who-may-use-whom), with `status` → `hatch`. For `store`, it allows the path to `Pane` and nothing else of `terminal`.
- **The list of modules still to move:** every top-level module that is neither a group nor a command beside them.
- **The named exceptions:** pairs such as `agent` → `pane`, each with the phase that ends it. `events`, `store`, `sync` and `agent` are groups by name from the start, and use modules that have not moved yet. So most exceptions are there from the first day.
- **The cycles of today:** what is left of the [two that the review found](architecture-review.md#the-numbers), among all top-level modules.

**When it failed** while modules were still to move:

| Case | What the message says |
| --- | --- |
| A group uses another one that the table does not allow | The two groups |
| A group uses a module that is still to move, without a named exception | The pair |
| Anything but `main` uses a command beside the groups, except `status` → `hatch`, without a named exception | The pair |
| A module on the list is gone from `src/` | Take it off the list. So the list gets shorter with every move. |
| A top-level module is no group, no command beside them, and not on the list | It has to go into a group |
| An exception is not needed any more | Take it out |
| The table itself has a cycle | The cycle |
| Modules use each other in a circle that is not among the cycles of today | The cycle |
| A cycle of today is gone or has become smaller | Update the list. So no cycle comes back. |

Apart from that, modules that were still to move could use each other as before. The part that reads paths has tests of its own with short pieces of text: braces, a comment, a test module, a path in the middle of a line.

### The contract fixtures

A folder `tests/contract/` holds what the real binary writes:

| File | Content |
| --- | --- |
| The stream | JSON lines of `buddy frames`, with at least one line for each type: `frame`, `picture`, `show`, `still`, `notice`, `buddy`, `level`, `desktop`, `sessions` and `state` |
| The answers | One answer of `buddy open` for each `type` and for each value of `jump`, and that of `--finished` |
| The status | `buddy status --json` |

- **A test of the CLI makes them** with the real binary, in a temporary data directory, with made-up logs, a small pet that the test draws, and stand-ins for the commands of terminals. Then it compares them with the files, byte for byte.
- **What changes with each run is made fixed** before that: times, IDs that Buddy makes, and the path of the data directory. They keep their form, so that a reader still accepts them.
- **There is one documented way to write them anew**, a variable for that one test. It never does so by itself. A change of these files in a pull request is then a change of the format, and has to be meant.
- **An answer that only one system can give** is compared on that system, and read on all.
- **The tests of the desktop core read every line** by a relative path, and check what they understood. That needs no built `buddy`.
- **`claude-mod/tests/recorded.ts` is generated from them.** A check that needs no Claude Code generates it again in CI and fails if it differs.
- **In CI, a missing `BUDDY_BIN` fails** the tests in `desktop/core/tests/frames.rs`, instead of letting them pass.
- **The workflow of the desktop pet** also runs when `tests/contract/` changes.

**Steps** 1. The test of the boundaries. 2. The fixtures, with the test of the CLI, the tests of the desktop core and the workflow. 3. The recording of the mod and its check.

**Must stay** The tests that run the real binary in `desktop/core/tests/frames.rs`. Fixtures show the format, and only these show that the programs work together.

**Not in scope** Running the tests of the mod in CI, which needs Claude Code. The type of the page in `desktop/ui/types.d.ts`.

**Done when** both tests run on every pull request, a made-up field in the stream makes them fail, and [Contributing](../CONTRIBUTING.md) says how to use them. This phase also mends two of the [known faults](architecture-review.md#confirmed-in-the-code), since they are in the checks themselves: the stale recording, and the tests that pass without running.

## Phase 2 — The base

**Scope** The modules that know nothing of Buddy, and the [edges by accident](architecture-review.md#a-flat-list-and-edges-by-accident).

**Steps**

1. `files`, `stdio`, `program`, `child`, `names` and `background` go below `base/`. `background::start` takes a path, and `has_id` goes from `pane` to `names`.
2. The text helpers go from `events` to `base/text.rs`, `now` from `store` to `base/time.rs`, and `new_id` from `store` to `base/names.rs`. `line_fields` becomes a part of `events`. `DEFAULT_NAME` goes from `hatch` to `identity`. One constant stays for the milliseconds of a day.

**Pinned by** the whole suite. No test is missing for these moves.

**Must stay** What `clean` removes, the words of `ago`, and the form of an ID.

**Not in scope** `store/local_time.rs`. It uses `clock` and `journal`, and moves with the live view in phase 7. Until then, the test has an exception for it.

**Done when** `base` uses nothing of the program, and none of `watch` → `hatch`, `git` → `store` for an ID, and `background` → `store` is left.

## Phase 3 — The terminals

**Scope** Everything that finds a pane or goes to one. Afterwards, the cycle of seven is gone.

**Steps**

1. **Pins**, see below. Nothing moves.
2. **Three modules that depend on no terminal:** `pane` (the type, the variables and the check of its shape, with the checks that are in `tab` today), `command` (`run` and its deadline) and `processes` (the table of `ps` and the walk upwards). This ends the tie of `app` and `tab`, and also the cycle of seven, because no terminal needs the module any more that calls them all.
3. **`tmux`, `jump` and `own`** get files of their own. `jump` is the dispatch that `Pane::focus` is today, and `own` finds the pane of the hook, with what `hook` does itself today. `rex` and `cmux` take fields, as `ghostty` and `console` do. `jump` and `own` call the terminals, and nothing that a terminal uses does. They come after step 4, since a part of `terminal` may not use a module that has not moved yet.
4. **All of it goes below `terminal/`.** Two traps: `src/console.rs` names one of its tests by its path in a string, and a mistake there fails only on Windows, where CI may fail without failing the run. And the integration reference links `src/tab.rs`.

**Pinned by** the unit tests in `pane`, `tab`, `app` and `raise`, `tests/hook.rs`, `tests/codex_pane.rs`, `tests/codex_proc.rs`, `tests/ghostty.rs`, `tests/watch/enter.rs`, `tests/watch/open.rs` and `tests/front_app.sh`.

**Pins to add first**

- The literal JSON in `panes.json` for all eight variants of `Pane`. Reading back what was just written does not notice a renamed field.
- Every variable that is read when a pane is recorded is in the list that the search for Codex uses.
- The arguments and the environment of the `ps` that `tab` runs.
- Raise and jump for Ghostty, Terminal and iTerm2, in the unit test of `open`.

**Must stay**

- `panes.json` byte for byte, every variable that is read, and every command with its arguments. The two calls of `ps` stay apart.
- The limits: 5 seconds for a jump and again for bringing the app to the front, 1 second for finding the app, and 0.9 and 0.1 seconds for the search for Codex.
- The order of raise and jump for each terminal, the exit codes, and the values of `terminal` in the answer of `buddy open`.
- At the end of a session, the look for Ghostty still runs, and those of Windows and macOS do not.

**Not in scope** One walk for the three ways up the process tree, or one way for the three in which Buddy tells that a process is still the same.

**Done when** the cycle of seven is gone, and the test of the boundaries lists none of these modules as still to move. `store` uses only the type `Pane`.

## Phase 4 — Who the Buddy is, and how it looks

**Scope** The groups `companion` and `appearance`, and `buddy status`.

**Steps**

1. Pin the art of the dragon, then split `species.rs` into names and art.
2. Move `buddy status` out of `hatch.rs` into `status.rs`.
3. Make the two groups. `pet.rs` is split, and `VISIBLE` and the constants of a nap move so that `pet` and `nap` no longer use each other.
4. Add the [two types](#between-identity-and-appearance) between the groups, and use them in `status`, `watch` and `frames`.

**Pinned by**

| What | Test |
| --- | --- |
| Species | `the_keys_in_the_logs_stay_as_they_are`, `every_picture_is_complete`, `every_species_looks_as_it_always_did` |
| Status | `a_hatched_buddy_is_the_same_in_another_process`, `before_level_10_the_species_stays`, `status_offers_what_there_is_to_choose_and_says_what_is_drawn` |
| Pets and naps | `tests/pets.rs`, `a_pet_plays_the_row_of_the_state_and_sends_each_picture_once`, `a_pet_naps_in_pictures_that_are_sent_once` |
| What is drawn | `the_look_of_the_device_comes_after_a_choice_for_the_view_and_before_the_only_pet`, `what_was_asked_for_comes_before_the_only_pet_and_the_species_before_none_or_several` |

**Pins to add first** The dragon, before step 1. Before step 4, one table of the look, the pets, the hatched species and a species that this version does not know, checked against `status`, `watch` and `frames` together.

**Must stay** The form of the events. The six names of the species and their order, for clap and in the logs. The help texts, which are the comments of the enum. `look.json` and `pet.json`. The text and the JSON of `status`, `look`, `species`, `hatch` and `rename`.

**Not in scope** Looks that change with the level. Reading the logs before the pet is loaded, which waits for the stage that needs it.

**Done when** `companion` uses only `base` and `events`, the cycle of `nap` and `pet` is gone, and no view works out on its own whether a pet or a species is drawn.

## Phase 5 — Sync and skills

**Scope** Moves only.

**Steps**

1. `transport`, `git`, `github` and `witness` go below `sync/`.
2. `recipe`, `recipes`, `run`, `repository` and `test_failures` go below a new `skills/`.

**Pinned by** `tests/sync/`, `tests/recipes.rs`, `tests/run.rs`, `tests/pytest.rs` and the unit tests that move along. No pin is missing.

**Must stay** Every file format and every message, the arguments of `git` and `gh`, and the rules for what may leave the device.

**Not in scope** Anything inside these files.

**Done when** the test of the boundaries lists none of these modules as still to move, and `skills` uses only `base` and `store`.

## Phase 6 — The agents

**Scope** What is particular to one agent, the hook, and `buddy connect`. [A draft for one more agent](#work-under-way-elsewhere) waited until it was done.

**Steps**

1. **Pins**, see below.
2. **`entries` goes below `agent/`**, and the rules of a layout become methods of `Layout`. The two definitions of "a file of hooks" then stand side by side.
3. **`record.rs` comes out of `hook.rs`**, with the same effects in the same order.
4. **`hook`, `connect`, `config_file`, `json` and `usage`** go below `agent/`.

**Pinned by** `tests/connect.rs`, among them `copilot_can_read_what_is_left_without_a_complaint`, `hooks_of_others_for_copilot_stay_in_either_layout`, `a_hook_of_copilot_that_someone_else_shares_is_theirs` and `a_fresh_directory_gets_the_file_with_exactly_the_documented_entries`. Also by `tests/hook.rs`, `tests/payloads.rs`, `tests/codex_pane.rs`, `tests/usage.rs`, `tests/sync/background.rs` and `npm/tests/parts.test.js`.

**Pins to add first**

- What is left to the user after `buddy connect`, for every agent, through the real binary.
- The warning about an agent that nobody has tried, through the real binary.
- Every variant of `Agent` is in the list that the tests of `connect` go through.
- `buddy connect copilot` into a file named `settings.json` writes no `version`. `copilot_can_read_what_is_left_without_a_complaint` held this already.
- The waits of a hook add up to less than the timeout of its entry, for each entry that has one.
- The request for a sync comes before the waits for the name and the pane.

**Must stay**

- A hook ends with exit code 0 and writes nothing to stdout, whatever happens.
- The order: a waiting plan, the event, the request for a sync, the name, the pane.
- The nine fields of an event, and `Adapter::name`, which is in the logs.
- The entries exactly as documented. In settings files, the hooks of others, the order of the keys, links and the backup, and that nothing is written if the file changed during the question.
- The adapters directly in `src/agent/`, with their fields written out. The npm test reads them there, down to `not_on_windows: None`.

**Not in scope** Sharing what Copilot's events mean with `like_claude`, because [decision 022](decisions/022-one-file-per-agent.md) wants a type for each format. A helper for sentences that several adapters repeat, unless the npm test can still read the fields.

**Done when** `connect` names no layout, `hook.rs` holds no rule about what is recorded, and the test of the boundaries lists none of these modules as still to move.

## Phase 7 — The views

**Scope** `watch`, `frames`, `open`, `line`, `desktop`, and all that draws the beach.

**Steps**

1. **Pins**, see below.
2. **Split the two files**, moves only: `watch` into `guard`, `gallery` and `places`, `frames` into `message` and `figure`.
3. **`state_for`**, the one rule for the caller's finished bottle, for `open` and `frames`.
4. **`view/session.rs`**, [as above](#what-the-two-running-views-share). `frames` uses it first, then `watch`.
5. **The rest goes below `view/`**, with `clock` and `local_time`.

**Pinned by**

| What | Test |
| --- | --- |
| The bytes of each type of line | The [fixtures](#the-contract-fixtures) of phase 1 |
| The order of the stream | `the_hatched_buddy_gives_its_name_and_the_species_unless_one_was_asked_for`, `a_reader_that_skips_what_it_does_not_know_misses_nothing_else` |
| The caller's bottle | `a_session_does_not_see_its_own_finished_bottle`, `a_session_without_a_device_id_hides_nothing_and_creates_no_file`, `open_leaves_out_the_finished_bottle_of_the_session_it_was_called_from` |
| A new look | `a_running_stream_follows_the_look_unless_it_was_asked_for_something`, `an_open_view_follows_the_look_of_the_device` |
| How `watch` ends | `signals_restore_the_terminal`, `a_closed_terminal_ends_the_view` |
| Journal, gaps, sync | `the_castle_is_gone_at_midnight_without_any_news`, `tests/gaps.rs`, `views_receive_by_themselves_and_an_opened_bottle_disappears_elsewhere` |

**Pins to add first**

- An open `watch` receives a sync without a key press. The test for that covered only `frames`.
- `watch` looks at the logs at once, and then only after a pause.
- A running stream keeps what it knew when a gap comes, and says that something is missing.

**Must stay**

- The stream: its version, the names of the fields, and which are left out. The order is notice, picture or frame, `buddy`, `level`, `desktop`, `still`, `sessions`, `state`. Only changes are sent, and each picture once for each pet.
- How both end, the exit codes with a gap, and every text of `watch`.
- `frames`, `line`, `level` and `status` write nothing. Only the running views start a sync that receives.
- The first look comes at once, and then one about every 250 ms. Whether a sync is due is checked at most every 500 ms.

**Not in scope** One loop for both views. The commands that read the logs once. The [three faults](architecture-review.md#faults-seen-on-the-way) of the running views: the animation of `watch`, the level after a gap, and the end by the guard.

**Done when** the order of look, sync, poll and fold stands in one place, `store` uses nothing of `companion` or `view`, and nothing but the files beside the groups uses `view`.

## Phase 8 — The desktop pet

**Scope** `desktop/core` and `desktop/src-tauri`. It needs only phase 1 and can run beside phases 2 to 7.

**Steps**

1. **Core:** `size.rs`, and the split of `stream.rs`.
2. **Core:** the rules that need no window come out of the app, each with unit tests. These are what the page shows (`view.rs`), where the window goes and whether it is wanted (`aim.rs`), the arguments of a start (`start.rs`), the file of the spot, the double click, how often the status is asked, and the texts of the hints. The spot and the settings then share one way to replace a file.
3. **App:** `state.rs`, which uses no other module, and `status.rs` out of `supervisor.rs`. The page and the menu at the icon asked for the status themselves, when the cursor came onto the pet or onto the icon. Now the coordination does, at the same moments, so that no view calls a feature.
4. **App:** the menu at the icon only shows, and `actions.rs` carries out what is chosen, together with what `choice.rs` does.
5. **App:** `platform/` gets its callbacks as a struct of plain functions. `app` builds it.
6. **App:** `present.rs`. It comes last, because it touches every feature. It has one function for each order in which something is shown, so two orders that differ stay two. The coordination may still call a view itself, as for a drag, the icon, or the menu before a feature runs. Only the features are bound to `present`.

**Pinned by** the unit tests of the core, `desktop/src-tauri/tests/windows.rs`, and `sway.sh`, `grow.sh`, `key.sh` and `update.sh` in `desktop/tests/`. Steps 3 to 6 need the workflow of the desktop pet green on all three systems.

**Pins to add first** With step 2: which text comes first, whether the window is wanted, how a hidden pet tells something, that an older answer of the status never replaces a newer one, and the arguments of a start. With step 4: which action belongs to each fixed item of the menu.

**What the checks cannot see** A drag, clicks that go through and the jump are tried on a real desktop only on Windows. Of the menu, a Mac tries only the update. So the pull requests of steps 3 to 6 say what a person tried on a Mac and in Hyprland, or that nobody did.

**Must stay**

- `settings.json` and `position.json`, and that a broken settings file is never overwritten.
- `BUDDY_DESKTOP_HOME`, `BUDDY_DESKTOP_RELEASES` and `BUDDY_DESKTOP_PLAIN`, and the arguments `--at-login`, `--next`, `--updated` and `--not-updated`.
- The IDs, texts and order of the menu, and that no item changes while the menu is open at the pointer.
- The six commands and four events of the page.
- The update, with [all that must not change about it](decisions/034-updates-on-a-click.md#consequences).
- The rule about the lock.

**Not in scope** What the page decides for itself in `desktop/ui/`. The [threshold of alpha and the double click](architecture-review.md#confirmed-in-the-code), which change what a user notices.

**Done when** neither the core nor the app has a cycle, `platform/` uses no feature, no feature calls the page, the window or the menu except through `present`, and the rules of step 2 have unit tests.

## Phase 9 — The end

**Scope** What was only right for the way there goes away.

- The test of the boundaries has no list of modules still to move, and no exceptions.
- [Architecture](architecture.md) describes the groups first, and then the modules in each. The layer stays a column.
- [Decision 036](decisions/036-modules-by-what-they-are-for.md) is marked as done, and this page says so for every phase.

**Done when** a new contributor finds the right folder for a change from the table of groups alone, and the test refuses a wrong one.

## Work under way elsewhere

- **An adapter for one more agent is in an open draft.** It changes how settings are written, in files that phase 6 moved, so the owner decided on 2026-12-30 that it waits for the milestone. It can go on now: it is rebased onto the groups, and what it adds for other formats of settings goes below `agent/`.
- **New stages of the [roadmap](roadmap.md) no longer wait.** They build on the groups.
- **The [faults that are still open](#faults-that-are-still-open)** can be mended at any time.
