# Sync

**One transport exists: a git repository. Set it up once, then Buddy syncs by itself.** Tests cover two devices and one repository on the same disk. Two real devices [have synced](tried-live.md#sync) as well.

## Set it up with GitHub

From version 0.4.0 on, one command does it, the same on every device:

```sh
buddy sync setup
```

It uses `gh`, [GitHub's own program](https://cli.github.com), with the account that is signed in there, and looks for the repository `buddy-events` of that account.

| It finds | What happens |
| --- | --- |
| No such repository | It asks, makes a private one and syncs with it. This is the first device. |
| A private one, empty, with logs of Buddy or with only [its default branch](#the-default-branch) | It says how many devices have a log there, asks, and syncs with it |
| One that is not private, that holds something else, or that has moved to another name or owner | It refuses and changes nothing. To use such a private one all the same, there is [`buddy sync git`](#use-a-git-repository). |
| No `gh`, or no login in it | It writes down the steps, with `gh` and by hand, and ends with exit code 1 |
| That sync is set up here already | It says with what, and syncs once. It neither asks nor needs `gh` for that. |

Before the question, it says what the repository will show. Only `y` or `yes` agrees. `--yes` agrees in advance, and without a terminal nothing happens without it. Buddy checks only here whether a repository is private, not later and not for `buddy sync git`.

**If one of your devices already syncs with a repository of another name,** use that one on the others too, with [`buddy sync git`](#use-a-git-repository). `buddy sync setup` does not find it and would make a second one, and the two groups of devices would not see each other.

**On a second device, run it before you hatch.** Your Buddy then arrives with the first sync. If you have hatched there already, [the earlier Buddy counts](decisions/011-identity-from-the-event-logs.md) on both.

**`gh` only finds and makes the repository.** The sync itself is that of [a git repository](#use-a-git-repository), so git needs a login of its own. The address is the kind that `gh` is set to, `https://` or ssh. `gh auth login` usually sets up git too. If git cannot get in, the command says so. The repository is there and remembered then, so do what it names and run `buddy sync setup` again:

- With `https://`, `gh auth setup-git` lets git use the login of `gh`. It changes your git settings, so Buddy leaves that to you.
- With ssh, `ssh -T git@github.com` shows whether GitHub knows the key of this device.

If the repository is gone or was the wrong one, run `buddy sync off` first. Then the command looks again.

**If GitHub refuses to make the repository,** there usually is one of that name that the login of `gh` may not see. `gh auth refresh -s repo` lets it see your private repositories.

A login of `gh` in `GH_TOKEN` or a variable like it does not count, for the reason [below](#use-a-git-repository).

## Use a git repository

Create an empty private repository, for example on GitHub. It must allow [forced pushes](#if-the-host-refuses-the-forced-push) to `device/*`, as new repositories usually do. Then run this on every device:

```sh
buddy sync git git@github.com:you/buddy-events.git
```

This remembers the repository and syncs. The first device that sends something also gives an empty repository [a default branch](#the-default-branch). From then on, Buddy [syncs by itself](#syncing-by-itself). These commands exist for the rest:

| Command | What it does |
| --- | --- |
| `buddy sync setup` | Finds or makes [a repository on GitHub](#set-it-up-with-github) and uses that |
| `buddy sync status` | Says [how sync is doing](#what-buddy-sync-status-shows) |
| `buddy sync` | Syncs at once. Receives the logs of the other devices, sends this device's log and says so in one line |
| `buddy sync git <URL>` | Uses another repository, and forgets what was fetched from the old one. With the same address, it builds the local repository again. |
| `buddy sync restore` | [Takes back](#a-log-that-lost-something) what the repository holds of this device's log and the device lacks, then syncs. [Asks first](#before-something-is-replaced) if more than that differs, so a script needs `--yes`. |
| `buddy sync keep` | [Replaces](#keep-the-log-of-this-device) what the repository holds of this device's log with the log here. Always asks first. |
| `buddy sync off` | Forgets the repository. Logs that arrived stay on the device, and the repository stays as it is. |

Buddy runs your own `git`, version 2.31 or later, with your credential helper and ssh setup. Git itself does not ask for a password, neither in the terminal nor in a window of an askpass program. A sync without access fails, so set it up first. Two others may still ask. A credential helper can open a window of its own. `ssh` opens none (from OpenSSH 8.4 on), but it can ask in the terminal for the passphrase of a key or whether to trust a host, until the [time limit](#the-git-transport). An ssh agent and a known host avoid that. The address may be `https://`, `ssh://`, `user@host:path`, `file://` or a local path.

Sync signs in as the device, the same from every session. A login in the environment of one terminal or agent session is therefore not passed on to git: `GH_TOKEN`, `GITHUB_TOKEN`, `GH_ENTERPRISE_TOKEN` and `GITHUB_ENTERPRISE_TOKEN`. The credential helper of `gh` prefers these, and a sync started from such a session would sign in as an account that may not see the repository, which GitHub reports as "not found". If such a variable is your only login, use an ssh address, or store a login with `gh auth login` or another credential helper.

A failure of these commands is one line on stderr and exit code 1. Lines about logs that were skipped can come before it. `buddy sync status` writes its answer to stdout also when it [ends with 1](#what-buddy-sync-status-shows). A log of another device that is refused is named on stderr by `buddy sync` with the reason, and [the rest still syncs](#a-log-that-is-skipped).

## Syncing by itself

There is no service, and nothing is installed. Hooks send, views receive. [Decision 008](decisions/008-who-runs-sync.md) gives the reasons.

- **Sending** When a hook records an event, a bottle is opened with `buddy open` or in `buddy watch`, a Buddy hatches, is renamed, changes its species or evolves, or [`buddy tokens`](tokens.md#a-lifetime-of-tokens) stores a day, Buddy starts a sync in the background. The hook does not wait for it, and it cannot fail because of it.
- **Receiving** While `buddy watch` or `buddy frames` runs, it starts a sync when the last one is 30 seconds old. All views on a device share one record of the last sync, so ten Claude Code sessions sync as often as one. Without a view, nothing is fetched until this device sends something. Every sync does both.

| Pause | Length |
| --- | --- |
| Before the first sync for a new event | None, or the rest of the next one |
| Between a sync and the next one for a new event | 3 seconds |
| Between syncs while a view runs | 30 seconds |
| After failures | 30 seconds, then twice as long each time, up to 10 minutes |

A background sync is another run of the same binary with a hidden command. It holds none of the pipes of the hook, prints nothing and has no terminal. So neither git nor ssh can ask anything in the middle of your work. What needs an answer fails instead, and the status tells why. A credential helper can still open a window of its own.

**One at a time** A request is an empty file, `sync.wanted`. A sync removes it before it reads the log, so an event recorded later asks again. Any number of requests during a sync make exactly one more follow. One background process holds `sync-background.lock` and does them all. Others that start meanwhile end at once.

**Without a network** An event is recorded as always and stays requested. The background process waits for the pauses after a failure and tries again, for about 15 minutes in total. Once the pause is 10 minutes long, it ends. After that, the next event or an open view tries again, but only when the pause is over. A sync by hand never waits for a pause, and the pauses start over if it fails. An event that it could not send is tried again in the background. If you interrupt it, the last result still counts.

**If the background process is killed** A process that is ended at once, or a machine that restarts, forgets the request it was working on. Nothing runs then that could remember it, so nothing is kept for that case. The next event or the next open view on this device sends the whole log, and the event with it.

### What `buddy sync status` shows

```text
Sync is set up with github.com:you/buddy-events.git.
It last worked 12m ago.
The latest attempt failed 1m ago: git fetch failed: Could not resolve host: github.com
```

The last line appears only if the latest attempt failed. The address is shown without its login. One more line appears if this device's log [lost something](#a-log-that-lost-something) or the copy [is not the one it sent](#a-copy-that-is-not-what-this-device-sent), also if [only the next sync can tell](#between-two-syncs). It goes by the same record as `buddy status`, `buddy hatch`, `buddy rename`, `buddy species` and `buddy evolve`, so they never disagree. It says that the log `was not sent` if the last sync held it back, else that it `needs attention`. There is one more line for each log that was [skipped because of a fault on this device](#a-log-that-is-skipped). The exit code is 0 if sync is set up, the latest attempt worked or none was made yet, and none of these lines appears. Otherwise it is 1. If the last sync held the log back, but nothing is missing any more, a line says so and the exit code is 0. If `buddy status` names a [log that was rewritten](#a-log-that-was-rewritten), a last line points there. That is no fault and leaves the exit code alone. Logs that were refused for what the repository holds are not mentioned here, only by `buddy sync`.

## What syncs

Only copies of the logs in `events/` in the [data directory](architecture.md#data-directory). Each device writes one file there, named after its device ID. Never sync the whole data directory. It holds the device ID, and two devices with the same ID would write to the same file. It also holds the device name, which reaches other devices only [inside events](#labels), the address of the repository, the record of the last syncs, and the terminal panes of this device's sessions, which mean nothing elsewhere. After [`buddy tokens on`](tokens.md#a-lifetime-of-tokens), the log also holds how many tokens you used each day. [The names of your sessions](agent-integration.md#name-your-sessions) are there too, and they are to stay on this device.

## Why copying files is safe

- Each file has a single writer, so there are no conflicting edits.
- State is the union of all files, in any order.
- Duplicate event IDs count once, so repeated or overlapping copies are harmless.
- An incomplete final line waits until the rest arrives. Buddy reads a file again when it is replaced or shrinks.

The [merge rules](decisions/004-event-logs.md#merge-rules) are the contract every transport relies on.

## Labels

Buddy never records the host name. Each device has a name instead, which its events carry as `device_label`. By default it is `device-` and the first four characters of the device ID. `buddy device-name <NAME>` sets another one, and `buddy device-name` prints it.

Logs from before this rule still hold the host name. Buddy does not rewrite them on the device. **Every transport must therefore follow one rule: what leaves the device carries the current device name in every line, also in lines written earlier.** So a transport sends a copy of this device's log with the label replaced, never the log itself. `exchange` in `sync` makes this copy for every transport.

On the device itself, `buddy watch`, `buddy open` and `buddy frames` follow the same rule when they show a bottle. An event of this device appears under its current name, whatever its line says. An event of another device appears under the name it carries. The name is read again each time, so a new one shows with the next bottle you open and, inside Claude Code, within a second.

The name of each session's working directory still travels with the log. Every device that receives the log can see it, and so can the provider of the transport. That is accepted for a private repository of the user's own.

## A species that another device does not know

**Update Buddy on every device before you hatch a dragon.** Versions before the dragon skip such a hatch:

- They say that there is no Buddy yet, and show a sprout without a name. `buddy hatch` there hatches a second Buddy.
- **Nothing is lost.** They take in the log with the dragon like any other, and neither change it nor send it back. The sessions, the bottles and the level are right.
- After the update, the dragon is the Buddy there too, because the earliest hatch counts. A second Buddy that was hatched later, and any name it got, count for nothing.

Since the dragon, a species of a newer version is no such problem: the Buddy keeps its name, is [drawn as a sprout](domain-model.md#the-buddy), and `buddy status` says that a newer version may know it.

**A Buddy that [becomes a dragon later](domain-model.md#another-species) is no such problem either.** A version that does not know the change goes on showing the species before.

## The contract of a transport

A transport does three things. It **lists** the devices whose logs the other side holds, **reads one** of these logs, and **sends** a copy of this device's log. Of a log that cannot be read, it also hands over the file as it is, so that [`buddy sync keep`](#keep-the-log-of-this-device) can save it. Everything else is the same for all of them and happens in `exchange`.

**The copy of a device's log on the other side only grows.** No sync takes an event out of it, whatever happened to the log on the device.

The order is:

1. List the devices. One counts only if its ID is a UUID in lowercase and not this device's own. This device's log is never taken from a transport here, only by `buddy sync restore`. With more than 64 other devices, stop before any log is read.
2. Read the logs one at a time, so that only one is in memory. Refuse one above 32 MiB.
3. Keep only complete lines that are JSON objects written by that device. A log without any such line is refused.
4. Replace `events/<device-id>.jsonl` as a whole, and only if it differs or cannot be read. A log the transport no longer has stays on the device. If a log cannot be taken in, in this step or before, [skip it](#a-log-that-is-skipped) and go on.
5. Compare this device's log with the copy of it on the other side. If the log does not begin with all events of that copy, [send nothing](#a-log-that-lost-something), and say [whose copy it is](#a-copy-that-is-not-what-this-device-sent) if the transport can tell copies apart. If the copy cannot be read, fail.
6. Send a copy of this device's log. The transport replaces the one that was compared, and no other. The new one holds only its own complete lines, each under the [current name](#labels). All other fields keep their values exactly as written, also those this version does not know. Only their order may change, and of a field that appears twice the last one counts. The same log and name always give the same bytes. A copy above 32 MiB is not sent, and the command fails.

Nothing received becomes a command or a file path, except for a device ID that passed step 1. `sync.lock` is held for the whole run. A second run waits up to five seconds for it, then a command gives up and a background process goes on waiting.

### A log that is skipped

Whatever is wrong with the log of another device, the others are taken in and this device's log is sent. What arrived from that device earlier stays. `buddy sync` names it:

```text
buddy sync: skipped the log of 00000000-0000-4000-8000-00000000000b: cannot read the event log "00000000-0000-4000-8000-00000000000b.jsonl": Is a directory (os error 21)
Received the log of 1 other device, 1 changed. This device's log was sent.
buddy sync: a fault on this device kept out at least one log
```

| The fault | Example | `buddy sync` | `buddy sync status` |
| --- | --- | --- | --- |
| In what the repository holds | The log is too large, there is no `events.jsonl` on the branch, or it holds no event of that device | Names it, exit code 0 | Says nothing |
| On this device, until you mend it | Something else is in the place of the file, `events/` may not be written, or the [local repository is damaged](#the-git-transport) | Names it, exit code 1 | Names it, exit code 1 |

Neither counts as a failed attempt, so sync goes on as often as before. If something else then goes wrong, for example this device's log cannot be sent or a signal stops the sync, both commands still say what was skipped until then.

**A file that is there but may not be read** is no fault. The log that arrived takes its place, as it would with one that can be read. It is only a copy, and that device sends its whole log, so nothing is lost. A folder in its place is left alone, because Buddy did not put it there.

### A log that lost something

A log can lack events that were sent before: the file was deleted or cut off, or came back from an older backup. Then the copy in the repository may be the only complete one, so it stays as it is:

```text
Received the log of 1 other device, 0 changed. This device's log was not sent.
buddy sync: the repository holds 2 events of this device that its log here lacks. Take them back with `buddy sync restore`
```

If the message is longer and names possible causes, it is [another case](#a-copy-that-is-not-what-this-device-sent), and a restore may be wrong. If the shorter log is the one you want, [keep it](#keep-the-log-of-this-device).

- `buddy sync` ends with exit code 1, and `buddy sync status` says the same after a sync in the background. A hook says nothing and does not wait, as always.
- The logs of other devices still arrive, as often as before.
- What this device records stays in its own log until then.
- `buddy status` and `buddy hatch` ask nobody else. They [compare the log with what the repository was last seen to hold](#between-two-syncs). Damaged lines and those that repeat an event do not count, so deleting one is no loss. [Setting up sync](#use-a-git-repository) with another address starts without knowing anything. With the same one, all of this stays known. Without a Buddy, both then name the way out, and nothing hatches. The logs of other devices tell nothing about it, because each holds only the events of its own device.

`buddy sync restore` puts the log together again: first every event of the copy, as it is there, then those that only this device has, in their order. An event that both have but that differs counts as in the copy. So does one that Buddy can no longer read here, for example because the name of the device is missing in its line. If the copy holds an event only in a form that this Buddy cannot read, and the log here has it in one that it can, both lines stay. If anything else than missing events differs, or the copy is known to be another one than this device sent, it [asks first](#before-something-is-replaced). Without the ID of this device it [does nothing](recovery.md#the-id-of-this-device-is-gone).

Like any sync, it refuses a repository with too many devices and a copy that is too large or cannot be read, and then the log stays as it was. The log from before is kept as `log-before-restore.jsonl` in the data directory, until the next time. Agents can go on working meanwhile, and [no event they record gets lost](decisions/014-a-sent-log-only-grows.md#events-that-come-meanwhile). Then it syncs, and the whole log is sent. If you stop it, for example with Ctrl-C, the log is as it was or fully restored, and it says which. [Decision 014](decisions/014-a-sent-log-only-grows.md) gives the reasons.

### Keep the log of this device

`buddy sync keep` is the other way out: the log here is right, whatever the repository holds. It shows how the two differ, [asks](#before-something-is-replaced), and puts this device's log in the place of the copy:

```text
The repository's copy of this device's log is not the one that was sent from here last: 1 event with other content, 1 only there.
Keeping the log here replaces that copy with it. What only the copy holds is then gone from the repository and from your other devices. The copy is saved on this device first.

Replace the repository's copy? [y/N] y
The repository holds this device's log as it is here now.
The copy from before is in …/copy-before-keep-1.jsonl.
```

- **Only this device's own branch is ever replaced.** No argument names a branch or a device. The branch is not deleted, so this also works if it is the default branch.
- **It replaces exactly the copy it has shown.** If the branch gets another one at the last moment, git refuses, nothing is replaced, and the command shows the new difference and ends with 1.
- **The copy is saved first**, as `copy-before-keep-1.jsonl` in the data directory, for you only. The next one gets the number after the highest one there, also if you deleted some before that, so no saved copy is ever replaced. If something else has that name, it takes the next number. The file holds the copy to the letter. If one of these files says the same already, that one is named and nothing more is saved. A link does not count as such a file. If it cannot be saved, nothing is replaced. If the push fails, the file stays. Buddy never reads these files as a log. **They may hold lines that somebody forged**, so look before you use one, and delete them when you no longer need them.
- **If the log here begins with everything the copy holds**, there is nothing to replace. It says so and syncs as usual, without a question.
- **A copy that cannot be read** can be replaced as well, for example if somebody put another file on the branch or a log above 32 MiB. Nothing tells what is in it then. The command says so and why, and asks. It saves the file `events.jsonl` of the branch as it is, unless there is none or it is larger than 100 MiB. Then it says that nothing is saved. If git here cannot read what it fetched, that is [a fault on this device](#the-git-transport), and nothing is replaced.
- **It refuses** if the log here holds no events, cannot be read or is too large, and if [the ID of this device is gone](recovery.md#the-id-of-this-device-is-gone).
- **Your other devices** take the log in and [note one rewrite](#a-log-that-was-rewritten). What they recorded meanwhile stays: if somebody opened a forged bottle there, the log of that device keeps this event, with the ID of the forged session and the name of its project. The bottle is gone from every view all the same, and XP is as before.

If a push fails and Buddy cannot find out whether it arrived, it says that the next `buddy sync` tells. [Decision 018](decisions/018-an-owner-may-replace-the-copy.md) gives the reasons.

#### Before something is replaced

`buddy sync keep` always asks. `buddy sync restore` asks if an event has other content or another place, if some are only here among the others, if an event would count differently here afterwards, because the restore mends a line that readers skip, or if the copy is known to be another one than this device sent. It goes by the copy it has just fetched. If events are merely missing here and [Buddy does not know whose copy it is](#if-it-does-not-know-whose-copy-it-is), it goes on without a question, because that is the case after every new setup.

- The difference and the question go to stdout. Only `y` or `yes` agrees, and only if it is typed after the question appears. What was typed or pasted before is dropped, so that nobody agrees to something they have not seen. On Windows, that is written but was never tried. After any other answer nothing is changed, and the exit code is 0.
- **Without a terminal for both input and output, nobody is asked.** Then nothing is changed, the error names `--yes`, and the exit code is 1. So a script that runs `buddy sync restore` needs `--yes`, which version 0.1.0 did not have. Syncing by itself never runs these commands.
- `--yes` agrees in advance. The difference is shown all the same.
- While the question waits, agents go on recording and other syncs run. After a yes, both sides are looked at again. New events at the end of the log here are fine. If the copy, the repository, the device ID or the older lines here changed, even if they would be sent as before, nothing is replaced, and the command shows the new difference and ends with 1.
- Ctrl-C at the question ends the command, and nothing was changed.

#### If the host refuses the forced push

Every send is a [forced push](#the-git-transport), and `keep` is no exception. A host or a rule that forbids it, often only for the default branch, refuses with a message like this, and nothing changes there:

```text
buddy sync: git push failed: ! [remote rejected] … -> device/<ID> (non-fast-forward)
```

GitHub calls such a branch protected. A normal sync fails in the same way then. Allow forced pushes to `device/*`, or [make another branch the default one](#if-the-branch-may-not-be-deleted) if the rule is only for that. Then run the command again.

**Buddy does not work with a host that never allows them.** Deleting the branch by hand gets one log through, because that push replaces nothing. The sync after the next event fails again.

### A copy that is not what this device sent

Buddy remembers which copy of its log it sent last, or found and could go on from. For git that is the ID of the commit. It stays in `sync-status.json` on this device, and is only ever compared. Together with what differs, it tells four cases apart. In all of them nothing is sent, and the log here stays as it is.

| The copy in the repository | What differs | What Buddy says |
| --- | --- | --- |
| Is the one from this device, or that is not known | Events are only there | [The log here lost them](#a-log-that-lost-something). Restore. |
| Is the one from this device | Events have other content or another order, or some are only here among the others | The log here was changed since it was sent. A restore puts back what was sent, and `keep` sends the log as it is. |
| Is the one from this device, or that is not known | The events are the same, but some are not there equally often | [Nothing is lost](#lines-that-only-repeat-an-event). Either way. |
| Is another one, or that is not known and more differs than events that are only there | Any of these | See below |

```text
buddy sync: the repository's copy of this device's log is not the one that was sent from here last: 1 event with other content, 1 only there. Possible causes: this data directory came from a backup, a second computer uses the same device ID, or somebody changed the branch device/<ID>. `buddy sync restore` takes over the repository's version, `buddy sync keep` replaces it with the log here. Both show the difference and ask first. Which one is right: …
```

`buddy sync status`, `buddy status`, `buddy hatch`, `buddy rename`, `buddy species` and `buddy evolve` say the same, and `buddy status --json` has [the numbers](domain-model.md#the-buddy). What to do depends on the cause:

- **The data directory came from a backup.** The copy is newer and right. Run `buddy sync restore`.
- **A second computer has the same `device-id`**, because its data directory was copied. A restore gives this one the events of both, and then the other one is told the same. So let one of them [start over](recovery.md#start-over). Neither overwrites the other until then.
- **Somebody changed the branch by hand.** Do not restore. [Check who can write there](#if-somebody-wrote-the-branch-by-hand), then run `buddy sync keep`.
- **The log here was edited**, if Buddy does not know whose copy it is. `buddy sync restore` takes the repository's version, and `buddy sync keep` the one here.

A repository that went back to an older state is no cause on its own. The log here goes on from what it holds, so it is sent again without a message.

#### Lines that only repeat an event

An event that is in a log twice [counts once](#why-copying-files-is-safe). If somebody repeated a line in the log here, or took a repeated one out, no reader sees a difference. The [comparison](decisions/014-a-sent-log-only-grows.md) goes line by line all the same, so the log is held back:

```text
buddy sync: the log here has every event of the repository's copy, but some are not there equally often. Each counts once, so nothing is lost. `buddy sync restore` takes over the lines of the copy, `buddy sync keep` replaces them, and then this log can be sent again
```

Buddy causes this in no known way: a line that a hook and a restore both saved comes after everything that was sent. Until one of the two, new events stay on this device. The restore does not ask here, because no event changes, unless the copy is known to be another one or [a line that it mends would](#before-something-is-replaced). It changes neither bottles nor XP. `buddy hatch` works meanwhile, because no Buddy can be missing.

#### Between two syncs

`sync-status.json` keeps how many events and lines of this device the repository was last seen to hold, and a checksum of them. So `buddy status` and `buddy hatch` see without asking the repository whether the log here still begins with them. They say no more than that tells:

| The log here | They say |
| --- | --- |
| Begins with all of them | Nothing, also if the last sync held the log back. `buddy sync status` then says that the log changed since. |
| Has all events, but other repeated lines | [Nothing is lost](#lines-that-only-repeat-an-event) |
| Is the one that was held back, without any change | The same as that sync, with its numbers |
| Has fewer events | Events are missing, without a number |
| Anything else, or a record of another version of Buddy that lists more lines or held the log back | The log may lack events or differ, and `buddy sync` tells |

The last one also counts if a push failed and what it sent may have arrived, but is not all here any more, and always if that push came from `buddy sync keep`, until a sync can compare the two again. `buddy hatch` refuses in the last three cases. If the repository changed since, only the next sync notices.

A version of Buddy that works out the checksums in another way does not use the old ones. Until its first sync that works, it knows as little as after an update from a version without them.

#### If it does not know whose copy it is

**It does not always know.** Nothing is remembered before the first sync, after `buddy sync off` or `buddy sync git` with another address, before the first sync that worked after an update from a version without this, and if this device [has another ID](recovery.md#the-id-of-this-device-is-gone) than before. Then Buddy suspects nobody: events that are only in the repository count as a loss, also if somebody added them there. If another device [says that this log was rewritten](#a-log-that-was-rewritten), look before you restore.

### A log that was rewritten

When the log of another device arrives, Buddy checks that it begins with every event of the copy from before. The [comparison](decisions/014-a-sent-log-only-grows.md) is the one that is made before a log is sent, and it also notices [a line that can no longer be understood](progression.md#another-device-as-a-witness). If it does not, `buddy status` says so for 30 days:

```text
The log of laptop no longer begins with the events this device had seen, noticed 3 days ago: 2 events gone, 1 changed
Likely causes: you ran `buddy sync keep` on that device, or deleted its branch, the repository went back or you set up an older one, or somebody wrote the branch by hand.
If you did not want this, do not run `buddy sync restore` on that device, even if Buddy suggests it there: its own log would take over the changes. If its own log is right, run `buddy sync keep` there.
```

**Nothing is held back.** The new log is taken in, its events count, and the exit codes stay. The older version is not kept. Buddy cannot know which one is true.

| It counts events that are | Meaning |
| --- | --- |
| `gone` | Not in the new log |
| `changed` | There, but they say something else, or Buddy can no longer read them, or only now |
| `moved` | There, but in another order |
| `inserted` | New, and before one of the old ones instead of after all of them |

Buddy never sends such a log by itself. So one of these happened:

- **You ran `buddy sync keep` on that device**, or deleted its branch, and it sent a log that lacks something or differs. Then there is nothing to do.
- **The repository went back** to an older state, or you set up an older repository again. The next sync of that device brings its events back, and that is not reported again.
- **Somebody wrote the branch by hand.** See [below](#if-somebody-wrote-the-branch-by-hand).
- **The copy on this device was edited**, in `events/`. The log that arrived has already replaced it.
- **A build from before 0.1.0 runs on that device.** It replaces the copy also after a loss. [Update it](recovery.md#update).

#### If somebody wrote the branch by hand

**Do not run `buddy sync restore` on the device it belongs to.** That device usually [notices by itself](#a-copy-that-is-not-what-this-device-sent) that the copy is not its own. If it cannot know, it may take the change for a loss and suggest the restore. A restore takes the version of the repository, so the changed events would be in its own log, and it would send them as its own. Instead:

1. Check who may write to the repository.
2. Make sure that the log on that device is right. Then run [`buddy sync keep`](#keep-the-log-of-this-device) there. The changed copy is saved on that device, in case you want to look into it.
3. The other devices take the log in with their next sync and report it once more, because it differs from the changed one.

**If you ran the restore already**, the log from before it is still there as `log-before-restore.jsonl`, until the next restore. Close your agent sessions on that device. Look into the current log for events that were recorded since, and add their lines to the end of the kept one. Put that in the place of `events/<ID>.jsonl`, and go on with step 2. Until then, `buddy sync` takes the changed copy for the known one, and says that the log here was changed or lost events. Do not restore again.

#### If the branch may not be deleted

You need this only to delete a branch by hand, or if [the host refuses to replace it](#if-the-host-refuses-the-forced-push) because it is the default one. That can be so in a repository [from before Buddy sent a default branch](#the-default-branch). Git hosts refuse to delete that one, and git itself says `refusing to delete the current branch`. Make another branch the default one first:

1. Push an empty branch, unless there is one already that belongs to no device. Buddy ignores every branch that is not called `device/<ID>`.

   ```sh
   git init default-branch
   cd default-branch
   git commit --allow-empty -m "Default branch"
   git push <URL> HEAD:refs/heads/main
   ```

2. Make `main` the default branch. Hosts have a setting for that. On GitHub, it is in the general settings of the repository. In a bare repository of your own, run `git --git-dir <PATH> symbolic-ref HEAD refs/heads/main`.
3. Delete the branch of the device, with the ID from its file `device-id`: `git push <URL> --delete device/<ID>`. If only the replacing was refused, run `buddy sync keep` instead.

`buddy status --json` has the ID of the device, for example if two have the same name, and keeps the findings [after the 30 days](domain-model.md#the-buddy). A new device name, a restore, a damaged line and the like [are not reported](progression.md#another-device-as-a-witness). The device that the log belongs to does not learn of the finding. It compares the branch [with its own log](#a-copy-that-is-not-what-this-device-sent).

## The git transport

Each device has one branch, `device/<device-id>`. It holds one file, `events.jsonl`, in a single commit without a parent. Every send replaces that commit. The push names the commit it replaces (`--force-with-lease`), which is the one whose log was compared. If the branch has changed meanwhile, git refuses, and the next sync compares again. Decisions [007](decisions/007-sync-transports.md) and [014](decisions/014-a-sent-log-only-grows.md) give the reasons.

- The commit has a fixed author, `Buddy <buddy@localhost>`, and a fixed date. The same log gives the same commit, and then nothing is pushed.
- Buddy works in a bare repository of its own, `sync/git` in the data directory. It has no work tree and runs no hooks.
- If git cannot read what it has already fetched, for example after a fault of the disk, Buddy says that the local repository seems damaged. `buddy sync git <URL>` with the same address builds it again, and no event is lost by that. Buddy does not do this by itself. Usually this keeps out [only the log it concerns](#a-log-that-is-skipped). If it is the copy of this device's own log, nothing is sent until then. If git cannot read the commit of any branch, it fetches nothing at all, and the whole sync fails.
- Git's messages are always in English, because Buddy picks the reason of a failure from them. For this, `LC_MESSAGES` is `C` for git and what it starts. Which characters they use stays as you set it.
- Commands on the local repository may take 30 seconds each, fetch and push 120 seconds each. After that, Buddy ends git: first it asks, so that git removes its lock files, and two seconds later it insists. A signal to Buddy (SIGINT, SIGTERM or SIGHUP) does the same at once.
- Without a terminal, as in a background job, whatever git started ends with it, such as `ssh` or a credential helper. Only a program that moved into a process group of its own is not reached. This also happens when git fails. Buddy waits until they are gone, for at most five seconds, before another sync may start. After a command that succeeded, what it left running stays, such as a shared ssh connection or a cache for logins.
- With a terminal, git shares it with Buddy, so that `ssh` can ask there and Ctrl-C reaches all of them. A program that git started may then outlive the time limit, or a signal sent to Buddy alone. What counts is whether Buddy has a terminal at all, not whether its input comes from one, because `ssh` opens the terminal itself.
- An address is refused if it starts with `-`, holds control characters or names a remote helper, as `ext::` does. It is kept in `sync.json`, because it can hold a token. Like [everything there](architecture.md#data-directory), only the user may read that.
- Settings of yours for a git remote never apply, because Buddy gives its remote a new random name in every run. Neither do your push options or signing. Your credential helper and ssh setup still do. So do your address rewrites, `url.*.insteadOf` and `url.*.pushInsteadOf`, as for every other git command: if one of them sends pushes for this address elsewhere, the logs go there too. Both must lead to the same repository: Buddy pushes only when the log differs from what it fetched.
- Logins are removed from what git says before any of it is shown.
- The size of a log is checked before it is read. Other branches are ignored.
- The repository must allow forced pushes to `device/*`, because the new commit does not build on the old one. [If it does not](#if-the-host-refuses-the-forced-push), nothing can be sent.

### The default branch

Hosts such as GitHub make the first branch that arrives in an empty repository the default one, refuse to delete it, and may have stricter rules for it. So that this is never the branch of a device, Buddy sends another one first: `main`, with a short `README.md` that says what the repository is. It has the same author and date as every commit of Buddy, and names neither you nor a device.

- **It is sent once**, right before the first log, and only if the repository has no branch at all. Buddy asks for that only if it saw the branch of no device. So the first send to an empty repository costs two more trips to it, and one more if there is only a branch of your own. Once the branch of a device is there, no sync costs more. Until then, for example while the host refuses the log itself, each try asks again.
- **It is pushed without force.** If `main` appeared meanwhile, it stays as it is. Every device sends the same commit, so two can do this at the same time.
- **Nothing depends on it.** Buddy never reads or fetches it, and does not send it again as long as there is any branch. You may change it, or delete it if the host lets you.
- **The branch of a device can still become the default one**, if the host refuses `main` or the connection fails just then. The log is sent all the same, and Buddy does not try again once it is there. `buddy sync keep` works there too, and you can [make another branch the default one by hand](#if-the-branch-may-not-be-deleted). If the push of `main` hangs, the sync ends after the [time limit](#the-git-transport) without sending the log, and the next one tries both again.
- **The name is always `main`.** An empty repository can have another name in its settings, but `git ls-remote` does not tell it. In a bare repository of your own, `HEAD` then goes on naming a branch that does not exist. That disturbs nothing, and no device's branch is the default one there either.

**A repository that has a branch already stays as it is**, and you need do nothing. The branch of a device may be the default one there, but [`buddy sync keep`](#keep-the-log-of-this-device) replaces it without deleting it. If you want another default branch, [make one by hand](#if-the-branch-may-not-be-deleted), with steps 1 and 2.

This relies on hosts choosing the first branch that arrives, or `main`. Tests imitate such a host with a hook in a local repository. A new repository on GitHub [took the logs](tried-live.md#sync), but nobody noted which branch became the default one there.

## Planned transports

1. A folder that OneDrive, Dropbox, iCloud Drive or Syncthing already syncs, holding copies of the logs.
2. [iroh](https://www.iroh.computer/), directly between devices.
3. Copying over ssh or a hosted relay, only if the others prove too slow or too hard to set up.

## Open questions

- **Cost** Buddy [syncs by itself](#syncing-by-itself), every 30 seconds while a view runs. What does that cost in battery and in requests to the provider?
- **Latency** How long does "needs you" take to reach another device? The sender starts at once, or three seconds after its last sync. A view on the receiving side looks every 30 seconds, and both syncs take their time. After failures it takes longer. Between two real devices, one event took less than a minute. More has not been measured. Is 30 seconds short enough?
- **Clock skew** Freshness compares the writer's time with the local clock. A device that runs ahead keeps its bottles too long, and one that runs behind loses them early. Sessions that work or wait on the device that runs ahead also count for too long, and while they count, the Buddy does not [nap](domain-model.md#napping). How much skew is common?
- **Growth and compaction** Logs only grow, `buddy watch` reads them completely at start, and every changed log is sent as a whole. At 32 MiB, a device can no longer send. A device may only rewrite its own file, and other devices must accept the shorter one. IDs of opened bottles must survive as long as the bottles. The counts behind the [level](progression.md#what-follows-from-this) and the [tokens of each day](tokens.md#how-it-adds-up) must be carried forward.
- **Growth of the local repository** Every replaced commit leaves its objects in `sync/git` until git cleans up by itself. Running `buddy sync git <URL>` again starts it afresh. Is that enough now that every event can cause a sync? The remote keeps replaced commits for as long as its provider decides, so old events do not vanish at once.
- **A remote that goes back** Buddy takes what the branch holds. A remote that returns to an older state, by accident or on purpose, makes the received log shorter and can bring back opened bottles until that device syncs again. That device sends its whole log again, because it extends the older copy. A reader [notices and says so](#a-log-that-was-rewritten), but takes the older state all the same. Should it keep the longer log until then?
- **Identity** Answered. A second device adopts the Buddy by syncing, because the earliest hatch in all logs [is the Buddy](decisions/011-identity-from-the-event-logs.md). If both hatched one before their first sync, they agree on the earlier one after it.
- **Copied devices** A machine restored from a backup of another starts with the same device ID. Since [a log is compared before it is sent](#a-log-that-lost-something), they no longer overwrite each other. The one that syncs later is told that [the copy is not the one it sent](#a-copy-that-is-not-what-this-device-sent), and that a second computer can be the cause. `buddy sync restore` gives it the events of both, but then the other one lacks some. One of them has to [start over](recovery.md#start-over). Buddy cannot tell this case from a branch that somebody changed.
- **Forged device IDs** Answered in part. A log that arrives through a transport cannot hold events of another device, and cannot replace this device's own log, unless the user runs `buddy sync restore`, which asks first if it knows that the copy is another one. `buddy sync keep` undoes such a change. But whoever may write to the repository can still write the branch of any other device, because events are not signed. They can also open any bottle, replace the Buddy with an earlier hatch, rename it, change its species, or reuse an event ID so that one of the two events is ignored. Files put into `events/` by other means are not checked. An event with this device's ID there can only select a [pane this device recorded](agent-integration.md#jump-to-the-pane), and only when the user opens a bottle.
- **Unreadable logs** Answered for logs that arrive through a transport. They are complete before they get their name in `events/`, so a reader never sees one that is still arriving. For a file that something else puts there, a reader leaves out what it cannot read, [says so](domain-model.md#what-cannot-be-read) and tries again at its next look. `buddy open` looks once and may miss it.
- **A hostile remote** Limits apply to logs, after git has fetched them. [What one large line costs](domain-model.md#large-lines) below them was measured. Nothing but the deadline limits how much a remote can make git download.
- **Working directories** The [names of working directories](#labels) are visible to the provider of the transport. Is that also acceptable for transports other than a private repository of the user's own?
