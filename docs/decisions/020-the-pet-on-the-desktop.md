# 020 — The pet on the desktop

**Status** Accepted, and released since 0.3.0. On macOS, on Linux where the compositor has `wlr-layer-shell`, and on trial on Windows. [Decision 025](025-downloads-of-the-desktop-pet.md) is about its downloads.

The pet is seen in Claude Code and in the terminal. Whoever looks at a browser or an editor does not see it, and that is when it matters which session waits. So there is a third view: a small window on the desktop, above all others, with the same pet.

## A view, like `buddy watch`

**It runs while it is open and starts nothing that outlives it**, except for [an update](034-updates-on-a-click.md) that the user asked for. No hook starts it, it opens no port and runs no service, and it does not sync. It asks the network for one thing, [whether there is a newer version](034-updates-on-a-click.md), and only on a click. [With that click](043-one-click-for-all-three.md), it can also have the program and the mod updated. If it crashes, `buddy frames` ends with it. So Buddy still has no daemon, as in [decision 008](008-who-runs-sync.md#alternatives).

**It reads `buddy frames` as a child process, as the mod does, and runs `buddy open` for a click.** Animation, the state of the sessions and which pet is drawn stay in the CLI, so the desktop always shows what the mod shows. It does not link Buddy's Rust code: the CLI has no library target, and the loop in `frames` is what the pet needs as a whole. A second process costs about 3 MB for a species. Calling Buddy inside the app may be weighed again later.

**It uses the `buddy` the user installed and brings none of its own.** The hooks run that one. Two versions writing to one data directory would be a risk.

**It lives in `desktop/`, a Cargo workspace of its own.** `cargo install buddy-cli`, the package on crates.io and the checks of the CLI never build Tauri. Its part without a window, `buddy-desktop-core`, holds every rule and is tested on Linux too.

## The jump from the desktop

A jump started from the desktop is not one from a terminal. That jump is what the pet is for, so it is the first thing to try live, before the rest of the pet counts:

- **An app started from the Finder has a short `PATH` and none of the shell's variables.** The pet adds the usual folders to the `PATH` of its processes and passes `BUDDY_HOME` and `REX_CLIENT` from its settings, the same to `buddy frames` and to `buddy open`, so that what is read and what is written is one data directory. `buddy status --json` names the data directory, and the menu shows it.
- **tmux** is also looked for where Homebrew and MacPorts put it.
- **The terminal may stay behind the app in front.** `buddy open --raise` brings Rex or cmux to the front with the system's `open`, and only an app it has just seen running. The mod does not pass it. The terminal around tmux is not known, so nothing is raised for it.
- **In Terminal and iTerm2, it brings the tab.** iTerm2 has a documented link for it, which needs no permission, and so its AppleScript is not used. For Terminal, AppleScript is the only way, and macOS asks the user once whether Buddy may control it. That was avoided before, because the permission covers more than Buddy needs. But the choice is the user's, nothing asks before a jump to Terminal, and without the permission the app still comes to the front as in any other terminal. Which tab it is follows from the processes above the hook, as for the app. A device alone is not enough, since a new tab gets that of a closed one, so the start of the first process in the tab counts too.
- **In any other terminal, a Mac still brings the app.** Most terminals have no way to choose a tab from outside. Wave, for one, can only choose a block in the tab that shows, and only from inside. So the hook records the app that the session runs in, and the pet says that the user has to look for the tab. The answer calls this no jump: `jump` stays `unknown`. There is no list of apps, so a new terminal needs no new code. The app is found by the processes above the hook and not by the variable `__CFBundleIdentifier`, which names [the wrong one](../integration-reference.md#the-jump) for a terminal that was started from another. Where no process above is an app, nothing is raised, because the wrong app is worse than none.
- **Buddy never changes the settings of a terminal.** cmux refuses programs from outside its terminals unless its Automation mode is on, which allows every program of the user. After a refused jump, the pet says what that mode does and leaves the choice to the user. It never writes the configuration of cmux.

## The window

- **Transparent parts let the mouse through.** The app reads the position of the cursor about 30 times a second and compares it with the pixels of the picture and the boxes of the bubble, the badge and the lines. This needs no permission, unlike a global hook of the mouse. While a button is held, also during a drag, the window keeps the mouse.
- **What stays is the spot the pet stands on**, the middle of its lower edge, with its screen, and only a drag changes it. The window around it grows and shrinks with its texts, so its corner means nothing. Near an edge, the texts reach the other way, and the pet does not move. All of this is worked out in points, because on macOS Tauri multiplies positions with the scale of one screen or another.
- **The hand holds the pet where the button went down**, by its distance from the feet. A drag and `Any size…` begin only once the cursor has moved a little, and the app hears of that later still. Counted from there, the pet would stay behind by all that way, the more the faster the hand is. Counted from the corner of the window, it would jump if a bubble came or went in between.
- **On Wayland, it is made in [another way](#on-wayland).** There a window can neither place itself nor stay above others, and the cursor cannot be read.
- **It moves without new art.** The page bends the picture that the stream shows: it dangles in a drag, jumps when a session finishes or the level rises, and stretches now and then. So every species and every pet of the user's own can do it, and the terminal stays as calm as it was. The unused rows of a sprite sheet were not taken for this, since the species have none. A session that waits comes before all of it, except in the user's own hand: the pet then only waves, so that the wave keeps its meaning. It never walks around, because it would cover what the user works on. During a motion, the mouse goes by the picture at rest.
- **A motion is an object in a list.** It says when it starts and how it moves, and one player plays them all without knowing their names. So a new motion changes neither the player nor the others. There are no motions from files or plugins. The one hop when a session starts to wait is not in the list: it belongs to the wave and the badge.
- **No new art otherwise.** The five moods of the stream, a badge with the number of sessions that wait, and the text of the bottles. A species is enlarged by whole factors, so that its pixels stay square at any scale.
- **The pet keeps no choice of pet.** It runs `buddy frames` without `--pet` and `--species`, so it draws what `buddy watch` draws by default. A choice of the pet that every view follows belongs in the CLI. The menu offers that one: it runs [`buddy look`](021-one-look-per-device.md), and `buddy status --json` says in `looks` what there is to choose. So the menu never offers a species that the installed `buddy` does not know.
- **The icon of the menu is the pet at rest.** It changes with the pet and with nothing else, so that it stays an icon and costs nothing. The stream sends that picture as `still`, because only the CLI knows when another pet is drawn: the app sees poses, and cannot tell one from another pet. It shows the whole pet, since nobody can say where the head of a pet of the user's own is.
- **Its size grows with the level.** [Decision 033](033-sizes-by-level.md) is about that.
- **Whether it shows is a switch of the CLI too**, `buddy desktop on` and `off`, which the stream reports. The app follows it and changes it only when asked.

## A key for the next session

[A key](../../desktop/README.md#a-key-for-the-next-session) does from any app what a click on the pet does, for those who do not want to reach for the mouse. It runs the same `buddy open --raise`, so there is one rule for which session comes next.

- **Only the user turns it on.** An app that takes a key takes it from all others, and an update must not do that unasked. So it is one click in the menu.
- **The default has three keys to hold**: `⌃⇧⌘B` on a Mac and `Ctrl+Alt+Shift+B` on Windows. On a Mac, Control and Option together belong to VoiceOver, and [with Command and B it looks for bold text](https://support.apple.com/guide/voiceover/cpvokys08/mac). On Windows, [the system keeps its own key for itself](https://learn.microsoft.com/en-us/windows/win32/uxguide/inter-keyboard), and VS Code has `Ctrl+Shift+B` and [`Ctrl+Alt+B`](https://code.visualstudio.com/docs/configure/custom-layout). The guide of Windows also advises against `Ctrl+Alt`, which writes characters on some keyboards, and against keys for all apps. That is one more reason to leave it off.
- **A key that the user types with is refused**, such as a letter with only Shift or Alt, and so are media keys, which need a permission on macOS.
- **It asks the system for the key alone**, and hears of no other. That needs no permission. A key that another app keeps to itself is refused, and the pet says so for as long as the key is on. On a Mac, an app can also share a key, and then the pet gets it. Tauri's plugin was not chosen, because its version of the library underneath, `global-hotkey`, takes the key on macOS without noticing that.
- **On Wayland, the compositor has the keys.** `buddy-desktop --next` tells the app that is open to go on, so that any program that can bind a key can do it. The portal for global shortcuts was not chosen for now: Hyprland's users bind keys in their configuration anyway.

## On Wayland

An ordinary window cannot be the pet there. In Hyprland, rules for windows can make one float and stay, but clicks on its transparent parts are lost, and a click on the pet takes the focus. So the window becomes a surface of the protocol `wlr-layer-shell`, on the layer above everything. Hyprland, Sway and KDE Plasma have the protocol, GNOME does not. Without it, the app says so and ends, rather than show a pet that cannot be moved.

- **Two surfaces, one over the other.** The page draws and never takes the mouse. The glove draws nothing and takes the mouse, only on the pixels that are drawn. The compositor sends the rest to the window below, so nothing asks 30 times a second where the cursor is.
- **During a drag, the page moves and the glove stays.** Wayland reports the cursor relative to the surface that was pressed. If that one moved along, a report could be relative to its place before or after a move, and the pet jumped on the way. With the glove at rest, each report is exact, and the pet moves across monitors too.
- **The surfaces have room for all texts from the start.** A surface that grew with a bubble would change its size, its place and its picture in steps that others can see. So the page puts the pet at a fixed point, and a bubble opens without moving anything.
- **It never gets the keyboard.** So a click leaves the focus where it is.
- **It binds nine functions of the C library gtk-layer-shell itself.** The crate for it is unmaintained and wants other bindings of GTK than Tauri.

**What it costs.** GTK redraws the whole surface for each new picture of the pet, about twice a second while it naps. The surface has about 450 by 740 points. The other way to an exact drag, a surface that covers the monitor, would be redrawn whole as well: about six times as much on a monitor of 1920 by 1080, and 25 times on one of 3840 by 2160 at scale 1. Making it that large only during a drag would show the pet at a wrong place for a moment when it grows. A drag draws it again for each move. The glove has nothing to draw, and sends one pixel when other pixels are to take the mouse. None of this was measured on a real graphics card. Any surface above a window in full screen keeps Hyprland from passing that window straight to the screen, whatever its size.

## Windows

The app is the same. What differs is in files of its own, and three things are decided otherwise there:

- **One scale divides all screens.** Windows gives every position in the same physical pixels, whatever the scale of a screen is. Divided by their own scales, as on macOS, two screens would overlap or leave a gap. So all are divided by the scale of the screen the pet stands on.
- **The window can never be activated.** On Windows a click brings a window to the front, which would take the keyboard from the app the user types in. Only the menu comes to the front, because it could not be closed otherwise, and gives the keyboard back.
- **A job object ends `buddy frames` with the app.** There, it does not notice that its parent is gone.

It is [not signed](025-downloads-of-the-desktop-pet.md#nothing-is-signed).

## A stream that is quiet is not dead

`buddy frames` writes only what changed. A pet of the user's own that naps holds one picture, and the state may stay the same for hours. So the pet never takes silence for a fault. A stream counts once its first picture and state have come, and stops counting when its process ends, its output closes, or a line breaks a rule: another version, a line over 512 KiB, a picture over 192×208 or pixels that do not fit it, more than 48 MiB of pictures, more than 200 bottles, or a picture shown before it was sent. Then the pet turns gray with its last picture, shows no count and says why, and the stream starts again after one second, then twice as long each time, up to a minute. Each run starts with empty pictures, because their numbers only hold within one stream. A page that reloads gets everything again from the app.

## Alternatives

**A local HTTP server that the hooks post to** would make the pet react sooner. It was not chosen: it is a port, a service that has to run, and a second way for events to arrive, beside the logs.

**Tauri's plugin for the state of windows** saves the position of the window. It was not chosen, because it saves the corner at whatever size the window has, so the pet moved a bit with each restart.

**A sidecar `buddy` in the app bundle** would remove the search for the program. It was not chosen, for the two versions it could put on one data directory.

**A global mouse hook for the click-through**, as some Tauri plugins do it, would see every movement at once. It needs the permission for input monitoring on macOS, for a pet.

## Consequences

- The CLI gained `buddy open --raise`, `--id` and `--finished`, the lines `sessions` and `still` of the stream, and `data_directory`, `looks` and `usage` in `buddy status --json`, and looks for `tmux` at known places.
- The pet works only with a `buddy` that has them. With an older one, a click asks again without `--raise`, and the menu does not show the data directory. Without `sessions` or `looks`, the submenu for it is gray. Without `usage`, there is no line for it.
- With a `buddy` from before `buddy desktop`, the pet always shows and the item in the menu is gray.
- The [strip](009-strip-beside-sessions.md#removed) is gone. The pet took its place.
- Changes to `desktop/` alone raise the version of both, because [they share it](025-downloads-of-the-desktop-pet.md#decision).
- On Windows, a click jumps to [Windows Terminal](023-a-mark-in-the-title.md) and to console windows, and to no other terminal.
- GNOME and X11 are not supported.
- On Linux, the build needs the headers of WebKitGTK and gtk-layer-shell. The app needs the libraries, and one for the icon in the tray.
- Building it needs Rust and the Tauri CLI, and each release from 0.3.0 on has it ready. Only the one for macOS is [signed](031-signing-the-desktop-pet-for-macos.md), from 0.6.0 on.
