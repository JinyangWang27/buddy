# 043 — One click updates the pet, the program and the mod

**Status** Accepted. Extends [decision 034](034-updates-on-a-click.md). How the pet replaces itself, and what it checks before that, stays as it is there.

`Check for updates…` updated the app on a Mac, and a `buddy` that a download had brought. Whoever has the program from cargo or Homebrew got a command, and nobody heard of [the mod](../agent-integration.md#update-the-mod). So three parts of one Buddy had three ways to be updated, and only one of them was a click.

## Who decided

**The owner, on 2027-01-02:** that the click also updates the program and the mod, and that it is this button for users, without a script for whoever follows `main`.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page.

## Decision

1. **Still only a click asks, and one question names everything before anything is updated.** The pet asks GitHub for the newest release, `buddy` for its version, and Claude Code whether the mod is installed for the user. Then it lists what it would update, with who does it and that cargo takes some minutes and brings the program from crates.io.
2. **The pet goes first, and the new one has the rest updated.** So the part that takes long and can fail runs in the newest version, and nothing of it has to be undone if the new app does not start.
3. **The old app leaves a file for the new one**, `update.json` beside the settings. It holds the version and the words `program` and `mod`, and never a command. Each start takes the file away first, and only the start by the update goes by it, if it is for its own version. Anything else in it counts as no file. An older pet leaves none, so the new one asks.
4. **Who brought a program updates it.** For cargo, that is `cargo install buddy-cli --version … --locked --root ~/.cargo`, and for Homebrew `brew upgrade buddy`. The pet starts them only if they then renew the very file that it runs: the one in `~/.cargo/bin`, or a link that Homebrew keeps in its `bin` or `opt`. A link of the user's own counts if it leads to one of these, and not if it leads to the folder of one version, which the next one removes. cargo is told the folder of that file with `--root`, because `CARGO_INSTALL_ROOT`, `CARGO_HOME` or its settings can name another one, and the command to copy tells it too. The pet takes the `cargo` or `brew` that lies beside the `buddy` it installed, and only without one the first on the `PATH`, where a cargo of Homebrew can come before that of rustup. It touches no other program, such as a link to a build of the user's own or the folder of one version in the settings. Of these it says that they stay and what the user can do, and offers the mod all the same.
5. **Only the new version counts as done.** The pet asks `buddy --version` again, however the command has ended, and names the version that it hears. Homebrew can fail although the new program is there, for example when it tidies up. It can also end well and have nothing, because [its formula is written after the release](../../packaging/homebrew/README.md#after-each-release). By itself, it also looks for new versions only once a day, so the pet sets `HOMEBREW_AUTO_UPDATE_SECS` for that one command. Then the stream begins anew with the new program, as with `Restart` in the menu. A note that is being typed stays.
6. **Claude Code updates the mod**, with `claude plugin marketplace update buddy` and then `claude plugin update buddy@buddy --scope user`. If the first one fails, the second would find nothing new and say that all is well, so it is not run. Open sessions need `/reload-plugins`, which the pet says.
7. **The pet never says that the mod is old.** Its version is that of a commit, and nothing on the device tells whether there is a later one. If all else is the newest, the pet says so and offers `Update the mod`.
8. **Each step stands alone.** One that fails stops no other. In the end, one line says what was updated, or a window what was not, with the last error of the program and the command to copy. A `buddy` that does not say its version is left alone, and the pet says so. It names the command of npx only for a download, because that would put a second `buddy` beside one of cargo or Homebrew.
9. **The pet can be used meanwhile.** The item in the menu shows the step and takes no click. cargo has half an hour, and each step of the mod five minutes.

## Why this is not two owners of one file

Decision 034 left the program of cargo and Homebrew alone, because two owners of one file would be a mess at the next upgrade. That still holds: the pet writes none of their files. It starts their own command, as the user would in a terminal. They keep their records, and the next upgrade finds what it expects. `~/.local/bin/buddy` still changes together with the app.

## Who is asked now

Before, it was only GitHub, by `curl`. Each of these is still asked only after the click, and all but the first and the list of plugins only after `Update`:

| Program | When | Whom it asks |
| --- | --- | --- |
| `curl` | At the click, and for the new app | GitHub |
| `claude` | At the click, for the list of plugins. Then for the mod | The list is on the device. For the mod, GitHub |
| `cargo` | For a program from cargo | crates.io, or the registry that the user has set in its place |
| `brew` | For a program from Homebrew | Homebrew's own servers, and GitHub for the formula and the program |

What these programs send by themselves is up to them and to how the user has set them. The pet gives them nothing about Buddy beside the version it wants. It starts them with the variables that it has itself and the `PATH` of its processes.

## By system

| | The pet | The program | The mod |
| --- | --- | --- | --- |
| macOS | By the click | By the click | By the click |
| An app that cannot replace itself, and Linux | The command of npx | By the click, once the pet is the newest | The same |
| Windows | The command of npx | The command. Windows lets nobody replace a program that runs, and the pet runs it all the time | By the click, once the pet is the newest and with a `claude.exe` |

On Windows, Claude Code from npm is started by a script, `claude.cmd`. The pet does not look for that one, so it offers nothing for the mod there.

With Homebrew on Linux, the hooks name the folder of one version. So the pet says that `buddy connect` has to run again, in a window that stays until it is closed. It does not do that itself, because `buddy connect` shows a change to the settings of an agent and asks.

## What was not chosen

- **To do the rest before the pet.** The user would wait for cargo before anything happens, and a later step could fail after the program has changed.
- **To keep the commands in the file.** Whoever can write there could then have the pet run anything.
- **To go on at the next start of any kind**, if the new app was not started by the update. cargo would then run at a login, long after the click.
- **To compare the commit of the mod with that of the repository.** It would be one more question to GitHub, and it would call the mod old after each commit that changed something else.
- **Every config folder of Claude Code.** Nothing tells which there are. The pet takes the default one, or that of `CLAUDE_CONFIG_DIR` if it was started with it.
- **To update the rest although the app could not be replaced.** The pet then says that nothing was updated and why, which is easier to understand than half of it.

## Consequences

- **These have to stay as they are:** the name `update.json`, its two fields and its words, because one version writes them and a later one reads them. With a word that it does not know, the new app asks again.
- **If the pet is quit meanwhile, cargo ends with it, and Homebrew and Claude Code go on.** cargo changes nothing until all is compiled. It writes to the pet, so it ends with the next line that nobody reads. Homebrew takes the link to the old version away before it sets the new one, and must not be stopped in between. So both have a process group of their own on macOS and Linux, because launchd ends that of an app that it opened at login, and write into files without a name, because Homebrew gives up when nobody reads it. They finish the step that they have begun. The next click finds what is left.
- **A step that takes too long is ended.** With Homebrew and Claude Code, that is all that they have started, by their group. Of cargo it is only cargo itself. A compiler that it has started ends by itself and installs nothing.
- **A build with `--git` or `--path` is replaced by the release** as soon as the release has a higher version. Both are `buddy-cli` to cargo. The question says that the new one comes from crates.io.
- **If the app cannot be updated for good**, as on a macOS that is too old for it, the program and the mod need their commands.
- The tests have scripts in the place of cargo, Homebrew and Claude Code, and no way to the real ones. [`desktop/tests/update.sh`](../../desktop/tests/update.sh) goes the whole way on a Mac in the workflow: the app, then cargo and the mod, a cargo that fails, and the mod alone.
