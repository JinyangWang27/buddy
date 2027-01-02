# Recovery

What to do when something is wrong, and how to update or remove Buddy. Buddy has no command that repairs or diagnoses by itself, except for [a log that the sync repository holds in another version](#keep-the-log-as-it-is-here). This page says what to look at, and also what is not possible yet.

## See what Buddy knows

| Command | What it tells |
| --- | --- |
| `buddy --version` | The version of the program that your shell finds. Builds from different commits can have the same one. |
| `buddy status` | Your Buddy, its level and which pet is drawn. Without a Buddy, it says if [this device's log has lost events](#a-log-cannot-be-read). It says `incomplete`, names the file and ends with exit code 1 if [an event log cannot be read](#a-log-cannot-be-read). |
| `buddy watch \| cat` | One line per unopened bottle, without the live view |
| `buddy connect claude`, and the same for [each other agent](../README.md#where-it-works) that you use | Whether all hook entries are there. It shows what it would change and asks first, so the answer no changes nothing. |
| `buddy sync status` | Whether sync is set up, when it last worked and why it failed |
| `buddy desktop status` | Whether the [desktop pet](integration-reference.md#the-switch-of-the-desktop-pet) may show, but not whether its app is open |
| `buddy skills` | Which recipes this repository has, and which of them were learned here |

Everything Buddy knows is in its data directory:

| System | Data directory |
| --- | --- |
| macOS | `~/Library/Application Support/buddy` |
| Linux | `$XDG_DATA_HOME/buddy`, or `~/.local/share/buddy` if that is not set |
| Windows, [not supported yet](architecture.md#windows) | `%LOCALAPPDATA%\buddy` |

**If `BUDDY_HOME` is set, it is used instead.** Hooks inherit it from their agent. If your Buddy seems to be gone in one terminal, look at `echo "$BUDDY_HOME"` there first.

## No bottles appear

Go through this in order:

1. **Are the hooks there?** Run `buddy connect claude`, or the same with [the name of your agent](../README.md#where-it-works). It should say "Buddy is already connected". Every Claude Code config directory needs its own entries, see [`CLAUDE_CONFIG_DIR`](agent-integration.md#set-it-up).
2. **Did you allow them?** Codex and Hermes skip hooks until you do, and Buddy cannot see whether you did. In Codex, open `/hooks` and [trust them](agent-integration.md#add-the-codex-hooks). For Hermes, `hermes hooks list` shows which ones are allowed. Start `hermes` in a terminal to [allow the others](agent-integration.md#connect-hermes-agent).
3. **Was the session open before?** Restart it.
4. **Did you wait long enough?** When Claude Code asks for permission, it tells Buddy only after about six seconds without typing.
5. **Does Buddy itself work?** Send it a payload by hand:

   ```sh
   echo '{"hook_event_name":"Stop","session_id":"test","cwd":"/tmp/test"}' | buddy hook claude
   buddy watch | cat
   ```

   A line with `test` should appear. If the hook writes an error instead, that is the reason. The entries that `buddy connect` writes hide such errors, so that they never disturb a session. Only those for Hermes do not. Buddy keeps no record of them. The test counts as a finished turn, and there is no command to take it back. To leave your data alone, try it in a directory of its own:

   ```sh
   (export BUDDY_HOME="$(mktemp -d)"
   echo '{"hook_event_name":"Stop","session_id":"test","cwd":"/tmp/test"}' | buddy hook claude
   buddy watch | cat)
   ```

**The Buddy waves although nothing waits.** After an interrupted turn or a refused request, some agents tell no hook about it. The next prompt or the end of the session clears it, else it stops after 12 hours. Read about the limits of [Claude Code](agent-integration.md#known-limits-of-claude-code), [Codex](agent-integration.md#known-limits-of-codex), [Copilot CLI](agent-integration.md#known-limits-of-copilot-cli), [Qwen Code](agent-integration.md#known-limits-of-qwen-code), [CodeBuddy Code and WorkBuddy](agent-integration.md#known-limits-of-codebuddy-code-and-workbuddy), [QwenWork](agent-integration.md#known-limits-of-qwenwork) and [Hermes Agent](agent-integration.md#known-limits-of-hermes-agent).

**A bottle opens, but the pane does not come.** The [guide](agent-integration.md#jump-to-the-pane) says what each terminal needs. In Rex, that is Remote Control. In cmux, it is Automation mode if you jump from outside cmux. In Terminal, it is [a permission of macOS](agent-integration.md#terminal-and-iterm2). In a terminal that Buddy cannot jump in, the desktop pet brings [only its app](agent-integration.md#other-terminals-on-a-mac) to the front, and only on a Mac. After an update of Buddy, that works from the next event of the session on.

## A log cannot be read

Then every view shows less than there is, and says so. `buddy level`, `buddy open` and `buddy watch` write one line:

```text
buddy level: part of the event logs cannot be read, so this may be incomplete. `buddy status` says more
```

The line of `buddy line` ends in `some logs unread`. In its view, `buddy watch` shows the same above the level, and so does the text beside the pet inside Claude Code. `buddy status` names every file and ends with exit code 1:

```text
buddy status: incomplete, cannot read the event log "….jsonl": Permission denied (os error 13)
buddy status: incomplete, cannot read all of the event log "….jsonl": line 7 is damaged
```

Its other lines come from what could be read. Do not worry if they name no Buddy. `buddy hatch`, `buddy rename`, `buddy species` and `buddy evolve` refuse to do anything until all logs can be read.

**A file that cannot be opened** needs your permission to read it. Give yourself access again, and everything is back. If it is the log of another device, the next sync does that by replacing it.

**The logs are behind a link that leads nowhere.** That happens if the data directory or `events/` is a link to a disk that is not connected:

```text
buddy status: incomplete, cannot read the event logs: the link "/…/buddy" leads to something that is not there, such as a disk that is not connected
```

Connect the disk, and everything is back. An open view goes on by itself. Until then, `buddy hatch`, `buddy sync` and the like refuse. What your agents do meanwhile is not recorded, because Buddy never creates a second history in its place.

If the disk will not come back, remove the link. Then Buddy starts anew. If you sync, what was sent comes back:

- **Only `events/` was the link:** run `buddy sync restore`, as for a log that is gone, see below.
- **The whole data directory was the link:** `device-id` and `sync.json` are gone with it, so `buddy sync restore` says that sync is not set up. Run [`buddy sync git URL`](sync.md#use-a-git-repository) with the same repository again. This device then counts as a new one, and its old log arrives as that of another device, with your Buddy and the sessions.

Buddy can only tell this from a link. If `BUDDY_HOME` names a folder on the disk itself, or the link leads to a mount point that stays as an empty folder, a missing disk looks like a new start.

**A damaged line** is no event any more, for example after an edit or a fault of the disk. A line that merely stops too early is not reported: a crash [interrupted the write](domain-model.md#interrupted-writes) of that one event, and there is nothing to do. Every line stands for itself, so all others still count. Close your agent sessions, make a copy of the file, and delete the line in a text editor that keeps the others as they are. Then Buddy is quiet again. If that line had already been sent, `buddy sync` notices that it is missing, and `buddy sync restore` brings it back, see below. That also takes out the damaged lines.

**If the whole file holds something else**, put a backup in its place, or move the file away. If it is the log of another device, the next sync brings it back. If it is this device's own, whose name is in the file `device-id`, read on.

**This device's own log is gone, cut off or from an old backup.** If you sync, the repository still has every event that was sent, and Buddy refuses to replace that with less:

```text
This device's log was not sent: the repository holds 2 events of this device that its log here lacks. Take them back with `buddy sync restore`.
```

```sh
buddy sync restore
```

This brings the events back and puts those recorded since then after them, so nothing of either is lost. The log from before is kept as `log-before-restore.jsonl` in the data directory. Then it syncs. Read more about [what counts as a loss](sync.md#a-log-that-lost-something).

If more differs than missing events, the command shows that and [asks first](sync.md#before-something-is-replaced).

**If the whole data directory came from an older backup**, the message is another one: the copy `is not the one that was sent from here last`. That is right, because this directory does not know what was sent after the backup. `buddy sync restore` is the way here too, and asks first. If no backup was involved, [look at the causes](sync.md#a-copy-that-is-not-what-this-device-sent) first.

**Do not hatch another Buddy meanwhile.** If yours was in the lost log, `buddy status` says so, and `buddy hatch`, `buddy rename`, `buddy species` and `buddy evolve` refuse:

```text
No Buddy here, but this device's log lacks events that the sync repository holds, and your Buddy may be among them. Take them back with `buddy sync restore`.
```

They go by [what the last sync recorded](sync.md#a-log-that-lost-something) and do not ask the repository. If the copy is not the one this device sent, they say `the sync repository may hold your Buddy`, with the reason. If it is gone for good, `buddy sync off` lets you hatch again.

Without sync, or for events that were never sent, only a backup of your own helps.

### The ID of this device is gone

The file `device-id` in the data directory is missing or damaged. Without it, Buddy does not know which log is its own, neither here nor in the repository. `buddy sync restore` and `buddy sync keep` change nothing then, and say this. Do one of these before your agents record anything, because the next event creates a new ID if the file is missing:

- **Write the ID back.** It is the name of this device's log, `events/<ID>.jsonl`, and of its branch `device/<ID>` in the repository. If there are several, the name of the device in the lines tells which. Put the ID into `device-id`, alone and without quotes, and run `buddy sync`.
- **Or go on as a new device.** Delete `device-id` if it is damaged, and run `buddy sync`. The old log then counts as that of another device, with your Buddy and the level. What the old log held that was never sent is lost if the repository has an older copy, so prefer the first way.

### Keep the log as it is here

If you do want the shorter log, or changed it on purpose, or somebody else changed the copy in the repository:

```sh
buddy sync keep
```

It shows how the two differ and [asks first](sync.md#before-something-is-replaced). Then it replaces the repository's copy with the log here. What only the repository held is gone from there and from your other devices, but the copy is saved on this device as [`copy-before-keep-1.jsonl`](sync.md#keep-the-log-of-this-device). On your other devices, [`buddy status` says](sync.md#a-log-that-was-rewritten) for 30 days that the log was rewritten.

If the host [refuses the push](sync.md#if-the-host-refuses-the-forced-push), nothing has changed there. Allow forced pushes to `device/*`. Without them, Buddy cannot sync at all.

## Sync fails

`buddy sync status` gives the reason in its last lines, and `buddy sync` tries at once.

| It says | What helps |
| --- | --- |
| `Sync is not set up` | [`buddy sync setup`](sync.md#set-it-up-with-github), or `buddy sync git <URL>` with a repository of your own |
| `sync.json is damaged` | The same command as when you set it up. It sets everything up again, and your logs stay. |
| `git was not found` | Install git 2.31 or later |
| `git fetch failed` or `git push failed` | Try `git ls-remote <URL>` in a terminal. Buddy uses the same credential helper and ssh setup, but [no login from environment variables such as `GH_TOKEN`](sync.md#use-a-git-repository). In the background nothing can ask for a password. |
| `its log here lacks` | [`buddy sync restore`](#a-log-cannot-be-read), or [`buddy sync keep`](#keep-the-log-as-it-is-here) if you want the log as it is here. Look first if another device says that [this log was rewritten](sync.md#a-log-that-was-rewritten). |
| `the log here may lack events` | `buddy sync`. It [compares the two](sync.md#between-two-syncs) and says which case it is. |
| `but some are not there equally often` | `buddy sync restore` or `buddy sync keep`. [Nothing is lost](sync.md#lines-that-only-repeat-an-event). |
| `the ID of this device is gone` | [Write it back](#the-id-of-this-device-is-gone) |
| `the log here was changed since this device sent it` | `buddy sync restore`, if you want back what was sent. Otherwise [`buddy sync keep`](#keep-the-log-as-it-is-here). |
| `the repository's copy of this device's log` … `Possible causes` | [Look for the cause first](sync.md#a-copy-that-is-not-what-this-device-sent). `buddy sync restore` takes the repository's version, [`buddy sync keep`](#keep-the-log-as-it-is-here) the one here. |
| `(non-fast-forward)`, `protected branch` or the like after `git push failed` | The host [forbids forced pushes](sync.md#if-the-host-refuses-the-forced-push) to this branch. Allow them for `device/*`, because every sync needs them. |
| `there is no terminal to ask in` | Run the command in a terminal, or [agree in advance](sync.md#before-something-is-replaced) with `--yes` |
| `changed after you were shown the difference` | Look at the new numbers and run the command again |
| `The local repository seems damaged` | `buddy sync git <URL>` with the same address builds it again. Your logs stay. Until then, the log it names does not arrive, or nothing is sent if it is this device's own. |
| `the copy of this device's log cannot be read`, without that | Something else is on the branch `device/<ID>` of this device. Look at it in the repository. [`buddy sync keep`](#keep-the-log-as-it-is-here) replaces it with the log here, after asking. If that does not work, [delete the branch by hand](sync.md#if-the-branch-may-not-be-deleted). |
| `cannot read the event log` | If it is this device's own, [get access to the file](#a-log-cannot-be-read). If it is the log of another device, something else is in its place, such as a folder. Move that away, and the next sync brings the log back. |
| `skipped the log of …` from `buddy sync`, `The log of … was skipped` from the status | The log of that device was not taken in, with the reason. [All others were synced](sync.md#a-log-that-is-skipped). |

Nothing is lost while sync fails. Events stay on the device, and the [next sync that works](sync.md#syncing-by-itself) sends them.

**Stop syncing on one device** with `buddy sync off`, on that device. Logs that arrived stay there, and its own stays in the repository and on the other devices.

**The address was that of another repository**, for example after a typing error. Run `buddy sync off` on each device that was set up with it. Then delete the branch `device/<ID>` of each in that repository, with `git push <URL> --delete device/<ID>`. If the repository was empty, Buddy has also put [`main`](sync.md#the-default-branch) there, so your own first push of `main` is rejected. Delete that too, or replace it with `git push --force <URL> main` from your project if the host does not let you delete it. If nothing else is in the repository, you can also delete it and make it anew. Then set up sync with the right address.

**Make the others forget a device.** There is no command for this. Once that device has stopped syncing, you can delete its branch in the repository with `git push <URL> --delete device/<ID>`, in an older repository perhaps only after [making another one the default](sync.md#if-the-branch-may-not-be-deleted), but devices that have its log keep it. Delete the file `events/<ID>.jsonl` there too. Its XP goes with it, and also the Buddy if it hatched there.

**Two devices with the same data directory**, for example after copying one to a new computer, count as one device. The one that syncs later is told that [the copy is not the one it sent](sync.md#a-copy-that-is-not-what-this-device-sent), and after `buddy sync restore` there, the other one is. To part them, do this on the new one:

1. Run `buddy sync restore` and agree. It sends what was recorded there, which is nowhere else.
2. [Start over](#start-over), and set up sync again. It is a device of its own then.

The old one is told once more that the copy is not the one it sent. Run `buddy sync restore` there too, and it has the events of both.

## Another command is running

A command that finds another one at work waits for a moment, most of them for up to five seconds. Then it changes nothing and says one of these. Try again after a moment.

| It says | What runs |
| --- | --- |
| ``another `buddy hatch`, `buddy rename`, `buddy species` or `buddy evolve` is running`` | One of them, in another terminal |
| ``another `buddy look` is running``, ``another `buddy pet add` is running`` or ``another `buddy learn` or `buddy forget` is running`` | That command, in another terminal |
| ``another `buddy tokens` is at work`` | Usually `buddy tokens on`, which waits for ccusage, in another terminal. `buddy tokens off` waits for it for over a minute, and a second `buddy tokens on` not at all. |
| ``another `buddy sync` is running`` | A sync, which may have started by itself |
| ``events are being added to this device's log all the time`` | Agents, so often that `buddy sync restore` never got its turn |
| `` `buddy sync restore` is replacing this device's log `` | That command |

A hook can also say `panes.lock is busy`. You only see that if you run one by hand. [Its session](architecture.md#data-directory) keeps the pane it had.

## A recipe does not run

`buddy run` says why on stderr, and the [exit code](skills.md#what-a-run-does) tells it too.

- **3, not learned here.** Run `buddy learn <name>` in a terminal, in this repository. Another clone, a repository that was moved, and another `BUDDY_HOME` each need it once.
- **3, `recipes.json` is damaged or from a newer version.** Update Buddy if an older one runs here. Otherwise delete `recipes.json` in the [data directory](#see-what-buddy-knows). That forgets all recipes on this device, and you learn them again.
- **4, another definition.** Somebody changed the file, or this worktree has another one. `buddy learn <name>` shows the old and the new one.
- **4, the program leads to another file.** Often an update of that program. `buddy learn <name>` shows where it led and where it leads now.
- **5, `.git` names a repository that does not list this folder.** A worktree that was moved by hand is repaired with `git worktree repair`.
- **6, the program is no longer where it was.** `buddy learn <name>` looks it up again.
- **8, the time limit.** Raise `timeout_seconds` in the definition, which has to be learned again, or run the command itself to see what hangs.
- **2, no answer.** Run the command of the definition yourself. The [skill says what it does not understand](skills.md#what-it-reads).

If Buddy was killed with SIGKILL, the program it had started goes on until it ends by itself.

## The pet inside Claude Code is only a line of text

| Line | What it means |
| --- | --- |
| `buddy not found, install it or set its path in /config` | The mod found no program on the `PATH` or at `~/.cargo/bin/buddy`. Install it, or set the full path in `/config`. The mod tries again at least once a minute. The band says this only for the first minute and is then empty, while `/pet` still says it. |
| `` `buddy frames` stopped, trying again (is buddy up to date?) `` | The program ran, but did not work with the mod. [Update](#update) both. To see its error, run `buddy frames \| head -1` in a terminal. |
| `waking up` | The mod is waiting for the program to start. Only the pane says this. If it stays for more than ten seconds, another line of this table takes its place. |
| `some logs unread` | Part of the event logs [cannot be read](#a-log-cannot-be-read). |
| How many sessions wait or work | All is well. There is too little room, or `/pet-picture` has hidden the picture. |
| Nothing at all | `/pet-band` may have hidden the band, use it again. Or the program is missing, see the first line. |

VS Code and mobile apps always show one line.

These lines appear for a few seconds as a toast, or as the answer to `/pet-open`:

| Line | What it means |
| --- | --- |
| `Claude Code refused these commands of Buddy: …` | Claude Code has commands of its own with these names. The pet and Buddy's other commands work. |
| `Went to a guessed pane, which can be the wrong one.`, and ` · guessed pane` after the text of a bottle in `buddy watch` | The session is one of Codex or Hermes. For Codex, Buddy took [the pane of the one Codex process in its folder](agent-integration.md#the-pane-of-a-codex-session), and for Hermes [that of the terminal which shows the session by Hermes' own notes](agent-integration.md#the-pane-of-a-hermes-session). |
| `Rex did not bring its pane to the front. Is Remote Control on in its settings?` | See what [each terminal needs](agent-integration.md#jump-to-the-pane). For a guessed pane, the line says `the guessed pane`. |
| `Its terminal did not bring the pane to the front.` | The same. Terminal needs [a permission of macOS](agent-integration.md#terminal-and-iterm2). Or the tab is closed. |

## A new feature is missing

Your shell or the hooks may start another `buddy` than you think.

1. `which -a buddy` lists every one on your `PATH`. The first counts. `cargo install --list` tells where the one from cargo came from.
2. `buddy connect claude` and the same for each other agent show if the hooks run one at another path, and offer to change that. Codex then wants its hooks trusted again, and Hermes asks about each of them again.
3. Programs that already run stay old. Close `buddy watch` and open it again, and restart Claude Code sessions with the mod.

## Update

**The program**, in the way you installed it. `which buddy` says where it is:

| Installed with | Usually at | Update |
| --- | --- | --- |
| npx | `~/.local/bin/buddy` | `npx buddy-pet@latest` |
| Homebrew | `/opt/homebrew/bin/buddy`, on an Intel Mac `/usr/local/bin/buddy` as a link, on Linux `/home/linuxbrew/.linuxbrew/bin/buddy` | `brew upgrade buddy` |
| cargo | `~/.cargo/bin/buddy` | `cargo install buddy-cli`. If you used `--git` or `--path`, the same again. |
| [By hand](../README.md#1-install-the-program) | `/usr/local/bin/buddy`, which is no link | The same commands again, with the new version |

**[The mod](agent-integration.md#update-the-mod)** in Claude Code:

```sh
claude plugin marketplace update buddy
claude plugin update buddy@buddy
```

Then restart open sessions and `buddy watch`. A [strip](agent-integration.md#the-strip) that a version up to 0.5.0 opened closes after its sessions, or with `q`. Your data stays. If the program is now at another path, run `buddy connect` again. **With Homebrew on Linux, that is so after each upgrade**, because the hooks name the folder of one version. Until then, they do nothing once Homebrew has removed the old one. Codex and Hermes ask you about changed hooks again. On macOS, they name the link that Homebrew keeps.

**[The desktop pet](../desktop/README.md#install)** is updated by `npx buddy-pet@latest`, whichever way it was installed. Homebrew and cargo do not update it. From 0.6.0 on, [`Check for updates…`](../desktop/README.md#updates) in its menu does it by a click on a Mac, together with a `buddy` in `~/.local/bin`. On Linux and Windows, that gives you the command. Without Node.js, take [the commands by hand](../desktop/README.md#without-nodejs) with the new version.

## Two installs

If you installed Buddy with cargo and with Homebrew, or in any two ways, both stay, and an update renews only one.

- **In your shell**, the one that comes first in the `PATH` runs. `which -a buddy` lists them in that order. That is `~/.local/bin/buddy` for npx, `~/.cargo/bin/buddy` for cargo, usually `/opt/homebrew/bin/buddy` for Homebrew on a Mac with Apple silicon, and `/usr/local/bin/buddy` by hand.
- **The hooks** run the one that you used for `buddy connect`, with its full path, whatever comes first in the `PATH`. `buddy connect` with the other one, for each agent, shows the change and asks.
- **The mod** takes the first one on the `PATH` of Claude Code, unless `/config` names another.
- **Your Buddy is the same**, because all of them use the same [data directory](#see-what-buddy-knows).

It is best to keep one: [remove the program](#remove-everything) in the way you do not want, only step 6 there, and then run `buddy connect` again for each agent.

## The level fell after an update

**Nothing was lost.** Since [rule set 2](progression.md#rule-set-2), some things no longer earn XP: turns under 5 seconds, turns whose beginning is not in the log, what goes beyond the limits of one day, and bottles whose turn or answer does not count or had another bottle that did. The rules hold for old events too, so a level can fall once with the update. All events are still in the logs. `buddy level` says what was not counted and why.

Until all your devices have the same version, they can show different levels. If `buddy level` does not explain it, see whether [a log cannot be read](#a-log-cannot-be-read).

## The pet is small after an update

**Nothing was lost.** After 0.6.0, a species is drawn as an infant until you evolve the Buddy, whatever its level is. `buddy level` says what is ready, from level 10 on. `buddy evolve` takes one step, and the first one brings back the look of 0.6.0. Below level 10, it stays an infant until then. A pet of your own keeps its look. [Evolution](evolution.md#ready-and-evolved) says more.

## Start over

A Buddy hatches once. It can [become another species](domain-model.md#another-species) a single time, from level 10 on, and [`buddy look`](agent-integration.md#one-look-for-every-view) shows another one on this device at any time. There is no command to undo that change, to let the Buddy go or to set the level back. The only way is to delete the data directory, and that deletes everything on this device: the history, the level, the Buddy, the device's name and sync settings, the pets you put into `pets/`, the recipes it learned, and the [notes](notes.md#the-file) in `notes/`. These are all of them if you never chose a folder, and otherwise those from before you did.

**Before you delete anything**, copy the folders `events/`, `pets/` and `notes/` to a place outside the data directory, unless you are sure that you want to lose them.

**What comes back by itself** is only what the sync repository still holds. `buddy sync git <URL>` fetches the log of every device that has a branch `device/<ID>` there, also the one this device had before. With them come the history, the level and the Buddy. This device then counts as a new one. `pets/`, `notes/` and the settings of the device are never in the repository.

**What does not** is a log whose branch is gone, or all of them if the repository is lost. Each device sends only its own log, never one it received. So a copy on another device does not reach you through a sync, not even with a new repository.

**By hand**, such a copy still helps. Copy the missing `<ID>.jsonl` files from `events/` of your backup or of another device into `events/` in the new data directory. Leave out the file `device-id`, and never replace a file that is already there. Buddy reads them at once, but does not send them, so do this on every device that lacks them.

**To be rid of it everywhere**, run `buddy sync off` on every device, delete the repository, and then delete the data directory on every device.

Close `buddy watch` and agent sessions first, because every event writes the directory again.

## Remove everything

1. Remove the hook entries, for every config directory you connected:

   ```sh
   buddy disconnect claude
   buddy disconnect codex
   buddy disconnect copilot
   buddy disconnect qwen
   buddy disconnect codebuddy
   buddy disconnect workbuddy
   buddy disconnect qwenwork
   buddy disconnect hermes
   ```

   If you put `buddy line` or `buddy usage` into the status line of Claude Code, take it out of `statusLine` in its `settings.json` yourself. Without the program, `buddy usage --tee | ` leaves the command behind it without input.

2. Stop syncing:

   ```sh
   buddy sync off
   ```

3. Remove the mod:

   ```sh
   claude plugin marketplace remove buddy
   ```

4. Close `buddy watch`, [remove the desktop pet](../desktop/README.md#remove-it) if you have it, and restart your agent sessions. Open ones may still use the old hooks.
5. Delete the [data directory](#see-what-buddy-knows). This deletes the history, the level and the Buddy on this device, and your own pets and [notes](notes.md#the-file) in it. So copy `notes/` first if you want to keep it. Copies in the sync repository and on other devices stay, but [only those in the repository come back by themselves](#start-over). Delete the repository yourself if you do not need it.
6. Remove the program:

   ```sh
   cargo uninstall buddy-cli
   ```

   With npx, it is `npx buddy-pet@latest remove`, which also does the first step. With Homebrew, it is `brew uninstall buddy`, and then `brew untap JinyangWang27/buddy`. If you installed it by hand, it is `sudo rm /usr/local/bin/buddy`.

Do the first step before the last. Without the program, delete the entries by hand: those whose command runs a program called `buddy` with `hook` and the name of an agent, such as `hook claude`, with or without `2>/dev/null || true` at the end. If its path holds spaces or other special characters, it stands in quotes, as in `'/My Tools/buddy' hook claude 2>/dev/null || true`. Entries that stay do no harm if `buddy connect` wrote them, because they ignore a missing program. Hermes only writes a line to its log.

What stays: the backups `settings.json.buddy-backup`, `hooks.json.buddy-backup`, `buddy.json.buddy-backup` and `config.yaml.buddy-backup` beside the settings, Copilot's `hooks/buddy.json` without any hooks, in Codex's `config.toml` the record that you trusted the entries, and in `shell-hooks-allowlist.json` of Hermes the record that you allowed them.

## An install from before 0.1.0

This is only for those who installed Buddy before its first release.

**cargo refuses because `buddy` already exists.** The package was called `buddy` before it became `buddy-cli`. Remove the old one, then [install](../README.md#install) again. Your data stays.

```sh
cargo uninstall buddy
```

**The mod or a checkout cannot be updated.** The repository was [converted](decisions/013-sha-1-objects.md) on 2026-12-25, and copies from before that belong to the old one. Clone a checkout again. For the mod, remove the marketplace and add it again, once:

```sh
claude plugin marketplace remove buddy
claude plugin marketplace add JinyangWang27/buddy
claude plugin install buddy@buddy
```

This resets what the mod saved, such as its options and whether the band or its picture is hidden. Buddy's own data is not touched.
