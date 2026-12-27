# 020 — The pet on the desktop

**Status** Proposed. On macOS, and on trial on Windows.

The pet is seen in Claude Code and in the terminal. Whoever looks at a browser or an editor does not see it, and that is when it matters which session waits. So there is a third view: a small window on the desktop, above all others, with the same pet.

## A view, like `buddy watch`

**It runs while it is open and starts nothing that outlives it.** No hook starts it, it opens no port and runs no service, and it does not sync. If it crashes, `buddy frames` ends with it. So Buddy still has no daemon, as in [decision 008](008-who-runs-sync.md#alternatives).

**It reads `buddy frames` as a child process, as the mod does, and runs `buddy open` for a click.** Animation, the state of the sessions and which pet is drawn stay in the CLI, so the desktop always shows what the mod shows. It does not link Buddy's Rust code: the CLI has no library target, and the loop in `frames` is what the pet needs as a whole. A second process costs about 3 MB for a species. Calling Buddy inside the app may be weighed again once the pet is released.

**It uses the `buddy` the user installed and brings none of its own.** The hooks run that one. Two versions writing to one data directory would be a risk.

**It lives in `desktop/`, a Cargo workspace of its own.** `cargo install buddy-cli`, the package on crates.io and the checks of the CLI never build Tauri. Its part without a window, `buddy-desktop-core`, holds every rule and is tested on Linux too.

## The jump from the desktop

A jump started from the desktop is not one from a terminal. That jump is what the pet is for, so it is the first thing to try live, before the rest of the pet counts:

- **An app started from the Finder has a short `PATH` and none of the shell's variables.** The pet adds the usual folders to the `PATH` of its processes and passes `BUDDY_HOME` and `REX_CLIENT` from its settings, the same to `buddy frames` and to `buddy open`, so that what is read and what is written is one data directory. `buddy status --json` names the data directory, and the menu shows it.
- **tmux** is also looked for where Homebrew and MacPorts put it.
- **The terminal may stay behind the app in front.** `buddy open --raise` brings Rex or cmux to the front with the system's `open`, without AppleScript, and only an app it has just seen running. The mod does not pass it. The terminal around tmux is not known, so nothing is raised for it.
- **Buddy never changes the settings of a terminal.** cmux refuses programs from outside its terminals unless its Automation mode is on, which allows every program of the user. After a refused jump, the pet says what that mode does and leaves the choice to the user. It never writes the configuration of cmux.

## The window

- **Transparent parts let the mouse through.** The app reads the position of the cursor about 30 times a second and compares it with the pixels of the picture and the boxes of the bubble, the badge and the lines. This needs no permission, unlike a global hook of the mouse. While a button is held, also during a drag, the window keeps the mouse.
- **What stays is the spot the pet stands on**, the middle of its lower edge, with its screen, and only a drag changes it. The window around it grows and shrinks with its texts, so its corner means nothing. Near an edge, the texts reach the other way, and the pet does not move. All of this is worked out in points, because on macOS Tauri multiplies positions with the scale of one screen or another.
- **No new art.** The five moods of the stream, a badge with the number of sessions that wait, and the text of the bottles. A species is enlarged by whole factors, so that its pixels stay square at any scale.
- **The pet keeps no choice of pet.** It runs `buddy frames` without `--pet` and `--species`, so it draws what the strip and `buddy watch` draw by default. A choice of the pet that every view follows belongs in the CLI.
- **Whether it shows is a switch of the CLI too**, `buddy desktop on` and `off`, which the stream reports. The app follows it and changes it only when asked.

## Windows

The app is the same. What differs is in files of its own, and three things are decided otherwise there:

- **One scale divides all screens.** Windows gives every position in the same physical pixels, whatever the scale of a screen is. Divided by their own scales, as on macOS, two screens would overlap or leave a gap. So all are divided by the scale of the screen the pet stands on.
- **The window can never be activated.** On Windows a click brings a window to the front, which would take the keyboard from the app the user types in. Only the menu comes to the front, because it could not be closed otherwise, and gives the keyboard back.
- **A job object ends `buddy frames` with the app.** There, it does not notice that its parent is gone.

A test build comes from the workflow, unsigned. Signing it is a question for the first release.

## A stream that is quiet is not dead

`buddy frames` writes only what changed. A pet of the user's own that naps holds one picture, and the state may stay the same for hours. So the pet never takes silence for a fault. A stream counts once its first picture and state have come, and stops counting when its process ends, its output closes, or a line breaks a rule: another version, a line over 512 KiB, a picture over 192×208 or pixels that do not fit it, more than 48 MiB of pictures, more than 200 bottles, or a picture shown before it was sent. Then the pet turns gray with its last picture, shows no count and says why, and the stream starts again after one second, then twice as long each time, up to a minute. Each run starts with empty pictures, because their numbers only hold within one stream. A page that reloads gets everything again from the app.

## Alternatives

**A local HTTP server that the hooks post to** would make the pet react sooner. It was not chosen: it is a port, a service that has to run, and a second way for events to arrive, beside the logs.

**Tauri's plugin for the state of windows** saves the position of the window. It was not chosen, because it saves the corner at whatever size the window has, so the pet moved a bit with each restart.

**A sidecar `buddy` in the app bundle** would remove the search for the program. It was not chosen, for the two versions it could put on one data directory.

**A global mouse hook for the click-through**, as some Tauri plugins do it, would see every movement at once. It needs the permission for input monitoring on macOS, for a pet.

## Consequences

- The CLI gained `buddy open --raise` and `data_directory` in `buddy status --json`, and looks for `tmux` at known places.
- The pet works only with a `buddy` that has them. With an older one, a click asks again without `--raise`, and the menu does not show the data directory.
- With a `buddy` from before `buddy desktop`, the pet always shows and the item in the menu is gray.
- The [strip](009-strip-beside-sessions.md#deprecated) is deprecated. It is removed once the pet can be downloaded and installed.
- Changes to `desktop/` alone do not raise the version of the CLI. release-please leaves the folder out.
- On Windows, a click opens the bottle and does not jump, because `buddy open` knows no terminal there.
- Linux is not supported yet. On Wayland a window cannot place itself or stay on top, and the cursor cannot be read.
- There is no signed build and no release yet. Building it needs Rust and the Tauri CLI.
