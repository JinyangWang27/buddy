# 018 — The owner of a log may replace its copy

**Status** Accepted. Extends [decision 014](014-a-sent-log-only-grows.md).

Since decision 014, a device sends its log only if that begins with everything the repository holds of it. That protects the last complete copy. But if the copy is the wrong one, for example because somebody changed it, or the log was shortened on purpose, the only way out was to delete the branch by hand. Git hosts refuse that for the default branch, which is often the one of the first device.

## Who decided

On the owner's behalf on 2026-12-26, as one of the open questions of the roadmap that the owner delegated. The owner may overrule it.

## Decision

**A sent log still only grows, with one exception: the owner of the log replaces the copy on purpose, with `buddy sync keep` on the device itself.**

- It shows how the two differ and asks. Nothing in Buddy runs it by itself.
- It saves the copy on this device before it replaces it.
- It replaces only the copy that was shown, with the lease of decision 014. If there is another one by then, nothing happens.
- It replaces the branch and never deletes it.
- Its target is always the branch of this device. No argument can name another.

**`buddy sync restore` asks in the same way** if more differs than events that are missing here, or if the copy is known to be another one than this device sent. Until now it took over whatever was there.

The [specification](../sync.md#keep-the-log-of-this-device) has the details.

## What was not chosen

- **Deleting the branch by hand**, as before. It is refused for default branches, saves nothing, and between the deletion and the next sync the repository holds no copy at all. It stays as the way out for a host that refuses the forced push.
- **A restore that always asks.** A plain loss is the common case, and a restore cannot lose anything there. After an update or a new setup, Buddy does not know whose copy it finds. Every recovery would then need an answer that the user cannot base on anything.
- **No exception at all.** Then a forged copy stays until somebody works on the repository with git, and Buddy meanwhile suggests a restore that would make the forgery its own.

## Consequences

- **Other devices see a rewrite.** They take the new log in and [note it](../progression.md#another-device-as-a-witness). They cannot tell a `keep` from a forgery, so the note names both.
- **Whoever can use this device can rewrite its log in the repository.** They could before, with git and the same login. The witness on another device is what notices.
- **The question protects a person from a mistake, and nobody from a program.** A script or an agent with a shell can add `--yes`. The lease and the saved copy also work then, and the difference is printed.
- **One gap stays in the restore.** If Buddy does not know whose copy it is and events are only missing here, it does not ask. Somebody may have added them there, for example while sync was off. Their events then become this device's own. Another device that had the log before may [say that it was rewritten](../sync.md#a-log-that-was-rewritten), but not if they were added at the end. The log from before the restore is kept.
- Saved copies add up, because none is ever replaced. Each is at most 32 MiB, and the user may delete them.
