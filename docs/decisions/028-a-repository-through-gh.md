# 028 — The repository for sync, made through `gh`

**Status** Accepted. Extends [decision 007](007-sync-transports.md).

Sync needs a private repository. Until now, each user had to make one by hand and type its address on every device, and nothing told them whether it was private.

## Decision

**[`buddy sync setup`](../sync.md#set-it-up-with-github) finds the repository `buddy-events` in the user's GitHub account, or makes it after a question, and hands its address to `buddy sync git`.** Everything after that is as before.

- **It goes through `gh`, GitHub's own program.** That has the login already and keeps it safely. Buddy never sees a token and speaks to no server itself.
- **The name is fixed.** By it, the second device finds what the first one made, without an address to copy.
- **It asks each time before it makes or connects anything**, as [`buddy connect`](../agent-integration.md#set-it-up) does, and says what the logs show.
- **It refuses rather than guesses.** A repository of that name that is not private, holds something else or belongs to somebody else by now gets no log. `buddy sync git` remains for whoever wants it all the same.
- **It uses the login of the device**, not that of one session, as [every sync does](008-who-runs-sync.md). So `gh` runs without `GH_TOKEN` and the like, or it could make a repository that a sync cannot reach.
- **It does not change the settings of git.** If git cannot sign in, it names the command that helps. The repository is remembered by then, so a second run goes on from there.

What is particular to GitHub is in `src/sync/github.rs`. The order of the steps, the questions and the refusals are in `src/sync/setup.rs`. Another host would be a file beside the first one.

## What was not chosen

- **A login of Buddy's own at GitHub**, as an OAuth app. It would need an app that the owner looks after and a place for the token, and git would still need a login of its own.
- **Doing it from the npm package.** The installer only mentions the command. Most people have one device, and a question about GitHub would be in their way.
- **Searching all repositories of the user for one with logs.** It would find another name too, but `buddy sync git` does that with less doubt.
- **A check with every sync that the repository is still private.** It would need `gh` in the background, and a network request more each time.

## Consequences

- Whoever makes the repository public later is not warned.
- A new device without `gh` still needs the address.
