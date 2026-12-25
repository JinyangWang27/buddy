# Changelog

## 0.1.0 — unreleased

The first version.

### Know who is waiting

- `buddy watch` shows your Buddy on a beach. It waves while a Claude Code or Codex session needs you. Each session that waits or has finished sends a message in a bottle, and each one that works is a boat at sea.
- Enter opens the most urgent bottle. In Rex, tmux and cmux, it also goes to the pane of that session.
- `buddy connect claude` and `buddy connect codex` add the hooks this needs. They show every change and ask first. `buddy disconnect` removes them.

### Where you work

- A mod for Claude Code shows the pet above the prompt or in a side pane, with `/pet`, `/pet-open`, `/pet-band` and `/pet-picture`. It is installed separately.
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

### Privacy

- Buddy stores no prompts, messages, tool input, full paths or host names. With sync, the folder name of each session and the name you give a device leave it.

### Known limits

| System | State |
| --- | --- |
| macOS | In daily use, and tested in CI |
| Linux | Tested in CI on Ubuntu, with stand-ins for Rex, tmux and cmux. No person has installed or used it there yet. |
| Windows | Not supported. It compiles with Rust 1.101 or later, and [some parts are tested](docs/architecture.md#windows). |

Not tried live, only in tests:

- A Claude Code session with hook entries that `buddy connect` wrote. Entries like these have run in Codex.
- The jump in tmux. In Rex, it has selected the right tab, but was not tried with Remote Control on.
- A strip closed by hand in Rex, and a restart of the Rex server

Other limits:

- A species cannot be changed after the hatch, and there is no command to start over. [Recovery](docs/recovery.md) says what is possible.
- Two Codex sessions in one folder get no jump and no strip.
- A session that is interrupted or fails can look busy or waiting for a while, because the agents do not report it.
- Event logs only grow. At 32 MiB, a device can no longer sync.
