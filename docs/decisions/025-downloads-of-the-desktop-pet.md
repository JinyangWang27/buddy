# 025 — Downloads of the desktop pet

**Status** Accepted. Extends [decision 019](019-archives-for-each-release.md) and [020](020-the-pet-on-the-desktop.md). [Decision 026](026-npm-package.md) adds an npm package that installs these files. Since [031](031-signing-the-desktop-pet-for-macos.md), the app for macOS is signed.

Until now, whoever wanted the pet on the desktop had to build it, with Rust, the Tauri CLI and on Linux the headers of WebKit. That also keeps the deprecated [strip](009-strip-beside-sessions.md#deprecated) alive.

## Decision

**Each release has the pet too, as one archive for each system, built and tried by the workflow that builds the program.**

| Archive | Holds | For |
| --- | --- | --- |
| `buddy-desktop-<version>-universal-apple-darwin.tar.gz` | `Buddy.app` | macOS 11 or later, Apple silicon and Intel |
| `buddy-desktop-<version>-x86_64-unknown-linux-gnu.tar.gz`, and `aarch64` | The program, an entry for launchers and its icon | Linux with glibc 2.39 or later, such as Arch and Ubuntu 24.04 |
| `buddy-desktop-<version>-x86_64-pc-windows-msvc.zip` | The program | Windows on x64, on trial |
| `buddy-<version>-x86_64-pc-windows-msvc.zip` | `buddy.exe`, which the pet needs | The same |

They are laid out like those of the program: one folder of the same name, the license in it, and the sum in a file beside it.

- **One plain archive, and every way to install takes it.** A person with `curl` or a browser, an installer and a package manager all get the same file with the same sum. A new way needs no new build.
- **The pet has the version of the program.** Both come from one tag, and the pet needs what that `buddy` can do. release-please raises the version in `desktop/` too, and the build fails if the two differ. So a change to `desktop/` alone now makes a release, because it would reach nobody otherwise. The crate is then published with nothing new in it, or left out.
- **The pet still brings no `buddy`.** It uses [the one the user has](020-the-pet-on-the-desktop.md#a-view-like-buddy-watch). Since a download needs a place that takes no administrator, the pet also looks in `~/.local/bin`, after `~/.cargo/bin`. Claude Code's own installer uses that folder too, on all three systems, so it is on the `PATH` of many who run agents.
- **Everything goes into the home**: `~/Applications`, `~/.local/bin` and `%LOCALAPPDATA%\Programs\buddy-desktop`. No step asks for a password, and the places stay the same with each update, which `Open at login` relies on.

## What a release holds is one list

[`packaging/release-files.txt`](../../packaging/release-files.txt) names them. `release.yml` reads it from the tag of the release, attaches exactly these with their sums, and goes on failing on `main` while the newest release lacks one. A release from before the list has the eight files of decision 019.

**To add a system**, add its line there and its target to the build. That is `archives.yml` for the program and [`desktop-archives.yml`](../../.github/workflows/desktop-archives.yml) for the pet, which `archives.yml` calls so that both lie in one run.

## What is checked before

[`desktop/tests/install.sh`](../../desktop/tests/install.sh) and `install.ps1` take the commands out of [the install section](../../desktop/README.md#install) and run them with the archives of the same run. So the pet stands beside the program that the same release will have:

| On | It has to |
| --- | --- |
| macOS with Apple silicon, and with Intel | Open from `~/Applications`, find `buddy` and read its stream |
| A bare Arch Linux on x86-64, and a bare Ubuntu 24.04 on x86-64 and ARM | Miss no library beyond those the README names. Show in Sway, and follow `buddy desktop off` and `on`. |
| Windows Server on x64 | Start without the mark of a download, find `buddy.exe` and read its stream |

Nobody looks at the picture there. A build that fails holds back the whole release, also the program, so that a release never has only half of its files. Only Arch may fail in a release: it changes every day, so a fault there may be none of the pet. A pull request [that builds the archives](019-archives-for-each-release.md#which-pull-requests-build-them) has to pass it.

## Nothing is signed

**For macOS, [decision 031](031-signing-the-desktop-pet-for-macos.md) has replaced this.** It still holds for Windows.

Apple's certificate costs money each year, and those that Windows knows cost money or need a project to apply for one. Either one is a secret in the repository. So the app for macOS is signed for itself only, and the one for Windows not at all.

What a system asks depends on the way: a browser marks what it downloads, and Gatekeeper and SmartScreen go by that mark. `curl` sets none, so the commands of the README start the pet without a question. For the browser, the README says what to press. Smart App Control on Windows 11 needs no mark and refuses the pet where it is on. Only a signature helps there.

## What was not chosen

- **A disk image for macOS.** It shows where to drag an app, and the archive does all else.
- **An installer for Windows** from Tauri. It would bring an entry among the installed apps. But it knows nothing of `buddy.exe`, and unsigned it meets SmartScreen like the program itself. It can be added while Windows leaves its trial.
- **AppImage.** It carries WebKit and GTK of the machine that built it, which then meet the graphics drivers and the compositor of another. The pet runs only where a compositor with `wlr-layer-shell` runs, and the packages it needs are in Arch and Ubuntu.
- **A `.deb` or `.rpm`.** Their usual desktops, GNOME above all, [cannot show the pet](020-the-pet-on-the-desktop.md#on-wayland).
- **A build with older libraries**, for glibc before 2.39. Hyprland is hardly packaged for such systems.
- **A version of its own for the pet.** It would need a second release pull request and a table of which pet fits which program.

## Consequences

- A release has nine archives and nine sums, and [the npm package](026-npm-package.md) with its own. It takes longer until they are there, about a quarter of an hour.
- The program has an archive for Windows, although Windows is [not supported yet](../architecture.md#windows). The README of the program does not offer it.
- The condition for removing the strip is met with the first release that has these files. It was [removed](009-strip-beside-sessions.md#removed) after 0.5.0.
- To add missing files to a release from before the list, take the workflow of that release: `gh workflow run release.yml --ref v0.2.0 -f tag=v0.2.0`.
