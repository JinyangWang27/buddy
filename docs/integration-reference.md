# Integration reference

The exact events, files, commands and formats behind the [guide to Buddy with your coding agents](agent-integration.md), for contributors and for programs that talk to Buddy. Everything here is implemented, except what is under [Planned](#planned).

## Claude Code hook

Claude Code runs `buddy hook claude` and passes one JSON payload on stdin. Buddy appends at most one event to this device's log. The names below were checked against the [hooks reference](https://code.claude.com/docs/en/hooks) in December 2026.

| Hook event | Recorded as | Notes |
| --- | --- | --- |
| `UserPromptSubmit` | `working` | |
| `PostToolUse` | `working` | Only when the session's state changes or its last `working` event is a minute old |
| `PostToolUseFailure` | `working` | Same rule. A failed tool does not fire `PostToolUse`, so an approved command that fails would otherwise keep the Buddy waving. |
| `Notification` | `needs_you` | Only for `permission_prompt`, `elicitation_dialog` and `elicitation_url_dialog` |
| `Stop` | `finished` | |
| `SessionEnd` | `ended` | |

Everything else is ignored.

The hook never writes to stdout, because Claude Code adds the stdout of some hooks to the conversation. It always exits 0, also for malformed input, an unknown host or an unwritable data directory, because exit code 2 blocks some actions. Diagnostics go to stderr.

If [sync](sync.md#syncing-by-itself) is set up, the hook also starts a sync in the background after it recorded an event. It does not wait for it and says nothing about it. The background process holds none of the hook's pipes and has no terminal. If the [strip](agent-integration.md#the-strip) is on, the hook starts another such process that may open one. Without both, the hook starts nothing. The same goes for the [Codex hook](#codex-hook).

Of the payload, Buddy uses `hook_event_name`, `session_id`, `notification_type` and the last part of `cwd`. [What is stored](agent-integration.md#what-is-stored) is the full list of what it keeps.

### What connect changes

[`buddy connect claude`](agent-integration.md#set-it-up) adds the entries [below](#by-hand), with a longer command: the full path of the `buddy` that you ran, and an end that keeps a missing binary from disturbing a session.

```sh
/Users/you/.cargo/bin/buddy hook claude 2>/dev/null || true
```

That end also hides Buddy's diagnostics. The path is the one the binary was started by. On macOS, a symbolic link in it stays. On Linux, the system resolves it, so after an update that moves the binary, run `buddy connect claude` again. A path with special characters is quoted.

On Windows, which is [not supported yet](architecture.md#windows), the entry needs Git Bash, and the program may be called `buddy.exe`.

**What counts as Buddy's own.** A hook of type `command`, on any event, whose command only runs a program with the file name `buddy` and exactly the arguments `hook claude`. It may end with `2>/dev/null || true`, written just like that. A path, quotes and variables such as `$HOME` in it are fine. Any other command around it, another redirection or a variable set in front makes it someone else's. Buddy leaves those alone and does not count them, so remove them first if they run Buddy. For the same reason, a binary under another name refuses to connect.

- If one of Buddy's own entries has another command than the one above, `connect` changes the command in place. Its matcher, timeout and other fields stay.
- `connect` adds an entry only to events that have none of Buddy's.
- `disconnect` removes all of Buddy's own. It also removes a group, an event or the `hooks` object that this leaves empty. What was empty before stays. A file that `connect` created stays as `{}`.

**What happens to the file**

- All other settings and hooks stay, in their order. The file is written anew with one item per line, so short lists on one line are spread out. The preview says so. The indentation and the last line break stay as they were. Windows line breaks become plain ones, and characters written as `\u` codes may be written as themselves. Numbers stay exactly as they are written, also `1.10`, `1e2` and those with more digits than a program can count with.
- A file that is not valid JSON, for example one with comments, or whose `hooks` are laid out in another way, is refused and not touched. So is one in which a key appears twice in the same object, at any depth, because only one of the two would stay.
- If the path is a symbolic link, the file it leads to changes and the link stays. The preview shows both. A link to a missing file is refused.
- The file is replaced as a whole and keeps its permissions. The previous content goes to `settings.json.buddy-backup` beside the real file. There is one backup, so the next change replaces it.
- If the file changes while the question is open, or its path then leads to another file, nothing is written.

#### By hand

You can also merge this into the settings file yourself. `buddy connect claude` recognizes these entries later.

```json
{
  "hooks": {
    "UserPromptSubmit": [
      { "hooks": [{ "type": "command", "command": "buddy hook claude", "timeout": 5 }] }
    ],
    "PostToolUse": [
      { "hooks": [{ "type": "command", "command": "buddy hook claude", "timeout": 5 }] }
    ],
    "PostToolUseFailure": [
      { "hooks": [{ "type": "command", "command": "buddy hook claude", "timeout": 5 }] }
    ],
    "Notification": [
      {
        "matcher": "permission_prompt|elicitation_dialog|elicitation_url_dialog",
        "hooks": [{ "type": "command", "command": "buddy hook claude", "timeout": 5 }]
      }
    ],
    "Stop": [
      { "hooks": [{ "type": "command", "command": "buddy hook claude", "timeout": 5 }] }
    ],
    "SessionEnd": [
      { "hooks": [{ "type": "command", "command": "buddy hook claude" }] }
    ]
  }
}
```

Use the full path to the binary if `buddy` is not on the `PATH` that Claude Code sees. Do not set `async`. Background hooks can finish out of order, and Buddy relies on the order of a session's events. `SessionEnd` keeps its default limit of 1.5 seconds. To remove Buddy, delete these entries or run `buddy disconnect claude`.

### Subagents

The hooks reference says that a subagent's tool calls fire the same `PostToolUse` hooks as the main conversation, with an added `agent_id`. Its examples show the parent's `session_id`, but it does not state this in words. Buddy ignores `agent_id`, so this activity counts as work of the parent session.

- `SubagentStop` is not mapped. A subagent that finishes leaves no bottle.
- While one subagent waits for permission, a tool call finished by another clears the waving too early. Parallel tool calls in the main conversation can do the same.
- A background subagent that calls a tool after `Stop` removes the finished bottle and marks the session as working. The reference says that its report starts a new turn in the parent session, which should then end with another `Stop`.

## Codex hook

Codex runs `buddy hook codex` in the same way, and the same rules hold: at most one event per payload, nothing on stdout, always exit 0. Its sessions appear among the bottles as `codex · project · device`. Codex has no way to draw in its own interface, so nothing is shown there. The [desktop pet](../desktop/README.md) counts them like those of Claude Code. The [strip](agent-integration.md#the-strip), which is deprecated, shows the pet beside them.

The events and fields follow the [Codex hooks page](https://learn.chatgpt.com/docs/hooks), read in December 2026, and the source of Codex 0.179.0. In the source of 0.180.0, nothing about hooks that Buddy relies on is different.

| Hook event | Recorded as | Notes |
| --- | --- | --- |
| `UserPromptSubmit` | `working` | |
| `PostToolUse` | `working` | Under the same rule as for Claude Code. Shell commands that fail fire it too. |
| `PermissionRequest` | `needs_you` | Fires right before Codex asks for approval |
| `PreToolUse` | `needs_you` | Only for the tool `request_user_input`, with which Codex asks a question and waits. The name comes from the source, the page does not list it. |
| `Stop` | `finished` | |
| `Interrupt` | `ended` | The user stopped the turn. The session neither works nor waits, and there is nothing to read. The next prompt sets it to work again. |
| `SessionEnd` | `ended` | |

Everything else is ignored, also `SubagentStop`. The `notify` setting of Codex is not used, because it only reports the end of a turn.

**Buddy never decides anything.** A hook on `PermissionRequest` or `PreToolUse` could approve or deny through its stdout, or deny with exit code 2. By the page, a hook that exits 0 without output succeeds and Codex continues, and a request that no hook decides goes to the normal approval prompt. The source of 0.179.0 treats empty output with exit 0 as no decision for all seven events.

Of the payload, Buddy uses `hook_event_name`, `session_id`, `tool_name` and the last part of `cwd`. It only compares `tool_name` and does not store it.

### Trust in Codex

[`buddy connect codex`](agent-integration.md#add-the-codex-hooks) follows [the same rules for the file](#what-connect-changes). Codex runs a hook only after the user has trusted it:

- By the source of 0.179.0, Codex stores a hash of each trusted hook under the path of its file, its event and its place in the list. The hash covers the command, so an entry that `connect` changes, for example to another path, has to be trusted again. The preview says so before the question.
- `connect` adds its entries at the end of an event's list, so hooks of others keep their place and their trust.
- `disconnect` closes the gap that its entries leave. If a hook of someone else comes after one of them, it moves up, and Codex may skip it until you trust it again. The preview names the events.
- Trust for removed entries stays in `config.toml`. If the same entries come back to the same place, Codex still trusts them.

#### Codex hooks by hand

You can also merge this into the file yourself. `buddy connect codex` recognizes these entries later.

```json
{
  "hooks": {
    "UserPromptSubmit": [
      { "hooks": [{ "type": "command", "command": "buddy hook codex", "timeout": 5 }] }
    ],
    "PostToolUse": [
      { "hooks": [{ "type": "command", "command": "buddy hook codex", "timeout": 5 }] }
    ],
    "PermissionRequest": [
      { "hooks": [{ "type": "command", "command": "buddy hook codex", "timeout": 5 }] }
    ],
    "PreToolUse": [
      {
        "matcher": "^request_user_input$",
        "hooks": [{ "type": "command", "command": "buddy hook codex", "timeout": 5 }]
      }
    ],
    "Stop": [
      { "hooks": [{ "type": "command", "command": "buddy hook codex", "timeout": 5 }] }
    ],
    "Interrupt": [
      { "hooks": [{ "type": "command", "command": "buddy hook codex", "timeout": 3 }] }
    ],
    "SessionEnd": [
      { "hooks": [{ "type": "command", "command": "buddy hook codex", "timeout": 3 }] }
    ]
  }
}
```

Then [trust them](agent-integration.md#add-the-codex-hooks) when Codex asks, or in `/hooks`. Codex skips them until then, and again after every change to an entry. `Interrupt` and `SessionEnd` allow three seconds at most. As with Claude Code, do not set `async`, and use the full path if Codex does not find `buddy`. To remove Buddy, delete these entries or run `buddy disconnect codex`.

### How the pane of a Codex session is found

[The guide](agent-integration.md#the-pane-of-a-codex-session) says what to expect. This is how it works.

By default, interactive Codex sessions share a background server, which also runs their hooks. The server keeps the environment of the terminal that started it, so all [variables of the terminal](#the-jump), also `TERM_PROGRAM`, may belong to the pane of another session. Codex users have reported this in [48500](https://github.com/openai/codex/issues/48500) and [67297](https://github.com/openai/codex/issues/67297). A jump to the wrong session is worse than none.

So the hook asks `ps` whether the process that started it has a terminal. If it has, Codex runs in a process of its own and the hook's variables count as they do for Claude Code. That is so for `codex exec` in a terminal and for `codex --no-daemon`, or for every session with `daemon_auto_start = false` under `[features]` in `config.toml`.

The server has no terminal, and nothing in the payload leads to one. **Then the pane is that of the one Codex process in the session's folder.** Buddy looks at your own processes that are called `codex`, have a terminal and are not the server. If exactly one of them has the `cwd` of the payload as its working directory, its pane is recorded and marked as `inferred`. The strip and the jump use it like any other. `buddy open` then says `"inferred": true`.

With none or several in the folder, or with anything in doubt, for example a Codex process whose folder cannot be resolved, no pane is recorded, and opening the bottle only shows the text.

- On macOS it runs `ps` and `lsof`, on Linux `ps`, and it reads `/proc`. On other systems no pane is found.
- Of the environment of the one process that was found, only the variables in [this table](#the-jump), `TERM_PROGRAM` and, for the strip, `CMUX_WORKSPACE_ID` are taken. Everything else is dropped at once. It is never stored, logged or shown.
- `ps` on macOS writes the arguments and the environment into one line, joined by spaces. Buddy takes off the arguments, which it asks for separately. A variable counts only if its name starts exactly one word, and its value ends before the next word that looks like `NAME=`. If a name occurs twice, if another word with a `=` follows the value, or if the value holds a backslash, which `ps` uses for characters it cannot show, there is no pane.
- **A text in another variable can pass for a pane on macOS.** `ps` does not show where a value ends. With `NOTE=use TMUX_PANE=%3 TMUX=/tmp/default,7,0`, Buddy takes the last two for variables. This needs three things at once: the Codex process has none of the real variables for that terminal, its `TERM_PROGRAM` is not set or names that terminal, and the value of some other variable contains such a text after a space. The jump and the strip then go to the pane that the text names.
- For the same reason, a socket path that contains a space and then something like `b=` is cut short on macOS. The jump then fails.
- The server is the process whose first argument is `app-server`, alone or followed by an option. If other words follow, it may be a prompt that begins with that word, since `ps` on macOS does not show where an argument ends. Then, and if the word stands anywhere else, that process is in doubt and no pane is recorded.
- With more than eight Codex processes in terminals, none is looked at.
- **The event is written first and never waits for this**, also if Codex has a terminal of its own. So if the session ends while the hook still looks, the end is the later event and the session stays ended. Right after the event, the hook removes an older pane of the session. It may have to [wait for other hooks](architecture.md#data-directory) before it can, for a second at most. A bottle opened before that still leads to the older pane. If the hook gives up, that pane stays until the session's next event. After that, finding the pane usually takes about 0.15 seconds, and a bottle opened meanwhile shows only the text. The search is left out when the session ends.
- **After one second, the hook goes on without a pane**, whatever the search is waiting for, for example a folder on a network drive that does not answer. The search runs on a thread that only reads, and ends with the hook.
- **A later hook of the same session wins.** Each hook puts an ID on record before it asks `ps` anything, also if Codex has a terminal of its own. The pane it finds counts only if that ID is still there and the log holds no later event of the session. So a slow hook cannot bring back the pane of a session that has ended or moved meanwhile, and opens no strip for it. A search that found nothing, or that a later event overtook, removes its own ID and nothing else. So does one that cannot read the log any more, which it says on stderr.

## Copilot CLI hook

GitHub Copilot CLI runs `buddy hook copilot` in the same way, and the same rules hold: at most one event per payload, nothing on stdout, always exit 0. Its sessions appear among the bottles as `copilot · project · device`.

The events and fields were recorded from [the real program](../tests/payloads/README.md), version 1.0.129, and compared with `copilot help hooks` and the [hooks reference](https://docs.github.com/en/copilot/reference/hooks-reference) in December 2026. Copilot has two names for most events. Buddy uses those of Claude Code, such as `Stop` and not `agentStop`, because only then does the payload say which event it is.

| Hook event | Recorded as | Notes |
| --- | --- | --- |
| `UserPromptSubmit` | `working` | |
| `PostToolUse`, `PostToolUseFailure` | `working` | Under the same rule as for Claude Code |
| `Notification` | `needs_you` | Only for `permission_prompt` and `elicitation_dialog`. It comes at the moment Copilot asks, and not when it approves by itself. |
| `PreToolUse` | `needs_you` | Only for the tool `exit_plan_mode`, with which Copilot shows a plan and waits. There is no notification for that. |
| `Stop` | `finished` | |
| `SessionEnd` | `ended` | Also when the terminal is closed, and for the old session after `/clear`. After `/new`, the old one ends only with the program. |

Everything else is ignored. `PermissionRequest` is not used: it also fires for what Copilot then approves by itself, and not for access to a path outside the folder. Other notifications say that a subagent or a command in the background is done. `ErrorOccurred` is not used either: it also fires for errors after which Copilot tries again.

**Buddy never decides anything.** A hook on `PreToolUse` that fails denies the call. The entry always exits 0 and prints nothing, also if Buddy is missing, and Copilot goes on.

**A subagent has a session ID of its own,** and its hooks fire like those of a session, also `Stop`. They name the parent in `parent_agent_id`. So Buddy counts only the tool calls of a subagent, as work of its parent, and only if that parent is a session on record that has not ended. A subagent that another subagent started names that one, which is no session, and its tool calls are left out. When a subagent asks for approval, the notification has the ID of the session, so the Buddy waves for the right one.

**Several requests at once** come as one notification each, all at the same time. None says which tool call it is about, so Buddy cannot count them down: the first tool call that ends counts as going on, also one that needed no approval.

Of the payload, Buddy uses `hook_event_name`, `session_id` or `sessionId`, `parent_agent_id`, `notification_type`, `tool_name` and the last part of `cwd`. It only compares `tool_name` and does not store it.

### The file of Copilot

[`buddy connect copilot`](agent-integration.md#connect-copilot-cli) writes to `hooks/buddy.json` in Copilot's folder. Copilot reads every `.json` file there, so this one is Buddy's own, and [the same rules](#what-connect-changes) hold for it. With `--file`, you can name another one, for example `.github/hooks/buddy.json` or `~/.copilot/settings.json`.

- An entry is a hook with its matcher, and not a group of hooks as in Claude Code. The command is in `bash`. Buddy also recognizes its own command in the other fields that Copilot knows, such as `command`, and in a group.
- After `buddy disconnect copilot`, `{"version": 1, "hooks": {}}` stays, because Copilot reports a file of hooks without `hooks` as broken. You can delete it.
- A new file whose name begins with `settings.` gets no version. Copilot warns of one in its settings.
- A hook can have a command for each system, such as `bash` and `powershell`. It counts as Buddy's own only if every one of them is.
- Copilot also runs the hooks in `.claude/settings.json` of a project, where [`--file`](agent-integration.md#set-it-up) can put those for Claude Code. Otherwise each session would be there twice, so `buddy hook claude` records nothing if Copilot runs it. It sees that by the variable `COPILOT_HOOK_DEPTH` together with the field `timestamp`, which only Copilot sends. A session of Claude Code that a hook of Copilot started has the variable too, and counts.

#### Copilot hooks by hand

You can also put this into a file of that folder yourself. `buddy connect copilot` recognizes these entries later, if the file is `buddy.json`.

```json
{
  "version": 1,
  "hooks": {
    "UserPromptSubmit": [{ "type": "command", "bash": "buddy hook copilot", "timeoutSec": 5 }],
    "PostToolUse": [{ "type": "command", "bash": "buddy hook copilot", "timeoutSec": 5 }],
    "PostToolUseFailure": [{ "type": "command", "bash": "buddy hook copilot", "timeoutSec": 5 }],
    "Notification": [{ "matcher": "permission_prompt|elicitation_dialog", "type": "command", "bash": "buddy hook copilot", "timeoutSec": 5 }],
    "PreToolUse": [{ "matcher": "exit_plan_mode", "type": "command", "bash": "buddy hook copilot", "timeoutSec": 5 }],
    "Stop": [{ "type": "command", "bash": "buddy hook copilot", "timeoutSec": 5 }],
    "SessionEnd": [{ "type": "command", "bash": "buddy hook copilot", "timeoutSec": 5 }]
  }
}
```

As with Claude Code, use the full path if Copilot does not find `buddy`. To remove Buddy, delete the file or run `buddy disconnect copilot`.

## The jump

[The guide](agent-integration.md#jump-to-the-pane) says what each terminal needs.

With each event it records, the hook also notes the terminal pane it runs in. It reads these environment variables and no others for this:

| Terminal | `TERM_PROGRAM` | Variables | Recorded |
| --- | --- | --- | --- |
| tmux | `tmux` | `TMUX_PANE`, `TMUX` | Pane ID and socket path |
| Rex | `rex` | `REX_BLOCK`, `REX_SERVER` | Block ID and server address |
| cmux | `ghostty` | `CMUX_SURFACE_ID`, `CMUX_SOCKET_PATH` | Surface ID and socket path, if there is one |
| Ghostty on Linux | `ghostty` | `GHOSTTY_SURFACE_ID`, without `CMUX_SURFACE_ID` | Surface ID, and the process ID of the shell |

**Only the innermost terminal counts.** A program started from a terminal inherits its variables, also if it is a terminal or an editor itself. cmux started from a Rex pane hands `REX_BLOCK` to all its tabs. But each terminal sets `TERM_PROGRAM` anew. So the variables of a terminal count only if `TERM_PROGRAM` has exactly the value in its row. With any other value, such as `vscode`, `zed`, `Apple_Terminal` or `iTerm.app`, none of these panes is recorded, whatever else is set, and on macOS only the app or its tab, as below. cmux says `ghostty` because it draws with Ghostty. A window of Ghostty itself has no `CMUX_SURFACE_ID`.

For Ghostty, the variables alone are not enough, because a terminal that sets no `TERM_PROGRAM` hands on those of the Ghostty it was started from. So Buddy goes up from the hook in `/proc` to the first process that leads a session with a terminal. That is the shell. It counts only if its parent is called `ghostty` and it was started with the same `GHOSTTY_SURFACE_ID`. Of its environment, nothing else is looked at. The variable is there since Ghostty 1.4, `0x` and 16 digits.

- tmux inside Rex or cmux says `tmux`, so the tmux pane is recorded. Without a valid `TMUX_PANE`, no pane is.
- If `TERM_PROGRAM` is not set, the first terminal in the table whose first variable is set counts. Set to an empty value or to something that is not text, it names no terminal in the table, and no pane is recorded. tmux usually runs inside another terminal, and a Rex server started from a cmux terminal keeps the variables of cmux.
- If the values of the terminal that counts do not have the expected shape, no other one is tried, because it would be the wrong pane.

**On macOS,** a session without a pane gets the app it runs in. The hook asks for the parents of all processes, their terminals and when they were started, always in the same language and time zone, and goes up from itself. It asks about each process on the way until one is an app of the type `Foreground`, which is one with a place in the Dock:

```sh
LC_ALL=C TZ=UTC0 ps -o pid= -o ppid= -o tty= -o lstart= -A
/usr/bin/lsappinfo info -only bundleid,name,applicationtype #PROCESS
```

Up to macOS 26, the answer has a line such as `"CFBundleIdentifier"="com.apple.Terminal"` for each value. macOS 27 takes the same options, but answers in the layout for people, with `bundleID="com.apple.Terminal"` and `type="Foreground"` among other things. Buddy reads both.

It records the bundle ID and the name of that app as `app`. All of it has one second. On virtual Macs, such a hook took 0.1 to 0.4 seconds instead of 0.005. The hook of a session that ends does not look. An app without a bundle ID is not recorded, and neither is one further up, because that is only where it was started from. The same goes for one of the type `UIElement`, which can be a terminal that its user has hidden from the Dock, unless its ID begins with that of the app further up, as for `com.microsoft.VSCode.helper`. The variable `__CFBundleIdentifier` would be quicker, but it can name the wrong app: in an iTerm2 that was started from a shell in Terminal, it is that of Terminal. An ID may have letters, digits, `-`, `_` and `.` and starts with a letter or a digit.

If that app is `com.apple.Terminal` or `com.googlecode.iterm2`, the hook records the tab instead:

| App | Recorded |
| --- | --- |
| Terminal | `apple_terminal`: the device of the highest process below the app that has a terminal, such as `/dev/ttys001`, its process ID, when it was started, and the process ID of the app |
| iTerm2 | `iterm2`: the value of `ITERM_SESSION_ID`, such as `w0t1p0:` and a UUID, and the same about that process and the app. Only if `TERM_PROGRAM` is `iTerm.app` and `TERM_PROGRAM_VERSION` at least 3.5. |

That process is usually `login`, which lasts as long as the tab. If one of these does not have the expected shape, the app is recorded as for any other.

If there is no app either, and on other systems without a pane, also because a value does not have the expected shape, nothing is recorded and an older entry of the session is removed. A pane that cannot be recorded never costs the event. The event is written first, and the pane right after it. Several hooks at once [wait for each other](architecture.md#data-directory), for a second at most. A bottle opened in that moment leads to the pane the session had before, if any. Codex sessions have [a condition of their own](#how-the-pane-of-a-codex-session-is-found).

The record is `panes.json` in the [data directory](architecture.md#data-directory), outside `events/`, and **never syncs**. It keeps the 200 sessions with the latest events. A pane that was [found by the folder of a Codex session](agent-integration.md#the-pane-of-a-codex-session) has the field `inferred`. When Enter goes to such a pane, `buddy watch` puts ` · guessed pane` after the text of the bottle, and leaves that out before it shortens anything else. While a hook looks for the pane of a Codex session, the session's entry holds only an ID named `search`. It stays only if the hook was stopped, and never takes the place of a pane.

Opening a bottle looks up its host and session ID there, but only if the bottle's device is this one. Files in `events/` may come from other devices, so nothing in them becomes a command, an argument or a path. They can only select a pane this device recorded itself. Its shape is checked again before use, and the commands run without a shell:

```sh
tmux -S SOCKET switch-client -t PANE

rex -S SERVER --autostart=false focus -s BLOCK BLOCK
rex -S SERVER --autostart=false session inspect BLOCK --json
rex -S SERVER --autostart=false do session.select session_id=SESSION

cmux --socket SOCKET focus-panel --panel SURFACE

LC_ALL=C TZ=UTC0 ps -o pid= -o ppid= -o tty= -o lstart= -A
/usr/bin/osascript -e SCRIPT DEVICE
/usr/bin/open -b com.googlecode.iterm2 iterm2:reveal?sessionid=PLACE
```

The last three are for Terminal and iTerm2. The first of them tells whether the process of the tab still is the one that was recorded, and whether the app that was recorded is still above it. Otherwise the jump fails, and the others do not run: they would start an app that has quit, and an iTerm2 that was started again may have given the session another ID. `SCRIPT` is [always the same](../src/tab.rs). It looks for the tab with this device, brings its window back if it is minimized, selects the tab, puts the window in front of the others and activates Terminal. It fails if there is no such tab or if macOS does not allow it. iTerm2 brings itself to the front, and does not say whether it has the session. So `done` means there that the process of the session still runs and that iTerm2 took the link. iTerm2 lets a session run on for some seconds after its tab was closed, so that this can be undone. A jump in that time is `done` and shows another tab.

`rex focus` moves the focus within the session that holds the block. The other two bring that session to the front of the app. `SESSION` is the ID that the second command returns.

A surface is a tab in a pane of cmux, which `focus-panel` calls a panel. This one command also selects its workspace and brings the app to the front. By the source of cmux, that includes the right window. `SURFACE` is a UUID. By the documentation of cmux, it stays the same when the surface moves to another pane, workspace or window. It changes when cmux is quit and opened again. Short names like `surface:4` are never recorded. Without a recorded socket, `--socket` is left out and cmux looks for its default one.

Their output is discarded and they are stopped after five seconds. If the program is missing or fails, only the text appears. In `buddy watch` they run in the background. Pressing Enter for another session, or when it shows that nothing is waiting, stops a jump that is still running, and so does leaving the view, also by a signal or by closing its pane. Enter that only dismisses the text of the last bottle leaves its jump alone, because the user asked for it. If the bottle cannot be opened, the error appears and no jump follows.

The commands follow the help text of Rex 1.0.1 and cmux 0.65.2 and the tmux manual. For cmux, its public documentation and source at that version were read too.

- For Rex, Buddy runs `rex` from the `PATH`, else the one below your home directory that Rex keeps there: on macOS `~/Library/Application Support/com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex`, elsewhere `~/.local/bin/rex`, where [its install script](https://www.superlogical.com/rex/docs/linux/installation) puts it with `--user`. On macOS, Rex puts its command on the `PATH` of its own terminals only. Buddy does not use `REX_BIN_DIR`, and no recorded pane decides which program runs. A file on the `PATH` counts only if you may start it, and the one below the home directory only if that directory is an absolute path.
- For cmux, Buddy runs `cmux` from the `PATH`, else `/Applications/cmux.app/Contents/Resources/bin/cmux`. cmux puts its command on the `PATH` of its own terminals only.
- For tmux, Buddy runs `tmux` from the `PATH`, else the first one of `/opt/homebrew/bin/tmux`, `/usr/local/bin/tmux`, `/opt/local/bin/tmux`, `/usr/bin/tmux` and `/home/linuxbrew/.linuxbrew/bin/tmux` that you may start: where Homebrew on Apple silicon and on Intel, MacPorts, the system and Homebrew on Linux put it. An app started from the Finder or the Dock has none of the first three on its `PATH`.
- If cmux is not running or the surface is gone, its command fails and only the text appears. Buddy never starts cmux.
- `REX_SERVER` can name a server on another machine. For the strip, Buddy would have to be at the same path there.

**For Ghostty,** Buddy first checks again that the shell runs and belongs to a Ghostty. Then it does this, for five seconds at most in total:

1. It asks each Hyprland that has a folder in `$XDG_RUNTIME_DIR/hypr` for `j/clients`, on its socket `.socket.sock`. The one with windows of that Ghostty process counts.
2. It finds where that Ghostty is on the session bus. `NAME` is the class of its windows, which is Ghostty's application ID, if that name belongs to the process. Otherwise it is the first connection of the process that knows the action. `PATH` follows from the class.
3. It listens to `.socket2.sock` of Hyprland, and asks Ghostty to show the surface, through the action behind a click on its notifications.
4. It waits for `urgent>>ADDRESS` with the address of a window of that process: two seconds at most, or 0.7 if Ghostty has the focus, and less once one was named. If none comes, it makes sure with `Describe` that Ghostty is not stuck.
5. If a window was named, it goes back to step 3. One that is named twice in a row and does not have the focus is given it, in Lua or in the older language of Hyprland.
6. If no window was named and one of Ghostty has the focus, that is the right one, since only a window with the focus does not ask for attention. Its workspace is shown if it is not. Otherwise the jump failed, also after seven rounds.

```sh
busctl --user --timeout=2 call org.freedesktop.DBus /org/freedesktop/DBus org.freedesktop.DBus GetConnectionUnixProcessID s NAME
busctl --user --timeout=2 --no-pager --no-legend --unique list
busctl --user --timeout=2 call NAME PATH org.gtk.Actions Describe s present-surface
busctl --user --timeout=2 call NAME PATH org.gtk.Actions Activate 'sava{sv}' present-surface 1 t SURFACE 0
```

The list is read only if the name belongs to another process. `busctl` is the one on the `PATH`, else `/usr/bin/busctl`.

**On Windows,** no variable names the tab. `WT_SESSION` of Windows Terminal is an ID that no command and no interface of it takes. But each program with a console can be asked for the window of that console, and in Windows Terminal that is a hidden one, which belongs to the window with the tab.

If no variable names a pane, the hook goes up through its parents, and joins the console of each for a moment. The first one whose console has a window decides. An agent usually runs its hooks without one, so that is the agent itself. If a window of the class `CASCADIA_HOSTING_WINDOW_CLASS` owns it, or if it is a visible `ConsoleWindowClass`, Buddy records the highest parent in the same console, usually the shell: its process ID, and when it was started. Otherwise there is no pane. Nor is there one if a parent on the way there has no console and is no program for one, by the head of its file. That is an editor or another app, which may have been started from a tab, and what runs inside it does not show there. A parent that is younger than its child is none, since Windows gives the ID of an ended process to a new one.

For the jump, Buddy runs itself without a console, for five seconds at most:

```sh
buddy find-console PROCESS STARTED --tab
```

1. It joins the console of that process, if the process still is the one that was recorded, and asks for the window again. A tab may have moved to another one.
2. It asks UI Automation, the interface for screen readers, for the tabs of that window.
3. It adds 32 characters to the title of the console, each U+200B or U+200C, and waits 0.7 seconds at most until the name of a tab has them. Then it puts the title back, unless the agent has set another one meanwhile. In that case it tries again, for three seconds at most. A window that shows no tabs, as in full screen, has the title of its tab. A tab with splits has the title of the one with the focus.
4. It selects that tab, and prints the window and whether that now shows the session.

Then `buddy open` or `buddy watch` restores the window if it is minimized, shows it if it is hidden, and asks Windows to bring it to the front, which may take 1.4 seconds more. The jump is done only if the tab is certain and the window is in front.

## Open from a program

`buddy open` does once what Enter does in `buddy watch`. It waits for the jump, writes one JSON object to stdout and ends. The [mod](agent-integration.md#open-a-bottle) uses it.

| Option | Meaning |
| --- | --- |
| `--from=ID` | The Claude Code session it is called from. Its own finished bottle is left out, as in [the stream](#the-stream), and one that waits opens without a jump. With every bottle opened, the sessions that wait after it come first. |
| `--after=ID` | The `id` of the last answer. With every bottle opened, the next session that waits follows. While there are bottles, it changes nothing. |
| `--id=ID` | The session or bottle with this `id` of [`sessions`](#the-stream) instead of the most urgent. If its session has gone on, also if it waits for something else now, or the finished bottle was opened meanwhile, the answer is `nothing`, and no other one is opened in its place. Not together with `--after`. |
| `--raise` | After the jump, also bring the terminal's app to the front. For a program outside the terminal, such as a desktop pet, behind whose window the terminal would stay. See [below](#bring-the-terminal-to-the-front). |
| `--finished` | Every finished bottle at once instead of one. Nothing jumps, and the bottles of sessions that wait stay. Only together with `--from`. The [answer](#open-all-finished-bottles) is another one. |

The first three take a UUID and nothing else. They are only compared with what the logs hold.

| Field | Meaning |
| --- | --- |
| `v` | Version of the answer, currently 1 |
| `type` | `opened` for a bottle, `waiting` for a session that still waits after its bottle was opened, or `nothing` |
| `lines` | The text from complete to shortest. Not with `nothing`. |
| `jump` | `done`, `failed`, `here` for the calling session, `elsewhere` for another device's, or `unknown` without a known pane, also if `app` is known. Not with `nothing`. |
| `terminal` | `rex`, `tmux`, `cmux`, `ghostty`, `apple_terminal`, `iterm2`, or `console` for Windows Terminal and a console window, only after a jump that is `done` or `failed` |
| `inferred` | `true` if the jump went to the pane of the one Codex process in the session's folder, which [can be the wrong one](agent-integration.md#the-pane-of-a-codex-session). Otherwise left out. |
| `id` | The event shown, for `--after`. Left out if it is not a UUID, because events may come from other devices. |
| `working` | Sessions that work, only with `nothing` |
| `xp` | What this opening earned, by the [rules](progression.md#what-earns-xp). Left out if that is nothing, as for the bottle of a request that nobody has answered yet: it earns with the answer. |
| `raised` | Only with `--raise` after a jump that is `done` or `failed`: `true` if the terminal's app came to the front. For Ghostty, the same as `jump` being `done`. For Terminal and iTerm2, always `true` after `done`. Also with `app`. |
| `app` | The name of the app the session runs in, only on macOS and if Buddy knows no pane there. `jump` is then `unknown`, whether or not the app came to the front. |

- `failed` means that one of the terminal's commands did not succeed. In Rex, the pane may still have the focus within its session.
- If [part of the event logs cannot be read](domain-model.md#what-cannot-be-read), a line on stderr says so. The answer and the exit code are those for the rest.
- If the bottle cannot be opened, nothing is written to stdout, stderr says why and the exit code is 1. A wrong option gives 2.
- SIGINT, SIGTERM and SIGHUP stop a jump that is still running.
- Two calls at the same moment may both open the same bottle. Both then show it and go to the same pane, and the second `opened` event changes nothing.

### Open all finished bottles

`buddy open --finished` writes one `opened` event for each bottle, all in one write, and asks for one sync. Each earns what it would earn if it were opened alone. The answer has these fields:

| Field | Meaning |
| --- | --- |
| `v` | Version of the answer, currently 1 |
| `type` | `opened_finished`, also if there was no such bottle |
| `opened` | How many bottles it opened |
| `waiting` | Sessions that still wait for the user |
| `xp` | What all of them earned together. Left out if that is nothing. |

A `buddy` that does not know the option ends with exit code 2 and opens nothing.

### Bring the terminal to the front

With `--raise`, Buddy runs these after the terminal's own commands, also after a jump that failed. Rex may then still have moved the focus within its session, and cmux may have refused a program from outside its terminals. Ghostty, Terminal and iTerm2 are different, as said below.

```sh
/usr/bin/lsappinfo find bundleid=APP
/usr/bin/open -b APP
```

`APP` is the recorded bundle ID if Buddy knows only the app. It is `com.superlogical.rex` for Rex, `com.apple.Terminal` for Terminal and `com.googlecode.iterm2` for iTerm2. For cmux, the name of the recorded socket decides, because cmux NIGHTLY is a separate app with its own socket: `cmux.sock`, `cmux-501.sock` with the ID of a user, or no recorded socket is `com.cmuxterm.app`, and `cmux-nightly.sock` is `com.cmuxterm.app.nightly`. Any other socket, such as that of a debug build, raises nothing rather than the wrong app. tmux runs inside another terminal that Buddy does not know, so nothing is raised for it. On Linux, nothing is raised this way. The jump to Ghostty brings its window to the front by itself. So does one to Terminal or iTerm2, and these commands run only if it failed. After one that worked, iTerm2 would take the second one for a click on its icon in the Dock, and hide a hotkey window that it has just shown.

On Windows, the jump brings the window to the front too, also if it fails because Buddy cannot tell the tab. `--raise` asks for that once more, and `raised` says whether the window is there.

- The first command tells whether the app runs, and only then does the second bring it to the front. If the app quits in between, `open` starts it again. Neither is AppleScript, so macOS asks for no permission. Only [the jump to a tab of Terminal](#the-jump) needs one.
- `open` also asks the app to reopen, which can bring back windows that were minimized or hidden.
- Together they have five seconds, so `buddy open --raise` can take ten seconds with the jump. On Windows, it can take three more. The same signals stop them. `raised` is `false` if the app does not run, is not known or a command fails.
- `raised` says nothing about the pane. Only `jump` does: after `failed`, cmux may show what it showed before.

## The commands of the strip

[The guide](agent-integration.md#the-strip) says when a strip opens and closes. [Decision 009](decisions/009-strip-beside-sessions.md) explains the design.

The hook only starts a process in the background and does not wait for it. That process runs the commands of the terminal, without a shell and for five seconds at most in total.

In Rex, the strip repeats the first two to look at its window.

```sh
rex -S SERVER --autostart=false block inspect -s BLOCK BLOCK --json
rex -S SERVER --autostart=false block ls -s BLOCK -w WINDOW --json
rex -S SERVER --autostart=false block call -s BLOCK -b BLOCK size
rex -S SERVER --autostart=false split -s BLOCK -b BLOCK --split=below --focus=false --shell=none --ratio=PERCENT "--label=buddy strip" --env BUDDY_HOME=DIR --env PATH --env SSH_AUTH_SOCK --json -- /path/to/buddy watch --strip
```

In cmux, the strip repeats the first one. `WORKSPACE` is `CMUX_WORKSPACE_ID`, which the process and the strip read from their own environment. The hook gives the process the variables of the recorded pane and removes those of other terminals. It has to be a UUID, like every ID below.

```sh
cmux --socket SOCKET --json --id-format uuids list-panes --workspace WORKSPACE
cmux --socket SOCKET --json --id-format uuids new-split down --workspace WORKSPACE --surface SURFACE --command LINE --focus false
```

cmux types `LINE` into the login shell of the new pane:

```sh
exec /usr/bin/env BUDDY_HOME=DIR /path/to/buddy watch --strip
```

`exec` replaces the shell, so the pane closes when the strip ends, and Buddy needs no command to close it. zsh, bash and fish read the line alike. A path with other characters than letters, digits and a few signs is put in single quotes, as `buddy connect` does. No strip opens if a path holds a backslash or a control character, because fish reads the first differently and the second would be a key, or if the line is longer than 1000 bytes.

In Rex, a strip is recognized by its label or by its block ID in `strips.json`, so you may rename it. In cmux, only the surface ID in `strips.json` tells. What the terminal answers is checked. A list of blocks or panes counts only if every ID in it has the expected shape and the one that was asked about is among them. In cmux, it also has to name the workspace. Otherwise nothing changes until the next event or look. Only an ID with the expected shape becomes an argument.

### The height in cmux

cmux always splits a pane in half. So the strip sets its height itself, after it has looked at its workspace:

```sh
cmux --socket SOCKET resize-pane --pane PANE_ABOVE --workspace WORKSPACE -D --amount POINTS
```

- The list of panes tells the height of the strip in points, and its own terminal tells the rows. That gives the height of a row. The strip keeps nine of them, because the padding takes part of the height, or 40 percent of both panes if that is less. The pane above gets the rest.
- If there is less than one row to give, nothing happens. After it worked once, the strip never does it again, so a height you choose stays.
- While the workspace is not on screen, all heights are 0. The strip then waits until it is.
- If no pane of the same width lies right above, or the command fails, the strip tries again with its next look, three times in all. Then it keeps its height.

### Access to cmux

[By default](agent-integration.md#cmux-from-outside), cmux only accepts commands from processes started in its own terminals. The strip is one. The process that the hook starts was started by one, but has left its terminal. cmux 0.65.2 accepts it, because it inherits `CMUX_SOCKET_CAPABILITY` from the terminal. So the strip needs no setting in cmux. Should cmux refuse it, no strip opens, nothing is said, and the next event tries again.

For a Codex session in the shared server, the workspace is the `CMUX_WORKSPACE_ID` of the Codex process that was found. Without one, the pane is recorded for the jump and no strip opens. Buddy does not take `CMUX_SOCKET_CAPABILITY` from that process, because it is a key. So in the default mode, cmux probably refuses the strip, unless the server was itself started in a terminal of cmux.

## The mod

### The stream

The mod runs `buddy frames`, with `--species SPECIES` if one is set in `/config`, `--pet=ID` for a pet of your own and `--from=ID` for the ID of its session, and reads its stdout. Each line is one JSON object with `v`, currently 1, and a `type`. A frame, `show`, `desktop`, `level`, `sessions` or state is sent only if it differs from the last one. The first line is a frame, a picture if a pet of your own is drawn, or a notice if the one that `--pet` names cannot be.

| Type | Field | Meaning |
| --- | --- | --- |
| `frame` | `width`, `height` | Size in pixels, currently 20 by 16 |
| | `pixels` | Base64 of four bytes per pixel, red, green, blue and alpha, row by row from the top. Alpha is 255, or 0 where nothing is drawn. |
| `picture` | `id` | Number of a picture to keep. Each is sent once, right before it is first shown. After a [change of the look](#a-look-that-changes), a picture takes the place of an earlier one with its number. Only for a [pet of your own](agent-integration.md#your-own-pet). |
| | `width`, `height` | At most 192 by 208. All pictures of a pet have the same size. After a [change of the look](#a-look-that-changes), those of another pet can have another one. |
| | `pixels` | As in a frame, with any alpha |
| `show` | `picture` | Shows the picture with this ID. Stands in for a frame. |
| `still` | `width`, `height`, `pixels` | The pet at rest, whatever it does now, for an icon. It is like a frame, or like a picture for a pet of your own. Sent again when [another pet is drawn](#a-look-that-changes), or your own is chosen again. Only a desktop pet needs it. |
| `notice` | `text` | One line for the user, such as why a pet cannot be shown. Frames of the species follow. It holds until the next one, and an empty text takes it back. |
| `buddy` | `name` | What the [hatched Buddy](domain-model.md#the-buddy) is called now, or `null` if it is gone from the logs. Sent again when it is renamed. Not sent before one has hatched. |
| `state` | `waiting` | Sessions that wait for the user, also after their bottles were opened. The pet waves while there is one. |
| | `finished` | Sessions with an unopened finished bottle, also those that `bottles` has no room for. With `--from`, without that session. |
| | `working` | Sessions that work |
| | `bottles` | Unopened bottles, at most 200, in the [order](domain-model.md#state) in which they open: the longest wait first, then the latest finished. With `--from`, without the finished bottle of that Claude Code session on this device, which then does not change the pose either. |
| | `incomplete` | `true` if [part of the event logs cannot be read](domain-model.md#what-cannot-be-read), so that all the rest may be too little. Otherwise left out. |
| | `napping` | `true` while the Buddy [naps](domain-model.md#napping), which its pictures show too. Otherwise left out. |
| `desktop` | `on` | Whether the [desktop pet](#the-switch-of-the-desktop-pet) may show on this device, or `null` at the start if nobody can know. Only a desktop pet needs it. |
| `sessions` | `sessions` | Every session to go to, for a list to choose from, at most 20: those that wait, also after their bottles were opened, with the longest wait first, and then those with an unopened finished bottle, the latest first. With `--from`, without the finished bottle of that session. Only a desktop pet needs it. |
| | `rest` | How many there are besides |
| `level` | `level`, `xp` | The [level](progression.md) and the total XP |
| | `level_xp`, `next_level_xp` | The totals at which this level started and the next one starts |
| | `rose` | `true` if this message brings a higher level than every one before it in this stream, also if it skips some. The first message is never a rise. A message about more XP in the same level says `false`, which does not end the moment. The reader decides how long that lasts. |

The first `level`, `desktop`, `still` and `sessions`, and before them `buddy` if there is one, come before the first `state`. The number fields of `level` have the names that `buddy level --json` uses.

Each bottle has `urgent`, `at` in milliseconds since the Unix epoch, and `lines`, its text from complete to shortest. Each session of `sessions` has a `line`, the complete text, and an `id` for [`buddy open --id`](#open-from-a-program). It is left out if it is not a UUID, and then the session can only be shown.

**Compatibility** A reader skips types it does not know and refuses another `v`. A program that does not know an option ends at once. The mod then starts it again without `--from`. If that fails too, a line of text asks whether Buddy is up to date.

Without `--species`, a [look](agent-integration.md#one-look-for-every-view) and a [pet of your own](agent-integration.md#your-own-pet), the frames show the species of the hatched Buddy. A hatch that arrives while the stream runs, as with a [sync](sync.md#syncing-by-itself), changes the name and the frames at the next look at the logs, within about 0.4 seconds. A rename changes the name in the same way, and with it the band and the title of an open pane. A [change of species](domain-model.md#another-species) changes the frames. The mod checks the name again: it removes control characters and those that turn the direction of text, and keeps at most 32 characters.

#### A look that changes

A look that cannot be drawn at the start is told like a pet that `--pet` names: the first line is a `notice`.

`buddy look` also changes a stream that runs, unless `--species` or a `--pet` that can be read decides. So **a reader must take a `frame` after pictures, pictures after frames, and another size at any time.** The new pet comes with its next look at the logs. Nothing else in the stream changes.

- For a pet of your own, `picture` and `show` follow. Each pet has its numbers from 0 on, and no `show` names a picture of the pet before. So a reader that replaces pictures by their number never keeps many more than those of one pet. A pet that comes back, or is chosen again, is sent again.
- For a species, a `frame` follows.
- After either, a `still` shows the new pet at rest. It is no picture that `show` can name.
- A `notice` comes before them if the new pet cannot be drawn, and an empty one if there was one that no longer holds. Versions of the mod from before this show an empty line for it in the terminal, and no pet in the desktop app, until the stream starts again. Where such a version draws images, a species that follows a pet can also stand still for a few seconds first.

### The switch of the desktop pet

A desktop pet is a window that shows Buddy outside the terminal. [Its app](../desktop/README.md) relies on the switch and on the message about it.

| Command | Effect |
| --- | --- |
| `buddy desktop on` | The pet shows on this device while its app is open. Opens and installs nothing. |
| `buddy desktop off` | The pet does not show. One that is there hides within seconds. |
| `buddy desktop` or `buddy desktop status` | Prints whether the pet may show |

[`buddy strip`](agent-integration.md#the-strip) is a switch of its own: each of the two can be on or off, and neither changes the other. Like the strip's, this one holds for this device only and does not sync.

**It is on until you turn it off**, unlike the strip. A strip opens by itself beside an agent, so it needs a yes first. The pet shows only after you opened its app, and that is the yes. With `off` at first, the app would open and show nothing.

**If the pet does not follow the switch**, its app reads another [data directory](architecture.md#data-directory), because an app does not see a `BUDDY_HOME` that only your shell sets. Or it still runs a `buddy` from before the switch, until you open it again.

#### What the app does with it

The app learns the switch from `desktop` in the [stream](#the-stream), never from the file in the data directory. It keeps one value for as long as it runs, also across streams:

| What the stream says | What the app takes |
| --- | --- |
| `"on": true` or `"on": false` | That. One comes before the first `state`, and another within about 0.4 seconds of each change. |
| `"on": null` | What it had, and on if it had nothing. The stream cannot know: there is no data directory yet, or it cannot be read, for example because its disk is away. This comes only before the first `state`. Later, the stream says nothing until it knows again. |
| A `state`, and no `desktop` before it in this stream | On, whatever it had. This `buddy` is older than the switch and cannot turn it on again. |
| Nothing, because the stream ended or did not start | What it had, and on if it had nothing, so that the pet can say what is wrong |

- **While it is off**, the window is hidden, with all that belongs to the pet, such as the text of a bottle. The app goes on with its menu and reads the stream, so the pet is up to date when it comes back. `false` is not the end of a stream.
- **At its start**, the app keeps the window hidden until the first `state`, or until it knows that no stream comes. Otherwise a pet that is off would show for a moment.
- **If the app hides the pet for a while by itself**, that leaves the switch alone. The pet shows only if both allow it. When the switch goes from off to on, the app ends its own hiding too, because the user just asked for the pet.
- **If the user opens the app while it is off**, the app tells them where they see it, not only in a closed menu, and offers to turn it on. It never changes the switch without being asked.
- **To change the switch**, the app runs `buddy desktop on` or `buddy desktop off` with the program and the environment of its stream. Exit code 0 means that it holds, so the app takes the new value at once, also while no stream runs. After any other, it keeps the old value. With 1, stderr says why. With 2, this `buddy` is older than the switch.

The commands fail if the switch cannot be read. A data directory that is not there counts as a new one for them, so there the pet is on.

### What the mod reads

The mod reads the stream, the answers of [`buddy open`](#open-from-a-program), the ID of its session, its three options, its own stored choices about the band and its picture, and `HOME`. It does not read prompts, messages, tool calls, files (also not those of a pet) or the event logs, and it uses no network. If [sync](sync.md#syncing-by-itself) is set up, `buddy frames` and `buddy open` start syncs, which do.

The model never sees the pet or the text of a bottle. After a command, its next request holds the name of the command, and for `/pet`, `/pet-band` and `/pet-picture` also the answer.

### Lifecycle

- Each Claude Code session that has a surface to draw on runs one child. `claude -p` runs none.
- If part of the event logs cannot be read, the text beside the pet says `some logs unread`. Run `buddy status` to see which.
- Without the binary on the `PATH`, the mod tries `~/.cargo/bin/buddy`.
- If the child ends, cannot start, does not send a stream of version 1, or has not sent a picture and the state ten seconds after it started, a line of text says so. If there is no binary, the band says it for one minute and then shows nothing until Claude Code is started again, also after `/clear` or `/resume`, while `/pet` goes on saying why. The mod tries again after one second, then after twice as long each time, up to a minute.
- The child [ends with its session](architecture.md#the-stream), also when Claude Code is killed.
- When `/clear`, `/resume` or a branch puts another session in place of this one, the mod starts the child again with the new ID. The previous session is then one like any other, so its finished bottle appears.
- With the picture hidden by `/pet-picture`, the child runs on, because the pane and the desktop app may need its pictures at any time. The band then gets no mosaic, no image and no repaint, and is redrawn only for news.
- When repaints are refused because the drawing is off screen, the mod soon tries only one in eight. The same goes for finding out whether the terminal shows images.
- `buddy open` runs only when asked, once at a time, with the program that sends the stream. The mod stops it after ten seconds.

### Rows of a sprite sheet

A [pet of your own](agent-integration.md#your-own-pet) shows the state of the sessions with these rows. [Decision 006](decisions/006-your-own-pet.md) explains the design.

| Sessions | Row, counted from 0 | Pace |
| --- | --- | --- |
| One needs you | 6, waiting | 4 frames a second |
| None does or works, and nothing has happened for 10 minutes | 0, idle, with "z"s | Holds the first frame. The second "z" comes and goes. |
| None of these, and a finished bottle is unopened | 8, review | 2 frames a second |
| None of these, and one works | 7, running | 4 frames a second |
| None of these | 0, idle | Once at 4 frames a second, then 4 seconds of rest on the first frame |

- What needs the user comes first, so a finished session hides that others work. The one-line form of the band still counts them. Beside the pet, the bottles take the lines, and the count of working sessions returns once they are opened.
- A row without frames is replaced by the idle row. The other rows are not used. Buddy records no failures, so nothing selects the failed row.
- Buddy knows no row for a [nap](domain-model.md#napping), so the pet holds still, with open eyes if it was drawn that way. Buddy adds a small "z" at its head and a larger one farther up and out, and changes nothing else about it. In `buddy watch` they are pixels of the beach. For the mod they are part of two more pictures, each sent once and only if it naps.
- The head is the filled area in the upper third of the pet that is nearest to its middle. Thin parts such as feelers do not count, and a "z" may cover a bit of them. Where the picture or the pane ends close above the head, there is only the small "z", beside the head. If the pet fills its picture, that one covers a corner of it.
- In `buddy watch`, the pet stands where a species does, drawn with the same half blocks, or [as an image](agent-integration.md#in-buddy-watch) of the same size. It gets up to 24 columns and 26 pixel rows, two to a row of text, and twice or more that where a species is also drawn larger. In a quiet pane it gets the full height, 16 pixel rows in a strip of 8 rows. It keeps its shape and the beach shows through its transparent parts. In blocks, it is made smaller by averaging the pixels, so small details fade. It is made larger only by whole factors.

### Pictures in the desktop app

The mod enlarges small pictures before [the app](agent-integration.md#the-desktop-app) gets them, because the app smooths them. The types of the mod API (Claude Code 2.1.357) have no property that asks for sharp scaling.

- It uses the largest whole factor that keeps the longer side within 240 pixels. Each pixel becomes a square with sharp edges. A species of 20 by 16 becomes 240 by 192. A pet of your own with a side of more than 120 pixels goes out as it is.
- An image may have 2048 pixels a side, and all images of one drawing 2 MiB together.
- The sizes in the band and the pane are constants in `claude-mod/hooks/cells.ts`.

### Commands

The mod registers `/pet`, `/pet-open`, `/pet-band` and `/pet-picture`, and not `/buddy`. Claude Code refuses the name of a command of its own. Then the pet and the other commands work all the same, and a toast names those that were refused. By the types of the mod API, any other name that is registered again is replaced.

## Planned

Nothing in this section is implemented.

### A tool inside Claude Code

The mod is to register one tool for each learned [recipe](skills.md#who-calls), so that the agent can call it by itself. This is what the API types that Claude Code 2.1.357 writes say about it. Nothing of it has been tried.

- `$.tool.register` declares a tool with a name, a description and a JSON schema for its input. The model calls it as `mcp__buddy__<name>`, from the next prompt on. `dispose` takes it off the list again.
- The mod answers the call in a hook. At `tool.run`, the call has passed the permission check. At `tool.call`, it comes before that check. **So Buddy must answer at `tool.run`**, or the rules of the user would not apply.
- `runsCode` marks a tool that runs code. It has one effect: a session with `--restricted` leaves the tool out unless `--tools` names it. Traits like this one skip no check.
- `isDeferred` decides where the tool waits. With `false`, its schema is in the tool list of the prompt. Otherwise it waits behind the tool search and is loaded when the model asks for it. Buddy leaves it there.
- A changed description reaches the model only in a new thread or after a compaction, unless the whole prompt cache is rewritten. This is said of the hook that describes tools. Whether it also holds for a tool that is registered again has to be tried.
- `$.process.run`, with which the mod already starts Buddy, has an option `sandbox`. It runs the program inside the sandbox of the session, and fails where that is off or unavailable, and on Windows.
- `$.command.register` serves the command of the user, as it does for `/pet`. The answer has a `text` that is shown and a `context` that only the model reads. **The model reads the `text` too**, unless the answer sets `isTextDisplayOnly`. So a long text for the user costs tokens without it. The types name a case in which the text stays in requests all the same: a panel that is answered in the middle of a turn.

To be tried before building: what the permission question shows for such a tool, whether the rules a user has for shell commands say anything about it, whether allowing one tool for good leaves the other tools of the mod asking, whether a rule for the whole mod would cover later ones, whether Buddy can read its data directory inside the sandbox, and whether the model finds a tool behind the tool search without being told.

### MCP and workspace grants

An MCP server gives typed access to status and learned [skills](skills.md) over stdio, for hosts that neither the mod nor `buddy run` can serve. Stdout is reserved for protocol messages.

Start with no MCP access. During connection, the local user may approve individual worktree roots after seeing their canonical paths. Store each exact root and its permitted operations per connection in device-local settings outside repositories and outside `events/`. Only the local user can change grants. Neither agent requests nor repository files can grant access. Disconnect revokes the connection's grants.

Require an absolute workspace root on each MCP call. Resolve it again and compare it with the current grant before inspecting the workspace. Reject missing, revoked, unresolvable or mismatched roots, including symlink escapes, neighboring directories and nested repositories. Bind inspection to the validated directory and fail closed if it changes or metadata points outside the grant. The first version may reject linked worktrees. Return `workspace_denied` without invoking the skill or awarding XP.

Hooks cannot grant permissions or certify a successful skill execution.

### Measuring delegation

Compare direct agent execution with a Buddy call on identical fixture repositories using the same host, model, task and initial context. Include discovery, tool results and retries. Record answer correctness, input and output tokens, latency and any secondary inference separately. Report unavailable metrics as unknown. A shorter tool response alone does not establish total savings.

**A tool costs tokens in sessions that never use it.** Each learned recipe has one, so measure with one, five and twenty. In the tool list, its description and schema are part of every request. Behind the tool search, the types say that its schema is not, but the model then needs a search before the first call, and may not find the tool. So measure three things: a session that never calls it, one that calls it once and one that calls it often, each with the tool in front and behind the search. Count cached and uncached input apart. The savings of a call have to pay for all sessions without one.

Compare with what an agent would have without Buddy, also with a tool that shortens command output, and not only with the raw output. Record whether the agent then ran the tests again to see more.
