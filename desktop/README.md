# Buddy on the desktop

A small transparent window above all other windows, with the same pet as in Claude Code and `buddy watch`. It waves when a session waits for you, and a click opens the most urgent bottle and jumps to its session, like Enter in `buddy watch`. Why it is built this way is in [decision 020](../docs/decisions/020-the-pet-on-the-desktop.md).

**Not released, and only for macOS so far.** There is no signed app yet. You build it yourself.

## What it needs

- `buddy` with `buddy open --raise` and `data_directory` in `buddy status --json`. With an older one the pet still runs, but the terminal may stay behind the app you look at after a click, and the menu does not show the data directory.
- Rust, and for an app that you open from the Finder, the Tauri CLI: `cargo install tauri-cli --version "^2" --locked`.

## Build and run

From this folder:

```sh
cargo run -p buddy-desktop
```

That starts it from your terminal, with your shell's `PATH` and variables. To try it as an app from the Finder, which has neither:

```sh
cd src-tauri
cargo tauri build --bundles app
open ../target/release/bundle/macos/Buddy.app
```

The app is signed for this Mac only. It has no icon in the Dock: its menu is in the menu bar, and a right click on the pet opens the same menu.

## What it does

| Action | What happens |
| --- | --- |
| A session starts to wait | The pet waves, jumps once and shows the number of sessions that wait. No sound and no notification. |
| Point at the pet | The bubble shows the text of up to five bottles, how many sessions work, and `some logs unread` if part of the logs cannot be read. |
| Click | `buddy open --raise`: opens the most urgent bottle, jumps to its pane and brings the terminal to the front. A second click within a minute moves on to the next session that waits. A double click is one click. |
| Drag | Moves the pet. It remembers where it stands, and goes to the bottom right of the main screen if that screen is gone. |
| Menu | The name, which pet is drawn and why, the data directory, the size, hide for an hour, open at login, the settings, restart and quit. |

Wherever nothing is drawn, the mouse goes through to the window behind.

The pet draws what `buddy frames` draws without `--pet` and `--species`, so it is the same as in the strip and `buddy watch`. The menu offers no other pet. With several pets of your own and none chosen, the menu says why it draws the species instead.

If `buddy frames` ends, or sends something the app cannot read, the pet turns gray and says why, and the app starts it again after a second, then after twice as long each time, up to a minute. A pet that holds still is not a fault: the stream writes only what changes.

## Settings

`Edit settings…` opens `settings.json` in the app's folder, `~/Library/Application Support/com.github.jinyangwang27.buddy.desktop/`. Choose `Restart` afterwards. Nothing in it goes into Buddy's data directory or syncs.

| Field | Meaning |
| --- | --- |
| `buddy` | The path of `buddy`, if it is not on the `PATH`, in `~/.cargo/bin`, `/opt/homebrew/bin` or `/usr/local/bin` |
| `buddy_home` | The data directory, passed on as `BUDDY_HOME`. Set it if your shell sets `BUDDY_HOME`: an app from the Finder does not see it, and would read another data directory than your hooks write to. `Read BUDDY_HOME from the login shell` in the menu fills it in. |
| `rex_client` | Passed on as `REX_CLIENT`, for several connected Rex apps |
| `size` | `small`, `medium` or `large`: 64, 96 or 128 points high |

## The jump from the desktop

What each terminal needs is in [the guide](../docs/agent-integration.md#jump-to-the-pane). From the desktop, it matters more:

- **Rex** needs Remote Control in its settings. Without it, the pet says so after a click.
- **cmux** refuses programs from outside its terminals unless you turn on its Automation mode, in Settings > Automation in cmux. That allows every program of your macOS user to control cmux, so it is your choice. Buddy never changes it. Without it, the pet shows the text of the bottle and brings cmux to the front as it is.
- **tmux** switches its client, but the terminal around it is not known and is not brought to the front. The pet adds `/opt/homebrew/bin` and `/usr/local/bin` to the `PATH` of its processes, so a tmux from Homebrew is found.

## To try on a Mac

None of this has been tried on a Mac yet. The window and the menu were only run on Linux under Xvfb.

1. In Chrome, with Rex behind it and Remote Control on: a session that starts to wait makes the pet wave within about half a second. A click brings Rex to the front with the right session, and the bottle is gone in `buddy watch` and in the mod.
2. The same in cmux with Automation mode on and off, and in tmux inside Rex.
3. Started from the Finder with `BUDDY_HOME` set in the shell: the menu shows the right data directory after `Read BUDDY_HOME from the login shell`.
4. No colored background around the pet. A click on a transparent part goes to the window behind, also right after the cursor moved in fast, during a drag, and while dragging between two screens with different scaling.
5. Whether the pet shows above an app in full screen, on its Space.
6. After `kill` of `buddy frames`, the pet turns gray and comes back. After quitting, no `buddy frames` is left.

Results go into [Tried live](../docs/tried-live.md).

## Checks

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
BUDDY_BIN=../target/debug/buddy cargo test -p buddy-desktop-core --locked
npx -p typescript tsc -p .
```

`BUDDY_BIN` names a built `buddy`, which two tests run. Without it, they pass without running anything. [The workflow](../.github/workflows/desktop.yml) runs all of these on macOS, and those without the window on Linux.
