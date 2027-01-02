# Notes

**Eight of the nine [slices](#slices) are implemented:** `buddy note`, also with `--session`, `--for` and `--done`, `buddy notes`, `/pet-note` and `/pet-note-done` in Claude Code, that a note comes back in `buddy open`, in `buddy watch`, in Claude Code and in the desktop pet, and `Take a note…` in the menu of that pet, also for a session or a folder that you choose there. That a note for a folder comes back too is proposed. The [roadmap](roadmap.md#the-slices-of-notes) has the slices in short. [Decision 037](decisions/037-notes-that-come-back.md) and, for the folders, [decision 044](decisions/044-folders-that-a-note-can-be-for.md) have the reasons and who decided what.

A thought comes while an agent works. Buddy takes it, and shows it again when the session it belongs to needs you. There are two steps:

1. **Capture.** `buddy note`, `/pet-note` inside Claude Code, or `Take a note…` in the menu of the desktop pet adds the text to a Markdown file in a folder that you choose.
2. **A note for a session.** A note that was taken for a session, as `/pet-note` does and the desktop pet can do, also shows with the next bottle of that session.

The file is yours. Open it with any editor. Buddy only ever adds to it.

## Commands

| Command | Effect |
| --- | --- |
| `buddy note TEXT…` | Adds one note. Several words are joined with a space, so quotes are needed only for what the shell would change. |
| `buddy note --session ID TEXT…` | The same, for the Claude Code session with this ID. The mod and the desktop pet use it. |
| `buddy note --for PATH TEXT…` | The same as `buddy note`, for [a folder](#folders-that-a-note-can-be-for), which the entry names |
| `buddy note` or `buddy note -` with a pipe | Takes the text from stdin |
| `buddy note --done --session ID` | [Ends all notes](#end-the-notes-of-a-session) of that session now. The Markdown file stays as it is. |
| `buddy notes` | Prints where notes go. Changes nothing. |
| `buddy notes --folder PATH` | Notes go into this folder on this device |
| `buddy notes --file NAME` | Notes go into the file with this name in that folder |
| `buddy notes --reset` | Forgets both choices |
| `buddy notes --add-folder PATH` | Adds a folder to [the list of those that a note can be for](#folders-that-a-note-can-be-for). Notes still go to the same file. |
| `buddy notes --remove-folder PATH` | Takes it out of that list. Deletes no note and no file. |
| `buddy notes --sessions` | Prints [the sessions and the folders that a note can be taken for](#list-the-sessions), as JSON for other programs. Changes nothing. |
| `/pet-note TEXT` | In Claude Code with the mod: the same as `buddy note`, for the session it is typed in |
| `/pet-note-done` | In Claude Code with the mod: ends all notes of the session it is typed in |
| `Take a note…` | In the menu of the desktop pet: [a small window](#from-the-desktop-pet) for a note, for a session, a folder or neither |

`buddy note` has no subcommands, because `buddy note folder` is a note that says "folder". So the settings have a command of their own.

**Two options are about folders, and mean different things.** `--folder` is where the file with all notes is. `--add-folder` is what a note can be about.

### Take a note

```console
$ buddy note check the lock file too
Noted in Buddy.md.
```

With `--session`, the answer names the session. So you see it if the ID was that of another one:

```console
Noted in Buddy.md. It comes back with the next bottle of web · login.
```

If neither the folder nor the name of that session is known, as before its first prompt, the end is `the next bottle of this session`.

With `--for`, it names the folder:

```console
$ buddy note --for ~/code/web check the lock file too
Noted in Buddy.md. It is for the folder web.
```

| Case | stderr | Exit code |
| --- | --- | --- |
| No text or only `-`, and stdin is a terminal, or the text is empty or only space | `buddy note: there is nothing to note` | 1 |
| Longer than 8192 bytes | `buddy note: the note has 9001 bytes, and at most 8192 fit. Nothing was noted` | 1 |
| Not UTF-8 | `buddy note: the note is not valid UTF-8. Nothing was noted` | 1 |
| [The file cannot be written](#if-the-file-cannot-be-written) | The reason, and the text | 1 |
| With `--for`, a folder that [cannot be used](#folders-that-a-note-can-be-for) | `buddy note: the folder "/home/you/wbe" is not there. Nothing was noted. The text was:` and the text | 1 |
| The file was written, but the note could not be kept for its session | `buddy note: it does not come back with its session: ` and the reason | 0 |
| An unknown option, `--session` with something that is no UUID, or `--for` together with `--session` or `--done` | The usage | 2 |

- **If only the session could not be kept,** the note is in the file as always. So stdout says `Noted in Buddy.md.` and nothing about the session, stderr has the reason, and the exit code is 0.
- **Stdin is read only if there is no text in the arguments, or `-` alone, and stdin is no terminal.** At a terminal, the command would seem to hang. With text in the arguments, stdin is left alone. No more than the limit and one byte are read. So the error for a longer text says `at least 8193 bytes` there. The limit is for the text as it was given, with the space around it.
- **A note that is too long is refused and not cut.** A cut would lose text without a word.
- **If the first word begins with `-` and is longer than that, it needs `--` in front.** Without it, a misspelled option would become a note. After the first word, everything is text, also `--help`. So options come before the text.

  | Command | What it does |
  | --- | --- |
  | `buddy note -x is broken` | Notes nothing: the usage on stderr, and exit code 2 |
  | `buddy note -- -x is broken` | Notes `-x is broken` |
  | `buddy note "- buy milk"` | Notes nothing, also with exit code 2, because the quotes make it one word. Write `buddy note -- "- buy milk"`, or leave out the quotes. |
  | `buddy note - buy milk` | Notes `- buy milk` |
  | `buddy note -` | Takes the text from stdin, as without any text. So does `buddy note -- -`. |

- **The text stays in the history of your shell,** as every command does. With a pipe, `/pet-note` or [the desktop pet](#from-the-desktop-pet), it does not.

### From the desktop pet

`Take a note…` in the menu of [the desktop pet](../desktop/README.md#take-a-note), at the pointer and at the icon, opens a small window with a field for the text. Below it, `For:` says whom the note is for. With `General notes`, it is **a plain note**: it belongs to no session, goes into the file and shows nowhere else. With a session from the list, it also [comes back](#a-note-that-comes-back) with the next bottle of that, as with `/pet-note`. With a folder, the entry in the file names that, and nothing comes back.

- **Enter saves, Shift+Enter begins a new line, and Esc closes the window.** `Save` and `Cancel` do the same as Enter and Esc. While an input method composes a word, both keys belong to it.
- **The list has the Claude Code sessions of this device** that wait, work, have a finished bottle or are idle, each with what it does now, such as `web · login — waiting for you · 5m ago`. `General notes` stands first and is chosen at first. [`buddy notes --sessions`](#list-the-sessions) says which they are and in which order.
- **Folders that you added** come right after it, as `web — folder`, each with [its sessions](#which-session-is-in-which-folder) below it, which are indented. The sessions in none of your folders come last.
- **`+` beside the list adds a folder.** It opens the dialog of the system, and the folder that you pick is added and chosen. **`−` takes the chosen folder out of the list.** It does not ask, because it deletes no note and no file. Then `General notes` is chosen, and the sessions of that folder stay in the list. While no folder is chosen, `−` cannot be pressed. While the dialog is open, nothing can be saved, and your text stays. If either fails, the window says why, as for a note.
- **The window asks for them each time it opens, and never waits for them.** So the field takes the keyboard at once. `For:` is below it from the start, at first with `General notes` alone, and the sessions are in it a moment later. It also asks if you choose `Take a note…` again while the window shows, and the cursor, the text and the choice then stay as they are. Without a session, `General notes` stays the only entry. It also does if nobody knows the sessions, as with a `buddy` that is older, fails or takes longer than ten seconds. You are not told of that, and plain notes work as always. With a `buddy` that knows no folders, or [cannot read the list of them](#files), `+` and `−` are not there, and all else works.
- **The choice belongs to the draft.** It stays when you close the window or a note cannot be saved, and once it is saved, the next note is for `General notes` again. If the chosen session is not in the new list, it stays chosen and is marked, as in `web · login — not active now`. Such a note is kept for it all the same, and [shows if the session goes on](#cases). A chosen folder that is gone from the list stays too, as `web — no longer in the list`, and a note can still be for it. If nobody knows the sessions, either stays without such a mark.
- **In the list, Enter saves nothing,** and Esc closes an open list before it closes the window. While the list has the keyboard, it stays as it is, and a newer one shows once you have left it. Only if it had `General notes` alone does the first answer come into it at once.
- **The app runs `buddy note` and passes the text on stdin,** with the same program and the same data directory as for all its commands. So the text does not show in the list of processes, and a `-` at its start needs no care. The session goes along as `--session=ID`, and the app refuses what is no UUID. A folder goes along as `--for=PATH`, in one argument and without a shell, so nothing in its name is taken for an option.
- **Once it is noted, the window closes** and the pet says the answer, such as `Noted in Buddy.md. It comes back with the next bottle of web · login.`, also with what stderr says at exit code 0. While the pet is hidden or off, it says nothing of a note that is simply in the file, because it would take a window that you have to click away. What stderr says then still comes in one.
- **If it fails, the window stays with the text,** and shows the reason without repeating the text. Nothing is tried again by itself.

  | Case | What the window says |
  | --- | --- |
  | `buddy note` ends with 1 | Its reason, as in [the table above](#take-a-note) |
  | It ends with 2, as a `buddy` without the command does | `This buddy cannot take notes yet. Update it. Nothing was noted.` |
  | There is no `buddy` | `buddy is not installed, or cannot run.` |
  | It takes longer than ten seconds, and is ended | `buddy note took too long. The note may be in your file or not, so look there before you save it once more.` |
  | It ends in another way | That it broke off or gave no reason, and the same last sentence |

- **What you typed stays when you close the window,** also with its own button, and is there again the next time, until it is saved or [the app ends](#limits). It is only in the memory of the app, and in no file or log. If you close the window while a note is on its way and that fails, the pet says why.
- **Nothing is saved twice.** While a note is on its way, the field, the list and `Save` take nothing. If the field is empty or holds only spaces, `Save` does nothing.

### List the sessions

```console
$ buddy notes --sessions
{"v":1,"sessions":[{"id":"00000000-0000-4000-8000-000000000001","text":"web · login","state":"waiting for you · 5m ago","folder":"/home/you/code/web"}],"folders":[{"path":"/home/you/code/web","text":"web"}]}
```

It is for programs that let the user choose a session or a folder, such as [the window of the desktop pet](#from-the-desktop-pet). It belongs to `buddy notes`, because `buddy note` takes every other word as text, and because these are only the sessions that can have notes.

| Field | Meaning |
| --- | --- |
| `v` | Version of the answer, currently 1 |
| `sessions` | The sessions in their order, or an empty list |
| `id` | The ID for `buddy note --session` |
| `text` | The folder and [the name you gave it](agent-integration.md#name-your-sessions), each cut to 32 characters with `…` at the end. The folder is that of the last event of the session, as in [the answer of `buddy note`](#take-a-note) and in the file. The text of its bottle can name another one, if the session has moved since. |
| `state` | What it does now and since when, as text to show: `waiting for you · 5m ago`, `working for 12m`, `finished · 2h ago` or `idle for 2h`. In the first minute, only `working` or `idle`. |
| `folder` | The `path` of [the folder of yours that the session is in](#which-session-is-in-which-folder). Left out if there is none. |
| `folders` | The [folders that you added](#folders-that-a-note-can-be-for), in the order of their texts, or an empty list. Left out if the list cannot be read. Then stderr says why, and the sessions are there all the same. |
| `path` | The full path, for `buddy note --for` and `buddy notes --remove-folder`. It is as you gave it, with any character that a path can have. |
| `text` of a folder | The last part of the path, such as `web`. Two that read alike get as much of the parts before it as tells them apart, such as `own/web` and `work/web`. A part of more than 32 characters is cut, unless that would hide the difference. A `?` stands for [what controls the terminal or the direction of the text](domain-model.md#events). |

The version stays 1, because a reader from before the folders skips both fields.

- **Only sessions of Claude Code on this device are there,** because [only those have notes that come back](#limits), and only those whose ID `buddy note` takes.
- **Those that wait come first,** the longest wait before the others. Then come those that work, the one that began last before the others, because that is the one you have just talked to. Then come those with a finished bottle that is not opened, the latest first. What counts as waiting, working and finished is [as everywhere](domain-model.md#state). Those that are idle come last, the one with the latest event before the others.
- **Idle is every other session that has not ended** and whose last event is less than three days old: one whose finished bottle is opened, one that has waited or been finished for so long that its bottle [expired](domain-model.md#state), and one that worked and was not heard of for ten minutes. For how long it is idle counts from its last event. Three days are enough for a weekend. Without a limit, a session that was killed would stay for ever, because it never reports its end.
- **A session that never had a prompt is not there,** because Buddy has no event of it. Neither is one that ended and that you resumed, until its next prompt, unless its finished bottle is still unopened. `/pet-note` in such a session works.
- **How long it works** counts from the first event after a prompt or an answer, and anew after ten minutes without an event. So the order stays while the sessions work on.
- **At most 20 are there,** as in the list of [the stream](integration-reference.md#the-stream), because a longer one is of no use to choose from. So those that are idle the longest are left out first.
- **Two sessions in one folder** mostly differ in their state. If that is the same too, both get the start of their IDs, as in `web · 3f2a`, with as many characters as tell them apart, and four at least.
- **It only reads,** writes nothing and asks for no sync. Without a data directory, the list is empty. If the log of another device or only some lines of a log cannot be read, stderr says so and the rest is there. If the log of this device, the folder of the logs or the ID of this device cannot be read, the command fails with 1 and prints no list, because an empty one means that there is no session. The other options of `buddy notes` cannot go with it.

### Folders that a note can be for

```console
$ buddy notes --add-folder ~/code/web
Notes can be for "/home/you/code/web" from now on. They still go to the same file.
$ buddy notes --remove-folder ~/code/web
"/home/you/code/web" is no longer in the list. No note and no file was deleted.
```

The list is yours: only you add and remove folders, here or [in the desktop pet](#from-the-desktop-pet), and Buddy suggests none. It has at most 20. It is on this device only, in [`note-folders.json`](#files), and is never synced.

| Case | Answer | Exit code |
| --- | --- | --- |
| The folder is in the list already, also by another path to it | `Notes can be for "/home/you/code/web" already.` | 0 |
| `--remove-folder` with a folder that is in the list and gone from the disk | `"/home/you/code/web" is no longer in the list. No note and no file was deleted.` | 0 |
| `--remove-folder` with one that is not in the list | `"/home/you/code/web" is not in the list.` | 0 |
| `--add-folder` with a folder that is not there | `buddy notes: the folder "/home/you/wbe" is not there. The list stays as it is` on stderr. In place of `is not there`, it says `is no folder`, `has a path that is not valid UTF-8`, `has a path of more than 1024 bytes`, or `cannot be used: ` and the reason of the system. | 1 |
| There are 20 already | `buddy notes: there are 20 folders in the list, and no more fit. The list stays as it is` on stderr | 1 |
| [The list cannot be read](#files) | `buddy notes: note-folders.json not used: it is damaged, or a newer version of Buddy wrote it. The list stays as it is` on stderr, or another reason | 1 |
| The lock is not free within a second, or the file cannot be replaced | The reason on stderr, with the same end | 1 |
| Together with another option of `buddy notes` | The usage on stderr | 2 |

- **A folder is kept as a full path, as you gave it.** A link in it stays. For whether two paths lead to one folder, and for what is inside, links are followed first. On a disk that ignores case, so is another case. A slash at the end makes no difference.
- **`buddy note --for` takes a folder that is not in the list too,** so that a script needs no setup. But then it has to be there, or a misspelled one would go unnoticed. One that is in the list can be away, for example with its disk.
- **A note for a folder is in the file and shows nowhere else.** That it comes back is [proposed](#slices).
- Removing a folder changes no note that was for it.

#### Which session is in which folder

**A session belongs to the folder it was started in,** also after Claude has changed the directory. The hook of Claude Code keeps that on this device, in [`session-folders.json`](#files). It gets it from Claude Code as [`CLAUDE_PROJECT_DIR`](integration-reference.md#the-folder-of-a-session), or else takes the working directory of the first event it sees.

- **It is in the deepest folder of yours that contains that one,** or is it. With `~/code` and `~/code/web` in the list, a session in `~/code/web/src` is in `web`. Only whole parts of a path count, so one in `~/code/web-old` is not.
- **A session of which Buddy does not know it has no folder,** as one that had no event since Buddy keeps this. Its next event, except its end, puts that right.
- The text of a session can name another folder than the one it is in, because it has the folder [of its last event](#list-the-sessions).

### End the notes of a session

```console
$ buddy note --done --session 00000000-0000-4000-8000-000000000001
2 notes of web · login are done. They stay in your file.
```

It takes all notes of that session out of [`session-notes.json`](#files), under the same lock, so they show no more. It does not touch the Markdown file and does not read stdin. If none is kept for that session, it writes nothing and takes no lock.

| Case | Answer | Exit code |
| --- | --- | --- |
| One note | `1 note of web · login is done. It stays in your file.` | 0 |
| No note, or only some that [have ended](#a-note-that-comes-back) already | `web · login has no notes.` | 0 |
| Neither the folder nor the name of the session is known | The same with `this session`, as in `This session has no notes.` | 0 |
| `session-notes.json` can be opened, but what it holds cannot be understood | It counts as empty, so there are no notes | 0 |
| `session-notes.json` is too long, no plain file, or cannot be opened, as without permission | The reason on stderr. The file stays as it is, and none of its notes shows anyway. | 1 |
| The lock is not free within a second, or the file cannot be replaced | The reason on stderr. The notes stay. | 1 |
| A text, or no `--session` | The usage on stderr | 2 |

Only notes that have not ended yet are counted. The answer names no file, because the notes may be in one that was chosen earlier.

### Choose the folder

```console
$ buddy notes
Notes go to "/home/you/.local/share/buddy/notes/Buddy.md". No folder is chosen on this device.
$ buddy notes --folder ~/vault --file Chat.md
Notes go to "/home/you/vault/Chat.md" from now on. Earlier notes stay where they are.
```

- **If nothing is chosen,** notes go to `notes/Buddy.md` in the [data directory](architecture.md#data-directory). So the first note works at once, and creates both.
- **A folder has to be there** when it is chosen. If not, the command says so, ends with 1 and changes nothing. Buddy never creates a folder that you choose, because a disk or a cloud folder may only be away. It is kept as a full path.
- **What else cannot be chosen** is refused in the same way, as in `buddy notes: the folder "/home/you/vault" is not there. Notes go where they went`. In place of `is not there`, it says `is no folder` for a file, `leads into the data directory`, `has a path that is not valid UTF-8`, or `cannot be used: ` and the reason of the system, such as a folder above it that is closed to you.
- **A folder inside the data directory is refused.** What is there belongs to Buddy, and `events/` may leave the device. Links are resolved first. The check is [made again with each note](#how-it-is-written). Only the default folder `notes` is there, and `--reset` goes back to it.
- **The name of the file** has at most 64 characters, ends in `.md`, does not begin with a dot, and holds no slash, backslash or control character.
- **The choice holds for this device** and does not sync, like [`buddy look`](agent-integration.md#one-look-for-every-view). It is in `notes.json`. If that is damaged, `buddy note` writes nothing and says so. It does not take the default instead, because you would look for the note in the other folder. Either option or `--reset` replaces it.

## The file

An entry is one item of a list, with the local time in 24 hours:

```markdown
#### 31 December, Thursday
- [ ] `14:05` check the lock file too
  from web · login
- [ ] `16:40` ask about the flag
  It has two meanings:

  - in the hook
  - in the view
```

- **A heading with the day** stands before the first note of a day, in English everywhere. To know whether it is there, Buddy reads the last 64 KiB of the file and compares the last such heading. Only one shaped like a day counts, so your own `#### Ideas` does not. Two notes at the same moment can both write it, which does no harm.
- **Further lines** of a text are indented by two spaces. So they belong to the item, and a line such as `#### x` or `- [ ] x` in a text begins no new entry. Empty lines stay empty.
- **`from`** and a last line name the session: its folder and [the name you gave it](agent-integration.md#name-your-sessions), if there is one. A note without a session, or of one about which nothing is known, has no such line.
- **`for`** and a last line name the folder of a note with `--for`, as in `for web`. It is [the text from the list](#list-the-sessions) and not the whole path, because the file may be in a folder that you share.
- **Markdown in a text stays as it is.** Line breaks of Windows become plain ones, and space around the whole text goes. A `?` stands for each other control character but a tab, so that `cat` shows the file safely.
- **The time** is that of [the zone of this device](decisions/012-local-time.md). If that cannot be found, as always on Windows, it is UTC.

### How it is written

- **Buddy only appends, in one write, and never replaces the file,** because an editor may have it open. If the file does not end with a line break, the entry begins with one. Two notes at once do not mix.
- **An editor with an old copy can overwrite a note.** If it had read the file before the note and saves its own text after it, the note is gone from the file. Buddy cannot see that. Many editors notice that a file has changed, and ask or load it again.
- **If the disk is full,** a part of the entry can be in the file. The command fails then, and its error says `That part is in the file` instead of `Nothing was noted`, before the text.
- **A file that Buddy creates is for you only.** One that is there keeps its permissions. It may be a link, because it is yours. What is no plain file in the end, such as a pipe, is refused.
- **Before each note, Buddy resolves the links of the folder and of the file,** and refuses what then lies in the data directory, except in its default folder. A folder that has become a link to `events/` would otherwise get the note into what syncs. The check goes by the path, so [it does not notice everything](#limits). The command [fails and gives the text back](#if-the-file-cannot-be-written).

### If the file cannot be written

The folder can be missing, its disk away, the file not writable, or either now a link into the data directory. **Then nothing is noted, and the command gives the text back:**

```console
$ buddy note check the lock file too
buddy note: cannot write "/home/you/vault/Chat.md": the folder is not there. Nothing was noted. The text was:
check the lock file too
```

It ends with 1, and nothing is kept for the session either. Buddy does not write to the default folder instead: notes would then lie in two places, and you would look in one. `/pet-note` shows the reason and the text too. The text comes back as it would have been [written](#the-file): without the space around it, with plain line breaks, and with a `?` for each other control character but a tab.

### With files.md

[files.md](https://github.com/zakirullin/files.md) keeps quick thoughts in `Chat.md` at the top of its folder. **Its source, as of 2026-12-30 (commit `bcda0c6`), reads the entries above as its own.** This was read and not tried:

| What | In its source |
| --- | --- |
| How it writes an entry | The web app adds `` - [ ] `14:05` text `` at the end of the file, with an empty line before it and no heading (`sendToChat` in `web/chat.js`). The bot writes the same line, after a heading such as `#### 31 December, Thursday` if the file does not hold that of today (`appendToChat` in `server/chat.go`). So the newest comes last. |
| How it reads one | Each line that begins with `- [ ] ` or `- [x] ` begins an entry, and each with `#### ` a day. Every other line continues the entry before it. The time is optional (`parseMessagesFromChat` and `readChatMsgs`). |
| What it does with the file | It replaces the whole file when an entry is ticked, moved or deleted. It reads the file right before it ticks one. The bot also replaces the whole file for each entry it adds, right after it has read it (`appendToChat`). |

So `buddy notes --folder PATH --file Chat.md` with the folder of files.md should show each note as a message there, also one with several lines. The line `from web · login` is then part of the message. If you use its sync, that sends your notes where it sends the rest.

The default name is `Buddy.md` and not `Chat.md`. In a folder with other notes, it says who writes it, and Buddy adds to a file of another program only if you say so.

## Which session a note belongs to

**Only `--session ID` gives a note a session.** It names one of Claude Code on this device, as [`--from`](integration-reference.md#open-from-a-program) does for `buddy open`. `/pet-note` passes the ID of its own session, and the desktop pet that of [the session you choose](#from-the-desktop-pet). Buddy does not check that it knows the session, because one has no event before its first prompt.

Without the option, as from a plain terminal, the note is a plain one: it goes into the file and shows nowhere else.

## A note that comes back

With `--session`, `buddy note` also keeps the note in `session-notes.json`: the agent, the ID of the session, the time, and the first line, cut to 120 characters with `…` at the end. The whole text is only in the Markdown file.

**A note shows with every bottle of its session that is later than the note.** In the session itself, it also shows [while that has finished and has not gone on](#in-the-stream).

**It ends** when the first of these happens:

- A finished bottle of its session that is later than the note has been opened, and the session has worked again after that bottle.
- It is seven days old.
- Five later notes for the session, or 200 later ones in all, have pushed it out. Only notes that are still kept count.
- You end it with [`buddy note --done`](#end-the-notes-of-a-session), or with `/pet-note-done`.

Nothing else ends it, and the Markdown file keeps it in every case. These numbers are proposals.

- **Opening alone does not end it,** because you then arrive in the session, and there the note still shows.
- **Working again alone does not end it,** because not every prompt is typed. By its API types, Claude Code also has [prompts that a machine made](progression.md#what-the-logs-can-tell), for example for a task in the background that is done, and the events do not say who sent one. Then maybe nobody has seen the note.
- **A note can show with more than one bottle,** for example with each request for approval of one turn and then with the finished one. Opening a request ends nothing.

**In the terms of the events:** a `finished` event of the session is later than the note, by the clock of this device, which wrote both times. An `opened` event in any log holds the ID of that `finished` event in `bottle`. And a `working` event of the session comes after that `finished` event in the log of this device. The place in the log decides that, and no time of another device is compared. So a bottle that was opened on another device counts too, once sync has brought its log. When it was opened does not matter.

Every reader works this out from the logs and `session-notes.json`, and changes no file for it. Only `buddy note` writes `session-notes.json`.

### Cases

| Case | What happens | Why |
| --- | --- | --- |
| The session waits for an approval, and you give it | The note shows with that bottle and with the next one, also if you opened the first | The turn goes on, and a note is often meant for its end |
| The session has finished, you open the bottle and type | The note ends | You have been told, and were there |
| You open the finished bottle, read the note and do not go on in the session | The bottle is gone, so the note shows only in the band and the pane of the session itself, if that is still open with the mod. Elsewhere it shows nowhere. The next prompt there ends it. Without one, it ends when it is seven days old. | You have been told, and the file has it |
| The session has finished, and a prompt that nobody typed comes before you looked | The bottle goes. The note stays and comes with the next bottle. | Nobody has seen it |
| The session has finished, and a prompt that you had queued during the turn goes in | The same, if Claude Code ends the turn before it takes the prompt. If not, the turn has not finished yet, and the note waits for its end. | You typed it before the end |
| You go back without opening the bottle, or never left, and type | The note comes again with the next finished bottle. `/pet-note-done` ends it. Otherwise it goes on until you open one of these bottles, or it is seven days old, or five later notes push it out. | [The price](#limits) for losing none unseen |
| Another device opens the finished bottle | The bottle is gone here too, after a sync. The note still shows in the session itself, and ends when that goes on, whoever sent the prompt. | Nobody can tell who saw what |
| An older desktop pet or mod opens the finished bottle | It shows no note. You arrive in the session, and its band shows the note until the session goes on. | |
| [All finished bottles](integration-reference.md#open-all-finished-bottles) are opened at once | They count as opened, though no text was shown. The notes still show in their sessions, and end when these go on. | The events are the same |
| The finished bottle expires after 12 hours | It was not opened, so the note waits for the next bottle. In the session itself, it still shows. | |
| The bottle is there already when the note is taken | The note comes with the next bottle, not with this one | You have just written it |
| The session ends without a bottle | The note shows nowhere. If the session is resumed under the same ID within the seven days, it comes with the next bottle. | There is nothing to show it with, and it is in the file |
| The session has finished and then ends | The note shows beside the finished bottle, which [stays](domain-model.md#state), only if that is later than the note. Else it shows nowhere. If the session is resumed, what counts is whether the bottle was opened, as above. | |
| `/clear` | **The session gets another ID.** The note stays with the old one, and shows beside its finished bottle only if that is there and later than the note. Else it shows nowhere. Later notes belong to the new session. | The conversation it was about is over |
| Two notes at once | Both are in the file. `session-notes.lock` keeps both for the session. A command waits for it for a second at most, and then [says so](#take-a-note). | |
| Several notes for one bottle | The oldest first | The order in which they were written |
| The session goes on or ends while you write a note for it in the desktop pet | The note is kept for it, and comes with the next bottle after the note. If there is none, it shows nowhere, as above. | The text is in the file, whatever the session does |
| `--session` names a session of another device | The note is in the file, and shows nowhere | Notes show only for events of this device, as [names](integration-reference.md#the-name-of-a-session) do |
| A turn is interrupted or ends with an error, so there is no bottle | The note waits for the next one | |
| `session-notes.json` holds something else, is too long or is no plain file | [See the files](#files) | The text is in the Markdown file |

## Where it shows

What is shown is the first line, with a `?` for [what controls the terminal or the direction of the text](domain-model.md#events). A tab counts as such too.

| Place | How |
| --- | --- |
| [`buddy open`](integration-reference.md#open-from-a-program) | The field `notes`, see below |
| `buddy watch` | Behind the text of an opened bottle: `login — finished · check the lock file too`. With several notes, the oldest and ` · +2 more`. The text of the bottle is shortened first, then the note. If fewer than 20 characters of the note and the `…` behind them fit, it shows none. Bottles on the beach look the same with and without a note. |
| `buddy watch` in a pipe | At the end of the line of the bottle, as ` · note: check the lock file too`, so there is still one line for each bottle. With several notes, it ends in ` · +2 more` too. |
| The band and the pane of the mod | A line of its own below the bottle, as `  note: check the lock file too`. Those of the session itself stand at the end and are not indented. Bottles come first: notes get only the rows that are left, those of the session itself before the others, and in the pane they come before the level. If a bottle has more notes than rows, the last line ends in ` · +2 more`. The line does not say how to end a note. |
| The pane in the desktop app, VS Code and mobile apps | It lists no bottles, so only the notes of the session itself, each as `note: check the lock file too` |
| The one line of the band, also in the desktop app and VS Code | `· 1 note` or `· 2 notes` at the end, only for notes of the session itself |
| `/pet-open` | Behind the answer, as `Note: check the lock file too`, or `Notes: check the lock file too · ask about the flag` |
| [The desktop pet](../desktop/README.md) | In the bubble after a click, below the text of the bottle, as `note: check the lock file too`. It has one line within the bubble's greatest width, however long it is and however many there are: it is cut with `…`, and with several notes, the oldest shows and ` · +2 more` behind it. Pointing at the pet shows no notes. Neither does the window that tells of a failed jump while the pet is hidden. Reminders do not show notes, because the system may keep them. |

### In `buddy open`

`opened` and `waiting` get a field `notes`, a list of texts with the oldest first. It is left out if there is none. **It is not part of `lines`:** these are versions of one text, and a reader shows one of them. `buddy open` only reads the notes.

### In the stream

The [stream](integration-reference.md#the-stream) stays at version 1 and gets no new type. The message `state` gets two fields, and both are left out if they would be empty:

| Field | Meaning |
| --- | --- |
| `notes` in a bottle of `bottles` | The notes that go with it, the oldest first, at most 5 of at most 120 characters. Only for a session of this device. |
| `notes` of the `state` itself | Only with `--from`: the notes of that session that are older than its finished bottle, while it has not gone on. Also after that bottle was opened or has expired. |

```json
{"v":1,"type":"state","waiting":0,"finished":1,"working":0,"bottles":[{"urgent":false,"id":"00000000-0000-4000-8000-000000000001","here":true,"at":1800000000000,"lines":["claude · web · login · desk — finished · 2m ago"],"notes":["check the lock file too"]}],"notes":["ask about the flag"]}
```

**The second one is needed** because the session that shows the band [leaves out its own finished bottle](agent-integration.md#open-a-bottle). Without it, a note taken with `/pet-note` would not show after the turn in the session it was written for. There it stays until the session goes on, also after its bottle was opened elsewhere. That is the moment at which you arrive by a jump.

- `sessions` and all other messages stay as they are.
- `buddy frames` still writes no files. It looks at `session-notes.json` as often as at the logs, so a new note shows within about half a second of its bottle.
- **Older readers ignore both fields.** The mod and the desktop pet pick the fields that they know from a `state`, a bottle and an answer, and skip the rest. An older one shows no notes. If it opens a bottle, the band of the session still has the note [until the session goes on](#cases). A newer reader with an older `buddy` shows no notes.

**The recorded lines** in [`tests/contract/`](../tests/contract/README.md) change like this:

| File | [Slice](#slices) | Change |
| --- | --- | --- |
| `open.jsonl` | 3 | An `opened` and a `waiting` with `notes` |
| `stream.jsonl` | 4 | A bottle with `notes`. Its run has no `--from`, so it cannot hold the other field. |
| `stream-from.jsonl`, new | 4 | A short run with `--from` and `notes` in the `state` |
| `mod/notes.jsonl`, new | 4 | A scene for the band with both fields. `claude-mod/tests/recorded.ts` is written anew with it. |
| `note-sessions.jsonl`, new | 7 | The answers of [`buddy notes --sessions`](#list-the-sessions). The stream does not change. |
| `note-sessions.jsonl` | 8 | A third answer with `folders`, and `folder` in a session |
| `status.jsonl` and the other files | | None |

The tests of the desktop pet compare each recorded line with all that its core understood, and fail for a file in this folder that none of them reads. So **each slice also taught the core what it added**, although the pet shows it only since the fifth. The third slice did so for `notes` in an answer, and the fourth for `notes` in a bottle and in the `state`.

## In the mod

**A command of a mod gets its arguments.** By the API types that Claude Code 2.1.358 writes, `command.run` has `args`, "everything after the name, as typed". [It does](#what-was-tried).

- `/pet-note TEXT` runs `buddy note --session=ID` with the program of the stream, and passes the text on stdin. So a `-` at its start needs no care, and the text does not show in the list of processes.
- **It is registered with `immediate`.** By the types, a command without it waits until the turn has ended, which is too late for a thought that comes meanwhile. With it, the command [runs at once](#what-was-tried), but its answer shows only after the turn.
- **Its answer is meant for you only,** with `isTextDisplayOnly` as for `/pet-open`. That [does not hold for an answer in the middle of a turn](#what-was-tried). So the answer has the text only if the note may not have been written.
- If the note is in the file but [could not be kept for the session](#take-a-note), the answer shows the reason from stderr too, although the exit code is 0.
- Without a text, it says how it is used: `Type your note behind it, as in /pet-note check the lock file.`
- If there is no program, or an older one that ends with exit code 2, the answer says that nothing was noted, and has the text. **No program also means that the stream is still starting, or has stopped and waits to start again,** which can take up to a minute. Then nothing runs, and the answer names that as the reason, as in `Nothing was noted: waking up.`
- If the program fails, the answer has [its reason and the text](#if-the-file-cannot-be-written). If it gives no reason, or no answer within ten seconds, the answer has the text and says that the note may be missing, because nobody knows whether it was written.
- If Claude Code gives no proper ID of the session, the note is taken without one.
- **`/pet-note-done` runs `buddy note --done --session=ID`.** It is registered with `immediate`, and its answer is for you only, both as for `/pet-note`. It takes no arguments. With some, it ends nothing and says how it is used: `Type /pet-note-done alone. It ends all notes of this session.` If the command fails, the answer shows the reason. If the program is missing or older, or Claude Code gives no proper ID of the session, it says that no note was ended.
- The description of `/pet-note` in the list of commands says what it does. It and the [guide](agent-integration.md#take-a-note) also name `/pet-note-done`.

### What was tried

**The model does not read a note that was taken.** This was tried on 2026-12-31 with Claude Code 2.1.358 in a terminal on macOS, before the command was built. The program was the real one, with settings of its own and without an account. [A script in place of a model](../tests/payloads/README.md) kept each request whole. The mod had a small `/pet-note`, registered as above, that passed its `args` to a script on stdin. Each note held a made-up word, and all requests were searched for it. The commands were typed through a pseudo-terminal in place of tmux, and the stand-in held back its answers for some seconds, so that a turn lasted. The scripts were made for this once and are not kept.

| Question | What was seen |
| --- | --- |
| Is the text in a request? | No, neither after a note between two turns nor after one during a turn. The later requests hold the name of the command with an empty `<command-args>`. The same goes for the request of `/compact`, and for those after `/clear` and `--continue`. |
| Is the answer in a request? | Not if it was given between two turns. **If it was given during a turn, all requests after that turn hold it,** also that of `/compact`, in spite of `isTextDisplayOnly`. |
| Does `immediate` work? | Yes. The script had the text within a second, while the model still held back its answer, and the turn went on. The answer to the command showed only when the turn had ended. |
| Does `args` hold the text? | Yes, byte for byte, also with quotes, a `-` at its start, and 30 pasted lines |
| Where else is the text? | The transcript shows `/pet-note` without it. No file in the settings folder of Claude Code held it, except the transcript where an answer had repeated it. |

The command itself was then tried in the same way, with the built program and a temporary data directory. A note between two turns, one during a turn and one after `/clear` were in the file and in no request. Without the folder, the answer had the reason and the text. In all of this, a script typed.

**So in this trial, the model got the text of a note only from an answer that was given during a turn and held it.** The answer holds the text whenever the note may not have been written, also if it is in the file after all. That is the price for not losing it. A field for the text in the side pane is not needed.

**A disk that is really full** was tried on 2026-12-31 on Linux, with a file system of 8 KiB in memory. With some room left, a part of the note was in the file, and the command said so and gave the whole text back. With no room, nothing was noted, with the reason of the system and the text. Both ended with exit code 1.

## Files

All are in the data directory. None ever leaves the device.

| File | Content | Limits |
| --- | --- | --- |
| `notes.json` | The chosen folder and the name of the file. Missing if neither is chosen. | 16 KiB. Damaged, or longer: nothing is noted until it is replaced. |
| `session-notes.json` | For each note: agent, session, time, first line | 1 MiB, and of more than 200 notes only the last 200 count. **Content that cannot be read** as JSON of the known version counts as empty, an entry by itself, and the next note replaces it. **A file that is longer or no plain file,** such as a link, counts as empty for every reader too, but `buddy note` never replaces it. It [says each time](#take-a-note) that the note does not come back, and why. The way out is to delete the file by hand. |
| `session-notes.lock` | Empty, held while `session-notes.json` is replaced | |
| `note-folders.json` | The [folders that you added](#folders-that-a-note-can-be-for), as full paths | 20 folders and 256 KiB. **If it is damaged, longer, a link or no plain file,** it is neither used nor replaced, and every command that needs it says so. The way out is to delete the file by hand and add the folders again. |
| `note-folders.lock` | Empty, held while `note-folders.json` is replaced | |
| `session-folders.json` | For each Claude Code session: agent, session, and the full path of [the folder it was started in](#which-session-is-in-which-folder) | The 200 sessions that were written down last, each with a path of at most 1024 bytes. A damaged file counts as empty, and hooks fill it again. |
| `session-folders.lock` | Empty, held while a hook replaces `session-folders.json` | |
| `notes/Buddy.md` | The notes, if no folder is chosen | None. Buddy reads only its end. |

- **Only `buddy note` writes `session-notes.json`,** also with `--done`. All others only read it. Notes older than seven days no longer show, and leave the file with the next note for a session.
- It is replaced as a whole, like `session-names.json`. So are the two files with folders.
- **These two hold full paths,** which say more about your work than the last part that the events have. So they stay on this device. Nothing but the answer of [`buddy notes --sessions`](#list-the-sessions) and of the two options has a path from them.
- **No event is written,** no sync is asked for and no XP is earned. The Buddy does not wake from a nap either.
- [What is stored](agent-integration.md#what-is-stored) names these files. Its sentence about what is never stored stays true: Buddy takes only what you hand to it.

## Where the code goes

The window of the desktop pet is part of [its app](../desktop/README.md#where-a-change-belongs), and uses only the command. In `buddy` itself, [the groups](architecture.md#the-groups) stay as they are, and so does `tests/architecture.rs`:

| Group | What it gets |
| --- | --- |
| `events` | What a note of a session is, and the rule for when it shows and when it ends, as a pure function of the logs, the notes and the time, which comes from outside. Also which sessions there are to choose from, in which order, and what each does, which folder a session is in, and what the folders are called. |
| `store` | The files above |
| `agent` | That the hook tells where a session was started |
| `view` | `buddy note` and `buddy notes`, with the form of an entry as a part that is a pure function of the text, the local time and the end of the file, and the answer of `buddy notes --sessions` as another. Also all that shows a note. |

The commands belong to `view` because a note is taken for a session and comes back where sessions show. `view` may use the names of agents and the local time, which they need. A file beside the groups could do so too, but would need a change of [decision 036](decisions/036-modules-by-what-they-are-for.md).

## Slices

Each is one pull request. The tests use temporary data directories and folders and made-up logs. Slices 1 and 2 are the first step and are of use without the others.

| Slice | Deliverable | Acceptance criteria, each held by a test |
| --- | --- | --- |
| 1. A note in a file (implemented) | `buddy note`, with `--session` and the line `from`, and `buddy notes` | Each case of [the command](#take-a-note) gives its exact text and exit code. A text with several lines, `#### x`, `- [ ] x`, a control character or `-` at its start gives the entry described here, and the pure function gives the same for the same time. The heading comes once a day, also after a file that does not end with a line break. What was in the file stays, byte for byte, and the file is never another one. Two notes at once are both there and whole. With a folder that is missing, a file that is not writable, a pipe in its place or a damaged `notes.json`, nothing is written and stderr has the text. The same holds for a folder or file that has become a link to `events/`. A folder that is not there, or leads into the data directory, is not chosen. With `--session`, the entry and the answer name the folder and the name of the session. One without any event is noted too, without the line `from`. The logs stay as they were, and no sync is requested. |
| 2. `/pet-note` (implemented) | The command in the mod | **First** it is tried what a request to the model holds after `/pet-note`, and that is written [here](#in-the-mod). The test of the mod sees `--session` with the ID, also the new one after `/clear`, and the text on stdin, also with quotes, line breaks and `-` at its start. The command is registered as `immediate`. A program that is missing, fails or is older gives an answer with the text. It was typed while a turn ran, [so far only by a script](#what-was-tried). |
| 3. It comes back in the terminal (implemented) | `session-notes.json`, `buddy note --done`, `notes` in `buddy open`, `buddy watch`, and the reading of an answer with `notes` in the core of the desktop pet | Each row of [the cases](#cases) is a test with made-up logs, and gives the same in any read order. What a row says about the band is tested in the next slice. The limits hold at their edges. A note shows with two requests of one turn and with its end. After the next prompt, it comes with the next bottle if the finished one was not opened, and with none if it was, here or in the log of another device whose clock is wrong. If the note cannot be kept for its session, stdout, stderr and the exit code are those of [the command](#take-a-note). A `session-notes.json` that is too long or a link stays as it is. Each case of [`--done`](#end-the-notes-of-a-session) gives its exact text and exit code. It leaves the notes of other sessions and the Markdown file as they were, also while another note is taken. `buddy open` and `buddy watch` leave `session-notes.json` as it was, byte for byte. `buddy watch` shows a note in 80 and in 40 columns. In a pipe, there is one line for each bottle. An answer without notes has the bytes it had before. |
| 4. In the stream and the mod (implemented) | `notes` in the stream, the lines in the band and the pane, `· 1 note`, the text of `/pet-open`, `/pet-note-done`, and the reading of both fields in the core of the desktop pet | The recorded lines hold both fields, and the tests of the desktop pet read them all. A stream without notes has the bytes it had before. The band shows the note of its own session after the turn, also once the bottle was opened elsewhere, and not while the session works. `/pet-note` shows the reason if a note does not come back. After `/pet-note-done`, the note is gone from the band. With an argument, it runs nothing. No bottle loses its line to a note. The mod and the desktop pet from before this slice read the new lines as they did the old ones. |
| 5. The desktop pet (implemented) | The note in the bubble | A click shows the note below the text of the bottle. A long note takes one line within the bubble's greatest width, so it makes the window no higher than a short one does. Reminders do not hold it. |
| 6. A note from the desktop pet (implemented) | [`Take a note…`](#from-the-desktop-pet) in the menu, and the window with the field | The text arrives on stdin as it was typed, also with quotes, line breaks and `-` at its start, and not in the arguments. With a real `buddy`, it is in the file, and the logs and `session-notes.json` stay as they were. Each case of the table there gives its text. After a failure, the field holds what was typed. Two presses of Enter save one note, and one that an input method uses saves none. An empty field saves nothing. The window opens beside the pet and within its screen, and on the main screen without a pet. The page of the pet cannot call the commands of the window, and the other way round. That the window takes the keyboard and gives it back is [tried by hand](../desktop/README.md#to-try-on-a-mac). |
| 7. For a session, from the desktop pet (implemented) | [`For:`](#from-the-desktop-pet), a list in that window to choose a session of Claude Code, which passes `--session`, and [`buddy notes --sessions`](#list-the-sessions), which says what is in it | Without a choice, it is a plain note, as in slice 6. With one, the note comes back with the next bottle of that session, and the answer names it, with a real `buddy`. The order, the limit and every text of the list are those described here, also with an idle session, with two sessions that read alike and with a name that would control a terminal. Listing changes no file. Without a session, and with a `buddy` that is older, fails or hangs, the list has only `General notes`, and the window works as in slice 6. The choice stays with the draft, also once the session is gone from the list, and ends when the note is saved. A list that comes while the user is in the old one changes nothing under their hand. Enter in the list saves nothing. |
| 8. Folders in the list (implemented) | [`buddy notes --add-folder` and `--remove-folder`](#folders-that-a-note-can-be-for), `buddy note --for`, [which session is in which folder](#which-session-is-in-which-folder), and `+` and `−` beside `For:` | Each case of the table gives its exact text and exit code. The list is in the order of the names, and two folders that read alike are told apart. A session is in the deepest folder around the one it was started in, also through a link, after it has moved, and not in one whose name only begins alike. No event holds a path, and a hook that cannot write the folder still writes the event and the pane. A list that is damaged, too long or a link stays as it is, byte for byte. Two folders that are added at once are both there. A note for a folder names it in the file and in the answer, and is kept for no session. In the window, a folder that is picked is chosen and keeps the text, one that is removed leaves its sessions, and a failure says why. With an older `buddy`, there is neither button, and the window works as in slice 7. |
| 9. A note for a folder comes back (proposed) | A note with `--for` shows with the next finished bottle of a session in that folder. It is kept with the path of the folder, and [which session is in which folder](#which-session-is-in-which-folder) is known since slice 8. | To be specified before it is built: with which of several sessions it shows, and what ends it. |

## Limits

- [An editor with an old copy](#how-it-is-written) can overwrite a note. So can [the bot of files.md](#with-filesmd), if a note comes between its reading and its writing.
- **[Where a note goes](#how-it-is-written) is checked by the path,** so a notes file that is a hard link to a log, or a folder that is swapped in the moment of the write, is not noticed. Both need somebody who can already write in your folders, and who could write to the logs as well.
- **A note can come again after you have read it.** If you go back to a session without opening its bottle, or never leave it, the note shows after every turn, because the session itself [cannot open its own finished bottle](agent-integration.md#open-a-bottle). `/pet-note-done` ends it. This was chosen over losing a note without a word.
- **A note can still end unseen** if its finished bottle was opened where the note did not show, and the session then goes on before you are there. The bottle can be opened on another device, by an older desktop pet or mod, or with all the others at once. The session can go on by a prompt that nobody typed, or by a subagent in the background that [works on after the turn](integration-reference.md#subagents). The note is in the file.
- If nobody has opened the bottle, such a subagent ends nothing: the bottle goes, and the note comes with the next one.
- If the clock of the device is set back, a note can wait longer or miss a bottle, and one that is taken right after can end at once, because its time is compared with that of the events.
- What is typed in the window of the desktop pet and not saved is gone once the app ends: by `Quit Buddy`, by `Cmd+Q` in that window on a Mac, by an update, which ends the app and starts the new one, or by a crash. A crash of the page in the window loses it too. It is written nowhere, and the app does not ask. `Restart` in the menu keeps it, because that only starts `buddy frames` anew.
- An agent can run `buddy note` like any other command, and Buddy cannot tell. Such a note looks like one of yours.
- Only sessions of Claude Code have notes that come back. For other agents, notes are plain ones. Their sessions are in no folder of the list either.
- **A folder that is moved or renamed is another one.** The list still has the old path. Remove it and add the new one.
- **A folder on a disk that does not answer,** such as a network disk that is away, is looked up for a second at most and then taken by its path, without resolving links. It can still be chosen and removed, and holds up no other. The one that you add has to answer.
- **The list in the desktop pet does not change by itself while the window is open,** so what it says of a session can be out of date. Choose `Take a note…` again for a new one. That changes nothing about the note. A session that had no prompt yet, also since you resumed it, or whose last event is three days old, [is not in the list](#list-the-sessions). `/pet-note` in that session works.

## Not in scope

No editor, search, links or tags, and no folders to sort notes into: a folder in the list is where you work, and all notes go to one file. No suggestions for that list. No list of notes in Buddy, and no command that changes or deletes a note in the Markdown file. No sync by Buddy. Nothing is sent to the agent. No XP for notes. No [finding the session from the pane of a terminal](decisions/037-notes-that-come-back.md#what-was-not-chosen).

## To be tried

- `/pet-note` during a turn, typed by a person and with a real model
- Whether `/pet-note` runs during a turn in the desktop app and VS Code, and what a request holds after it there. In a terminal, [both were tried](#what-was-tried).
- The note in the bubble of the desktop pet on a Mac: step 21 of [what to try there](../desktop/README.md#to-try-on-a-mac). In Sway, [it was seen](tried-live.md#in-sway-with-a-mouse).
- [The window for a note](#from-the-desktop-pet) on all three systems, and above all where the keyboard goes: step 25 of [what to try on a Mac](../desktop/README.md#to-try-on-a-mac), and the last steps for [Windows](../desktop/README.md#to-try-on-windows) and [Linux](../desktop/README.md#to-try-on-linux)
- The folders in that window on all three systems: the dialog of the system, where the keyboard is after it, and what VoiceOver says of a session in a folder
- The list `For:` in that window on all three systems: how it looks when it is open, and what its keys do. On Windows, also that it is fresh at the second opening: step 9 of [what to try there](../desktop/README.md#to-try-on-windows).
- The file in files.md, and in Obsidian, while Buddy adds to it
