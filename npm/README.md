# buddy-pet

Installs [Buddy](https://github.com/JinyangWang27/buddy) with its pet on the desktop. **Buddy shows you which of your sessions of Claude Code, Codex and other agents is waiting for you, and takes you there.** The pet floats above all your windows, waves when a session needs you, and goes to that session when you click it.

```sh
npx buddy-pet@latest
```

You need Node.js 20 or later for this, and not afterwards. It works on macOS 11 or later, on Linux with a Wayland compositor that has `wlr-layer-shell`, such as Hyprland, and on trial on Windows. GNOME cannot show the pet.

## What it does

1. **It fetches the programs from [the release on GitHub](https://github.com/JinyangWang27/buddy/releases)** and compares each with the sum in this package. If one differs, nothing is installed.
2. **It puts them into your home**, without an administrator:

   | System | The pet | `buddy` |
   | --- | --- | --- |
   | macOS | `~/Applications/Buddy.app` | `~/.local/bin/buddy` |
   | Linux | `~/.local/bin/buddy-desktop`, with an entry for your launcher | `~/.local/bin/buddy` |
   | Windows | `%LOCALAPPDATA%\Programs\buddy-desktop`, with an entry in the Start menu | `%USERPROFILE%\.local\bin\buddy.exe` |

   If you have a `buddy` from Homebrew, cargo or elsewhere, that one stays and no second one comes. If it is older than the pet, you are told how to update it. If something else lies in one of these places, nothing is installed and it stays.
3. **It starts the pet.** On Linux, it first looks whether the libraries that the pet needs are there, and names the command that installs them if not.
4. **It runs `buddy connect` for each agent that you use.** That shows the hooks it would add to the settings of the agent, and asks before it writes. On Windows, that is only Claude Code, whose hooks need Git for Windows.
5. **It says what is left to you**: a name and a species for your Buddy, a restart of open sessions, and [`buddy sync setup`](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#set-it-up-with-github) if you have more than one device.

The installer sends nothing anywhere, and this package has no dependencies and no install script. Of the programs, only the pet for macOS is [signed](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/031-signing-the-desktop-pet-for-macos.md), from 0.6.0 on. The others start all the same, because a file that was not downloaded by a browser gets no mark. Only Smart App Control, which some PCs with Windows 11 have on, refuses them.

## Update and remove

```sh
npx buddy-pet@latest
npx buddy-pet@latest remove
```

The first replaces what is there, also while the pet runs. From 0.6.0 on, a Mac can do the same [by a click in the menu of the pet](https://github.com/JinyangWang27/buddy/blob/main/desktop/README.md#updates). After 0.7.0, that click also updates a `buddy` from cargo or Homebrew and the mod in Claude Code. The second lists what it will take away and asks. Before that, `buddy disconnect` takes its hooks out of your agents, which asks too, unless another `buddy` is there that needs them. The history and the level of your Buddy stay, and it says where.

`--yes` agrees to every question in advance, also to the hooks.

## Without the network of GitHub

`BUDDY_PET_FROM` names another place for the files of the release: a folder, or an address without a slash at the end. The sums stay those of this package. If you are behind a proxy, set `HTTPS_PROXY`, and also `NODE_USE_ENV_PROXY=1`, which Node.js knows from 22.21 on.

## For contributors

There is one object for each system in `src/systems/`, and the rest does not ask which system it is on. [Decision 026](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/026-npm-package.md) says why the package is made like this.

```sh
node --test npm/tests/parts.test.js
```

`npm/tests/whole.js` installs, updates and removes with the real files. It replaces your own pet, so it runs only in [CI](https://github.com/JinyangWang27/buddy/blob/main/.github/workflows/archives.yml).

### After each release

The workflow makes the package, with the sums of that release in it, attaches it to the release and [publishes it](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/029-publishing-from-the-release.md). A few minutes after the run of "Release" is green, `npx buddy-pet@latest --version` prints the new version.

A version on npm can never be replaced, only followed by the next one. So if the files of a release are built anew after this, their sums no longer fit, and it takes a new release.

### By hand

If the workflow cannot publish it, the owner can, with the file of the release and its version in the first line. A checkout holds no release, so its version is 0.0.0 and it installs nothing.

```sh
version=X.Y.Z
gh release download "v$version" --repo JinyangWang27/buddy --pattern 'buddy-pet-*'
shasum -a 256 -c "buddy-pet-$version.tgz.sha256"
npm login
npm publish "buddy-pet-$version.tgz"
```
