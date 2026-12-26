# Buddy

[![crates.io](https://img.shields.io/crates/v/buddy-cli.svg)](https://crates.io/crates/buddy-cli)
[![CI](https://github.com/JinyangWang27/buddy/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JinyangWang27/buddy/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Buddy is a triage tool for people who run several coding agents at once, and it happens to be a pet. It lives inside Claude Code, or in a pane of its own, and shows you which Claude Code or Codex session is waiting for you.

![A green pixel-art sprout with closed eyes on a beach. Two sailing boats are out at sea and two bottles lie at the water's edge. Shells, a starfish and a small sandcastle are in the sand.](https://raw.githubusercontent.com/JinyangWang27/buddy/main/docs/images/beach.png)

*Two sessions work (the boats) and two have finished (the bottles). The sandcastle is today's work, the shells are the days before, and the starfish was a big day.*

**Early stage.** 0.1.0 is the first version. The [changelog](CHANGELOG.md) says what is in it, and [Tried live](docs/tried-live.md) what was never tried in real programs.

- **It waves** when a session needs you, and a message in a bottle says which one. Finished sessions send a bottle too, and each one that works is a boat at sea.
- **It takes you there.** Opening a bottle goes to the pane of its session in the terminal programs [Rex](https://www.superlogical.com/rex), [cmux](https://cmux.com) and [tmux](https://github.com/tmux/tmux/wiki). Some need a setting for it, see [where it works](#where-it-works).
- **It is yours.** Hatch a Buddy with a name. It earns [XP](docs/progression.md) when your agents finish work and when you answer them, and your beach shows the [time of day and your last days](docs/architecture.md#time-of-day).
- **It is the same on all your devices** if you [sync](#sync-between-devices) them.
- **It is private.** It never stores prompts, messages or tool input, has no server, and keeps the full path of a project only for [recipes you learn](docs/agent-integration.md#a-command-for-your-agent), on this device. Nothing leaves your device unless you set up sync. Here is [all it stores](docs/agent-integration.md#what-is-stored).

## Install

You need macOS or Linux ([Windows is not supported yet](#platforms)), a truecolor terminal, and Claude Code or Codex.

**1. Install the program**, in one of these ways. The command is `buddy`, whichever you take.

**With Rust** 1.97 or later. The package is called `buddy-cli`.

```sh
cargo install buddy-cli
```

For the newest commit in place of the release, use `cargo install --git https://github.com/JinyangWang27/buddy`, or `cargo install --path .` from a checkout.

**Without Rust**, from version 0.2.0 on: download the program, check that it arrived whole, and move it to `/usr/local/bin`. That needs an administrator's password. In the fish shell, start `sh` first. On macOS, with Apple silicon or Intel:

<!-- x-release-please-start-version -->

```sh
version=0.2.0
target=$(uname -m | sed s/arm64/aarch64/)-apple-darwin
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz.sha256"
shasum -a 256 -c "buddy-$version-$target.tar.gz.sha256" &&
    tar -xzf "buddy-$version-$target.tar.gz" &&
    sudo mkdir -p /usr/local/bin &&
    sudo install "buddy-$version-$target/buddy" /usr/local/bin/
```

On Linux, with x86-64 or 64-bit ARM:

```sh
version=0.2.0
target=$(uname -m)-unknown-linux-musl
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz.sha256"
sha256sum -c "buddy-$version-$target.tar.gz.sha256" &&
    tar -xzf "buddy-$version-$target.tar.gz" &&
    sudo mkdir -p /usr/local/bin &&
    sudo install "buddy-$version-$target/buddy" /usr/local/bin/
```

<!-- x-release-please-end -->

The program is not notarized by Apple. That does not matter for a file that `curl` downloaded. A browser marks what it downloads as quarantined, and macOS may then refuse to start the program. `xattr -d com.apple.quarantine` and the path of the program takes the mark off. This was not tried yet.

**With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall)**, if you have it: `cargo binstall buddy-cli` downloads the same archive. Also from 0.2.0 on, and not tried yet.

*Check:* `buddy --version` prints `buddy` and the version. If the command is not found, add `~/.cargo/bin`, or `/usr/local/bin`, to your `PATH`. If cargo says that `buddy` already exists, see [an old install](docs/recovery.md#an-install-from-before-010).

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

*Check:* send your agent a prompt. A boat appears while it works, and a bottle when it has finished. Press Enter to open the bottle, and `q` to leave. When Claude Code asks for permission, the Buddy waves only after about six seconds without typing.

**5. Hatch it.** Until then, a sprout without a name stands in.

```sh
buddy hatch Pip --species ember
```

Without a name, it is called Levey. A Buddy hatches once. You can change its name later with `buddy rename`, but not its species. If you use several devices, [update Buddy on all of them](docs/sync.md#a-species-that-another-device-does-not-know) before you hatch a dragon.

*Check:* `buddy status` prints its name and level.

**6. Bring it into Claude Code**, if you use that, with Buddy's mod. A mod is a plugin that draws inside Claude Code. At the prompt of a session in the terminal:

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
| cmux | The jump and the strip | `buddy strip on` for the strip. The jump from outside cmux needs [its Automation mode](docs/agent-integration.md#cmux-from-outside). |
| tmux | The jump, not yet tried live. No strip. | Nothing. `tmux` has to be on the `PATH`. |
| Any other terminal | `buddy watch`, and bottles as text without a jump | Nothing |

For a Codex session, the pane is usually that of [the one Codex in its folder](docs/agent-integration.md#the-pane-of-a-codex-session). With two in one folder, only the text appears.

## Platforms

| System | State |
| --- | --- |
| macOS | In daily use, and tested in CI |
| Linux | Tested in CI on Ubuntu, with stand-ins for Rex, tmux and cmux. No person has installed or used it there yet. |
| Windows | Not supported yet. It compiles with Rust 1.101 or later, and CI tests the hook, the event log, the level, sync and the entries for Claude Code, which need Git Bash. Read about [what is missing](docs/architecture.md#windows). |

## Use it

| Command | What it does |
| --- | --- |
| `buddy watch` | The live beach. Enter opens the most urgent bottle: the session that has waited longest for you, else the one that finished last. |
| `buddy status`, `buddy level` | Who your Buddy is and [how it earns XP](docs/progression.md) |
| `buddy line` | How many sessions wait, have finished and work, in one line for [a status line or a shell prompt](docs/agent-integration.md#one-line-for-a-status-line) |
| `cargo test --no-fail-fast 2>&1 \| buddy run test-failures`, `pytest 2>&1 \| buddy run test-failures` | Only [the tests that failed](docs/agent-integration.md#only-the-tests-that-failed), each with its place and message |
| `buddy skills`, `buddy learn NAME`, `buddy run NAME`, `buddy forget NAME` | [One short command for your agent](docs/agent-integration.md#a-command-for-your-agent): a test command that a repository brings and you have approved, with the same short answer |
| `buddy rename NAME` | Another name, on all your devices |
| `buddy device-name [NAME]` | Shows or sets what this device is called in a bottle. Buddy never records the host name. |
| `buddy sync`, `buddy strip` | See [sync](#sync-between-devices) and [the strip](#a-strip-beside-your-sessions) |

### Inside Claude Code

`/pet-open` or the button beside the pet opens the most urgent bottle and goes to its session. `/pet` opens the pet in a side pane, `/pet-band` hides or shows the one above the prompt, and `/pet-picture` hides or shows only its picture. Read more about [what the mod shows and reads](docs/agent-integration.md#inside-claude-code).

### Species and sizes

There are five species for the five elements: `glint` (metal), `sprout` (wood), `ripple` (water), `ember` (fire) and `pebble` (earth). Beyond them there is `dragon`, a little Chinese dragon without an element. Preview one with `buddy watch --species ember`, or choose one for Claude Code in `/config`. Small panes show a quiet strip, those of at least 80×24 the full beach. In a pipe, `buddy watch` prints one line per unopened bottle.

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

You need git 2.31 or later, and a login for the repository that works without a question, such as an ssh key in an agent or a credential helper. Create an empty **private** git repository, then run this on each device:

```sh
buddy sync git git@github.com:you/buddy-events.git
```

After that, it runs by itself. Each event is sent when it is recorded, and an open `buddy watch` or the pet in Claude Code fetches what the other devices recorded every 30 seconds. `buddy sync status` tells when it last worked and why it failed. `buddy sync` syncs at once, and `buddy sync off` forgets the repository. If the repository holds another version of this device's log, Buddy sends nothing over it. Then `buddy sync restore` takes that version and `buddy sync keep` replaces it, and both [ask before they overwrite anything that differs](docs/sync.md#before-something-is-replaced).

Keep the repository private. A copy of the event log goes there: what each session did and when, its ID, its agent and the name of its folder, the name and ID of the device, and the name and species of your Buddy. Read more about [what syncs and how](docs/sync.md).

## What comes next

Planned are more skills that your Buddy learns one by one, and mastery of them. None of this exists yet, see the [roadmap](docs/roadmap.md).

## Documentation

- [Recovery](docs/recovery.md): when something is wrong, updates and removal
- [Changelog](CHANGELOG.md)
- [Roadmap and acceptance criteria](docs/roadmap.md)
- [Architecture](docs/architecture.md) and [domain model](docs/domain-model.md)
- [Buddy with your coding agents](docs/agent-integration.md): connect, jump, strip, the pet inside Claude Code
- [Integration reference](docs/integration-reference.md): events, files, commands and formats
- [Tried live](docs/tried-live.md): what was seen working in real programs
- [Sync](docs/sync.md)
- [Progression](docs/progression.md), and [skill execution](docs/skills.md), which is planned
- [Contributing](CONTRIBUTING.md) and [agent instructions](AGENTS.md)

Released under the [MIT license](LICENSE).
