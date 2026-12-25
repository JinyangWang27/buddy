# Buddy

Buddy is a triage tool for people who run several coding agents at once, and it happens to be a pet. It lives inside Claude Code, or in a pane of its own, and shows you which Claude Code or Codex session is waiting for you.

**Early stage.** 0.1.0 is the first version. What is in it and what was never tried is in the [changelog](CHANGELOG.md).

- **It waves** when a session needs you, and a message in a bottle says which one. Finished sessions send a bottle too, and each one that works is a boat at sea.
- **It takes you there.** Opening a bottle goes to the pane of its session in Rex, tmux and cmux.
- **It is yours.** Hatch a Buddy with a name. It earns [XP](docs/progression.md) when your agents finish work and when you answer them, and your beach shows the [time of day and your last days](docs/architecture.md#time-of-day).
- **It is the same on all your devices** if you [sync](#sync-between-devices) them.
- **It is private.** It stores no prompts, messages, tool input or full paths, and has no server.

## Install

You need macOS or Linux ([Windows is not supported yet](#platforms)), Rust 1.97 or later, a truecolor terminal, and Claude Code or Codex.

**1. Install the program.**

```sh
cargo install --git https://github.com/JinyangWang27/buddy
```

From a checkout, `cargo install --path .` does the same. The package is called `buddy-cli`, the command is `buddy`.

*Check:* `buddy --version` prints `buddy 0.1.0`. If the command is not found, add `~/.cargo/bin` to your `PATH`. If cargo says that `buddy` already exists, see [an old install](docs/recovery.md#an-old-install).

**2. Connect your agents**, one or both.

```sh
buddy connect claude
buddy connect codex
```

Each shows the hook entries it would add and asks before it writes them. Your other settings stay, and the previous file is kept as a backup. Read more about [what it changes](docs/agent-integration.md#set-it-up).

*Check:* run it again. It says "Buddy is already connected".

**3. Restart the agent.** Sessions that are already open may not use the hooks. For Codex, also trust them: at its next start it asks "Hooks need review", or open `/hooks`. Codex skips them until you do, and [Buddy cannot do it for you](docs/agent-integration.md#add-the-codex-hooks).

**4. Watch your Buddy** in a second terminal or pane.

```sh
buddy watch
```

*Check:* send your agent a prompt. A boat appears while it works, and a bottle when it has finished. Press Enter to open the bottle, and `q` to leave.

**5. Hatch it.** Until then, a sprout called Levey stands in.

```sh
buddy hatch Pip --species ember
```

A Buddy hatches once. You can change its name later with `buddy rename`, but not its species.

*Check:* `buddy status` prints its name and level.

**6. Bring it into Claude Code**, if you use that. At the prompt of a session in the terminal:

```text
/plugin install buddy --marketplace JinyangWang27/buddy
```

*Check:* the pet stands above the prompt. If there is only a line of text, [it says why](docs/recovery.md#the-pet-inside-claude-code-is-only-a-line-of-text).

**Nothing happens?** [Recovery](docs/recovery.md) goes through it, also [how to update](docs/recovery.md#update) and [how to remove everything](docs/recovery.md#remove-everything).

## Where it works

| With | You get | Connect it with |
| --- | --- | --- |
| Claude Code | Bottles, boats and waving for its sessions | [`buddy connect claude`](docs/agent-integration.md#set-it-up) |
| Claude Code, the mod | The pet above the prompt or in a side pane, and `/pet-open` | [Step 6](#install), then [its commands](#inside-claude-code) |
| Codex | The same bottles, boats and waving. Codex cannot draw a pet itself. | [`buddy connect codex`](docs/agent-integration.md#add-the-codex-hooks), then trust the hooks |
| Rex | The jump to a session's pane, and [the strip](#a-strip-beside-your-sessions) | Nothing for the pane. [Remote Control](docs/agent-integration.md#jump-to-the-pane) in Rex to bring its tab to the front. `buddy strip on` for the strip. |
| cmux | The jump and the strip | `buddy strip on` for the strip. The jump from outside cmux needs [its Automation mode](docs/agent-integration.md#jump-to-the-pane). |
| tmux | The jump. No strip. | Nothing. `tmux` has to be on the `PATH`. |
| Any other terminal | `buddy watch`, and bottles as text without a jump | Nothing |

For a Codex session, the pane is usually that of [the one Codex in its folder](docs/agent-integration.md#the-pane-of-a-codex-session). With two in one folder, only the text appears.

## Platforms

| System | State |
| --- | --- |
| macOS | In daily use, and tested in CI |
| Linux | Tested in CI on Ubuntu, with stand-ins for Rex, tmux and cmux. Not yet tried in a live terminal, Rex or cmux. |
| Windows | Not supported yet. It compiles with Rust 1.101 or later, and CI tests the hook, the event log, the level, sync and the entries for Claude Code, which need Git Bash. Read about [what is missing](docs/architecture.md#windows). |

## Use it

| Command | What it does |
| --- | --- |
| `buddy watch` | The live beach. Enter opens the most urgent bottle: the session that has waited longest for you, else the one that finished last. |
| `buddy status`, `buddy level` | Who your Buddy is and [how it earns XP](docs/progression.md) |
| `buddy rename NAME` | Another name, on all your devices |
| `buddy device-name [NAME]` | Shows or sets what this device is called in a bottle. Buddy never records the host name. |
| `buddy sync`, `buddy strip` | See [sync](#sync-between-devices) and [the strip](#a-strip-beside-your-sessions) |

### Inside Claude Code

`/pet-open` or the button beside the pet opens the most urgent bottle and goes to its session. `/pet` opens the pet in a side pane, `/pet-band` hides or shows the one above the prompt, and `/pet-picture` hides or shows only its picture. Read more about [what the mod shows and reads](docs/agent-integration.md#inside-claude-code).

### Species and sizes

There are five species: `glint` (metal), `sprout` (wood), `ripple` (water), `ember` (fire) and `pebble` (earth). Preview one with `buddy watch --species ember`, or choose one for Claude Code in `/config`. Small panes show a quiet strip, those of at least 80×24 the full beach. In a pipe, `buddy watch` prints one line per unopened bottle.

### A strip beside your sessions

In Rex and cmux, the pet can open by itself in a small pane below a session, also beside Codex:

```sh
buddy strip on
```

Each window of Rex and each workspace of cmux gets at most one. It never takes the focus and closes after the last session there. If you close it yourself, that window stays without one until you run `buddy strip on` again. Read more about [when it opens and its limits](docs/agent-integration.md#the-strip).

### Your own pet

Buddy can show a pet you already have, such as one made in ChatGPT or Codex. Put it into a folder of its own in Buddy's data directory, on macOS `~/Library/Application Support/buddy/pets/my-pet/`, with two files:

- The sprite sheet, for example `spritesheet.png`. For a ChatGPT pet, download it from the Pets screen in ChatGPT.
- `pet.json`, which names the sheet: `{ "spritesheetPath": "spritesheet.png" }`. One that came with the pet works as it is.

If it is the only one there, `buddy watch`, the strip and the mod show it the next time they start, unless you chose a species. With several, choose one with `buddy watch --pet my-pet`, and in `/config` with "Your own pet". The strip then shows the species. `buddy status` says which pet is drawn, or why yours is not. Read more about [the layout and what each state shows](docs/agent-integration.md#your-own-pet).

### Sync between devices

Create an empty **private** git repository, then run this on each device:

```sh
buddy sync git git@github.com:you/buddy-events.git
```

After that, it runs by itself. Each event is sent when it is recorded, and an open `buddy watch` or the pet in Claude Code fetches what the other devices recorded every 30 seconds. `buddy sync status` tells when it last worked and why it failed. `buddy sync` syncs at once, and `buddy sync off` forgets the repository.

Keep the repository private. The folder name of each session travels with the log, and so does the name of the device. Read more about [what syncs and how](docs/sync.md).

## What comes next

Skills, mastery of them and MCP follow later. None of this exists yet, see the [roadmap](docs/roadmap.md).

## Documentation

- [Recovery](docs/recovery.md): when something is wrong, updates and removal
- [Changelog](CHANGELOG.md)
- [Roadmap and acceptance criteria](docs/roadmap.md)
- [Architecture](docs/architecture.md) and [domain model](docs/domain-model.md)
- [Claude Code and Codex hooks, mod and planned integrations](docs/agent-integration.md)
- [Sync](docs/sync.md)
- [Progression](docs/progression.md), and [skill execution](docs/skills.md), which is planned
- [Contributing](CONTRIBUTING.md) and [agent instructions](AGENTS.md)

Released under the [MIT license](LICENSE).
