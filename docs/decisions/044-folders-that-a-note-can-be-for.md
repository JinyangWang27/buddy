# 044 — Folders that a note can be for

**Status** Accepted. The first of its two steps is built, slice 8 of [the specification](../notes.md#slices). The second one is proposed. It extends [decision 037](037-notes-that-come-back.md).

In the window for a note, `For:` lists `General notes` and the sessions of this moment. But some thoughts are about a project and not about the session that runs there now.

## Who decided

**The owner, on 2027-01-02:**

- The user adds folders to the list `For:` and removes them there.
- A session is tied to a folder, and not the other way round. So the sessions stand inside the folders.
- It comes in two steps: first the folders in the list with their sessions, and then that a note for a folder comes back with the next finished bottle of a session in it.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page and about it in the specification.

## Decision

1. **The list is kept on this device only, as full paths,** in a file of its own. It never goes into the logs. Two folders can have the same name, and a path means nothing on another device.
2. **The hook of Claude Code keeps the folder in which each session was started,** in a second file on this device. The events have only the last part of the working directory, and that follows the session. Claude Code names the folder in `CLAUDE_PROJECT_DIR`, which [its reference](https://code.claude.com/docs/en/hooks) calls "the directory the session started in". If the variable is missing, the working directory of the first event counts.
3. **The hook keeps it for every session, also while the list is empty.** Otherwise a folder that is added would have none of the sessions that run already.
4. **A session is in the deepest folder of the list around its own.** So a folder inside another one takes its sessions out of the outer one, and each session is in the list once.
5. **The options are `buddy notes --add-folder` and `--remove-folder`, and `buddy note --for`.** `--folder` says where the file is, and keeps its meaning. `--for` is the word in the window.
6. **`buddy note --for` takes a folder that is not in the list,** if it is there. The list is for choosing, and not a permission.
7. **Adding what is there, and removing what is not, is no failure.** What the user wanted is so, and the answer says which case it was.
8. **A list that is damaged is never replaced.** Unlike the folders of the sessions, which hooks fill again, nobody can make it anew but the user.
9. **The answer says what the note is for, and not that it comes back,** until it does.

## What was not chosen

- **To tell the folder from the name in the events.** Two folders can be called `web`, and the name changes when the session moves.
- **Folders in the logs, and so on every device.** A full path holds the name of the user and often that of a client. It is the one thing about a project that [is never in an event](../agent-integration.md#what-is-stored).
- **The record of the panes, or that of the names of sessions, for the folders too.** A pane is forgotten when it is not known, and a name when the session has none. The folder holds on through both.
- **Groups with a heading in the list of the system,** as HTML has them in `optgroup`. A heading cannot be chosen, so each folder would be there twice. In place of that, the sessions are indented, and a screen reader gets `in the folder web` with each.
- **Suggestions for folders, and folders of other agents.** Nobody asked for them.
- **A question before a folder is removed.** Nothing is lost, and `+` brings it back.

## Consequences

- Buddy keeps full paths of projects without being asked, for the first time beside the paths of recipes that were learned. They are on this device only, and [what is stored](../agent-integration.md#what-is-stored) says so.
- The hook reads one small file more with each event it records, and writes it once for each session. At the first prompt of a session, it can wait a second longer for a lock than before.
- The second step finds all it needs: the path of each folder, and the folder of each session.
