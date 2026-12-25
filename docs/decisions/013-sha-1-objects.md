# 013 — SHA-1 objects in this repository

**Status** Accepted, converted on 2026-12-25

This repository began with SHA-256 objects, the newer of git's two formats. It now has SHA-1 objects, because tools that people need to install Buddy or work on it cannot read the other format:

| Tool | With SHA-256 objects |
| --- | --- |
| Claude Code 2.1.358 | `claude plugin marketplace update` failed as soon as there was a new commit, so [the mod](../agent-integration.md#update-the-mod) could not be updated. That the repository was private at first was not the reason. |
| cargo | `cargo install --git` failed with "unknown remote object format 'sha256'". |
| `actions/checkout@v4` | It could not fetch the repository. |

After the conversion, the update of the mod and `cargo install --git` worked.

## Consequences

- Every commit has a new ID. Files and history are otherwise the same.
- The old history and the pull requests #1 to #52 are in the archived repository `JinyangWang27/buddy-archive`. Numbers start again here, so a number in the message of a commit from before the conversion means a pull request there, also where GitHub links it to one here.
- Copies of the old repository cannot be updated. Checkouts have to be cloned again, and the marketplace in Claude Code has to be [added again](../recovery.md#an-install-from-before-010).
- CI fetches with git itself and would work with either format.

The repository that a user [syncs](../sync.md) through is another one and not affected.
