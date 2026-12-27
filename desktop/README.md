# Buddy on the desktop

A small transparent window above all other windows, with the same pet as in Claude Code and `buddy watch`. It waves when a session waits for you, and a click opens the most urgent bottle and jumps to its session, like Enter in `buddy watch`. Why it is built this way is in [decision 020](../docs/decisions/020-the-pet-on-the-desktop.md).

**Not released.** It is for macOS, and [on trial on Windows](#on-windows). There is no signed app yet. You build it yourself.

## What it needs

- `buddy` with `buddy open --raise` and `data_directory` in `buddy status --json`. With an older one the pet still runs, but the terminal may stay behind the app you look at after a click, and the menu does not show the data directory.
- Rust, and for an app that you open from the Finder, Node.js, whose `npx` fetches the Tauri CLI. Without Node.js, `cargo install tauri-cli --version "^2" --locked` builds it, and `cargo tauri` takes the place of `npx --yes @tauri-apps/cli@2`.

## Build and run

From this folder:

```sh
cargo run -p buddy-desktop
```

That starts it from your terminal, with your shell's `PATH` and variables. To try it as an app from the Finder, which has neither:

```sh
cd src-tauri
npx --yes @tauri-apps/cli@2 build --bundles app
open ../target/release/bundle/macos/Buddy.app
```

The app is signed for this Mac only. It has no icon in the Dock: its menu is in the menu bar, and a right click on the pet opens the same menu.

## What it does

| Action | What happens |
| --- | --- |
| A session starts to wait | The pet waves, jumps once and shows the number of sessions that wait. No sound and no notification. |
| Point at the pet | The bubble shows the text of up to five bottles, how many sessions work, and `some logs unread` if part of the logs cannot be read. |
| Click | `buddy open --raise`: opens the most urgent bottle, jumps to its pane and brings the terminal to the front. A second click within a minute moves on to the next session that waits. A double click is one click. |
| Drag | Moves the pet. It stays on that spot of that screen, whatever its bubble or its size does, also after a restart. While the screen is gone, it stands at the bottom right of the main one. |
| Menu | The name, which pet is drawn and why, the data directory, the size, [show on this device](#on-and-off), hide for an hour, open at login, the settings, restart and quit. |

Wherever nothing is drawn, the mouse goes through to the window behind.

The pet draws what `buddy frames` draws without `--pet` and `--species`, so it is the same as in the strip and `buddy watch`. The menu offers no other pet. With several pets of your own and none chosen, the menu says why it draws the species instead.

Near an edge of the screen, the bubble and the line of text go to the side where there is room, and the pet stays where it is.

If `buddy frames` ends, or sends something the app cannot read, the pet turns gray, says why when you point at it, and the app starts it again after a second, then after twice as long each time, up to a minute. A pet that holds still is not a fault: the stream writes only what changes.

## On and off

`buddy desktop off` hides the pet on this device, and `buddy desktop on` shows it again, while the app is open. `Show on this device` in the menu runs the same commands. If you open the app while the pet is off, it asks whether to turn it on. A start at login does not ask. `Hide for an hour` is the app's own and leaves the switch alone. With a `buddy` from before `buddy desktop`, the item is gray and the pet always shows.

## Settings

`Edit settings…` opens `settings.json` in the app's folder, `~/Library/Application Support/com.github.jinyangwang27.buddy.desktop/`. Choose `Restart` afterwards. If the file cannot be read, the pet says so and never replaces it: what you change in the menu then lasts only until you quit. Where the pet stands is in `position.json` beside it. Nothing in them goes into Buddy's data directory or syncs.

| Field | Meaning |
| --- | --- |
| `buddy` | The path of `buddy`, if it is not on the `PATH`, in `~/.cargo/bin`, `/opt/homebrew/bin` or `/usr/local/bin` |
| `buddy_home` | The data directory, passed on as `BUDDY_HOME`. Set it if your shell sets `BUDDY_HOME`: an app from the Finder does not see it, and would read another data directory than your hooks write to. `Read BUDDY_HOME from your shell` in the menu fills it in: it starts your shell once, as a terminal does, with `.zshrc` or `.bashrc`. |
| `rex_client` | Passed on as `REX_CLIENT`, for several connected Rex apps |
| `size` | `small`, `medium` or `large`: 64, 96 or 128 points high |

## The jump from the desktop

What each terminal needs is in [the guide](../docs/agent-integration.md#jump-to-the-pane). From the desktop, it matters more:

- **Rex** needs Remote Control in its settings. Without it, the pet says so after a click.
- **cmux** refuses programs from outside its terminals unless you turn on its Automation mode, in Settings > Automation in cmux. That allows every program of your macOS user to control cmux, so it is your choice. Buddy never changes it. Without it, the pet shows the text of the bottle and brings cmux to the front as it is.
- **tmux** switches its client, but the terminal around it is not known and is not brought to the front. The pet adds `/opt/homebrew/bin` and `/usr/local/bin` to the `PATH` of its processes, so a tmux from Homebrew is found.

## On Windows

The pet is the same, and what is said above holds, with these differences:

- **Its menu is in the notification area** of the taskbar, maybe behind the arrow there, and a right click on the pet opens it too. The pet has no button in the taskbar.
- `buddy` is looked for on the `PATH` and in `%USERPROFILE%\.cargo\bin`. The settings are in `%APPDATA%\com.github.jinyangwang27.buddy.desktop\`.
- **`Read BUDDY_HOME from your shell` is not in the menu**, since an app gets the same variables of the user as a terminal. Set `buddy_home` in the settings if only a profile of PowerShell or Git Bash sets `BUDDY_HOME`.
- **A click does not jump yet.** `buddy open` knows no terminal of Windows, so the bubble shows the text of the bottle and `Buddy does not know its pane`.
- **A session inside WSL does not show.** Its hooks write to the data directory inside WSL, and the pet reads that of Windows.
- The pet needs Microsoft's WebView2, which is part of Windows 11 and of a current Windows 10.

What Buddy itself can do on Windows is in [the architecture](../docs/architecture.md#windows). Its hooks for Claude Code need Git for Windows, and Codex cannot be connected yet.

### Build it, or try the build of the workflow

From this folder, `cargo run --release -p buddy-desktop`. A debug build also opens a console.

Each run of [the workflow](../.github/workflows/desktop.yml) that touched the pet keeps `buddy-desktop-windows-x64-unsigned` for two weeks, with the pet and a `buddy.exe` of the same commit. It is for trying, and to download it, one has to be signed in to GitHub. **Neither file is signed**, so Windows warns at the first start of the pet with "Windows protected your PC". `More info` and then `Run anyway` start it. Where Smart App Control is on, there is no such button and the pet does not start: [Windows has no exception for one app](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions).

### To try on Windows

Nobody has tried it on a PC yet. The workflow starts the pet on a real desktop of Windows Server with one screen, and moves a mouse there that Windows makes up. That test covers the window above the one in front, the keyboard that stays there, clicks that go through where nothing is drawn, the bubble, a click, the menu, a drag, the switch, that no console shows, and that no `buddy.exe` is left if the pet is killed. What it cannot tell:

1. How it looks while it moves: whether it flickers or jumps while a bubble opens or the cursor comes and goes.
2. A real mouse or touchpad: click, drag, and a click right after the cursor came in fast.
3. Two screens with different scales, beside and above each other: dragging from one to the other, pointing at it and clicking it on both, and unplugging the one it stands on and plugging it in again. Windows may then give the screens other numbers, and the pet knows a screen by its number.
4. `Win+Tab` and a second virtual desktop. It should not be among the windows, and it should show on every desktop.
5. A video or a game in full screen. It probably shows above it.
6. A drag while a program that runs as administrator is in front, such as the Task Manager.
7. The menu in the notification area: hide for an hour, size, `Edit settings…`, which should open in front, open at login with a restart of Windows, and quit.

## To try on a Mac

None of this has been tried on a Mac yet. The window and the menu were only run on Linux under Xvfb, with one screen. The rules for several screens and scales are tested without a window.

1. In Chrome, with Rex behind it and Remote Control on: a session that starts to wait makes the pet wave within about half a second. A click brings Rex to the front with the right session, and the bottle is gone in `buddy watch` and in the mod.
2. The same in cmux with Automation mode on and off, and in tmux inside Rex.
3. Started from the Finder with `BUDDY_HOME` set only in `.zshrc`: the menu shows the right data directory after `Read BUDDY_HOME from your shell`.
4. No colored background around the pet. A click on a transparent part goes to the window behind, also right after the cursor moved in fast.
5. Whether a drag starts at all and follows the cursor closely, also after a moment of holding still, and whether the pet then stays where it was dropped, after pointing at it and after a restart.
6. With a second screen, best with another scale than the first: dragging from one to the other, pointing at the pet and clicking it on both, and unplugging the one it stands on.
7. At each edge of the screen, the bubble opens on the side with room. Whether the pet jumps for a moment while a bubble opens or closes.
8. Whether a click takes the keyboard focus from the app in front. Type in that app before and after a click for which nobody waits.
9. Whether the pet shows above an app in full screen, on its Space. It probably does not.
10. After `kill` of `buddy frames`, the pet turns gray and comes back. After quitting, no `buddy frames` is left.
11. `buddy desktop off` and `on` in a terminal, the item in the menu, and opening the app again from the Finder while the pet is off: the question must come to the front.

Results go into [Tried live](../docs/tried-live.md).

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
BUDDY_BIN=../target/debug/buddy cargo test -p buddy-desktop-core --locked
npx -p typescript tsc -p .
```

`BUDDY_BIN` names a built `buddy`, which two tests run. Without it, they pass without running anything. [The workflow](../.github/workflows/desktop.yml) runs all of these on macOS, the first three on Windows, and those without the window on Linux.

On Windows, `BUDDY_BIN` ends in `.exe`, and one more test tries the pet on the desktop. It moves the mouse and covers the screen for half a minute, so it runs only if `BUDDY_PET` names a pet that was built with `--release`. It has a data directory and settings of its own, through `BUDDY_HOME` and `BUDDY_DESKTOP_HOME`, but a pet that runs has to be closed first:

```sh
cargo test -p buddy-desktop --test windows --locked
```

What differs between the systems is in `src-tauri/src/platform/`, one file for each.
