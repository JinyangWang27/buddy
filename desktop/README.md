# Buddy on the desktop

A small transparent window above all other windows, with the same pet as in Claude Code and `buddy watch`. It waves when a session waits for you, and a click opens the most urgent bottle and jumps to its session, like Enter in `buddy watch`. Why it is built this way is in [decision 020](../docs/decisions/020-the-pet-on-the-desktop.md).

It runs on macOS 11 or later, on Linux in [Hyprland](#on-linux), and [on trial on Windows](#on-windows). **The first release with the pet is 0.3.0.** You can [install it](#install) or [build it yourself](#build-and-run).

## Install

With [Node.js](https://nodejs.org) 20 or later, on each of the three systems:

```sh
npx buddy-pet@latest
```

This brings the pet, and `buddy` if you have none. The same command updates it, as does [a click in its menu](#updates) on a Mac, and `npx buddy-pet@latest remove` takes it away. Read more about [what it does](../npm/README.md).

### Without Node.js

The pet needs `buddy` of the same version or later, so [install that](../README.md#install) first and connect your agents. For Windows, both are below. With an older one the pet still runs, but it lacks what that one cannot do: the terminal may stay behind the app you look at after a click, and parts of the menu are gray.

These commands need no administrator. They download the pet into the current folder, check that it arrived whole, and put it into your home. In the fish shell, start `sh` first. To update, quit the pet from its menu and run them again with the new version.

<!-- x-release-please-start-version -->

**On macOS**, with Apple silicon or Intel:

```sh
version=0.7.0
name=buddy-desktop-$version-universal-apple-darwin
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/$name.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/$name.tar.gz.sha256"
shasum -a 256 -c "$name.tar.gz.sha256" &&
    tar -xzf "$name.tar.gz" &&
    mkdir -p ~/Applications &&
    rm -rf ~/Applications/Buddy.app &&
    mv "$name/Buddy.app" ~/Applications/ &&
    open ~/Applications/Buddy.app
```

**On Linux**, with x86-64 or 64-bit ARM. The pet needs a few libraries of the system. On Arch Linux and Omarchy:

```sh
sudo pacman -S --needed webkit2gtk-4.1 gtk-layer-shell libayatana-appindicator xdg-utils
```

On Ubuntu 24.04 or later:

```sh
sudo apt install libwebkit2gtk-4.1-0 libgtk-layer-shell0 libayatana-appindicator3-1 xdg-utils
```

Then the pet:

```sh
version=0.7.0
name=buddy-desktop-$version-$(uname -m)-unknown-linux-gnu
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/$name.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/$name.tar.gz.sha256"
sha256sum -c "$name.tar.gz.sha256" &&
    tar -xzf "$name.tar.gz" &&
    mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/128x128/apps &&
    install "$name/buddy-desktop" ~/.local/bin/ &&
    cp "$name/buddy-desktop.png" ~/.local/share/icons/hicolor/128x128/apps/ &&
    sed "s|^Exec=|Exec=$HOME/.local/bin/|" "$name/buddy-desktop.desktop" > ~/.local/share/applications/buddy-desktop.desktop
```

Start it from your launcher, where it is called Buddy, or as `~/.local/bin/buddy-desktop`.

**On Windows**, in PowerShell, with x64. This brings `buddy` too:

```powershell
& {
    $ErrorActionPreference = 'Stop'
    $version = '0.7.0'
    $release = "https://github.com/JinyangWang27/buddy/releases/download/v$version"
    $pet = "$env:LOCALAPPDATA\Programs\buddy-desktop"
    foreach ($name in "buddy-$version-x86_64-pc-windows-msvc", "buddy-desktop-$version-x86_64-pc-windows-msvc") {
        curl.exe -fLO "$release/$name.zip"
        curl.exe -fLO "$release/$name.zip.sha256"
        $sum = (-split (Get-Content "$name.zip.sha256"))[0]
        if ((Get-FileHash "$name.zip").Hash -ne $sum) { throw "$name.zip did not arrive whole" }
        tar.exe -xf "$name.zip"
    }
    New-Item -ItemType Directory -Force "$HOME\.local\bin", $pet | Out-Null
    Copy-Item "buddy-$version-*\buddy.exe" "$HOME\.local\bin\"
    Copy-Item "buddy-desktop-$version-*\buddy-desktop.exe" $pet
    & "$pet\buddy-desktop.exe"
}
```

Then connect Claude Code with `& "$HOME\.local\bin\buddy.exe" connect claude`. That needs Git for Windows.

<!-- x-release-please-end -->

*Check:* the pet stands at the bottom right of the main screen. Its menu opens with a right click. If it is gray, point at it, and it says why.

A download with `curl` as above starts without a question. **A download with a browser gets a mark, and then the system asks first:**

- **macOS** asks once whether to open an app from the internet. In the Finder, move `Buddy.app` to a folder for applications before you open it, because `Open at login` remembers where it is. [From 0.6.0 on, it is signed and notarized](../docs/decisions/031-signing-the-desktop-pet-for-macos.md). macOS refuses to open an older one. System Settings has `Open Anyway` for it under Privacy & Security, for about an hour after you tried. `xattr -dr com.apple.quarantine ~/Applications/Buddy.app` does the same.
- **Windows** says "Windows protected your PC", because the pet is not signed there. `More info` and then `Run anyway` start it.
- **Smart App Control**, which some PCs with Windows 11 have on, refuses the pet however it was downloaded, and [has no exception for one app](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions).

[CI](../.github/workflows/desktop-archives.yml) runs these commands with archives that it just built: on macOS with Apple silicon and Intel, in a bare Arch Linux and Ubuntu, and on Windows Server. It does not download with a browser. `npx buddy-pet@latest` was also run on a Linux server, and nobody has reported any of these installs from a computer of their own [yet](../docs/tried-live.md#install).

### Remove it

After an install with npx, that is `npx buddy-pet@latest remove`. By hand, turn off `Open at login` in the menu if you turned it on, and choose `Quit Buddy`. Then delete the files:

| System | The pet | What it made |
| --- | --- | --- |
| macOS | `~/Applications/Buddy.app` | `com.github.jinyangwang27.buddy.desktop` in `~/Library/Application Support`, `~/Library/Caches` and `~/Library/WebKit` |
| Linux | `~/.local/bin/buddy-desktop`, `~/.local/share/applications/buddy-desktop.desktop` and `~/.local/share/icons/hicolor/128x128/apps/buddy-desktop.png` | `com.github.jinyangwang27.buddy.desktop` in `~/.config` and `~/.local/share` |
| Windows | `buddy-desktop.exe` in `%LOCALAPPDATA%\Programs\buddy-desktop` | `com.github.jinyangwang27.buddy.desktop` in `%APPDATA%` and `%LOCALAPPDATA%` |

The first folder of each holds its [settings](#settings), and the others belong to the web view that draws it.

`buddy`, its hooks and its data [are removed apart from that](../docs/recovery.md#remove-everything).

## Build and run

This takes Rust, and for an app that you open from the Finder, Node.js, whose `npx` fetches the Tauri CLI. Without Node.js, `cargo install tauri-cli --version "^2" --locked` builds it, and `cargo tauri` takes the place of `npx --yes @tauri-apps/cli@2`. From this folder:

```sh
cargo run -p buddy-desktop
```

That starts it from your terminal, with your shell's `PATH` and variables. To try it as an app from the Finder, which has neither:

```sh
cd src-tauri
npx --yes @tauri-apps/cli@2 build --bundles app
open ../target/release/bundle/macos/Buddy.app
```

On Linux, see [below](#on-linux).

An app you build is signed for this Mac only. It has no icon in the Dock: its menu is in the menu bar, behind [an icon that shows your pet](#change-the-pet), and a right click on the pet opens the same menu.

## What it does

| Action | What happens |
| --- | --- |
| A session starts to wait | The pet waves and shows the number of sessions that wait, in red. It jumps once if none waited before. While none waits, a gray number counts those that have finished. |
| It has waited for five minutes | [One notification](#reminders), if nobody has opened its bottle |
| A session finishes, or the level rises | It ducks and jumps twice, for about a second, unless a session waits or you drag it. |
| The level rises | It says so for ten seconds, with the name of a [milestone](../docs/progression.md#a-form) that this crosses, as in `Level 30 · First Ascension ready`. |
| An evolution is ready | [A small star](#evolve-the-buddy) stands at its top left, and the menu begins with `Begin First Ascension` or whichever is next. |
| You [evolve the Buddy](#evolve-the-buddy), here or with `buddy evolve` | A burst of light goes out from it for a second and a half, and it has the [effects](#the-effects) of the new form around it. For ten seconds, it says the name of the evolution. |
| The level reaches 5, 10 or 20 | It also says which [size](#the-size) is unlocked, as in `Level 5 · Growth · medium size unlocked`. At 5 and 10, one that grows with its level takes it at once. |
| Now and then | It stretches, about every 25 to 60 seconds, unless it naps, a session waits or the cursor is on it. |
| Point at the pet | The bubble shows the text of up to five bottles, how many sessions work, how many still wait once every bottle is opened, and `some logs unread` if part of the logs cannot be read. |
| Click | `buddy open --raise`: opens the most urgent bottle, jumps to its pane and brings the terminal to the front. On a Mac, [another terminal](#the-jump-from-the-desktop) comes to the front without the jump. A second click within a minute moves on to the next session that waits. A double click is one click. The [XP that the bottle earned](../docs/progression.md#where-it-shows) rises from the pet, as `+5 XP`. If you took [a note for that session](../docs/notes.md#a-note-that-comes-back), it shows below the text of the bottle, as `note: check the lock file too`, in one line within the bubble's greatest width. |
| Drag | Moves the pet, which dangles meanwhile and is squashed for a moment when it lands. It stays on that spot of that screen, whatever its bubble or its size does, also after a restart. While the screen is gone, it stands at the bottom right of the main one. |
| Menu | [The next evolution](#evolve-the-buddy), if one is ready. Then the name, the [level](../docs/progression.md#where-it-shows) with the XP, how many sessions wait, have finished and work, the [limits of Claude Code](../docs/agent-integration.md#the-limits-of-claude-code) if you have set that up, which pet is drawn and why, and the data directory. Below them, [open all finished](#open-all-finished-bottles), [take a note](#take-a-note), [go to session](#go-to-a-session), [change pet](#change-the-pet), [form](#evolve-the-buddy), [play again](#evolve-the-buddy), [hide](#on-and-off), [remind me](#reminders), the size, [effects](#the-effects), [show on this device](#on-and-off), open at login, [next session with a key](#a-key-for-the-next-session), [read `BUDDY_HOME` from your shell](#settings), the settings, [check for updates](#updates) of the pet, the program and the mod, restart and quit. |

If the system is set to reduce motion, the pet does not dangle, jump or stretch, the XP of a click shows without rising, and of the effects only the glow is left. In place of the burst, there is a still flash. The pet still waves.

Wherever neither the pet nor a text is, also on its effects, the mouse goes through to the window behind.

Near an edge of the screen, the bubble and the line of text go to the side where there is room, and the pet stays where it is.

If `buddy frames` ends, or sends something the app cannot read, the pet turns gray, says why when you point at it, and the app starts it again after a second, then after twice as long each time, up to a minute. A pet that holds still is not a fault: the stream writes only what changes.

## Reminders

If a session of this device has waited for five minutes and nobody has opened its bottle, the pet shows one notification of the system, with the text of the bottle. A click on it goes to that session, as from [the menu](#go-to-a-session). `Remind me` in the menu changes the time to 2 or 15 minutes, or to never. [Decision 032](../docs/decisions/032-reminding-of-a-session-that-waits.md) says why it is so.

- **Once for each wait.** A session that goes on and asks again is a new one. A session that has finished is never told.
- **Only sessions of this device**, so that several devices that [sync](../docs/sync.md) do not all tell the same one. A session on a device without the pet is not told.
- **Not what has waited that long already** when you start the pet or choose another time.
- **While the pet is hidden or off, it is quiet.** Once it is back, it tells what still waits.
- **It can be wrong after an approval.** A session counts as waiting [until its tool has finished](../docs/agent-integration.md#known-limits-of-codex). So a build that you approved and that takes more than five minutes brings one too.
- **macOS asks once** whether Buddy may show notifications, when the pet first starts. If you said no, allow them in System Settings, under Notifications. There you can also turn off the sound. After `cargo run`, there are none.
- On Linux, a service for notifications has to run, such as mako or dunst. **On Windows, there are none yet**, and the menu has no `Remind me`.
- **It is not taken back** when the session goes on meanwhile. A click on it then says so. It names the project, the device and [the name of the session](../docs/agent-integration.md#name-your-sessions), also on a locked screen if your system shows notifications there.
- With a `buddy` that is older than this, there are none.

## Go to a session

A click on the pet opens the most urgent session. `Go to session` in the menu lists up to five: those that wait, with the longest wait first, and then those that have finished. A click there opens that one and jumps to it, with `buddy open --id`. If it has gone on meanwhile, the pet says so and opens no other. While the pet is hidden, a window says it.

While the menu is open at the pointer, the list stays as it is. The one at the icon can change below the first session that differs, while you look at it. With a `buddy` whose stream has no `sessions`, the item is gray, as it is when there is no such session.

## A key for the next session

`Next session with ⌃⇧⌘B` in the menu turns on a key that does from any app what a click on the pet does. So it goes to the next session that waits, and pressed again within a minute, to the one after that. Two presses within less than half a second are one, like a double click. Once no bottle of a session that waits is left, it opens those of finished sessions too, as a click does.

**It is off until you turn it on**, because a key that the pet takes is gone from every other app. It needs no permission.

- **On a Mac**, it is Control, Shift, Command and B. On Windows, it is `Ctrl+Alt+Shift+B`, and the menu says that.
- **To use another key**, set `shortcut` in the [settings](#settings), such as `"Ctrl+Alt+J"`, and choose `Restart`. It takes Ctrl, Alt, Shift, and Cmd or Win, and then a letter, a digit, F1 to F20, Space, an arrow (`Up`, `Down`, `Left`, `Right`), `Home`, `End`, `PageUp` or `PageDown`. A letter or a digit needs Ctrl or Cmd with it, and only F1 to F20 may stand alone, so that you can go on typing. On a Mac, a letter means its place on a US keyboard. On Windows, Ctrl and Alt together write characters on some keyboards, such as `@` with Q on a German one, so leave those out.
- **If it does not work**, for example because another app keeps the key to itself, the menu and a line beside the pet say so and why. The pet tries again after each `Restart`, and when you turn it off and on. On a Mac, not every app does that: with one that shares the key, the pet gets it and says nothing. A key that macOS itself uses may be given to the pet and still not arrive. Then nothing happens when you press it.
- **It also works while the pet is hidden** or turned off with `buddy desktop off`, for as long as the app is open. A window then says if nobody waits, or if the jump failed.

[On Linux](#on-linux), your desktop binds the key.

## Open all finished bottles

`Open all finished` in the menu opens the bottle of every session that has finished, on all your devices, with `buddy open --finished`. It goes to no session, and the pet says how many it opened, unless it is hidden, and lets the XP of all of them rise as one sum. Sessions that wait for you keep their bottles, so that you miss none of them. There is no way back, but a bottle is only the news: its session stays as it is.

With more than one, the item says how many, as in `Open all 8 finished`. It is gray while no session has finished. With a `buddy` that cannot do it yet, the pet asks for an update and nothing is opened.

## Take a note

`Take a note…` in the menu opens a small window with a field. What you type there goes into [your notes file](../docs/notes.md), with `buddy note`. With `General notes`, it belongs to no session and shows nowhere else. Choose a Claude Code session below the field, behind `For:`, and the note also comes back with the next bottle of that session.

- **Enter saves, Shift+Enter begins a new line, and Esc closes the window.** Then you are back in the app that you were in before.
- **`For:` lists the sessions on this device** that wait, work, have finished or are idle, each with what it does now. Without any, or with an older `buddy`, it has only `General notes`. After each note that is saved, it is at `General notes` again. A session that had no prompt yet, also since you resumed it, or that nothing was heard of for three days [is not in it](../docs/notes.md#list-the-sessions). Tab goes to the list, and Enter saves nothing in it.
- **The window opens beside the pet,** or on the main screen while the pet is hidden or off. Choose the item again to bring it to the front. There is never a second one.
- **Once it is saved,** the window closes and the pet says so. While the pet is hidden or off, the window only closes.
- **If the note cannot be saved,** the window stays with your text and says why.
- **If you close it without saving,** your text and the session you chose are there again the next time, until Buddy quits. If that session is no longer in the list, it says `not active now`, and the note is kept for it all the same. On a Mac, `Cmd+Q` in the window does that too, and the pet goes with it. An update and a crash also lose the text, as it is kept nowhere else. `Restart` in the menu keeps it.

The pet itself never takes the keyboard. Only this window does. [Notes](../docs/notes.md#from-the-desktop-pet) has the details.

## Change the pet

The pet draws what `buddy frames` draws without `--pet` and `--species`, so it is the same as in `buddy watch`. A species has [three looks](../docs/evolution.md#the-art-of-the-species), by the form that is drawn: the one that the Buddy has evolved to, or [the one that you chose](../docs/evolution.md#choose-a-form). `Change pet` in the menu lists the species and [your own pets](../docs/agent-integration.md#your-own-pet), with a mark at the one that is drawn. It runs [`buddy look`](../docs/agent-integration.md#one-look-for-every-view), so **every view on this device changes with it**, and the pet keeps no choice of its own. If your own pet cannot be read, the pet says why, and nothing changes.

- To go back to no choice at all, run `buddy look --reset` in a terminal.
- With several pets of your own and none chosen, the menu says why it draws the species instead.
- What there is to choose and which one has the mark is asked anew once a minute, and also when the cursor comes onto the pet or, except on Linux, onto the icon of the menu.
- With a `buddy` whose `buddy status --json` has no `looks`, the item is gray.
- **The icon of the menu shows the same pet**, and changes with it, also when a species takes another look. It holds still whatever the pet does, and stays while the pet is hidden. Until `buddy frames` has said how the pet looks, it is the sprout of the app. With a `buddy` whose stream has no `still`, it does not follow the pet. The app itself keeps the sprout in the Finder and in launchers.

## The size

**A new pet is small and grows with its [level](../docs/progression.md#level).** The medium size is unlocked at level 5, the large one at level 10 and any size between small and large at level 20. When that happens while the pet runs, it says so, and at levels 5 and 10 it takes the new size. `Size` in the menu shows them, a locked one in gray with its level.

- **To give it any size**, choose `Any size…` there. Then drag the pet up to make it larger, or down to make it smaller, and let go where it fits. A click leaves it as it is. Its feet stay where they are, except near an edge of the screen: there it first makes room for the largest size. A pet of your own changes smoothly. A species is drawn in whole pixels, so it has nine sizes on a Retina screen, and five on one at 100 %.
- **To keep the size it has**, turn off `Grow with the level` there. Choosing another size does that too. The next level then still unlocks one, but the pet stays as it is.
- **If you cannot see a small pet well**, unlock every size at once: choose `Edit settings…`, change the line `"all_sizes": false` to `"all_sizes": true`, save the file and choose `Restart`. Then choose the size in the menu.
- **If you had the pet before there were locked sizes**, it keeps the size it had, and the smaller ones. The larger ones come with their level. It does not grow by itself unless you choose `Grow with the level`.
- **What was unlocked stays**, also if the level falls. It holds for this device. On another one, a new pet starts small and gets its size once [sync](../docs/sync.md) has brought the logs.

[Decision 033](../docs/decisions/033-sizes-by-level.md) says why it is so.

## Evolve the Buddy

From level 10 on, some levels make [an evolution](../docs/evolution.md#ready-and-evolved) ready. It never plays by itself: you begin it.

- **A small star** at the top left of the pet says that one is ready. It stands [close to an infant too](../docs/evolution.md#where-the-star-and-the-number-stand), and so does the number of sessions. On macOS 11.0 to 11.2, both stay at the corners of the picture, because the web view there cannot move them in. The star holds still, is there with the effects off too, and clicks go through it.
- **`Begin <milestone>`** is then the first item of the menu, such as `Begin Evolution`. A click on it runs `buddy evolve` with the form that the item stands for. If several are ready, each takes a click of its own. So a click never does another step than the one it names, and the pet says why if there is nothing to do any more.
- **The burst** plays at once, also while a session waits, because you asked for it. The number of sessions shows as always. `buddy evolve` in a terminal on this device plays it too. An evolution that [sync](../docs/sync.md) brings from another device only changes the form. With the effects off, the pet only says the name.
- **While the pet is hidden or gray,** so is the item: gray, because you would not see it happen.
- **`Form` in the menu** shows the pet in a form that it has evolved to. `Latest`, at the top, follows each evolution. The mark is at what was chosen. A form is gray until the Buddy has evolved to it, with its level beside it, or `(ready)`. It runs [`buddy look --form`](../docs/evolution.md#choose-a-form), so every view on this device follows. If you evolve the Buddy while another form is chosen, the burst plays around that one, and it stays. With a `buddy` that cannot do it yet, the submenu is gray.
- **`Play again` in the menu** lists the evolutions that the Buddy has had, the highest first. A click [plays one once more](../docs/evolution.md#play-it-again): the look before, the burst, and the look after with the name for ten seconds. Then the pet is as it was. Nothing is written, and no other view shows anything. An evolution of your own, another pet or form, and hiding the pet end it at once. The submenu is gray without an evolution, while the pet is hidden or gray, and with a `buddy` that cannot do it yet.
- **A click on the pet** opens the most urgent bottle, as ever.
- **With an older `buddy`,** there is neither star nor item.

## The effects

Once you have [evolved](../docs/evolution.md#evolve) the Buddy, which its level allows from 10 on, the pet has a glow around it, and after later evolutions wisps and motes that rise. They grow with its [form](../docs/evolution.md#the-forms), and the stream says how strong they are and in which colors. They look as in `buddy watch`, for your own pet too, but for a color that is [nearly white](../docs/evolution.md#the-effects), and are drawn behind it in the room in which it also jumps. They also close around its feet, where `buddy watch` draws nothing. The window has room for that, which may reach beyond the edge of the screen or behind the Dock, so the pet stands as low as without them.

- **`Effects` in the menu** turns them off and on. It runs [`buddy look --effects`](../docs/agent-integration.md#one-look-for-every-view), so `buddy watch` follows, and the app keeps no setting of its own. After you did that in a terminal, the mark follows within a minute, or when the cursor comes onto the pet.
- **Beyond the pale rim, there is a faint shade of the color of the form,** so that the glow shows on a light background too. For `glint`, whose color is nearly white, it is a light gray. `buddy watch` has none, and Legendary needs none.
- **While a session waits, or the pet naps,** only the glow is left, and [the burst](#evolve-the-buddy) if you evolve the Buddy just then.
- **With an older `buddy`,** there are none, and the item is gray.

## On and off

`buddy desktop off` hides the pet on this device, and `buddy desktop on` shows it again, while the app is open. `Show on this device` in the menu runs the same commands. If you open the app while the pet is off, it asks whether to turn it on. A start at login does not ask. With a `buddy` from before `buddy desktop`, `Show on this device` is gray and the pet always shows.

`Hide` in the menu is the app's own and leaves the switch alone: it hides the pet for 30 minutes, 1 hour or 2 hours. Then the pet comes back by itself, also if the computer slept meanwhile. `Show now` there ends it sooner, as does opening the app again.

## Updates

`Check for updates…` in the menu updates the pet, the program `buddy` and [the mod in Claude Code](../docs/agent-integration.md#update-the-mod). It asks GitHub which release is the newest and Claude Code whether the mod is installed, and then lists what it would update. **It asks only on that click, and updates nothing before you choose `Update`.** GitHub hears nothing about you or your sessions.

**The pet, on a Mac.** It fetches the new version, checks that it is signed by the same developer and notarized by Apple, takes its place and comes back after a moment. If anything goes wrong, the pet says so, and the app you had stays or comes back.

**The program** is updated by whoever brought it, while you go on using the pet:

| Your `buddy` | What the click does |
| --- | --- |
| In `~/.local/bin`, where npx puts it | On a Mac, it changes together with the pet. |
| From cargo | `cargo install` compiles the new version, which takes some minutes. It also takes the place of one that you installed with `--git` or `--path`. |
| From Homebrew | `brew upgrade buddy`. Homebrew gets a new version some time after its release. Until then, the pet says that it is still the old one. |
| Anywhere else, or a link to a build of your own | The pet tells you that it is older and how to update it, and leaves it alone. It still offers to update the mod. |

- **The mod** is updated if it is installed for you, and not for one project only. Then type `/reload-plugins` in open sessions. It is the one in the default config directory of Claude Code, or in that of `CLAUDE_CONFIG_DIR` if the pet was started with it. For others, take [the commands](../docs/agent-integration.md#update-the-mod). Nothing tells whether the mod is old. So if all else is the newest, the pet says that and offers `Update the mod`.
- **If one of them fails**, the others go on. The pet then says why, and `Copy the command` gives you what to type.
- **If you quit the pet meanwhile**, cargo stops and your old program stays. Homebrew and Claude Code finish the step that they have begun. Click again to update what is left.
- **On Linux and Windows**, the pet cannot replace itself. `Copy the command` puts `npx buddy-pet@latest` into the clipboard. Paste it into a terminal. For some minutes after a release, that can still bring the version before. Once the pet is the newest, another click updates the program and the mod as on a Mac.
- **With Homebrew on Linux**, run `buddy connect` again afterwards, because the hooks name the folder of one version.
- **On Windows**, a program that runs cannot be replaced, so the pet tells you the command of cargo. It finds the mod only if Claude Code is a `claude.exe`, and not with the one from npm.
- **The command of npx also works** for an app that you built yourself, and for one that you opened right from your downloads, which macOS does not let change itself. npx puts the pet into `~/Applications`, so delete another copy elsewhere.
- **Right after a release**, its files can be missing for up to an hour. The pet then says so.
- This needs `curl`, which macOS and Windows have.

The first release with this is 0.6.0. To get there from an older one, run `npx buddy-pet@latest` once more. Up to 0.7.0, the click updates only the pet and a `buddy` in `~/.local/bin`. [Decision 034](../docs/decisions/034-updates-on-a-click.md) says how the pet knows that a new version is genuine, and [decision 043](../docs/decisions/043-one-click-for-all-three.md) who is asked for the rest.

## On Linux

It needs a Wayland compositor with the protocol `wlr-layer-shell`, by which bars and launchers float above windows. It was tried in [Hyprland](../docs/tried-live.md#the-pet-on-the-desktop). Others have the protocol too. In Sway, it was tried without a screen, and in KDE Plasma not at all. **On GNOME and on X11, the app says that it cannot float there and ends.** `buddy watch` shows the same pet in any terminal.

To build it, you need Rust 1.97 or later and, besides [the libraries to run it](#install), `base-devel` on Arch Linux and Omarchy. On Ubuntu 24.04 or later, it is `build-essential`, `pkg-config`, `libwebkit2gtk-4.1-dev` and `libgtk-layer-shell-dev`. From the folder `desktop/` of [the repository](https://github.com/JinyangWang27/buddy):

```sh
cargo build --release -p buddy-desktop
target/release/buddy-desktop
```

However you got it, start it inside Hyprland: from your launcher, a terminal or Hyprland's configuration. Everything in the table above holds here too, with these differences:

- **The menu** opens with a right click on the pet. It is also in the tray, if your bar has one. Hyprland itself has none. If the pet is hidden, start the app again to get it back. While the menu is open, the pet stands still.
- **The main screen** is the first one that the compositor names, because Wayland knows no main one. The pet stands there until you drag it, and while its own screen is gone. Room for your bar is not left free.
- **A click never takes the keyboard** from the window you type in. Only the window for [a note](#take-a-note) does.
- **The window for a note** opens where the compositor puts it, because Wayland lets no app place its windows. Hyprland probably tiles it like any other, which nobody has tried yet. A rule of yours for the title `Take a note` can let it float.
- **On an empty workspace, a drag reaches only about 200 points to the side at a time.** With no window there, Hyprland ends it at the edge of the pet's own surface. The pet stays where it got to, so drag it again.
- **The pet shows above a window in full screen.** Hyprland cannot pass such a window straight to the screen while the pet is on that monitor, which matters for games. `Hide` in the menu helps.
- **`Open at login`** writes `~/.config/autostart/Buddy.desktop`. Hyprland alone does not read that folder. If your session does not either, start the app with `--at-login` from Hyprland's configuration, for example with `exec-once = ~/.local/bin/buddy-desktop --at-login`.
- **The [key for the next session](#a-key-for-the-next-session)** is not in the menu, since Wayland gives no app the keys of others. Bind one in Hyprland's configuration instead, for example with `bind = SUPER CTRL, B, exec, ~/.local/bin/buddy-desktop --next`. It asks the pet that is open. If none is, it starts one, and the next press goes to a session.
- **The jump** works for tmux as on macOS, and for [Ghostty 1.4 or later in Hyprland](../docs/agent-integration.md#ghostty-on-hyprland). Rex and cmux were only tried on macOS. In any other terminal, the pet shows the text of the bottle.

## Settings

`Edit settings…` opens `settings.json` in the app's folder, `~/Library/Application Support/com.github.jinyangwang27.buddy.desktop/`, and on Linux `~/.config/com.github.jinyangwang27.buddy.desktop/`. Choose `Restart` afterwards. If the file cannot be read, the pet says so and never replaces it: what you change in the menu then lasts only until you quit. Where the pet stands is in `position.json` beside it. Nothing in them goes into Buddy's data directory or syncs. If you close one of them to other users of the computer with `chmod`, it stays closed when the pet writes it.

| Field | Meaning |
| --- | --- |
| `buddy` | The path of `buddy`, if it is not on the `PATH`, in `~/.cargo/bin`, `~/.local/bin`, or where Homebrew puts it: `/opt/homebrew/bin`, `/usr/local/bin` or `/home/linuxbrew/.linuxbrew/bin` |
| `buddy_home` | The data directory, passed on as `BUDDY_HOME`. Set it if your shell sets `BUDDY_HOME`: an app from the Finder does not see it, and would read another data directory than your hooks write to. `Read BUDDY_HOME from your shell` in the menu fills it in: it starts your shell once, as a terminal does, with `.zshrc` or `.bashrc`. |
| `all_sizes` | `true` unlocks [every size](#the-size) at any level. For whoever cannot see a small pet well. |
| `unlocked`, `grows` | Kept by the pet: [what the level has unlocked](#the-size), and whether it grows by itself. A `size` that is locked does not count, and neither does a `height` before any size is unlocked. |
| `height` | Kept by the pet: the height you gave it with `Any size…`, from 64 to 128 points. It counts in place of `size`. |
| `rex_client` | Passed on as `REX_CLIENT`, for several connected Rex apps |
| `shortcut` | The [key for the next session](#a-key-for-the-next-session), if not the default one |
| `shortcut_on` | Whether that key is on, as in the menu |
| `size` | `small`, `medium` or `large`: 64, 96 or 128 points high |
| `remind_after` | The minutes until a [reminder](#reminders), 5 if it is left out. Any whole number from 0 on works, and `0` means never. |

## The jump from the desktop

What each terminal needs is in [the guide](../docs/agent-integration.md#jump-to-the-pane). From the desktop, it matters more:

- **Rex** needs Remote Control in its settings. Without it, the pet says so after a click.
- **cmux** refuses programs from outside its terminals unless you turn on its Automation mode, in Settings > Automation in cmux. That allows every program of your macOS user to control cmux, so it is your choice. Buddy never changes it. Without it, the pet shows the text of the bottle and brings cmux to the front as it is.
- **tmux** switches its client, but the terminal around it is not known and is not brought to the front. The pet adds `/opt/homebrew/bin` and `/usr/local/bin` to the `PATH` of its processes, so a tmux from Homebrew is found.
- **Terminal** needs [your permission](../docs/agent-integration.md#terminal-and-iterm2). At the first click, macOS asks whether Buddy may control Terminal. The question stays, but the click waits for five seconds at most. So click again after you have allowed it. Without the permission, Terminal comes to the front as it is, and the pet says so.
- **iTerm2** needs version 3.5 or later and no permission.
- **Any other terminal on a Mac**, such as Wave or the one of VS Code, comes to the front as it is. So should an app that runs an agent without a terminal, such as WorkBuddy. Buddy cannot pick the tab or the session there. The pet says so, and [you look for the session](../docs/agent-integration.md#other-terminals-on-a-mac).

## On Windows

The pet is the same, and what is said above holds, with these differences:

- **Its menu is in the notification area** of the taskbar, maybe behind the arrow there, and a right click on the pet opens it too. The pet has no button in the taskbar.
- `buddy` is looked for on the `PATH` and in `%USERPROFILE%\.cargo\bin` and `%USERPROFILE%\.local\bin`. The settings are in `%APPDATA%\com.github.jinyangwang27.buddy.desktop\`.
- **There are no [reminders](#reminders)** yet.
- **`Read BUDDY_HOME from your shell` is not in the menu**, since an app gets the same variables of the user as a terminal. Set `buddy_home` in the settings if only a profile of PowerShell or Git Bash sets `BUDDY_HOME`.
- **A click jumps to the tab of the session** in [Windows Terminal](../docs/agent-integration.md#windows-terminal), or to its console window. If Buddy cannot tell the tab, its window comes to the front and the bubble says so. A session in another terminal, such as that of VS Code, has no pane.
- **A session inside WSL does not show.** Its hooks write to the data directory inside WSL, and the pet reads that of Windows.
- The pet needs Microsoft's WebView2, which is part of Windows 11 and of a current Windows 10.

What Buddy itself can do on Windows is in [the architecture](../docs/architecture.md#windows). Its hooks for Claude Code need Git for Windows, and the other agents cannot be connected yet.

### Build it, or try the build of the workflow

From this folder, `cargo run --release -p buddy-desktop`. A debug build also opens a console.

Each run of [the workflow](../.github/workflows/desktop.yml) that touched the pet keeps `buddy-desktop-windows-x64-unsigned` for two weeks, with the pet and a `buddy.exe` of the same commit. It is for trying, and to download it, one has to be signed in to GitHub. **Neither file is signed**, so Windows warns at the first start of the pet with "Windows protected your PC". `More info` and then `Run anyway` start it. Where Smart App Control is on, there is no such button and the pet does not start: [Windows has no exception for one app](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions).

### To try on Windows

Nobody has tried it on a PC yet. The workflow starts the pet on a real desktop of Windows Server with one screen, and moves a mouse there that Windows makes up. That test covers the window above the one in front, the keyboard that stays there, clicks that go through where nothing is drawn, the bubble, a click, the menu, a drag, the switch, that no console shows, and that no `buddy.exe` is left if the pet is killed. A second test turns on the key for the next session, presses it, and tries it while another app has it. A third one opens Windows Terminal with several tabs and windows, and a console window, jumps to each and types there. A script stands for the agent. What they cannot tell:

1. How it looks while it moves: whether it flickers or jumps while a bubble opens or the cursor comes and goes.
2. A real mouse or touchpad: click, drag, and a click right after the cursor came in fast.
3. Two screens with different scales, beside and above each other: dragging from one to the other, pointing at it and clicking it on both, and unplugging the one it stands on and plugging it in again. Windows may then give the screens other numbers, and the pet knows a screen by its number.
4. `Win+Tab` and a second virtual desktop. It should not be among the windows, and it should show on every desktop.
5. A video or a game in full screen. It probably shows above it.
6. A drag while a program that runs as administrator is in front, such as the Task Manager.
7. The jump with Claude Code itself: two sessions in tabs of one window, whose titles change, one in a second window, and one in a split. A click brings the right tab to the front, and typing goes there.
8. The menu in the notification area: hide, size, `Edit settings…`, which should open in front, open at login with a restart of Windows, and quit.
9. [`Take a note…`](#take-a-note), from the pet and from the notification area, with another app in front: the window comes to the front beside the pet, and typing goes into it at once. After Enter, Esc, `Cancel` and the button that closes it, the keyboard is back in the app from before. With an input method, such as Pinyin: Enter and Esc go to it while it composes. Two screens with different scales. The list `For:`: Enter and Esc while it is open belong to it, and Enter on the closed one saves nothing. Close the window, let a session finish or begin another one, and open the window again: the list says so, and the cursor is in the field, also if it was in the list before.

## To try on a Mac

What was seen so far is [on record](../docs/tried-live.md#the-pet-on-the-desktop): the jump of step 1 with Rex, a drag, the menu, and `buddy desktop off` and `on`, all before the pet got its motions and the rest of its menu. Since then, a click [to cmux, Terminal and iTerm2](../docs/tried-live.md#the-jump), a reminder and [an evolution](../docs/tried-live.md#the-pet-on-the-desktop). Much of the rest was seen [on Linux](../docs/tried-live.md#in-sway-with-a-mouse), but not on a Mac. What the steps below do not call seen is still to be tried.

1. In Chrome, with Rex behind it and Remote Control on: a session that starts to wait makes the pet wave within about half a second. A click brings Rex to the front with the right session, and the bottle is gone in `buddy watch` and in the mod.
2. The same in cmux, where a click works with Automation mode on by the word of its user, with several sessions and windows, and in tmux inside Rex.
3. Started from the Finder with `BUDDY_HOME` set only in `.zshrc`: the menu shows the right data directory after `Read BUDDY_HOME from your shell`.
4. No colored background around the pet. A click on a transparent part goes to the window behind, also right after the cursor moved in fast.
5. Whether a drag starts at all and follows the cursor closely, also after a moment of holding still, and whether the pet then stays where it was dropped, after pointing at it and after a restart.
6. With a second screen, best with another scale than the first: dragging from one to the other, pointing at the pet and clicking it on both, and unplugging the one it stands on.
7. At each edge of the screen, the bubble opens on the side with room. Whether the pet jumps for a moment while a bubble opens or closes.
8. Whether a click takes the keyboard focus from the app in front. Type in that app before and after a click for which nobody waits.
9. Whether the pet shows above an app in full screen, on its Space. It probably does not.
10. After `kill` of `buddy frames`, the pet turns gray and comes back. After quitting, no `buddy frames` is left.
11. `buddy desktop off` and `on` in a terminal, the item in the menu, and opening the app again from the Finder while the pet is off: the question must come to the front.
12. The XP that rises after a click on the pet and after `Open all finished`: whether it moves smoothly, and in the picture of your own pet too. `Open all finished`, `Go to session` and `Change pet` in both menus, with several sessions that wait. Also from the menu bar while the pet is hidden, and while a session starts to wait with the submenu open there.
13. `Hide` for 30 minutes, once with the Mac asleep in between: the pet must be back when the time is up.
14. A session in Wave, with another app in front: a click brings the terminal back and the bubble names it. Also with its window minimized, on another Space and in full screen, and with several windows. In Terminal, a click [brought the right window](../docs/tried-live.md#the-jump), and in iTerm2 the right one of two tabs. Still to try there: several tabs in Terminal, several windows in iTerm2, another Space, full screen, and Terminal once without the permission.
15. The [key for the next session](#a-key-for-the-next-session): turned on in the menu, then pressed in Chrome and in a terminal, twice with two sessions that wait. No letter arrives in the app in front. Once more while the pet is hidden, where the keyboard has to be in the terminal afterwards. Then with a key as `shortcut` that another app has.
16. How much the pet takes with every session idle, and while it moves.
17. A [reminder](#reminders), with the app built as above and not with `cargo run`. That it comes once and that a click opens the right bottle [was seen](../docs/tried-live.md#the-pet-on-the-desktop). Still to try: whether that click ends on the right tab of Rex, and in other terminals. A click with the pet hidden and with it off, which must neither show it nor ask to turn it on. A notification right after a click on the pet, so that Buddy is the active app, and with another app in full screen. After `Quit Buddy`, a click on one that is still there, which starts the app and goes to the session. After "Don't Allow", choosing a time makes the pet say so.
18. The [size](#the-size), with [a level to try things with](#a-level-to-try-things-with): whether the pet stays on its feet and does not flicker while you drag it with `Any size…`, also near an edge of the screen and with a pet of your own. That a click ends it without opening a bottle. That `Any size…` from the menu bar says why it cannot be done while the pet is hidden.
19. An [update](#updates) from one real release to the next, with a `buddy` in `~/.local/bin`, with one of cargo and with one of Homebrew, each with the mod installed. CI updates an app that it signed itself, from a made-up release, with scripts in the place of cargo and Claude Code. Not tried is what needs Apple: the certificate of a release, and that it is notarized. And what needs the real programs: whether cargo finds its compiler when the pet was opened from the Finder, whether Homebrew sees a release of the same day, and whether the mod is the new one after `/reload-plugins`. While cargo compiles: a click on the pet, a [note](#take-a-note) that is being typed when the new program starts, and `Quit Buddy`. While Homebrew works: `Quit Buddy` with a pet that was opened at login. With everything up to date: `Update the mod`.
20. [The effects](#the-effects), with [a level to try things with](#a-level-to-try-things-with): whether they can be told from a light and a dark desktop, beside a species and a pet of your own, and at every size. Whether the glow closes around the feet, also of a pet that was dragged down to the Dock, and whether the pet stands as low there as before. Whether the pet blinks while they move. Whether they follow `buddy evolve`. A click right beside the pet, which must reach the window behind. `Effects` in the menu with `buddy watch` open. With reduced motion set. How much of the processor the pet takes at rest at level 9, 10 and 100.
21. A [note](../docs/notes.md#where-it-shows) in the bubble after a click: a short one, one of 120 characters and three at once. Each time it has one line, cut with `…` before the edge of the bubble, and the pet stays where it is.
22. [An evolution](#evolve-the-buddy), with [a level to try things with](#a-level-to-try-things-with): whether the star is noticed, and can be told from a light and a dark desktop at each size. Beside the infant of each species, at each size: whether the star and the number of sessions stand close to it, cover neither its face nor its raised hand, whether the `+15 XP` after a click can be read beside a small one, where it may pass partly under the number, and move to their places together with the new look of the first evolution, also in a drag. A click on the star, which must reach the window behind. `Begin …` in the menu at the pointer and in the menu bar, once for each that is ready: it is at the top, a click plays the burst, and the next name takes its place until none is left. A second click while the burst still plays. The same with `buddy evolve` in a terminal, with a session that waits, with the effects off, and with reduced motion. While the pet is hidden or `buddy desktop off` holds, the item is gray. With the menu open at the pointer while `buddy evolve` runs in a terminal, a click on the item that is out of date: the pet says why.
23. `Form` in the menu, at the pointer and in the menu bar, with [a level to try things with](#a-level-to-try-things-with): the mark, what is gray and why, and that the pet and an open `buddy watch` follow a click at once. An evolution with `Hatchling` chosen, once with the pet dragged meanwhile: the burst plays, and then the pet has no effects. With the menu open at the pointer while `buddy look --form` runs in a terminal. A chosen form whose level is gone, which is gray and has the mark.
24. `Play again` in the menu, at the pointer and in the menu bar, with [a level to try things with](#a-level-to-try-things-with) and several evolutions done: the highest is at the top, and one that is only ready is not there. For a species and for a pet of your own, with and without sheets for its forms: the look before, the burst, the look after with the name, and then the pet, the star and the number of sessions as they were. Whether a second is long enough for the look before. A second click while one plays. `buddy evolve`, `buddy look --form` and `--species` in a terminal meanwhile, a drag, and `Hide`. With a session that waits, with the effects off, and with reduced motion. An open `buddy watch` shows nothing of it.
25. [`Take a note…`](#take-a-note), in the menu at the pointer and in the menu bar, with another app in front:
    - The window opens beside the pet, whole on its screen, and typing goes into the field at once. Also with the pet at an edge, on a second screen, hidden and off, and from another Space and an app in full screen.
    - After Enter, Esc, `Cancel`, the red button and `Cmd+W`, the app from before has the keyboard again, and the pet shows as before. Also if you went to a third app and back to the window meanwhile. If you work in another app when the note is saved, you stay there.
    - With an input method, such as Pinyin: Enter and Esc go to it while it composes, and do nothing else.
    - What you typed is there again after Esc, and after choosing the item twice. `Cmd+V` and `Cmd+Z` work. `Cmd+H` hides the window and not the pet. `Cmd+Q` quits Buddy with the pet, and the text is gone. After `Restart` in the menu, it is still there.
    - `For:` is below the field as soon as the window is there, with `General notes`. The sessions come into it a moment later, while you type, and the keyboard stays in the field. It lists the sessions of Claude Code with what they do, those that wait first and those that are idle last, and looks right in light and dark mode. Open it with the mouse, and with Tab and Space: the arrow keys and Enter choose, and Esc closes only the list. Enter on the closed list does nothing. Choose the item again with the cursor in the list: it stays there. In the field again, Enter saves. The pet names the session, and the note shows with its next bottle. The next note is for `General notes` again.
    - A session that is chosen in a draft and has its bottle opened: after Esc and choosing the item again, it is still chosen and says `idle`. Once it has ended too, it says `not active now`. With no session at all, `For:` is there with `General notes` alone.
    - With the pet hidden and with it off, a saved note closes the window and shows nothing else.
    - After `kill` of the process of this page, `com.apple.WebKit.WebContent`, with the window closed: no window comes up. With the window open, it stays, empty, and takes no keyboard from another app.
    - With a folder for notes that is gone: the window stays with the text and the reason, also read out by VoiceOver.
    - In dark mode, no white flash as it opens.
    - A click on the pet and a drag afterwards still take no keyboard.

### A level to try things with

[`desktop/tests/level.sh`](tests/level.sh) writes a made-up log, so that you can see a low level, and one that rises, without touching your own Buddy. Quit the pet first, because only one runs at a time. From the folder of the repository:

```sh
(cd desktop && cargo build -p buddy-desktop)
sh desktop/tests/level.sh /tmp/buddy-level 4
BUDDY_HOME=/tmp/buddy-level BUDDY_DESKTOP_HOME=/tmp/buddy-level/desktop desktop/target/debug/buddy-desktop
```

It is a new pet there, with settings of its own. It takes the `buddy` that is installed. To try one that you built, put `PATH="$PWD/target/debug:$PATH"` before the last line. `sh desktop/tests/level.sh /tmp/buddy-level 5` in another terminal makes it grow. `rm -r /tmp/buddy-level` removes it all.

The Buddy naps there, so of [the effects](#the-effects) it shows only the glow. A session that works wakes it up:

```sh
echo '{"hook_event_name":"UserPromptSubmit","session_id":"try","cwd":"/tmp/web"}' |
  BUDDY_HOME=/tmp/buddy-level target/debug/buddy hook claude
```

The effects come with an evolution, for which there has to be a Buddy. Hatch one there, go to level 10, 20, 30, 50, 75 or 100, and evolve it once for each, in the menu of the pet or with the last line. With `HOME` there too, neither command can touch your own Buddy:

```sh
sh desktop/tests/level.sh /tmp/buddy-level 30
HOME=/tmp/buddy-level BUDDY_HOME=/tmp/buddy-level target/debug/buddy hatch Momo
HOME=/tmp/buddy-level BUDDY_HOME=/tmp/buddy-level target/debug/buddy evolve
```

## To try on Linux

In Hyprland on a real computer. So far, the pet [showed there](../docs/tried-live.md#the-pet-on-the-desktop) without a window around it, and a click brought Ghostty back in an earlier build:

1. A click, the bubble and the menu, and whether the keyboard stays in the window you type in.
2. Whether a drag follows the cursor closely, also from one monitor to another with a different scale.
3. How much the pet takes: `buddy-desktop`, its two processes of WebKit and Hyprland in `top`, with the pet at rest.
4. Whether your bar shows the icon, and whether its menu works there.
5. Suspend and resume, and closing the lid with a second monitor.
6. A [reminder](#reminders) with your notification service: whether it shows, and a click on it.
7. [`Check for updates…`](#updates) with the newest pet, an older `buddy` of Homebrew or cargo and the mod. With Homebrew, the pet has to say that `buddy connect` is needed.
8. [`Take a note…`](#take-a-note): whether the window takes the keyboard when it opens, and when the item is chosen again while it is behind another one. Whether the window from before has the keyboard after Enter and Esc. An input method, such as fcitx5. How it looks when it is tiled. The list `For:`: whether it opens in its place, with the mouse and with Tab and Space, and Esc closes only the list.

Results go into [Tried live](../docs/tried-live.md).

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
BUDDY_BIN="$PWD/../target/debug/buddy" cargo test --workspace --locked
npx -p typescript tsc -p .
node --test tests/*.test.js
```

`BUDDY_BIN` names a built `buddy`, which the tests in `core/tests/frames.rs` run. Without it, they pass without running anything, but fail where `CI` is set. `cargo test -p buddy-desktop-core` also reads what the CLI's own tests wrote to [`tests/contract/`](../tests/contract/README.md), which needs no `buddy`. [The workflow](../.github/workflows/desktop.yml) runs all of these on macOS, and the first three on Linux and Windows, there with the tests of the core alone.

On Windows, `BUDDY_BIN` ends in `.exe`, and three more tests try the pet, its key and the jump on the desktop. They move the mouse, cover the screen and open terminals for a minute, so they run only if `BUDDY_PET` names a pet that was built with `--release`. They need Windows Terminal, Git for Windows and Node. They have a data directory and settings of their own, through `BUDDY_HOME` and `BUDDY_DESKTOP_HOME`, but a pet that runs has to be closed first:

```sh
cargo test -p buddy-desktop --test windows --locked
```

On Linux, three scripts start the pet in Sway without a screen, as the workflow does: `tests/sway.sh`, `tests/grow.sh` and `tests/menu.sh`, each with the paths of the pet and of `buddy`. The last one clicks the items of the menu over D-Bus and looks at what comes of each. It fails if there is an item that it does not know. On a Mac, `tests/key.sh` presses the key for the next session, with the paths of the program inside `Buddy.app` and of `buddy`. `tests/update.sh` updates the app by a click, with the paths of `Buddy.app`, of `buddy` and of a pet that was built as version 99.0.0. It replaces your own pet and the `buddy` of cargo, so it runs only where `CI` is set. Both need the permission to control the Mac.

What differs between the systems is in `src-tauri/src/platform/`. On Linux, `BUDDY_DESKTOP_PLAIN=1` leaves the pet an ordinary window that is placed and polled as on macOS. With it, that code can be tried on X11, for example under Xvfb.

### Where a change belongs

- **A rule that needs no window** goes into the core, `core/src/`, with unit tests: when something shows, what a text says, what counts as a click. [`core/src/lib.rs`](core/src/lib.rs) lists its modules, and each says at its top what it is for.
- **What the pages draw** is in `ui/`: `index.html` is the pet, and `note.html` the window for a note.
- **Everything else** is the app, `src-tauri/src/`. Its files are in layers, and each uses only those above it in this table, or others of its own:

| Layer | Files | What it does |
| --- | --- | --- |
| State | `state`, `threads` | The shared state, its fields grouped by feature. It uses no other module of the app. The settings are in it together with their file, as `Kept` of the core, and the app has no other way to that file. So it is read and changed only under the lock. `threads` takes work to the main thread, or a command of `buddy` to one of its own, and uses only the state. |
| Systems | `platform/` | What differs between systems. It gets what it has to call as a struct of plain functions. |
| Views | `page`, `desk`, `tray` | The page, the window, and the menu at the icon, which only shows |
| Showing | `present.rs` | The one place that sends to the page, settles the window and refreshes the menu together |
| Features | `settings`, `showing`, `shortcut`, `remind`, `update`, `jump`, `status`, `note` | They change the state and call `present`. `note` also has the window for a note. |
| Coordination | `app`, `commands`, `pointer`, `actions`, `supervisor` | The start, the threads, the commands of the pages and the menu, and what follows from a line of the stream |

No module uses another one in a circle. **Nothing is called on the window, the menu or the page while the lock of the state is held.** No test checks these rules.

### Add a reward for a level

Add one variant to `Reward` in `core/src/unlock.rs`, with its level and its name. The settings then keep it once it was reached, and the pet tells of it when the level rises. What it unlocks asks `Settings::has`. The sizes do that in `Settings::can_have`. Then add it to the [table of the levels](../docs/progression.md#what-a-level-unlocks).

### Change an effect

`ui/effects.js` draws them from a silhouette, the time, and the numbers and colors in `form`, and decides when there is something to draw. It has no list of forms or colors, and none may come there: a new form is a change of the CLI alone. A color that is too close to white for a light desktop gets darker by a rule in `shown`, whichever pet it belongs to. The page only takes the silhouette from what it has drawn and puts the result behind it. `buddy watch` has the formulas of the glow, the aura and the particles in `src/view/beach/effects.rs`. No test compares the two. The burst, the shade beyond a pale rim, what is below the feet and the star, which is in `ui/star.js`, are only here, and so is every effect to come, by [decision 035](../docs/decisions/035-forms-by-level.md#who-decided).

### Add an item to the menu

An item that is always there is one more variant in `Fixed` in `core/src/menu.rs`, with its name, which is its ID. One that follows the state, or stands above `Go to session`, is a `Choice`, with a `Kind` of its own. The build fails until `src-tauri/src/actions.rs` says what a click on it does. `tests/menu.sh` fails until it clicks the item too.

### Add a command for a page

Besides the function in `src-tauri/src/commands.rs` and its line in `app.rs`, it needs its name in `src-tauri/permissions/pages.toml`, under the page that calls it. Without that, Tauri refuses it. So neither page can call what is for the other. The tests in `app.rs` and `tests/note.test.js` compare the lists. The page of the pet hears from the app by events. That of the note has no permission for these, because it would then hear those for the pet too. It gives the app a channel with `note_ready`, by which it hears of each opening.

### Add a motion

Add one object to `MOTIONS` in `ui/motions.js`. It says how urgent the motion is, when it starts, by the change from one look at the signals to the next, and which pose the pet has after some time. The player in `ui/motion.js` plays whatever is in the list and stays as it is, and so do the other motions. The tests check each motion in the list for the room it has and for leaps.

- **Say what it tells the user**, or leave it out. The wave stays for a session that waits, and then only a motion with `isByHand` moves the pet.
- **For something the pet does now and then**, start it with a new beat, as `stretch` does. Of several with one priority, a beat plays any one.
- **If the signals do not tell what it goes by**, add a field to `Signals` in `ui/types.d.ts` and fill it in `ui/signals.js`. What the page does not know either has to come through the stream.
