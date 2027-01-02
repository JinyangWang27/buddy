# 037 — Notes that come back with their session

**Status** Accepted. All seven of its [slices](../notes.md#slices) are implemented. [Notes](../notes.md) is the specification.

A thought often comes while an agent works: something to tell it once it has finished, or something to look at later. Today it is lost, or it interrupts the session.

## Why Buddy takes notes at all

Buddy [is a triage tool for agent sessions that happens to be a pet](../roadmap.md), and not a pet platform. It is not a notes app either. But it knows two things that no notes app knows: which session a thought was written in, and when that session needs the user again. Triage says where to go. A note says what you wanted there.

So Buddy does only what follows from these two. It takes the text with the session, and shows it at that moment. Everything else about notes is left to the program with which the user opens the file.

> **Revised on 2027-01-01, because the owner asked for it.** The desktop pet gets a field for a note: [`Take a note…`](../notes.md#from-the-desktop-pet) in its menu opens a small window of its own. That replaces "the desktop pet gets no text field for now" and "A text field in the desktop pet first" below. The pet itself still never takes the keyboard. At first, it took plain notes, so it did not have to ask which session is meant. **Since the next slice, it asks,** with the list `For:` below the text, and the default is no session. So nobody has to answer before they can write. The window gets the list from [a command of its own](../notes.md#list-the-sessions) each time it opens. The stream does not hold it: it runs all the time, only this window needs the list, and its `sessions` are those to go to, so they have no sessions that work and no IDs of sessions. The owner agreed to the list. How the window works was decided on the owner's behalf. This page stays as it was decided.

> **Extended on 2027-01-02** by [decision 044](044-folders-that-a-note-can-be-for.md): the list `For:` also has folders that the user adds, with the sessions inside them.

## Who decided

**The owner agreed on 2026-12-31 to two steps, as they were proposed:**

1. `buddy note` and `/pet-note` add the text to a plain `.md` file in a folder that the user chooses, with the time and the session.
2. Such a note shows beside the bottle of that session when it next needs the user and when they go there.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page and in the specification. That includes that nothing goes into the logs or is synced, that the agent is told nothing, that the desktop pet gets no text field for now, and when a note ends. It also includes the form of an entry, all limits and the slices.

## Decision

- **The Markdown file is the only place with the whole text.** Buddy appends to it in one write and never replaces it, because an editor may have it open.
- **An entry has the form that files.md reads as its own,** by [its source](../notes.md#with-filesmd). It is a plain list for any other program. With the file name `Chat.md`, notes show up in the chat of files.md.
- **What a session gets back is the first line, kept on this device,** in a file with limits like that of [the names of sessions](../integration-reference.md#the-name-of-a-session).
- **A note belongs to a session only with `--session`,** which `/pet-note` passes. From a plain terminal, it is a plain note.
- **A note shows with every later bottle of its session.** It ends when a finished bottle of its session that is later than the note has been opened, and the session has worked again after that bottle. It also ends when it is seven days old or later notes have pushed it out. No reader changes a file when it shows something, because the logs hold what was opened. So the same logs and the same notes give the same picture in every reader on the device.
- **The user can end the notes of a session,** with `/pet-note-done` or `buddy note --done`. It is a command and not a rule, because the events do not say who typed a prompt. So no rule can tell that the user has read the note in the session itself.
- **The session itself shows its notes after the turn,** also after its bottle was opened, in a field of the stream, because it [leaves out its own finished bottle](../agent-integration.md#open-a-bottle).
- **Notes have a field of their own** in the answer of `buddy open` and in the stream, which stays at version 1. `lines` holds versions of one text, so a note among them would be shown in place of the bottle or not at all.
- **A note that cannot be written fails with its text,** and does not go to another folder.
- **No event, no sync, no XP.**

## What was not chosen

- **A notes app inside Buddy,** with an editor, a search, links or folders. There are good ones, and a plain file works with all of them.
- **Notes as events in the synced log.** They would come back on every device. But the logs leave the device and only ever grow, so a private thought could not be taken out again. Events hold [nothing that a user writes about their work](../agent-integration.md#what-is-stored), and that is why the names of sessions stay out of them too.
- **Sending the note to the agent,** as the next prompt or as context. Buddy would then act in a session. Whether a thought is still right after the agent has finished is for the user to say.
- **A text field in the desktop pet first.** A window that takes the keyboard is more work than all the rest, and would have to ask which session is meant. It waits until the two steps have proved useful.
- **XP for notes.** They would be worth farming, and [honest XP](016-honest-xp.md) counts finished work and answers.
- **A file for each note.** It suits Obsidian, but needs names and folders, and thoughts of one line would become many files.
- **To replace the file, with the newest note at the top.** It would undo what an editor saves at the same moment.
- **Finding the session from the pane of a terminal.** It would seldom apply, because an agent holds its terminal and a shell beside it is another pane. It needs a lookup from the pane to the session that does not exist, and on Windows the look for the pane leaves the console for good, so the command could not answer. Most sessions of Codex would get plain notes anyway, because their pane is only [inferred](../agent-integration.md#the-pane-of-a-codex-session).
- **A note ends as soon as its bottle is opened.** You then arrive in the session, and the note would be gone before you could read it there. A mod or a desktop pet from before this feature would open the bottle and end the note unseen. An option by which a reader says that it shows notes could prevent that, but is more than the feature is worth.
- **A note ends as soon as the session has finished and worked again.** Not every prompt is typed: by its API types, Claude Code also has [prompts that a machine made](../progression.md#what-the-logs-can-tell), and the events do not say who sent one. A note would then end with nobody there.
- **To have the hook end a note at the next prompt.** It could tell a prompt from the work of a subagent, which the log cannot. But it does not surely know who sent it, and a hook has little time, and one of Codex would then wait longer than [its timeout of five seconds](../architecture.md#data-directory) allows.

## Consequences

- Buddy keeps text that the user wrote about their work, for the first time. It is on this device only, but [what is stored](../agent-integration.md#what-is-stored) has to say so.
- An editor that saves an old copy can lose a note, and Buddy cannot prevent it.
- A note can show several times, for example with each request for approval of one turn, also after the user has read it.
- **Whoever stays in one session and opens no bottle sees a note after every turn,** until `/pet-note-done`, or for up to seven days or until five later notes. This was chosen over a note that is lost without a word.
- A note can still end unseen, if its bottle was opened where notes do not show and the session goes on before the user is there. The file has it.
- **In a trial, the text of `/pet-note` was in no request to the model,** with one exception: whenever a note may not have been written, the answer gives the text back, and if that happens during a turn, later requests hold the answer. [What was tried](../notes.md#what-was-tried) is Claude Code 2.1.358 in a terminal on macOS, with a script in place of the model.
- The second step is for Claude Code only, and in practice for those who use the mod.
- The contract between the three programs gets optional fields for notes, which older readers skip.
