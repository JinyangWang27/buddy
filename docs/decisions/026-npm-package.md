# 026 — An npm package that installs Buddy

**Status** Accepted. Extends [decision 025](025-downloads-of-the-desktop-pet.md). Since [decision 029](029-publishing-from-the-release.md), the workflow publishes the package.

The archives of a release can be installed with a few commands, different ones on each system. Then the hooks are still missing, and on Windows nothing had an installer at all. Many who run Claude Code, Codex or Copilot CLI have Node.js, and the owner asked for `npx` instead of an installer.

## Decision

**`npx buddy-pet` installs the pet, and `buddy` if there is none, updates both, and takes them away again.** The package is in [`npm/`](../../npm/README.md). It holds no program, only the names and the SHA-256 sums of the archives of its own release, which it fetches from GitHub.

- **It copies the programs to fixed places in the home** and is not needed afterwards. The hooks name the path of `buddy`, and `Open at login` that of the pet. The cache of npx is no such place: it has another folder for each version, and `npm cache clean` empties it.
- **It never adds a second `buddy`.** Two versions writing to one data directory would be a risk, as [decision 020](020-the-pet-on-the-desktop.md#a-view-like-buddy-watch) says. A `buddy` counts if it is on the `PATH` or at a usual place and says its version as Buddy does. An older one stays too, and the user is told how to update it. Only the file `~/.local/bin/buddy` is the package's own, unless that is a link or another program. Then it is refused, like another `Buddy.app`, rather than replaced.
- **It asks nothing that running it does not answer.** But the settings of an agent belong to the user, so [`buddy connect`](../agent-integration.md#set-it-up) shows and asks as always. Without a terminal it is not run, and named as a step that is left.
- **It does not hatch.** That works only once, so the user chooses the name and the species.
- **Everything is fetched, checked and unpacked before anything changes.** A new file then takes the place of the old one by renaming, which also works on Windows while the old one runs.
- **It never asks for an administrator.** On Linux, it names the command for missing libraries and does not run it.

## One package, and the files from GitHub

Tools such as esbuild publish one package for each system with the program in it, and a small one that depends on all of them. npm then fetches the right one. For Buddy, that would be six packages to publish with each release, about 25 MB of the same files in a second place. With one package, there is one name to own and one command to publish.

What it costs: a network that has npm but not GitHub cannot install. `BUDDY_PET_FROM` names another place there.

**The sums are in the package, not fetched beside the files.** So whoever could change a file of a release would also have to publish on npm.

## Who may do what

`archives.yml` packs the package after the archives of the same run and tries it on all systems: a changed file is refused, then an install, an update while the pet runs, and the removal. `release.yml` attaches it to the release like an archive, by [the same list](025-downloads-of-the-desktop-pet.md#what-a-release-holds-is-one-list). Then [it publishes that file to npm](029-publishing-from-the-release.md), and there is no secret for it.

## Another system, another way

A new system is one object in `npm/src/systems/` beside its archives. The rest of the package never asks which system it is on. A test compares what the package has to know twice with where it comes from: the agents, the libraries for Linux, and the names of the archives.

Homebrew casks and the AUR would take the same archives. Neither is made yet.

## What was not chosen

- **`curl … | sh`.** It needs no Node.js. But it needs a second script for Windows, and one cannot see before what it does.
- **`npm install --global`.** It puts programs where the version of Node.js puts them, so a new Node.js would lose them and the hooks. An install script in a package, which could copy them, is turned off for many.
- **A command `buddy` in the package.** npx puts the commands of a package on the `PATH`, where this one would be taken for the program.
- **Signing.** Not needed for this way: [only a browser marks its downloads](025-downloads-of-the-desktop-pet.md#nothing-is-signed).

## Consequences

- **The name has to be the owner's before the README names it on `main`.** Otherwise, somebody else could take it and be sent the users of Buddy. So the owner published a version 0.0.0 first, which installs nothing. The first real one is 0.3.0.
- Until the run that made a release has published it, `npx buddy-pet@latest` installs the version before.
- npx may use an old version from its cache if the command has no `@latest`. So every text has it, and a newer `buddy` is never replaced by an older one. The pet is, because it does not say its version.
- The package knows the agents that `buddy connect` knows. A new agent needs a line there too, and a test fails without it.
