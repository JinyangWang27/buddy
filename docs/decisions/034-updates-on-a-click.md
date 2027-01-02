# 034 — The pet on the desktop updates itself on a click

**Status** Accepted. Extends [decision 020](020-the-pet-on-the-desktop.md), [025](025-downloads-of-the-desktop-pet.md) and [031](031-signing-the-desktop-pet-for-macos.md). The first release that can update itself is 0.6.0, so the first update by a click is to the one after it. [Decision 043](043-one-click-for-all-three.md) adds the program from cargo or Homebrew and the mod in Claude Code to the same click.

Until now, only a terminal updated the pet, and nothing said that there was something new. Most who got it from a friend, with npx, never look at the repository.

## Who decided

**The owner, on 2026-12-30:** `Check for updates…` in the menu, and that the click there updates and does not only open a page.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page.

## Decision

- **Only a click asks.** Nothing looks in the background, at the start or once a day. So the pet still makes no connection of its own.
- **One question to GitHub**, for the page `/releases/latest`, which leads to the newest release. If that is newer, a second one asks whether its files are there. GitHub learns what any visitor of the page tells, the address of the device and the version of `curl`, and nothing about Buddy or its user.
- **It asks with the `curl` of the system**, without what the user has set for their own. Tauri's updater and any library for such requests would bring a stack of their own for a handful of requests. macOS and Windows have `curl`, and the pet says so if a Linux does not.
- **Both versions count.** The pet compares its own and that of the `buddy` it runs, because one can be new and the other old.
- **The pet replaces only what a download brought**: itself, and `~/.local/bin/buddy`, where [npx](026-npm-package.md) and the commands of the README put it. For a `buddy` of Homebrew or cargo, it gives their command. Two owners of one file would be a mess at the next upgrade. By [decision 043](043-one-click-for-all-three.md#why-this-is-not-two-owners-of-one-file), it runs that command itself where it can, and they stay the owners.

## On a Mac, the app replaces itself

1. **Everything is fetched and checked before anything changes**, in a hidden folder beside the app.
2. **The new app has to be a later version of this one, as macOS sees it.** Each signed app has a "designated requirement": the same identifier and the same team, also with a new certificate. `codesign` checks the new app against that of the one that runs. So no code names the owner, and there is no second key beside [the certificate](031-signing-the-desktop-pet-for-macos.md). If Apple has notarized the one that runs, the new one has to be notarized too.
3. **Its version has to be the one that was asked for, and newer.** An old app has a good signature as well. It also has to be for this macOS.
4. **The signed app vouches for `buddy`**, which nobody signs. `sign.sh` writes the sums of the archives of `buddy` into the app before it signs it. So a `buddy` that somebody exchanged on GitHub is refused, also if its `.sha256` file was exchanged with it. The new `buddy` also has to run and to name its version.
5. **Old and new app change places in one step of the system.** At no moment is there none. If `buddy` cannot be replaced then, the two change back.
6. **The old app ends, and its own program starts the new one**, from the folder where it is now. If the new one does not run, or not for three seconds, the two change places again and the old one comes back and says so. `buddy` stays the new one then, which an older pet can use. A script could do this with less code. But since macOS 13, only a program of the same team may change a notarized app, and a script has none.

If any of it fails, the pet says why and gives the command of npx. It does not if the new version is not genuine, needs a later macOS or did not run: npx would bring the same one, and has no way back.

**Not every app can do this.** One that was built on a Mac has a signature that no other app can fulfil. One that was opened where the browser put it runs from a copy that nobody may change. Both give the command.

## On Linux and Windows, the pet gives the command

It puts `npx buddy-pet@latest` into the clipboard, or opens the page of the release. Nothing there tells whether a new program is genuine: the `.sha256` file lies beside the archive and only shows that it came whole. The npm package brings the sums by another way. Once the program for Windows is signed, its `updater` can do what that for macOS does.

## What was not chosen

- **Tauri's updater.** It needs a key of its own, which then has to be kept for good: whoever loses it can never update those who have the app. It also needs a file with the versions beside each release. The signature of Apple is there already.
- **To sign `buddy` too.** That also works, with more to change in how it is built. The sums in the app are enough, and need no answer of Apple.
- **To take the sums from npm.** It would be a second server to ask, and it trusts npm in place of the certificate.
- **To compare the `.sha256` file of the app.** The signature covers every file in it.
- **To run `npx` from the pet.** Many Macs have no Node.js, or one that an app from the Finder does not find.
- **A look by itself, once a day.** It would find more, but the pet would then tell GitHub each day that it runs. It can be added, as a choice.

## Consequences

- **What the updater of a release cannot do, no later release can mend for those who have it.** They need `npx buddy-pet@latest` once. So it leaves alone what it does not know: if an app holds no sums, only the app is updated, and the pet says afterwards that `buddy` is older.
- **These have to stay as they are:** the address of the repository or one that GitHub leads on from there, the names of the archives and `Buddy.app` in them, its identifier, the team, the place and the format of the sums, and that the version in `Info.plist` is that of the tag. A new app also has to start with `--updated` and then run for three seconds. Whoever quits it sooner gets the old one back.
- **A logout or a shutdown right after the old app has ended** also ends the way back. The new app then stays, also if it does not run. In that case, `npx buddy-pet@latest` or a download mends it. The package `buddy-pet-<version>.tgz` in the release tells that its files are there.
- [`desktop/tests/update.sh`](../../desktop/tests/update.sh) tries the whole way on a Mac with each pull request that touches the pet: a click in the menu, a made-up release on that machine, and certificates made there, with an app that was opened by hand and one that was started at login. It cannot try Apple's certificate and notarization, nor what macOS allows only to notarized apps.
- `sign.sh` needs the archives of `buddy` of the same run. Without them, or with another sum, no release gets any file.
