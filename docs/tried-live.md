# Tried live

What was seen working in real programs, and what was not, up to version 0.6.0 and in what came after it. Where neither a version of Buddy nor a date is named, it was 0.1.0 or before. CI and the tests use stand-ins for Claude Code, Codex and the other agents, ccusage, Rex, tmux and cmux, so only this page tells about the real ones. Everything was tried on macOS, except where Linux or Windows is named. On a Linux computer of its user, only the desktop pet and its jump to Ghostty were tried, on Omarchy. Nobody has tried Buddy on a Windows PC yet.

## Hooks

| What | State |
| --- | --- |
| Claude Code, with entries added by hand | Works. The hook recorded the surface and the socket of a session in cmux. |
| Claude Code, with entries that `buddy connect` wrote | Works on [Windows Server](#the-jump) and, as the next row says, on a Linux server, both without an account. Not on record from macOS, and not tried is what open sessions do after a change. |
| [Names of sessions](agent-integration.md#name-your-sessions) in Claude Code 2.1.358, on 2026-12-29 on a Linux server, without an account | Works with the entries that `buddy connect claude` wrote. The program was the real one, but [a script answered in place of a model](../tests/payloads/README.md). Of two sessions in one folder, `buddy watch` in a pipe and `buddy open` showed the one that was started with `--name` by its name. The other one had its name with the first prompt after `/rename`, and kept it after `/clear`. Not after `/clear NAME`, which names the old session. `/branch NAME` gave the new session that name, and `/branch` alone the first prompt as its title, which Buddy leaves out. Not tried: `/rename` without a name, the desktop app of Claude, the names in the menu of the desktop pet and in the mod. |
| Subagents of Claude Code | Not tried |
| Codex CLI 0.180.0 | After the hooks were trusted, `working`, `finished` and, a minute after `/quit`, `ended` were recorded. The other events have not been seen. |
| Copilot without a terminal, on 2026-12-29 on a Linux server, without an account | Works with the entries that `buddy connect copilot` wrote, both through `copilot --acp` 1.0.129 and through GitHub's SDK for editors, `@github/copilot-sdk` 1.0.34, which loads the hooks if `enableConfigDiscovery` is on. A script stood for the editor and [another for the model](../tests/payloads/README.md). Seen: a prompt, an approval, the end of the turn and that of the session. VS Code and the GitHub Copilot app themselves were not tried. |
| GitHub Copilot CLI 1.0.129, on 2026-12-27 on a Linux server, without an account | Works with the entries that `buddy connect copilot` wrote. The program was the real one, but [a script answered in place of a model](../tests/payloads/README.md). Seen: a prompt, an approval, a question, a plan, a failed tool, a subagent that asked for approval, in the foreground and in the background, the end of a turn, `/exit`, `/clear`, and a terminal that was closed. After a refusal and after an interrupted turn, no hook ran. After `buddy disconnect copilot`, nothing was recorded any more. |
| GitHub Copilot CLI 1.0.126-4, on 2026-12-30 on macOS in Rex, with an account and a real model | With Buddy 0.5.0. Seen: a prompt, an approval, a question, a refusal, the end of a turn, `/exit`, a tab that was closed, and the jump of `buddy open` from another tab. While a plan waited, the Buddy stopped waving at once, because Copilot wrote the plan to a file at the same time. That is mended since. |
| Copilot CLI, not tried | A subagent with a real model, the GitHub Copilot app, and on macOS in cmux or Ghostty |
| Qwen Code 0.34.0, on 2026-12-29 on a Linux server, without an account | Works with the entries that `buddy connect qwen` wrote. The program was the real one, but [a script answered in place of a model](../tests/payloads/README.md). Seen: a prompt, an approval, a question, a plan, a subagent that asked for approval, the end of a turn and `/quit`. After a refusal, no hook but `idle_prompt` ran, which Buddy leaves out. |
| The server behind Qwen Code Desktop, `qwen serve` of the same version, in the same way | A script made the calls of the window. The same was recorded, and the end of the session when the server stopped. One that was closed before that told no end. |
| Qwen Code, not tried | The window of the desktop app, an account and a real model, macOS, and a click on the pet that goes to it |
| CodeBuddy Code 2.192.0, on 2026-12-29 on a Linux server, without an account | Works with the entries that `buddy connect codebuddy` wrote, in the same way as Qwen Code. Seen: a prompt, an approval, a question, a plan, a subagent that asked for approval, the end of a turn, `/clear` and `/exit`. After a refusal, no hook but `idle_prompt` ran, which Buddy leaves out. A turn that was interrupted ended with `Stop` and the reason `cancelled`. |
| CodeBuddy Code without a terminal, in the same way, with the entries of `buddy connect workbuddy` | A script stood for the app, and `CODEBUDDY_CONFIG_DIR` named `~/.workbuddy`. Both `codebuddy --acp` and `codebuddy-acp-server` ran the hooks of that folder and not those of `~/.codebuddy`. A prompt, an approval, the end of a turn and one that was stopped were recorded. The first told no end of the session. A question was shown only by the second, and no hook ran for it. |
| WorkBuddy | The app was not tried, only the program of the row above |
| QwenWork | Not tried, and we know of no part of it that runs without the app |
| Hermes Agent 0.19.0, on 2026-12-30 on a Linux server, without an account | Works with the entries that `buddy connect hermes` wrote, in the same way as Qwen Code. Hermes asked about each of the seven entries when it started. Seen with them: a prompt, an approval, the end of a turn and `/quit`. Seen [without them](../tests/payloads/README.md): a question, a turn that was interrupted, a subagent whose command Hermes refused by itself, and a turn that Hermes started to learn from the last one. After `buddy disconnect hermes`, the file was as before. `hermes --tui` ran no hooks. |
| Hermes Agent 1.1.2, on 2027-01-01 on a Linux server, without an account | Works with the entries that `buddy connect hermes` wrote into a file with comments and settings of its own, which all stayed. A script answered in place of a model. Hermes asked about each of the seven entries when it started. Seen: a prompt, an approval, a question, a turn that was stopped with Ctrl+C, the end of a turn, `/new`, `/compress`, `/branch`, `/resume`, `/quit`, `hermes --continue` and `hermes --resume` in another terminal. Two sessions ran at once in two folders and two panes of tmux, and each had its own project and pane, also one of `hermes --tui`. `hermes -z` left no bottle. Through `hermes acp`, with a script for the editor, a prompt, an approval and the end of a turn were recorded with the project `unknown`. After `buddy disconnect hermes`, nothing was recorded any more, also while the gateway went on. After connecting again, it was. |
| Hermes Agent, not tried | The desktop app, a real editor, an account and a real model, macOS, and a jump in another terminal than tmux |
| Claude Code 2.1.358 and Codex CLI 0.180.0 on Linux, in the same way | Their hooks were recorded for [the tests](../tests/payloads/README.md), with an approval in each. Not with Buddy's own entries. |
| A Codex session in the shared server | Got the right pane in Rex, marked as inferred |
| Codex in the ChatGPT desktop app, reported on 2026-12-29 | Its user reported that after `buddy connect codex`, a finished task there brought a bottle to the desktop pet. The versions were not noted, and an approval was not mentioned. |
| Claude's desktop app on macOS, on 2026-12-30, with a plugin made for the test and not with Buddy | In one new conversation, which ran as a Cowork task, `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse` and `Stop` ran on Linux in Anthropic's cloud, and none on the Mac. The app started the plugin's local MCP server on the Mac. A call that Claude made itself reached it, but those of `mcp_tool` hooks on `UserPromptSubmit` and `Stop` did not. Claude asked its question as plain text, so the turn just ended with `Stop`. Not tried: an approval, a question with choices, a chat, and a task that runs on the computer itself. |

## The jump

| Terminal | State |
| --- | --- |
| Rex 1.0.1 | Selected the right tab. Remote Control was off, so Rex refused the last step and `buddy open` answered `failed`. With Remote Control on, a click on the [desktop pet](#the-pet-on-the-desktop) brought the right session to the front. Not tried with a server on another machine. |
| Windows Terminal 1.23 | Seen on Windows Server 2025, in [the workflow of the desktop pet](../.github/workflows/desktop.yml), with a script that stands for the agent and runs its hook in Git Bash without a window. `buddy open --raise` took a tenth to a third of a second, and up to one for a title that changed all the time. It went to the right one of two tabs with the same title in one window, to one whose title changed ten times a second, to a minimized window, to a console window without Terminal, and to the split with the focus. What was typed then arrived in that session. So did a click on the desktop pet. For a tab with a fixed title, and for a split without the focus, the window came to the front and the answer was `failed`. For a closed tab it was `failed`, and no window moved. A session that a stand-in for an editor ran without a terminal had no pane, although the editor was started in a tab. |
| Windows Terminal 1.23 with Claude Code 2.1.358, on 2026-12-27 on Windows Server 2025, without an account | Works with the entries that `buddy connect claude` wrote. The program was the real one, but [a script answered in place of a model](../tests/payloads/README.md). Two sessions in two tabs of one window had the same title and both waited for an approval. `buddy open --raise` showed the tab of each, and Enter approved the command in that session. |
| Windows Terminal, not tried | Claude Code with an account, a PC with Windows 11, full screen, a tab that was moved to another window, a terminal that runs as administrator, another virtual desktop, a jump from `buddy watch` |
| cmux 0.65.2 | With Automation mode, the command, run from a Rex pane, selected the workspace of the surface and brought cmux to the front. With the default mode, it was refused. For a surface that no longer exists, it failed with exit code 1. |
| cmux, from the desktop pet, reported on 2026-12-29 | On its user's Mac, a click was refused and the pet said so. After Automation mode was turned on in cmux, it worked. The versions were not noted, nor whether cmux was restarted. |
| cmux, not tried | A surface behind a zoomed pane, which cmux may leave there and still report as done, by its source. A surface in another or a minimized window, a surface that was moved, password mode, `cmux claude-teams` and `cmux ssh` |
| Ghostty on Hyprland | Seen in a virtual machine with Hyprland 0.56.2 and Ghostty 1.3.0, whose shells were given the ID of their surface by hand, in the way 1.4 does it by itself. From another workspace, `buddy open --raise` brought the right window to the front with the right tab, for three sessions in two windows, with `misc:focus_on_activate` on and off. So did a click on the desktop pet. A second Ghostty process was found too. While a bell rang in another window three times a second, the jump ended at the right window or answered `failed`. For a closed tab it answered `failed` and no window moved. A session in another program's terminal inside Ghostty had no pane. |
| Ghostty on Omarchy, 2026-12-27 | Its user reported from a real computer that a click on the desktop pet brought Ghostty back to the front. The version of Ghostty was not noted. |
| Ghostty on Hyprland, not tried | A Ghostty that is known to be 1.4, the right one of several windows and tabs on a real computer, splits, windows under XWayland |
| tmux 3.4 on Linux, on 2026-12-27 | `buddy open` went from another window to that of a Copilot CLI session, in a server with one terminal attached. Not tried on macOS, with several terminals attached, or across sessions. |
| `buddy open --raise` in Terminal and iTerm2 3.7.10, before Buddy could pick the tab there, on 2026-12-29 on macOS 15 and 26, on virtual machines of GitHub | A hook that ran in a shell there recorded the app, and the app came in front of the Finder and of the other terminal. In an iTerm2 whose program was started from a shell in Terminal, it recorded iTerm2, although `__CFBundleIdentifier` named Terminal, and with iTerm2 hidden from the Dock it recorded nothing. A hook in a detached `screen`, started in Terminal with `screen -dm`, recorded nothing, and neither did one without an app above it. The events were made up. [CI](../tests/front_app.sh) sees with Terminal that the tab is recorded and that the app comes to the front without the permission. |
| The tab in Terminal, on 2026-12-30 on macOS 26.7 and 27.0, on virtual machines of GitHub | From behind the Finder, `buddy open --raise` brought the right one of three windows, the right one of three tabs in one window, and a minimized window, in about half a second. The events were made up, and the permission was given to the test beforehand. |
| The permission for Terminal, on the same machines | An app made for the trial, with the hardened runtime, the entitlement and the text of the pet, ran `buddy open --raise`. macOS asked once. The question stayed after the jump gave up, and after a click on Allow the next try worked, also after two tries while it was asked. Answered within the five seconds, the first try worked. On macOS 27, after Don't Allow, the tries failed at once, brought Terminal to the front and brought no new question, and an app that was built again after it was allowed was not asked about again. |
| The session in iTerm2 3.7.10, on the same machines | `buddy open --raise` brought the right one of four sessions in two windows, two tabs and a split, and one in a minimized window. No permission was needed. On macOS 26, iTerm2 let a closed session run on for some seconds. A jump in that time answered `done` and showed the tab that was there. With iTerm2 killed while its shells went on, the answer was `failed` and iTerm2 was not started. After it was started again, it showed those shells under new IDs. The answer for one of them was `failed`, and the app came to the front. The events were made up. |
| The tab from the desktop pet, reported on 2026-12-30 on a real Mac with macOS 27.2.1 and real sessions of Claude Code | At first, nothing was recorded for a session in Terminal, because `lsappinfo` answers in another layout there. With a change that reads both layouts, a click brought the right window of Terminal and the right one of two tabs in iTerm2 3.7.11. After the first question for the permission was answered, a second one seemed to come at the next click. That was not seen again on the virtual machines. |
| The tab in Terminal and iTerm2, not tried | The desktop pet with its Developer ID, a jump from `buddy watch` and from Claude Code, another Space, full screen, the hotkey window of iTerm2, a session that iTerm2 restored |
| Wave, not tried | A session in it. Of Wave 0.14.5, only its processes were seen: the server that starts its shells, by its source, is a child of the app `dev.commandline.waveterm`, which has a place in the Dock. |
| Other terminals on a Mac, not tried | Warp, kitty, Ghostty, Alacritty, the terminal of VS Code, two copies of one app, several windows, a minimized window, the bubble of the desktop pet with the name of the app |
| `buddy open --raise` | Brought Rex in front of Chrome, from the [desktop pet](#the-pet-on-the-desktop). `lsappinfo find bundleid=…` prints a line such as `ASN:0x0-0x23023-"Terminal":` for an app that runs and an empty one otherwise, both with exit code 0. Still to try on a Mac: whether `Rex Server.app` alone counts as Rex running; `open -b` from an app in the background with Rex minimized, on another Space and in full screen; cmux beside cmux NIGHTLY; two installed copies of one app; the bundle ID of the `rex-app@snapshot` cask. |
| `buddy open --raise` with Rex 1.0.2 behind the Finder, on 2026-12-30 on macOS 26.7 | With the jump before `open -b`, as up to 0.5.0, Rex went to the right tab and then back to the one it had shown last, and the answer was still `done`. In nine tries, Rex went back just before `open` returned and was in front a tenth of a second later. With the jump right after `open`, one of eight tries still ended on the wrong tab and one failed after 21 seconds, on a busy Mac. With the wait until Rex is in front, 16 of 16 ended on the right tab, in about 0.3 seconds. The events were made up. |

## The pet inside Claude Code

| Where | State |
| --- | --- |
| Terminal | Tested with Claude Code 2.1.357. A pet of your own was seen as a picture in cmux, far finer than the mosaic. In Rex, this version draws no images. |
| Terminal, with the dragon, 2026-12-26: Claude Code 2.1.358 in Rex on macOS | The mod was loaded from the checkout with `--plugin-dir`, with a temporary data directory. The events were made up and written with `buddy hook claude` from a second shell. The band drew the dragon and it waved. Beside it stood the lines of two bottles, the button, and "Level 2!" and then the level. The button was not pressed, and no jump was made. The [pictures](images/README.md#captured-in-claude-code) are from this trial. |
| `/pet-note` in a terminal, 2026-12-31: Claude Code 2.1.358 on macOS 27.2.1, without an account | Works. The program was the real one, but a script typed and [another answered in place of a model](../tests/payloads/README.md). A note between two turns, one during a turn and one after `/clear` were in the file and in no request. The answer to the one during the turn showed only after it. The answer to one during a turn is in later requests. [The whole trial](notes.md#what-was-tried) says more. |
| Desktop app, the band | The picture, the line, the level and the button stand in one row. A pet of your own of 178×194 pixels is sharp at six rows. |
| Desktop app, not looked at | A species since the mod enlarges small pictures, the pane with its progress bar, pressing the button, and whether the picture changes without flicker |
| VS Code and mobile apps | The progress bar in the pane, pressing the button and `/pet-note` have not been tried. |
| Updating the mod with `claude plugin` | Works with Claude Code 2.1.358 |

## One line

New in 0.2.0.

| Where | State |
| --- | --- |
| Prompt of zsh 5.9 and bash 3.2 | The line stood in the prompt. In zsh, the next prompt showed a session that had begun to wait meanwhile. |
| Status line of Claude Code 2.1.358, in Rex | With `refreshInterval` 5 and made-up events in a temporary data directory: the line stood below the prompt. While the session was idle, it followed a session that began to wait and one that worked within seconds, and showed `some logs unread` after a damaged line. Not tried: without `refreshInterval`, the desktop app and VS Code. |
| tmux | Not tried |

## Tokens

[`buddy tokens`](tokens.md) with the real [ccusage](https://github.com/ccusage/ccusage) on 2027-01-02, always with made-up sessions:

| Where | State |
| --- | --- |
| Linux, macOS and Windows on computers of CI, with ccusage 20.1.8 from npm, pnpm and bun | Counted right. Each was called in a folder that had a `ccusage`, a `node` and a `bun` of its own, which only failed, and settings for ccusage that leave out days. None of these was used. |
| macOS, with ccusage 20.1.3 from Homebrew | Counted right in the same folder |
| Windows, in Git Bash, PowerShell and `cmd` | Works, also with a data directory whose path has a space, `%`, `&` and `é` |
| Linux without a network | The same answer. No connection was tried, and no file was written but the settings for ccusage. |
| A damaged history of Hermes Agent | The others were counted, and the warning stood below |
| 169 MB of sessions on Linux | 60 milliseconds |
| `buddy tokens on` on Linux, with made-up sessions of the five agents over 7 and over 180 days | Every day counted as ccusage did, and was stored once. Seven days took a tenth of a second, and 180 days with 2.5 GB of sessions a minute and a half. |
| Between two data directories on Linux, by way of a git repository, one of them with version 0.7.0 of Buddy | The older one took the days in, showed the same Buddy and level, and passed every value on unchanged. The two new ones agreed on the sum. |
| `buddy tokens on` on macOS and Windows | Only with a stand-in for ccusage, in CI |
| The sessions of a person, Scoop, and version managers such as mise, asdf and Volta | Not tried |

## The skill for test output

`buddy run test-failures`, new in 0.2.0.

| Where | State |
| --- | --- |
| A pipe from `cargo test` 1.100.1, in zsh 5.9 and bash 3.2 | Works for small made-up crates with and without failures. Buddy's own suite was read from a file. With `set -o pipefail`, both shells report the exit code 101 of the first command although Buddy ends with 0. That was tried with a recorded output. |
| Called by an agent, first measurement on 2026-12-26: Claude Code 2.1.358 with `claude-sonnet-5-6`, macOS 27.2.1 | Works. In 10 of 24 runs, the dry run included in both numbers, the agent was told to use the skill after `cargo test`, and it did. The prompt of these 10 also spoke of the exit code of cargo. In each, the agent tried once to read it from the shell, and Claude Code denied that. Every run had a denial of some kind, also those without the skill. It went from one test binary to the next, [with many requests](skills.md#whole-tasks) in the larger project. |
| Called by an agent, second measurement on the same day, with the same versions | Works. In 10 of 30 runs the agent was told to use it after `cargo test --no-fail-fast`, and it did. Two test runs were [enough each time](skills.md#whole-tasks). Claude Code cut the answer for 15 failures down to 10,000 characters, as it did with other long results of failed commands, and the agent saw 13 of them. |
| Called by an agent, third measurement on the same day, with the same versions | Works. In 5 of 5 runs with the same 15 failures, the answer of at most 8000 bytes arrived whole, and the agent saw [all 15](skills.md#whole-tasks). |
| After a refusal, called by an agent | Not seen |

## Recipes

`buddy learn` and `buddy run` with a [recipe](skills.md#recipes-in-the-terminal), new in 0.2.0.

| Where | State |
| --- | --- |
| A made-up crate with `cargo test` 1.100.1, on macOS | Works, with `buddy learn` in a terminal that a script drove. A failed and a good run, a changed byte, a second clone, a linked worktree and a folder that only claimed to be one. |
| Called by an agent, 2026-12-26: Claude Code 2.1.358 with `claude-sonnet-5-6`, macOS 27.2.1 | Works. In 10 of 20 runs the agent was told to run the tests as `buddy run unit-tests`, and it did each time. Allowed were that one command, `Read`, `Glob`, `Grep` and `Edit`. Claude Code also lets commands through that only read, such as `cat`. A script had approved the recipe. In 2 runs the agent [cut the answer with `tail`](skills.md#recipe-against-pipe) and missed failures. |
| Called by an agent, with the names and counts at the end of the answer, on the same day and with the same versions | Works. In 3 of 5 runs the agent cut the answer with `tail` and still [saw all 15 names](skills.md#after-the-fix). In 5 runs with a sentence that told it to read all, it cut nothing. |
| The exit codes 2 to 8, met by an agent | Not seen |
| A person in a real terminal | Not tried |
| Linux | Not tried. The tests run there in CI. |

## One look for every view

`buddy pet add` worked on macOS on 2026-12-28, with a sheet that was drawn for the test: `buddy watch` then [showed that pet](#a-pet-of-your-own-in-buddy-watch). Not tried yet: a sheet from ChatGPT and a folder from Codex.

**Pets that an agent drew** from [the prompt](make-a-pet.md), on 2026-12-30 on a Linux server: four agents of Claude Code, all with the same model and each new and without Buddy's code, got versions of it that differ in a few sentences, with an idea each. All four sheets passed the check of `buddy pet add`. In the first two pets, the waiting row moved too little to notice, so the prompt now asks for more. One name was taken already, and that agent stopped and asked. After a yes, another one made a flag larger with the script that was there, and replaced the pet. One was also told to fill the rows for Codex, and the checker of OpenAI's skill found no fault in that sheet. Two of the pets were looked at in `buddy watch` in kitty and as the desktop pet in Sway, without a graphics card: idle, at work, finished and waiting, each with the right row. Not tried: other agents and models, an agent without Pillow, macOS, and what a person makes of the prompt.

[`buddy look`](agent-integration.md#one-look-for-every-view) was tried by tests alone, on Linux: they change the look while `buddy watch` and `buddy frames` run. Not tried yet in a real terminal program: the mod in Claude Code, which changes between a species and a picture there.

## A pet of your own in `buddy watch`

As [an image](decisions/030-images-in-the-live-view.md), on 2026-12-28, with a pet drawn for the test. All but cmux was tried on Linux with X11, on a virtual screen without a graphics card, with made-up events.

| Terminal | State |
| --- | --- |
| Ghostty 1.3.0 and kitty 0.48.2 | Works. The pet was sharp on the full beach and in a quiet pane, waved for a session that waited, and stood under the text of a bottle. A new size of the window and of the font moved it to its new place. While the size changed, it was in blocks. After `q` the shell was as before, without an image. In kitty also a nap, whose "z" stood beside the head, and a bottle in front of the pet in a pane of 21 columns. |
| Konsole of Ubuntu 26.10 | The pet was sharp on the full beach, and gone after `q`. No more was tried. |
| cmux, on a Mac | Its user reported that the pet is sharp. The version of cmux was not noted, and no more was reported. |
| tmux 3.4 | Blocks, and the title of the pane stayed. When Buddy was made to ask there, the question became the title. |
| Not tried | Rex, iTerm2, Ghostty and kitty on macOS, a connection over SSH, and a pet that somebody painted |

## The pet on the desktop

Built from the repository, and not from [a download](#install), but for the signed app.

**A signed app**, from a build of `main`, opened on its user's Mac before 0.6.0. No more was reported of it.

**The [key for the next session](../desktop/README.md#a-key-for-the-next-session) and the [update](../desktop/README.md#updates) by a click** were seen only on machines of GitHub: the key on macOS and Windows, and the update on macOS, from a made-up release with a certificate made there. No person has tried either. That the same click updates the program and the mod has only been tried by tests, with scripts in the place of cargo, Homebrew and Claude Code.

**A pet that [grows with its level](../desktop/README.md#the-size)** was seen on Linux on 2026-12-30, in headless Sway and as an ordinary window on a virtual screen, with made-up logs. It took the medium and the large size at levels 5 and 10, also when the level rose during a drag, where it grew after the drop. The menu showed the locked sizes and chose the others. With `Any size…`, a species and a pet of its user's own followed the cursor between small and large, on their feet and without moving, and kept the size where they were let go. A click left them as they were and opened nothing. In Sway, a small addition to the program took the place of the menu, which does not open there without a mouse. Nobody has tried it on macOS, on Windows or in Hyprland yet.

**An [evolution](evolution.md)** was seen on 2026-12-31 on macOS 27.2.1, in a build from before the release, with a made-up log and a species at level 30, on a dark desktop by day and at one size. `Begin Evolution`, `Begin Awakening` and `Begin First Ascension` came one after the other in the menu. Each played its burst with its name, around the new look where there is one, and after the third the star and the item were gone. The submenu `Form` offered the four forms that the Buddy had, and `Hatchling` brought back the infant. The star and the number of sessions stood beside the infant, and the level that made the next one ready was announced. A click on the star reached the desktop behind it. Not tried: a light desktop, night, the other sizes, a pet of one's own, less motion, and what the effects cost the processor.

**On Linux, as an ordinary window** on a virtual screen, on 2026-12-29, with the code after 0.4.0 and made-up events: `Open all 8 finished` in the menu opened the bottles of eight finished sessions with one click and left the two that waited. After a click that earned something, the XP rose from the pet. Neither was tried on macOS yet.

**A [reminder](../desktop/README.md#reminders)** came once in headless Sway on 2026-12-29, with made-up events and a stand-in for the notification service. A click that the stand-in made opened the bottle of that session. [Later](#in-sway-with-a-mouse), a real service showed one.

On a Mac, its user tried it on 2026-12-30: macOS 27.2.1 with Apple silicon, an app built there, and real sessions of Claude Code in Rex.

- macOS asked for the permission at the first start.
- With `After 2 minutes`, two sessions each brought one notification, two minutes after they began to wait. No second one came for the first in the next minute and a half.
- A click opened the bottle of the right session.
- **A hidden pet came back with that click**, because macOS opened another copy of the app for it. That is mended since, and was not tried again there.
- About 50 seconds after the click, Rex was on the tab of the other session. Nobody knows whether the jump failed or the tab was changed meanwhile. `buddy open --id` with the same bottle then went to the right one.

**What follows** was seen before the pet dangled, jumped twice and stretched, and before its menu had the level, the sessions, the choice of a pet, the limits of Claude Code and three times to hide. None of these is on record here yet.

**On macOS**, on 2026-12-27, with Rex, its Remote Control on and one session that waited for an approval:

- The pet showed a red 1. Chrome was in front, and Rex was on another session.
- After one click on the pet, Rex was in front at the first look, on the session that waited. The bubble said "waiting for you · just now".
- The 1 stayed after the click, as it should: the session still waited for the approval.
- That click was sent by a program (computer use) to the pet in the background, not made with a mouse. Its user also reported that a click goes back to Rex.

Later that day, with the code for Windows and Linux merged:

- Its user reported that a click, a drag and the menu with a right click work.
- `buddy desktop off` and `on` each took effect after about 0.3 seconds. The pet came back at the same place in the same size, by the system's list of windows. Nobody looked at the picture.
- While the pet played its animation, at about 4 pictures a second, all its processes together took about 2.7% of one core and 97 MB. That is the processor time that `ps` counted over 60 seconds, and the sum of what `footprint` gives for the app, its three processes of WebKit and `buddy frames`. With every session idle, it was not measured.

Not seen or not tried there: the wave as it moves, several sessions that wait, tmux, the keyboard focus after a click and a second screen.

**In Hyprland**, on 2026-12-27, version 0.56.2 with a configuration in Lua, in a virtual machine with Ubuntu 26.10, without a graphics card, driven by a virtual mouse and keyboard. The events were made up and written with `buddy hook claude`.

| What | State |
| --- | --- |
| Above other windows | Yes, also above one in full screen and on every workspace |
| The mouse | A click between the pixels of the pet reaches the window below, one on the pet does not. After it, keys still went to the window below. |
| The bubble | Opens over the pet and on the side with room, without moving the pet |
| A drag | The reports of the mouse and the places of the pet agree at each step. It moved to a second monitor with scale 1.6 and showed there before it was dropped. When it changes monitors, it was gone for a second or two on this slow machine, because it gets a new surface there. On a workspace without a window, Hyprland ended it as soon as the cursor left the place where the pet had stood. Since then the whole surface takes the mouse while the button is held, and it reached about 220 points. |
| A monitor that is unplugged | The pet went to the one that was left, and back once it returned |
| The menu | Opens with a right click. Size, `Hide for an hour`, which is one of three times by now, `Open at login` and `Quit Buddy` worked. After quitting, no process was left. A click elsewhere closes the menu, and the pet goes on. |
| Started a second time | Brings back a pet that was hidden, and asks if it was turned off |
| `buddy desktop off` and `on` | Hides it and shows it again within seconds |
| `buddy` that is gone | The pet turns gray and says why, and is back after `buddy` is |
| Weston, which has no `wlr-layer-shell`, and X11 | The app says that it cannot float there, and ends |

**On Omarchy**, on 2026-12-27, on a real computer, its user reported that only the pet shows, without a window around it. The [jump to Ghostty](#the-jump) was tried there just before, with a build in which the pet still was an ordinary window.

Not reported from there: a click on the pet as it is now, the bubble, the menu, a drag, what it takes, the tray and suspend.

### In Sway, with a mouse

On 2026-12-31, with Sway 1.9 on Ubuntu 24.04, without a screen and without a graphics card, with a virtual mouse and made-up events. An agent drove it and looked at pictures of the screen. The code was that of `main` with [#169](https://github.com/JinyangWang27/buddy/pull/169), [#170](https://github.com/JinyangWang27/buddy/pull/170) and the darker shade of `glint`.

| What | State |
| --- | --- |
| The menu at the pointer | Opens with a right click, closes by a choice and by a click elsewhere, and opens again. It stayed as it was while sessions began to work, finished and waited, and had the new ones once it was opened anew. Right after a drag, Sway passed on no click until the mouse had moved. |
| An evolution | `Begin Evolution`, `Begin Awakening` and `Begin First Ascension` were each the first item in turn. The first one was seen with its burst and its name. After the last, the item and the star were gone. With another form chosen, the burst played around that one, which stayed. |
| `Play again`, with the code of [#171](https://github.com/JinyangWang27/buddy/pull/171) | Offered three evolutions, the highest first. `Evolution` showed the infant for about a second, then the burst around the evolved look with its name, and about ten seconds later the pet was as before. |
| The submenu `Form` | Offered the forms that the Buddy had. A chosen form whose level was gone was gray and kept its mark. A choice in a terminal while the menu was open showed once it was closed. |
| The star | `glint` and `sprout` as infants at the small size: it could be told from white and from nearly black. |
| `Any size…` | The pet got smaller with a pull down, kept its feet where they were and kept the size after the drop. No bottle was opened. |
| A drag | To another place, into each corner, and onto a second screen. When that screen was turned off, the pet went to the other one, and back once it returned. There, both screens had the same name, so the pet took one for the other and did not go to the bottom right. With scale 2 it was sharp and stood where it was. |
| [Notes](notes.md#where-it-shows) in the bubble | A short one, one of 120 characters and three at once each had one row, with the `…` inside the bubble and `+2 more` in view. With a jump that failed, it was the text, the note and then the gray line. In each corner of the screen, the pet was at the same place in 12 pictures in a row while the bubble opened. |
| A click on the pet | Went to the right window of tmux in foot, twice |
| A reminder | mako showed it, without the note of the session. A click on it opened the bottle. |
| The effects | `glint`, `sprout` and a nearly white pet made for this, at the three sizes, on white and on nearly black, by day, and `glint` and `ripple` at night too: the glow could be told from both. A click on the effects reached the window behind, and one on the pet did not. `buddy look --effects off` and `on` changed the pet and an open `buddy watch` within a second. With less motion set in GTK while the app ran, the wisps stood still, and moved again without it. |

What it took there of one core of an Intel Xeon with 2.3 GHz, at rest and with a release build, over 25 seconds. Without a graphics card, the processor draws everything, so this is more than on most computers:

| Pet | Page and app together |
| --- | --- |
| An infant, without effects | 2.6% |
| A species as `evolved`, with only the glow | 5.4% |
| A species as `ascended-3`, with wisps and motes | 7.1% |
| A pet of one's own as `ascended-3`, whose effects are drawn 10 times a second | 18% |

## Sync

Two Macs synced by themselves through a private repository on GitHub. An event of one arrived on the other within a minute, without a command on either. How long it takes in general has not been measured.

[`buddy sync setup`](sync.md#set-it-up-with-github) worked with a real GitHub account on 2026-12-28. One Mac played both devices, with two data directories: the first run made the private repository, the second one found it, and the Buddy arrived there. Not tried: two computers, a login of `gh` that git cannot use, and the steps without `gh`. Tests use a stand-in for `gh`. That `gh` 2.89 ends with 4 without a login, and names the HTTP status of a failure, was seen with the real program.

## Install

On macOS, a person installed 0.1.0 from crates.io with `cargo install buddy-cli`, in place of an install from a checkout. Before that, `cargo install --git` and an upgrade from the package under its old name were done there too. On Linux, only CI has built it.

At the release of 0.2.0, on 2026-12-26:

| What | State |
| --- | --- |
| The [release workflow](decisions/019-archives-for-each-release.md), on its first real run | Attached all eight files to the release, and their sums are right |
| The archive for Apple silicon, fetched with `gh release download` | Ran on macOS without a question. It carried the attribute `com.apple.provenance`. |
| `brew install JinyangWang27/buddy/buddy` and `brew test`, on a Mac with Apple silicon | Work |
| The archives for Intel Macs and for Linux, and Homebrew on Linux | Not tried by hand |
| A download with a browser, and `cargo binstall` | Not tried |

At the release of 0.3.0, on 2026-12-28:

| What | State |
| --- | --- |
| The release workflow | Attached all twenty files to the release, and their sums are right |
| `npx buddy-pet@latest`, from npm | Installed 0.3.0 on a Linux server with x86-64, in an empty home. Nobody has reported it from a Mac, from a Windows PC or from a Linux computer with a desktop. |
| [The desktop pet by hand](../desktop/README.md#without-nodejs), and a download with a browser | Not tried by a person |
| [Publishing from the workflow](decisions/029-publishing-from-the-release.md), started by hand for this release | crates.io has 0.3.0 from there. npm had 0.3.0 already, published by hand. |

At the release of 0.4.0, on 2026-12-29:

| What | State |
| --- | --- |
| [Publishing from the workflow](decisions/029-publishing-from-the-release.md) to crates.io and npm | Both have 0.4.0 from there. npm refused it at first, because it knew no matching entry for the workflow. After the owner had added one, "Re-run failed jobs" published it. |
| The release pull request | Dropped two passages of `desktop/README.md`, because two pull requests were merged within a minute and release-please had read the page between them. So [look at its whole difference](decisions/019-archives-for-each-release.md#a-release-step-by-step) before the merge. |

[CI](decisions/019-archives-for-each-release.md#what-is-checked-before-the-archives-are-added) installs each of the four archives on a fresh machine as the README says, and runs the first steps there. It does the same with the formula, on macOS and Linux, and with the desktop pet and the npm package, on Windows too.
