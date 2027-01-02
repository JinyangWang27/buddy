# Buddy

[![crates.io](https://img.shields.io/crates/v/buddy-cli.svg)](https://crates.io/crates/buddy-cli)
[![CI](https://github.com/JinyangWang27/buddy/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/JinyangWang27/buddy/actions/workflows/ci.yml)
[![Coverage](https://codecov.io/gh/JinyangWang27/buddy/graph/badge.svg?branch=main)](https://codecov.io/gh/JinyangWang27/buddy)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**Buddy shows you which of your sessions of Claude Code, Codex and [other agents](#where-it-works) is waiting for you, and takes you there.** It happens to be a pet. It floats above your windows, stands on a beach in your terminal, and sits above the prompt of Claude Code. It runs on macOS and Linux, where the floating one needs Hyprland or a compositor like it, and on trial on Windows.

![A jade-green pixel-art dragon with golden antlers sits on a beach. A bottle with a red letter drifts ashore and the dragon waves. The bottle is opened, and a line says that the session "harbor" is waiting. A second bottle comes from a session that has finished. Then the sun sets, night falls and a new day begins.](https://raw.githubusercontent.com/JinyangWang27/buddy/main/docs/images/demo.gif)

*In a terminal: a session needs you, the dragon waves and a bottle lands. Enter opens it and, [in some terminals](#where-it-works), goes to that session. The boats are sessions that work. Drawn by the real program from made-up events.*

![The dragon waves above the prompt of Claude Code. Beside it stand two lines, "claude · harbor · studio — waiting for you · just now" and "claude · kite · studio — finished · just now", and below them a button "Open".](https://raw.githubusercontent.com/JinyangWang27/buddy/main/docs/images/claude-code-band.gif)

*Above the prompt of Claude Code. Captured there, also with made-up sessions.*

- **One look instead of a tour of all panes.** Every session that needs you or has finished sends a bottle, the most urgent one first. It works for sessions in any terminal, and for those on [your other devices](#on-several-devices) too.
- **One click on the pet, or Enter in the terminal, goes to the session** if it runs on this device in [Rex](https://www.superlogical.com/rex), [cmux](https://cmux.com), [tmux](https://github.com/tmux/tmux/wiki), [iTerm2](https://iterm2.com), the Terminal of macOS or, on Hyprland, [Ghostty](https://ghostty.org). Some of them [need a setting first](#where-it-works). In any other terminal, the bottle tells you which session it is.
- **It is private.** Buddy has no server and never stores prompts, messages or tool input. It keeps what your sessions did and when, with the names of their folders and those you gave the sessions, [on your device](docs/agent-integration.md#what-is-stored). Nothing leaves it unless you set up sync.
- **The pet can be your own.** The dragon is one of six that are built in. You can also add [a pet of yours](#your-own-pet), for example one that you made in ChatGPT or Codex.

**It is young.** The [changelog](CHANGELOG.md) says what each version brought, and [Tried live](docs/tried-live.md) what was seen working in real programs and what was not.

## Install

You need macOS or Linux, and at least one of [these agents](#where-it-works), such as Claude Code or Codex. For Windows, see [what works there](#platforms). If a command on this page is missing, [update](docs/recovery.md#update). If it still is, it may come with the next release.

### 1. Install the program

**With npx**, if you have [Node.js](https://nodejs.org) 20 or later. This is the shortest way, and the only one here that also brings the [pet on the desktop](desktop/README.md):

```sh
npx buddy-pet@latest
```

It needs no administrator, and afterwards nothing of Buddy needs Node.js. It also offers to do [step 3](#3-connect-your-agents) for each agent it finds, and ends with a list of what is left to you. If you have a `buddy` from another way already, that one stays. Read more about [what it does](npm/README.md).

On Linux, the pet needs Hyprland or [a compositor like it](desktop/README.md#on-linux). GNOME cannot show it, so take one of the next ways there.

**With [Homebrew](https://brew.sh)**, on macOS or Linux:

```sh
brew install JinyangWang27/buddy/buddy
```

On Linux, run `buddy connect` again after each `brew upgrade buddy`, because the hooks name the folder of one version.

**With Rust** 1.97 or later. The [rustup](https://rustup.rs) installer brings it, and `rustup update` renews an older one. Rust also needs a C linker: on macOS `xcode-select --install`, on Debian and Ubuntu `sudo apt install build-essential`.

```sh
cargo install buddy-cli
```

<details>
<summary><b>By hand</b>, without Node.js, Homebrew or Rust</summary>

These commands need `curl` and an administrator's password. They download the program into the current folder, check that it arrived whole, and copy it to `/usr/local/bin`. In the fish shell, start `sh` first.

On macOS, with Apple silicon or Intel:

<!-- x-release-please-start-version -->

```sh
version=0.7.0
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
version=0.7.0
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

With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall), `cargo binstall buddy-cli` should get the same archive. Nobody has tried that yet either.

</details>

*Check:* `buddy --version` prints `buddy` and the version. If the command is not found after npx, the list at its end has a command that mends that, for each terminal you open afterwards. Otherwise, add `~/.cargo/bin` (with Rust) or `/usr/local/bin` (by hand) to your `PATH`. For Homebrew, `brew doctor` says what is missing. If cargo says that `buddy` already exists, see [an old install](docs/recovery.md#an-install-from-before-010).

### 2. Hatch your Buddy

**You can do this only once.** If your Buddy lives on another device already, do not hatch one here. [Set up sync](#on-several-devices), and that one comes here too. If you use several devices, [update Buddy on all of them](docs/sync.md#a-species-that-another-device-does-not-know) first.

Choose one of these six:

![Six pixel-art pets in a row: a jade dragon with antlers, a grey bell with a golden ring, a green seedling with a leaf, a blue droplet with a curl, an orange coal with a flame, and a brown stone with smaller stones on its head.](https://raw.githubusercontent.com/JinyangWang27/buddy/main/docs/images/species.png)

These are their evolved looks. Your Buddy starts as a smaller infant, and gets this look and later a grander one [when you evolve it](docs/evolution.md#the-art-of-the-species).

`dragon`, `glint` (metal), `sprout` (wood), `ripple` (water), `ember` (fire) and `pebble` (earth). `buddy watch --species glint` shows one before you decide, as an infant while you have no Buddy, and `q` leaves it. If you see no clear picture there, your terminal [may lack the colors](#4-watch-it). Take any name you like in place of Long:

```sh
buddy hatch Long --species dragon
```

Without a name and a species, `buddy hatch` gives you Levey the sprout. You can change the name later with `buddy rename`, and the species a single time, from level 10 on, with `buddy species`. A species is only a look, and [`buddy look`](#your-own-pet) can show another one or a pet of your own at any time.

*Check:* `buddy status` prints its name, its species and its level.

### 3. Connect your agents

If npx has connected them already, go on with the restart below. Otherwise, connect those that you use. For Claude Code:

```sh
buddy connect claude
```

For Codex:

```sh
buddy connect codex
```

For GitHub Copilot CLI, and it should cover [Copilot in VS Code](docs/agent-integration.md#copilot-in-vs-code) too:

```sh
buddy connect copilot
```

For Qwen Code, in a terminal and as the desktop app:

```sh
buddy connect qwen
```

For CodeBuddy Code, and for the desktop app WorkBuddy:

```sh
buddy connect codebuddy
buddy connect workbuddy
```

For the desktop app QwenWork:

```sh
buddy connect qwenwork
```

For Hermes Agent, in a terminal and as the desktop app:

```sh
buddy connect hermes
```

Each shows the hooks it would add to the settings of that agent, and asks `[y/N]` before it writes. Answer `y`: Enter alone changes nothing. A hook is a command that the agent runs when something happens. Your other settings stay, and the file as it was is kept as a backup. Read more about [what it changes](docs/agent-integration.md#set-it-up).

**Then restart the agent**, because sessions that are open may not use the hooks yet. Codex also wants you to trust them: at its next start it asks "Hooks need review". If you missed that, type `/hooks` at the prompt inside Codex. Until you agree, Codex skips them, and [Buddy cannot do it for you](docs/agent-integration.md#add-the-codex-hooks). Hermes asks the same way when you start `hermes` in a terminal, [once for each of them](docs/agent-integration.md#connect-hermes-agent).

*Check:* run the same command again. It says "Buddy is already connected".

### 4. Watch it

**On the desktop**, on macOS and in Hyprland or a compositor like it, the pet waves when a session waits, and a click goes there. Point at it to read more, and click it with the right button for its menu. If a session has waited for five minutes, it [reminds you once](desktop/README.md#reminders). On a Mac, [a key](desktop/README.md#a-key-for-the-next-session) that you turn on in its menu goes to the next session from any app. With npx, you have it already. After another way to install, `npx buddy-pet@latest` brings it beside your `buddy`, and so do a few [commands without Node.js](desktop/README.md#without-nodejs).

**In a terminal**, run your agent in one window, tab or pane, and this in a second one beside it:

```sh
buddy watch
```

*Check:* send your agent a prompt. A boat appears while it works, and a bottle when it has finished. Press Enter to open the bottle, and `q` to leave. If Claude Code asks for permission, the Buddy waves about six seconds later, because Claude Code waits that long before it tells anybody.

Too many bottles? `A` opens those of all finished sessions at once, and so does `Open all finished` in the menu of the pet on the desktop.

The beach needs a terminal with 24-bit color, also called truecolor. If it looks wrong, run this there, and inside tmux too:

```sh
awk 'BEGIN { for (i = 0; i < 64; i++) printf "\033[48;2;%d;%d;%dm ", 244 - 3 * i, 78 + 2 * i, 50 + 2 * i; print "\033[0m" }'
```

It should print a bar that goes smoothly from orange to green. If you see steps, stripes or no color, use another terminal. tmux may have to be told that the terminal can do it.

### 5. Bring it into Claude Code

If you use Claude Code, Buddy's mod puts the pet above the prompt. A mod is a plugin that draws inside Claude Code. It was tried with the versions 2.1.357 and 2.1.358. Type this at the prompt of a Claude Code session in a terminal, not in your shell:

```text
/plugin install buddy --marketplace JinyangWang27/buddy
```

The mod looks for the program on the `PATH` and at `~/.cargo/bin/buddy`. If yours is elsewhere, set its path in `/config`. With npx that is `~/.local/bin/buddy`, unless that folder is on your `PATH`.

*Check:* the pet sits above the prompt. If there is only a line of text, [it says why](docs/recovery.md#the-pet-inside-claude-code-is-only-a-line-of-text).

### Later

- [Nothing happens?](docs/recovery.md#no-bottles-appear) goes through what can be wrong.
- [Update](docs/recovery.md#update) the program, the pet on the desktop and the mod.
- [Remove everything](docs/recovery.md#remove-everything), beginning with the hooks in the settings of your agents.

## Where it works

| Agent | What it needs |
| --- | --- |
| Claude Code | [`buddy connect claude`](docs/agent-integration.md#set-it-up). For the pet above the prompt or in a side pane, also [the mod](#5-bring-it-into-claude-code). |
| Codex | [`buddy connect codex`](docs/agent-integration.md#add-the-codex-hooks), and trust in its hooks |
| GitHub Copilot CLI | [`buddy connect copilot`](docs/agent-integration.md#connect-copilot-cli). It was [tried](docs/tried-live.md#hooks) on Linux without an account, and on macOS in Rex with one. |
| Qwen Code | [`buddy connect qwen`](docs/agent-integration.md#connect-qwen-code), for the program in a terminal and for Qwen Code Desktop. It was tried only on Linux and [without an account](docs/tried-live.md#hooks), and not in the window of the app. |
| CodeBuddy Code | [`buddy connect codebuddy`](docs/agent-integration.md#connect-codebuddy-code-and-workbuddy). It was tried only on Linux and [without an account](docs/tried-live.md#hooks). |
| WorkBuddy | [`buddy connect workbuddy`](docs/agent-integration.md#connect-codebuddy-code-and-workbuddy). Nobody has tried it yet. |
| QwenWork | [`buddy connect qwenwork`](docs/agent-integration.md#connect-qwenwork). Nobody has tried it yet. |
| Hermes Agent | [`buddy connect hermes`](docs/agent-integration.md#connect-hermes-agent), and your yes to its hooks in Hermes. [Tried](docs/tried-live.md#hooks) with version 1.1.2 in a terminal on Linux, without an account. |

`buddy watch` runs in any terminal with 24-bit color, and the bottles tell of sessions in every terminal. The jump to a session works in these:

| Terminal | What the jump needs |
| --- | --- |
| Rex | [Remote Control](docs/agent-integration.md#jump-to-the-pane) in Rex, which is off at first |
| cmux | Nothing from inside cmux. From outside, also from the pet on the desktop, [its Automation mode](docs/agent-integration.md#cmux-from-outside), which lets every program of your macOS user control cmux. |
| tmux | Nothing. It was tried live only on Linux. A click on the pet switches tmux, but does not bring its terminal to the front. |
| iTerm2 | iTerm2 3.5 or later |
| Terminal on macOS | [Your permission](docs/agent-integration.md#terminal-and-iterm2), which macOS asks for once |
| Ghostty on Linux | [Ghostty 1.4 and Hyprland](docs/agent-integration.md#ghostty-on-hyprland) |
| Windows Terminal | Nothing. It is on trial, like [all on Windows](#platforms). |

On a Mac, a click on the [pet on the desktop](desktop/README.md) also brings any other terminal to the front, such as Wave or the one of VS Code. Buddy cannot pick the tab there, so the pet names the session and [you look for it](docs/agent-integration.md#other-terminals-on-a-mac).

For a Codex session, Buddy usually takes the pane of [the one Codex in its folder](docs/agent-integration.md#the-pane-of-a-codex-session). With two in one folder, only the text appears. In Ghostty, only a Codex that runs without its shared server has a pane.

For a Hermes session from version 1.1 on, the jump works only in tmux, Rex and cmux. In the desktop app, in an editor and after `/branch`, Hermes does not tell its folder, so the session is called [`unknown`](docs/agent-integration.md#the-pane-of-a-hermes-session) in place of your project.

**Several sessions in one folder** look alike until you name them. In Claude Code, type `/rename login`, and with your next prompt the pet calls the session [`claude · web · login`](docs/agent-integration.md#name-your-sessions).

### Platforms

| System | State |
| --- | --- |
| macOS | In daily use, and tested in CI. The pet on the desktop needs macOS 11 or later. |
| Linux | Tested in CI on Ubuntu. The pet on the desktop needs [a Wayland compositor like Hyprland](desktop/README.md#on-linux). On a computer of a user, only that pet and its jump to Ghostty were tried, with Omarchy. |
| Windows | Not supported yet. On trial are [the pet on the desktop](desktop/README.md#on-windows) and the hooks for Claude Code, which need Git for Windows. `npx buddy-pet@latest` installs both. Nobody has tried them on a PC yet. The other agents cannot be connected, and [more is missing](docs/architecture.md#windows). |

## What else it does

### Commands

| Command | What it does |
| --- | --- |
| `buddy watch` | The live beach. Enter opens the most urgent bottle: the session that has waited longest for you, else the one that finished last. `A` opens all finished ones at once. In a pipe, it prints one line per unopened bottle. |
| `buddy status`, `buddy level` | Who your Buddy is, and how it earns XP |
| `buddy rename NAME` | Another name, on all your devices |
| `buddy species SPECIES` | Another species, on all your devices. This works only once, from level 10 on, and asks first. Without `SPECIES`, it says whether your Buddy can still change. |
| `buddy evolve` | Starts the next [evolution](docs/evolution.md#evolve) of your Buddy, once its level has made it ready: at levels 10, 20, 30, 50, 75 and 100. `buddy level` says what is ready. |
| `buddy look` | Shows or sets [what your Buddy looks like](#your-own-pet) on this device, in every view at once. It stays the same Buddy. `--form evolved` shows [a form](docs/evolution.md#choose-a-form) that it has evolved to, and `--form latest` the newest one again. `--effects off` turns off [the effects](docs/evolution.md#the-effects) that `buddy watch` and the desktop pet draw around it once it has evolved. |
| `buddy pet add FILE` | Adds [a pet of your own](#your-own-pet) from its sprite sheet, and shows it on this device. With `--id my-pet --form evolved`, it adds [a sheet for that form](docs/evolution.md#a-sheet-for-a-form) to a pet that is there. |
| `buddy desktop on`, `buddy desktop off` | Shows or hides [the pet on the desktop](desktop/README.md#on-and-off) while its app is open |
| `buddy note TEXT` | Adds [a note](docs/notes.md) to a Markdown file on this device. `buddy notes` says where it is, and `buddy notes --folder PATH` sends notes to a folder of yours. With `--session ID`, the note [comes back](docs/notes.md#a-note-that-comes-back) with the next bottle of that Claude Code session. |
| `buddy sync` | [Sync](#on-several-devices) with your other devices. `buddy sync setup` begins it, and `buddy sync status` says when it last worked. |
| `buddy device-name [NAME]` | Shows or sets what this device is called in a bottle. Buddy never records the host name. |
| `buddy line` | How many sessions wait, have finished and work, in one line for [a status line or a shell prompt](docs/agent-integration.md#one-line-for-a-status-line) |
| `buddy usage` | How much of its 5-hour and weekly limit Claude Code has used, once its [status line](docs/agent-integration.md#the-limits-of-claude-code) passes that on |
| `buddy tokens` | How many [tokens](docs/tokens.md) your agents have used in the sessions that they still keep, by agent and model. After `buddy tokens on`, those of each day stay, also when the sessions are deleted, and the days of all your devices add up. [ccusage](https://github.com/ccusage/ccusage) counts them, offline, and you install that yourself. |
| `cargo test --no-fail-fast 2>&1 \| buddy run test-failures`, `pytest 2>&1 \| buddy run test-failures` | Only [the tests that failed](docs/agent-integration.md#only-the-tests-that-failed), each with its place and message |
| `buddy skills`, `buddy learn NAME`, `buddy run NAME`, `buddy forget NAME` | [One short command for your agent](docs/agent-integration.md#a-command-for-your-agent): a test command that a repository brings and you have approved, with the same short answer |

`buddy learn` shows you a command and asks you, in a terminal. After you agree, `buddy run` starts that command with all your rights, and not in a sandbox.

In Claude Code with [the mod](docs/agent-integration.md#inside-claude-code), these work at the prompt:

| Command | What it does |
| --- | --- |
| `/pet-open` | Opens the most urgent bottle and goes to its session, where [the jump works](#where-it-works) |
| `/pet` | Shows the pet in a side pane |
| `/pet-band` | Hides or shows the pet above the prompt |
| `/pet-picture` | Hides or shows only its picture there, in terminals. The line of text stays. |
| `/pet-note TEXT`, `/pet-note-done` | Takes [a note](#notes) for this session, also while Claude works, and ends all of its notes. They stay in the file. |
| `/pet-evolve` | Starts the next [evolution](docs/evolution.md#evolve) of your Buddy, if one is ready |

### Notes

A thought comes while an agent works. Type `/pet-note check the lock file too` in Claude Code, and it goes into a Markdown file on this device. When that session next needs you or has finished, the note shows again on this device: beside its bottle in Claude Code, and in `buddy watch` and on the desktop once you open that bottle.

`buddy note TEXT` adds one from any terminal, and [`Take a note…`](desktop/README.md#take-a-note) in the menu of the pet on the desktop from any app. Both only go into the file, unless you choose a Claude Code session for the note on the desktop. Then it comes back with that one too. The file is yours: open it with any editor, or [choose another folder](docs/notes.md#choose-the-folder) for it. `buddy sync` never sends notes. Read more about [notes](docs/notes.md).

### On several devices

With a **private** git repository, your devices share one Buddy, and each shows the sessions of all. One command sets that up. Run it on each device:

```sh
buddy sync setup
```

On the first one, it asks and then makes the private repository `buddy-events` in your GitHub account. On the others, it finds that one. You need git 2.31 or later and GitHub's own program [`gh`](https://cli.github.com), signed in with `gh auth login`. Without `gh`, it says what to do by hand.

For any other repository, make an empty private one yourself. Then run this on each device, with its address:

```sh
buddy sync git git@github.com:you/buddy-events.git
```

After that, it syncs by itself. The repository then holds what each session did and when, its ID, its agent and the name of its folder, which bottles you opened, the name and ID of the device, the name, the species and the evolutions of your Buddy, and after [`buddy tokens on`](docs/tokens.md#a-lifetime-of-tokens) how many tokens you used each day. So keep it private. Read more about [what syncs, and what to do if something is lost](docs/sync.md).

### Your own pet

**[Your coding agent can draw a pet](docs/make-a-pet.md)** and add it, from a prompt that you copy.

Buddy can also show a pet that you already have, in the sprite sheet layout of ChatGPT and Codex pets. From ChatGPT, download the sprite sheet on its Pets screen. Then one command checks it, copies it into Buddy's data directory and shows it in every view on this device:

```sh
buddy pet add ~/Downloads/spritesheet.png
```

- **Its name** is that of the file, here `spritesheet`. `--id my-pet` gives it another one.
- **A pet that is a folder** with a `pet.json` and a sheet, for example one from Codex, is added the same way: `buddy pet add path/to/folder`.
- **New artwork** for the same pet goes in with the same command and the same name. It asks before it replaces a pet.
- **It can change its shape when it evolves,** with [more sheets](docs/evolution.md#a-sheet-for-a-form), each for a form: `buddy pet add evolved.png --id my-pet --form evolved`.
- **Use artwork that you have the right to use.** Buddy never sends it anywhere, not with sync either. So add it on each device yourself.

[The sheet](docs/agent-integration.md#the-files-of-a-pet) is a PNG or a lossless WebP with a transparent background, 1536 pixels wide, with 9 to 17 rows of 208 pixels. If Buddy cannot draw it, `buddy pet add` says why.

**To change the look later**, `buddy look --pet my-pet` shows that pet, `buddy look --species dragon` a species, `buddy look --hatched` the one your Buddy is, and `buddy look --reset` takes the choice back. If Claude Code does not follow, "Your own pet" or "Species" is set in its `/config`, which [comes first](docs/agent-integration.md#your-own-pet).

**How fine it looks** depends on the view. `buddy watch` shows a pet of your own as a sharp picture where the terminal can show images, as it did in cmux on macOS and in Ghostty, kitty and Konsole on Linux. Elsewhere it draws it in large pixels, so a face is hard to read in a small pane. Above the prompt, Claude Code decides: it showed a fine picture in cmux, and a mosaic of colored blocks in Rex.

### Levels and days

Your Buddy earns [XP](docs/progression.md) when your agents finish work and when you answer them. Its beach follows the [time of day](docs/architecture.md#time-of-day). The sandcastle is the work of today, and the shells are the seven days before. When a click on the pet on the desktop opens the bottle of a finished session, `+5 XP` rises from it.

**From level 10 on, your Buddy can evolve.** An evolution is ready at levels 10, 20, 30, 50, 75 and 100, and you start it: with `buddy evolve`, in the menu of the pet on the desktop, or with `/pet-evolve` in Claude Code. A species is an infant at first. Its evolved look comes with the evolution of level 10, and its ascended one with that of level 30. Every pet, also your own, gets a glow and later more [effects](docs/evolution.md#the-effects), in `buddy watch` and on the desktop. The desktop pet can [play an evolution again](docs/evolution.md#play-it-again). It is only a look, and [`buddy look --form`](docs/evolution.md#choose-a-form) goes back to an earlier one.

The pet on the desktop also [grows with the level](desktop/README.md#the-size). A new one is small, level 5 brings the medium size and level 10 the large one, and from level 20 on, it can have any size in between. If you cannot see a small one well, you can unlock them all at once.

### Skills

`buddy run` is for your agent. It gives the failures of a test run with `cargo test` or `pytest` in a short form, and refuses to answer rather than guess. [A few cases](docs/skills.md#when-it-refuses) can still fool it. In small [measurements](docs/skills.md#whole-tasks) with one model and two made-up projects, an agent that got its `cargo test` output this way usually needed two test runs, and three or four on its own. Much of that came from `--no-fail-fast`.

[More skills are planned](docs/roadmap.md), which your Buddy learns one by one.

## Documentation

**[The guides are also a site](https://jinyangwang27.github.io/buddy/)**, with a search, in English and [in Chinese (中文)](https://jinyangwang27.github.io/buddy/zh/).

- [Recovery](docs/recovery.md): when something is wrong, updates and removal
- [The pet on the desktop](desktop/README.md): install, menu, settings
- [Buddy with your coding agents](docs/agent-integration.md): connect, jump, the pet inside Claude Code, your own pet
- [Have an agent make your pet](docs/make-a-pet.md): a prompt to copy
- [Evolution](docs/evolution.md), [notes](docs/notes.md) and [tokens](docs/tokens.md)
- [Sync](docs/sync.md), [progression](docs/progression.md) and [skills](docs/skills.md)
- [Tried live](docs/tried-live.md) and the [changelog](CHANGELOG.md)
- For contributors: [contributing](CONTRIBUTING.md), [agent instructions](AGENTS.md), [architecture](docs/architecture.md), [domain model](docs/domain-model.md), [integration reference](docs/integration-reference.md), [roadmap](docs/roadmap.md)
- [How the pictures were made](docs/images/README.md)

Released under the [MIT license](LICENSE).
