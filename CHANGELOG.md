# Changelog

## 0.1.0 — unreleased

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
