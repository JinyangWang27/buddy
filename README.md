# Buddy

[![crates.io](https://img.shields.io/crates/v/buddy-cli.svg)](https://crates.io/crates/buddy-cli)
[![CI](https://github.com/JinyangWang27/buddy/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JinyangWang27/buddy/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Buddy shows you which of your Claude Code, Codex and Copilot CLI sessions is waiting for you, and takes you there.** It happens to be a pet, and lives in a pane of your terminal on macOS or Linux.

![A jade-green pixel-art dragon with golden antlers sits on a beach. A bottle with a red letter drifts ashore and the dragon waves. The bottle is opened, and a line says that the session "harbor" is waiting. A second bottle comes from a session that has finished. Then the sun sets, night falls and a new day begins.](https://raw.githubusercontent.com/JinyangWang27/buddy/main/docs/images/demo.gif)

*A session needs you: the dragon waves and a bottle lands. Enter opens it and, [in some terminals](#where-it-works), goes to that session. The boats are sessions that work. Drawn by the real program from made-up events.*

It also sits above the prompt of Claude Code:

![The dragon waves above the prompt of Claude Code. Beside it stand two lines, "claude · harbor · studio — waiting for you · just now" and "claude · kite · studio — finished · just now", and below them a button "Open".](https://raw.githubusercontent.com/JinyangWang27/buddy/main/docs/images/claude-code-band.gif)

*Captured in Claude Code, also with made-up sessions.*

- **One look instead of a tour of all panes.** Every session that needs you or has finished sends a bottle, the most urgent one first. It works for sessions in any terminal, and for those on [your other devices](#on-several-devices) too.
- **Enter goes to the session** if it runs on this device in [Rex](https://www.superlogical.com/rex), [cmux](https://cmux.com) or [tmux](https://github.com/tmux/tmux/wiki). Rex and cmux [may need a setting first](#where-it-works). The jump was seen working live in cmux and Rex. In tmux it was seen only on Linux. In any other terminal, the bottle tells you which session it is.
- **It is private.** Buddy has no server and never stores prompts, messages or tool input. It keeps what your sessions did and when, with the names of their folders, [on your device](docs/agent-integration.md#what-is-stored). Nothing leaves it unless you set up sync.
- **The pet can be your own.** The dragon is one of six that are built in. You can also use [a pet of yours](#your-own-pet), for example one that you made in ChatGPT or Codex.

**It is young.** The [changelog](CHANGELOG.md) says what each version brought, and [Tried live](docs/tried-live.md) what was seen working in real programs and what was not.

## Install

You need macOS or Linux ([not Windows yet](#platforms)), Claude Code, Codex or GitHub Copilot CLI, and a terminal with 24-bit color, also called truecolor. To see whether yours has it, run this:

```sh
awk 'BEGIN { for (i = 0; i < 64; i++) printf "\033[48;2;%d;%d;%dm ", 244 - 3 * i, 78 + 2 * i, 50 + 2 * i; print "\033[0m" }'
```

It should print a bar that goes smoothly from orange to green. If you see steps, stripes or no color, use another terminal, because Buddy has no other colors. Inside tmux, try it there too: tmux may have to be told that the terminal can do it.

**This page describes version 0.2.0 and later.** The one before it, 0.1.0, has no dragon and lacks some of the commands below.

### 1. Install the program

Choose one way. The command is `buddy` in each case.

**With npx**, if you have [Node.js](https://nodejs.org) 20 or later. This is the only way that brings the [pet on the desktop](desktop/README.md) too:

```sh
npx buddy-pet@latest
```

It works from version 0.3.0 on, on macOS, on Linux with Hyprland, and on trial on Windows. It needs no administrator, and afterwards nothing of Buddy needs Node.js. If you have a `buddy` from another way already, that one stays, and only the pet comes. It then does [step 3](#3-connect-your-agents) for each agent it finds, and says what is left. Read more about [what it does](npm/README.md).

**With [Homebrew](https://brew.sh)**, on macOS or Linux, and without Rust:

```sh
brew install JinyangWang27/buddy/buddy
```

This was tried by hand on a Mac with Apple silicon, and CI does it on macOS and Linux with archives that it builds itself. On Linux, run `buddy connect` again after each `brew upgrade buddy`, because the hooks name the folder of one version.

**With Rust** 1.97 or later. The [rustup](https://rustup.rs) installer brings it, and `rustup update` renews an older one. Rust also needs a C linker: on macOS `xcode-select --install`, on Debian and Ubuntu `sudo apt install build-essential`.

```sh
cargo install buddy-cli
```

**By hand**, without Homebrew or Rust. These commands need `curl` and an administrator's password. They download the program into the current folder, check that it arrived whole, and copy it to `/usr/local/bin`. In the fish shell, start `sh` first.

On macOS, with Apple silicon or Intel:

<!-- x-release-please-start-version -->

```sh
version=0.3.0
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
version=0.3.0
target=$(uname -m)-unknown-linux-musl
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz.sha256"
sha256sum -c "buddy-$version-$target.tar.gz.sha256" &&
    tar -xzf "buddy-$version-$target.tar.gz" &&
    sudo mkdir -p /usr/local/bin &&
    sudo install "buddy-$version-$target/buddy" /usr/local/bin/
```

<!-- x-release-please-end -->

Afterwards you can delete what was downloaded. If you download with a browser instead, macOS may refuse to start the program, because it is not notarized by Apple. `xattr -d com.apple.quarantine` and the path of the program should help, but nobody has tried it yet.

**With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall)**, if you have it: `cargo binstall buddy-cli` gets the same archive. Nobody has tried that yet either.

*Check:* `buddy --version` prints `buddy` and the version. If the command is not found, add `~/.local/bin` (with npx), `~/.cargo/bin` (with Rust) or `/usr/local/bin` (by hand) to your `PATH`. For Homebrew, `brew doctor` says what is missing. If cargo says that `buddy` already exists, see [an old install](docs/recovery.md#an-install-from-before-010).

### 2. Hatch your Buddy

**You can do this only once.** The name can be changed later with `buddy rename`, but the species only a single time, from level 10 on, with `buddy species`. A species is only a look, and [`buddy look`](#your-own-pet) can show another one on a device at any time. Choose one of these six:

![Six pixel-art pets in a row: a jade dragon with antlers, a grey bell with a golden ring, a green seedling with a leaf, a blue droplet with a curl, an orange coal with a flame, and a brown stone with smaller stones on its head.](https://raw.githubusercontent.com/JinyangWang27/buddy/main/docs/images/species.png)

`dragon`, `glint` (metal), `sprout` (wood), `ripple` (water), `ember` (fire) and `pebble` (earth). `buddy watch --species glint` shows one before you decide. If you add [a pet of your own](#your-own-pet), Buddy draws that instead, and your species wherever that pet cannot be read.

Take any name you like in place of Long. Without a name and a species, `buddy hatch` gives you Levey the sprout.

If your Buddy lives on another device already, do not hatch one here. [Set up sync](#on-several-devices), and that one comes here too. If you use several devices, [update Buddy on all of them](docs/sync.md#a-species-that-another-device-does-not-know) before you hatch a dragon.

```sh
buddy hatch Long --species dragon
```

`buddy watch` now shows your Buddy on its beach, and `q` leaves it.

*Check:* `buddy status` prints its name, its species and its level.

### 3. Connect your agents

Connect only those that you use. For Claude Code:

```sh
buddy connect claude
```

For Codex:

```sh
buddy connect codex
```

For GitHub Copilot CLI:

```sh
buddy connect copilot
```

Each shows the hooks it would add to the settings of that agent, and asks `[y/N]` before it writes. Answer `y`: Enter alone changes nothing. A hook is a command that the agent runs when something happens. Your other settings stay, and the file as it was is kept as a backup. Read more about [what it changes](docs/agent-integration.md#set-it-up).

**Then restart the agent**, because sessions that are open may not use the hooks yet. Codex also wants you to trust them: at its next start it asks "Hooks need review". If you missed that, type `/hooks` at the prompt inside Codex. Until you agree, Codex skips them, and [Buddy cannot do it for you](docs/agent-integration.md#add-the-codex-hooks).

*Check:* run the same command again. It says "Buddy is already connected".

### 4. Watch it

Run your agent in one terminal window, tab or pane, and this in a second one beside it:

```sh
buddy watch
```

*Check:* send your agent a prompt. A boat appears while it works, and a bottle when it has finished. Press Enter to open the bottle, and `q` to leave. If Claude Code asks for permission, the Buddy waves about six seconds later, because Claude Code waits that long before it tells anybody.

### 5. Bring it into Claude Code

If you use Claude Code, Buddy's mod puts the pet above the prompt. A mod is a plugin that draws inside Claude Code. It was tried with the versions 2.1.357 and 2.1.358. Type this at the prompt of a Claude Code session in a terminal, not in your shell:

```text
/plugin install buddy --marketplace JinyangWang27/buddy
```

The mod looks for the program on the `PATH` and at `~/.cargo/bin/buddy`. If yours is elsewhere, set its path in `/config`. With npx that is `~/.local/bin/buddy`, unless that folder is on your `PATH`.

*Check:* the pet sits above the prompt. If there is only a line of text, [it says why](docs/recovery.md#the-pet-inside-claude-code-is-only-a-line-of-text).

### 6. Put it on the desktop

The same pet can float above all your windows, beside whatever you look at. It waves when a session waits, and a click goes there. It runs on macOS, in Hyprland on Linux, and on trial on Windows, and each release from 0.3.0 on has it ready. If you installed with npx, you have it. Otherwise, `npx buddy-pet@latest` brings it beside your `buddy`, or a few [commands without Node.js](desktop/README.md#install).

### Later

- [Nothing happens?](docs/recovery.md#no-bottles-appear) goes through what can be wrong.
- [Update](docs/recovery.md#update) the program and the mod.
- [Remove everything](docs/recovery.md#remove-everything), beginning with the hooks in the settings of your agents.

## Where it works

| With | You get | What it needs |
| --- | --- | --- |
| Claude Code | Bottles, boats and waving for its sessions | [`buddy connect claude`](docs/agent-integration.md#set-it-up) |
| Claude Code, with the mod | The pet above the prompt or in a side pane | [Step 5](#5-bring-it-into-claude-code) |
| Codex | The same bottles, boats and waving. Codex cannot draw a pet itself. | [`buddy connect codex`](docs/agent-integration.md#add-the-codex-hooks), and trust in its hooks |
| GitHub Copilot CLI | The same bottles, boats and waving. It cannot draw a pet itself. | [`buddy connect copilot`](docs/agent-integration.md#connect-copilot-cli) |
| Rex | The jump to a session, and [the strip](#a-strip-beside-your-sessions), which is deprecated | [Remote Control](docs/agent-integration.md#jump-to-the-pane) in Rex, which is off at first, to bring the tab to the front. |
| cmux | The jump, and the strip, which is deprecated | Nothing inside cmux. To jump from outside, [its Automation mode](docs/agent-integration.md#cmux-from-outside), which lets every program of your macOS user control cmux. |
| tmux | The jump, tried live only on Linux. No strip. | `tmux` on the `PATH`, or where Homebrew or MacPorts put it |
| Ghostty on Linux | The jump, to the window, tab and split. No strip. | [Ghostty 1.4 and Hyprland](docs/agent-integration.md#ghostty-on-hyprland) |
| Windows Terminal | The jump, to the window and tab, on trial. No strip. | [Windows, which is not supported yet](docs/agent-integration.md#windows-terminal) |
| Any other terminal | `buddy watch`, and bottles as text without a jump | Nothing |

For a Codex session, Buddy usually takes the pane of [the one Codex in its folder](docs/agent-integration.md#the-pane-of-a-codex-session). With two in one folder, only the text appears. That is not done for Ghostty, where only a Codex that [runs without its shared server](docs/agent-integration.md#the-pane-of-a-codex-session) has a pane.

### Platforms

| System | State |
| --- | --- |
| macOS | In daily use, and tested in CI |
| Linux | Tested in CI on Ubuntu, with stand-ins for Rex, tmux and cmux. No person has used it there yet. |
| Windows | Not supported yet. Read about [what is missing](docs/architecture.md#windows). |

## What else it does

### Commands

| Command | What it does |
| --- | --- |
| `buddy watch` | The live beach. Enter opens the most urgent bottle: the session that has waited longest for you, else the one that finished last. In a pipe, it prints one line per unopened bottle. |
| `buddy status`, `buddy level` | Who your Buddy is, and how it earns XP |
| `buddy rename NAME` | Another name, on all your devices |
| `buddy species SPECIES` | Another species, on all your devices. This works only once, from level 10 on, and asks first. Without `SPECIES`, it says whether your Buddy can still change. |
| `buddy look` | Shows or sets [what your Buddy looks like](#your-own-pet) on this device, in every view at once. It stays the same Buddy. |
| `buddy pet add FILE` | Adds [a pet of your own](#your-own-pet) from its sprite sheet, and shows it on this device |
| `buddy device-name [NAME]` | Shows or sets what this device is called in a bottle. Buddy never records the host name. |
| `buddy sync`, `buddy strip` | [Sync](#on-several-devices) and [the strip](#a-strip-beside-your-sessions), which is deprecated. `buddy sync status` says when it last worked. |
| `buddy line` | How many sessions wait, have finished and work, in one line for [a status line or a shell prompt](docs/agent-integration.md#one-line-for-a-status-line) |
| `buddy usage` | How much of its 5-hour and weekly limit Claude Code has used, once its [status line](docs/agent-integration.md#the-limits-of-claude-code) passes that on |
| `cargo test --no-fail-fast 2>&1 \| buddy run test-failures`, `pytest 2>&1 \| buddy run test-failures` | Only [the tests that failed](docs/agent-integration.md#only-the-tests-that-failed), each with its place and message |
| `buddy skills`, `buddy learn NAME`, `buddy run NAME`, `buddy forget NAME` | [One short command for your agent](docs/agent-integration.md#a-command-for-your-agent): a test command that a repository brings and you have approved, with the same short answer |

`buddy learn` shows you a command and asks you, in a terminal. After you agree, `buddy run` starts that command with all your rights, and not in a sandbox.

In Claude Code with the mod, `/pet-open` opens the most urgent bottle, `/pet` shows the pet in a side pane, and `/pet-band` hides or shows it above the prompt. Read more about [the mod](docs/agent-integration.md#inside-claude-code).

### A strip beside your sessions

![A low, wide strip of the beach: the dragon waves beside two bottles, one of them with a red letter, and one boat is out at sea.](https://raw.githubusercontent.com/JinyangWang27/buddy/main/docs/images/strip.png)

In Rex and cmux, the pet can open by itself in a small pane below a session, also beside Codex. `buddy strip on` turns that on. It never takes the focus, and closes after the last session there. Read more about [when it opens](docs/agent-integration.md#the-strip).

**The strip is deprecated.** It still works, but gets no new features and will be removed in a later version, once the [desktop pet](desktop/README.md) has taken its place. You can [download that one](desktop/README.md#install) from version 0.3.0 on. It runs on macOS, in Hyprland on Linux, and on trial on Windows.

### On several devices

With a **private** git repository, your devices share one Buddy, and each shows the sessions of all. From version 0.4.0 on, one command sets that up. Run it on each device:

```sh
buddy sync setup
```

On the first one, it asks and then makes the private repository `buddy-events` in your GitHub account. On the others, it finds that one. You need git 2.31 or later and GitHub's own program [`gh`](https://cli.github.com), signed in with `gh auth login`. Without `gh`, it says what to do by hand.

For any other repository, make an empty private one yourself. Then run this on each device, with its address:

```sh
buddy sync git git@github.com:you/buddy-events.git
```

After that, it syncs by itself. The repository then holds what each session did and when, its ID, its agent and the name of its folder, which bottles you opened, the name and ID of the device, and the name and species of your Buddy. So keep it private. Read more about [what syncs, and what to do if something is lost](docs/sync.md).

### Levels and days

Your Buddy earns [XP](docs/progression.md) when your agents finish work and when you answer them. Its beach follows the [time of day](docs/architecture.md#time-of-day). The sandcastle is the work of today, and the shells are the seven days before.

### Your own pet

Buddy can show a pet that you already have, in the sprite sheet layout of ChatGPT and Codex pets. Use artwork that you have the right to use. Buddy ships only its own six pets, and it never sends yours anywhere, not with sync either. So copy it to each device yourself.

From ChatGPT, download the sprite sheet on its Pets screen. Then, from version 0.4.0 on, one command checks it, copies it into Buddy's data directory and shows it in every view on this device:

```sh
buddy pet add ~/Downloads/spritesheet.png
```

- **Its name** is that of the file, here `spritesheet`. `--id my-pet` gives it another one, with letters, digits, `-` and `_`.
- **A pet that is a folder** with a `pet.json` and a sheet, for example one from Codex, is added the same way: `buddy pet add path/to/folder`.
- **New artwork** for the same pet goes in with the same command and the same name. It asks before it replaces a pet.

By hand, or with an earlier version, make the folder `pets/my-pet/` in the [data directory](docs/architecture.md#data-directory). On macOS, this makes it and shows it in the Finder:

```sh
mkdir -p "$HOME/Library/Application Support/buddy/pets/my-pet"
open "$HOME/Library/Application Support/buddy/pets/my-pet"
```

Put the sheet in it and beside it a file `pet.json` with `{ "spritesheetPath": "spritesheet.png" }`. Then run `buddy look --pet my-pet`, also after you have changed its files. It says what is wrong if the pet cannot be drawn.

**The sheet** is a PNG or a lossless WebP with a transparent background. It is 1536 pixels wide and has 9 to 17 rows of 208 pixels, with up to 8 frames of 192 pixels in each. Buddy uses four of the rows: the first when nothing happens, the seventh when a session needs you, the eighth when one works, and the ninth when one has finished. If one of the last three is empty, it shows the first. A sheet of another size, a damaged one or one without transparency is not drawn. Then you see your species, and `buddy status` gives the reason.

**To choose:** with one pet in `pets/`, Buddy draws it by itself. With several, it draws your species until you choose one. `buddy look --pet my-pet` does that for every view on this device at once: `buddy watch`, the strip and Claude Code. `buddy look --species dragon` shows a species instead, `buddy look --hatched` the one your Buddy is, and `buddy look --reset` takes the choice back. For a single view, `buddy watch --pet my-pet` and `buddy watch --species dragon` come before that, and so do "Your own pet" and "Species" in `/config` for Claude Code. If Claude Code does not follow `buddy look`, one of these two is set.

**How it looks** depends on the terminal. Above the prompt of Claude Code, it was seen as a fine picture in cmux. In Rex, Claude Code 2.1.357 drew no pictures, so it is a mosaic of colored blocks there. Other terminals were not tried. `buddy watch` shows it as a fine picture where the terminal can show images, as Ghostty, kitty and Konsole do. Elsewhere it draws it in large pixels, so a face is hard to read in a small pane. Read more about [your own pet](docs/agent-integration.md#your-own-pet).

### Skills

`buddy run` is for your agent. It gives the failures of a test run with `cargo test` or `pytest` in a short form, and refuses to answer rather than guess. [A few cases](docs/skills.md#when-it-refuses) can still fool it. In small [measurements](docs/skills.md#whole-tasks) with one model and two made-up projects, an agent that got its `cargo test` output this way usually needed two test runs, and three or four on its own. Much of that came from `--no-fail-fast`.

[More skills are planned](docs/roadmap.md), which your Buddy learns one by one.

## Documentation

- [Recovery](docs/recovery.md): when something is wrong, updates and removal
- [Buddy with your coding agents](docs/agent-integration.md): connect, jump, strip, the pet inside Claude Code
- [Sync](docs/sync.md), [progression](docs/progression.md) and [skills](docs/skills.md)
- [Tried live](docs/tried-live.md) and the [changelog](CHANGELOG.md)
- For contributors: [contributing](CONTRIBUTING.md), [agent instructions](AGENTS.md), [architecture](docs/architecture.md), [domain model](docs/domain-model.md), [integration reference](docs/integration-reference.md), [roadmap](docs/roadmap.md)
- [How the pictures were made](docs/images/README.md)

Released under the [MIT license](LICENSE).
