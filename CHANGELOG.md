# Changelog

## [0.2.0](https://github.com/JinyangWang27/buddy/compare/v0.1.0...v0.2.0) (2026-12-26)


### Features

* a little Chinese dragon as a sixth species ([#34](https://github.com/JinyangWang27/buddy/issues/34)) ([2dc8b2e](https://github.com/JinyangWang27/buddy/commit/2dc8b2e84dee14837e0148707a77aaad83020885))
* count XP by rule set 2, which is harder to farm ([#25](https://github.com/JinyangWang27/buddy/issues/25)) ([38cc05a](https://github.com/JinyangWang27/buddy/commit/38cc05a556c8dc3b71ef46f11750bb646a7169e9))
* install Buddy without Rust, from archives of each release ([#38](https://github.com/JinyangWang27/buddy/issues/38)) ([d85c22f](https://github.com/JinyangWang27/buddy/commit/d85c22fb89c0b5e8b3abf56fe1d1fe91e57aef80))
* learn a recipe of a repository and let Buddy run it ([#33](https://github.com/JinyangWang27/buddy/issues/33)) ([cc58487](https://github.com/JinyangWang27/buddy/commit/cc58487054f5b4acc8353afb3f3891615d2f7ff9))
* let a device keep its own log, and ask before a restore takes over a copy that differs ([#29](https://github.com/JinyangWang27/buddy/issues/29)) ([bb0d552](https://github.com/JinyangWang27/buddy/commit/bb0d55218ff54ee6a08b972b91daca70fa0a60b4))
* notice when the log of another device was rewritten ([#27](https://github.com/JinyangWang27/buddy/issues/27)) ([21645cd](https://github.com/JinyangWang27/buddy/commit/21645cd8033af7100afa86bb8273203d18bdfa94))
* pick the failures out of the output of cargo test ([#26](https://github.com/JinyangWang27/buddy/issues/26)) ([9041c90](https://github.com/JinyangWang27/buddy/commit/9041c90b2ecd9ed88fd748f2abb6bde646ef8c87))
* print the counts in one line for a status line ([#21](https://github.com/JinyangWang27/buddy/issues/21)) ([90b2366](https://github.com/JinyangWang27/buddy/commit/90b23664db694af03187acc50c634e6d649f101e))
* read the output of pytest as the second format of test-failures ([#40](https://github.com/JinyangWang27/buddy/issues/40)) ([0891058](https://github.com/JinyangWang27/buddy/commit/0891058a7da7d183d14ae2241bd037b9404669d7))


### Bug Fixes

* end a skill's answer so that a reader of only its last lines knows what is above ([#36](https://github.com/JinyangWang27/buddy/issues/36)) ([c91686f](https://github.com/JinyangWang27/buddy/commit/c91686ff0f5710018f1d26553865a3d20bc86280))
* give an empty repository a neutral default branch, so that no device's branch becomes it ([#30](https://github.com/JinyangWang27/buddy/issues/30)) ([db9c8ef](https://github.com/JinyangWang27/buddy/commit/db9c8ef896480c1610fad49d6edb807a163174c2))
* read an event without a tree of the fields it does not know ([#31](https://github.com/JinyangWang27/buddy/issues/31)) ([78dfd9d](https://github.com/JinyangWang27/buddy/commit/78dfd9db1eb88080c0acc3fd30dc228a35af1944))
* say that a data directory behind a dead link cannot be read ([#24](https://github.com/JinyangWang27/buddy/issues/24)) ([f2526ba](https://github.com/JinyangWang27/buddy/commit/f2526ba80c5977e888658c4d0b50d95db2a33206))
* say when the repository's copy of this device's log was changed, not lost here ([#28](https://github.com/JinyangWang27/buddy/issues/28)) ([dec85f4](https://github.com/JinyangWang27/buddy/commit/dec85f43a092ff9f7f9a675204d09de489a79bfb))
* start a pet with its first picture, however long it took to load ([#42](https://github.com/JinyangWang27/buddy/issues/42)) ([b75981e](https://github.com/JinyangWang27/buddy/commit/b75981ed9672f18e54582972a2bd5c69182db84e))

## 0.1.0 — 2026-12-25

The first version.

### Know who is waiting

- `buddy watch` shows your Buddy on a beach. It waves while a Claude Code or Codex session needs you. Each session that waits or has finished sends a message in a bottle, and each one that works is a boat at sea.
- Enter opens the most urgent bottle. In Rex, tmux and cmux, it also goes to the pane of that session, also if many sessions reported at the same moment.
- `buddy connect claude` and `buddy connect codex` add the hooks this needs. They show every change and ask first, and leave every other setting as it was written. `buddy disconnect` removes them.

### Where you work

- A mod for Claude Code shows the pet above the prompt or in a side pane, with `/pet`, `/pet-open`, `/pet-band` and `/pet-picture`. It is installed separately. `/pet-open` says when Buddy guessed the pane of a Codex session, because it can be the wrong one.
- `buddy strip on` opens the pet by itself in a small pane below agent sessions in Rex and cmux.

### A Buddy of your own

- `buddy hatch` gives it a name and one of five species, `buddy rename` another name.
- It earns XP and levels when agents finish, when you answer them and when you open bottles.
- If part of the event logs cannot be read, every view says so, and `buddy status` names the file.
- The beach follows the time of day. A sandcastle grows with the turns that finish today, and shells stand for the seven days before.
- It naps when nothing has happened for ten minutes.
- You can use a pet you already have in the sprite sheet layout of Codex and ChatGPT pets.

### Several devices

- `buddy sync git <URL>` exchanges the event logs through a private git repository of yours, and then syncs by itself. A bottle opened on one device disappears on the others, and all of them share one Buddy.
- A sync never takes events out of the repository. If a device's log has lost some, `buddy sync restore` brings them back.
- A log that cannot be taken in does not stop the others or this device's own. `buddy sync` names it with the reason, and `buddy sync status` says when a fault on this device kept one out.

### Privacy

- Buddy never stores prompts, messages, tool input, the full path of a project or the host name. Nothing leaves the device without sync. With it, a copy of the event log does, with the folder name of each session. Here is [all it stores](docs/agent-integration.md#what-is-stored).
- On macOS and Linux, only you can read what Buddy stores.
- Names from another device are shown with `?` in place of control characters and of the invisible characters that change the direction of text, so they cannot reorder the line they appear in.

### Known limits

- macOS is in daily use. Linux is tested only in CI, and Windows is not supported. The README has [the state of each](README.md#platforms).
- The jump in tmux and hook entries that `buddy connect` wrote for Claude Code have been tested, but not tried live. [Tried live](docs/tried-live.md) has the whole list.
- A species cannot be changed after the hatch, and there is no command to start over. [Recovery](docs/recovery.md) says what is possible.
- Two Codex sessions in one folder get no jump and no strip.
- A session that is interrupted or fails can look busy or waiting for a while, because the agents do not report it.
- Event logs only grow. At 32 MiB, a device can no longer send its log.
