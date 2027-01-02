# Buddy with your coding agents

How to connect Claude Code, Codex, GitHub Copilot CLI, Qwen Code, CodeBuddy Code, WorkBuddy, QwenWork and Hermes Agent, how the jump to a session works, and what the pet inside Claude Code does. The [README](../README.md#install) installs all of it in order, and [Recovery](recovery.md) helps when something is wrong.

Formats, commands and the exact rules are in the [integration reference](integration-reference.md). What was seen working in real programs, and what was not, is in [Tried live](tried-live.md).

## Connect Claude Code

### Set it up

[Install the binary](../README.md#install), then run:

```sh
buddy connect claude
```

It shows the file and each entry it would add or change, and asks before it writes. The default answer is no. Running it again is safe. If nothing would change, it says so and asks nothing. `buddy disconnect claude` removes the entries in the same way.

| Option | Effect |
| --- | --- |
| `--yes` | Agrees in advance, for scripts. Without it and without a terminal, both commands show the changes, write nothing and fail. |
| `--file PATH` | Changes this file instead, for example `.claude/settings.json` of a project. |

Without `--file`, it is `settings.json` in `CLAUDE_CONFIG_DIR`, or in `~/.claude` if that is not set. Every Claude Code config directory needs its own entries, unless they share the file through a link.

The entries run Buddy with its full path and never disturb a session, also if Buddy is missing. Other settings and hooks stay, and the previous file is kept beside it as `settings.json.buddy-backup`. After an update that moves the program, run `buddy connect claude` again. The reference has [every rule about the file](integration-reference.md#what-connect-changes) and [the entries to paste by hand](integration-reference.md#by-hand).

Sessions that are already open may need a restart, or `/hooks` opened once, before they use the change.

### Known limits of Claude Code

- In terminal sessions, `permission_prompt` and the elicitation types arrive only after about six seconds without typing.
- `idle_prompt` is ignored. It arrives about 60 seconds after Claude finished if nobody typed in that session, so mapping it would turn every finished bottle into a needs-you bottle. Waving means a session is blocked in the middle of its work.
- Interrupting a turn fires neither `Stop` nor a tool event. A needs-you state then lasts until the next prompt, the end of the session or its expiry.
- A turn that ends with an API error fires `StopFailure`, which is not mapped. The session looks busy until it goes stale.
- `cwd` follows the session. After Claude changes directory, the project label does too.
- What subagents do counts as work of their parent session, with [some side effects](integration-reference.md#subagents).

### Chats and Cowork tasks in Claude's desktop app

**Buddy does not see them,** as far as was tried. This is not about Claude Code in the same app, where the mod [shows the pet](#the-desktop-app).

- **Chats** ignore the hooks of plugins, by [Anthropic's page about them](https://claude.com/docs/plugins/platform-support).
- **Cowork tasks** can run in Anthropic's cloud, and an ordinary new conversation in the app can be one. The one that [was tried](tried-live.md#hooks) was. The hooks of a plugin ran in that cloud too, and none on the computer, where Buddy is. A task that runs on the computer itself was not tried.

Hooks that call an MCP tool did not reach the computer either. By [a report to Anthropic](https://github.com/anthropics/claude-code/issues/111902), such hooks never run in these tasks. Only a tool call that Claude made itself got through. Buddy does not use that way: it would cost a step in every turn, and Claude can forget it.

## Connect Codex

### Add the Codex hooks

```sh
buddy connect codex
```

It works like [`buddy connect claude`](#set-it-up), with the same options, the same question and the same care for the file. `buddy disconnect codex` removes the entries. What differs:

- The file is `hooks.json` in `CODEX_HOME`, or in `~/.codex` if that is not set. The backup is `hooks.json.buddy-backup`.
- Buddy's own entries have the arguments `hook codex`.
- You have to trust the entries in Codex, see below.

**Trust.** Codex runs a hook only after you have reviewed and trusted it. At its next start, Codex asks with "Hooks need review". Choose "Review hooks" to look at them first, or "Trust all and continue", which also trusts new hooks of others. With "Continue without trusting" they do not run. You can also open `/hooks` at any time. **Buddy cannot do this for you and never records trust.** It never opens `config.toml`, where Codex keeps it. So it cannot see whether you trusted the entries, and `connect` reminds you of `/hooks` also when they are all there already.

`buddy connect codex` says before the question if a change costs trust, for Buddy's entries or for hooks of others. The reference explains [how Codex remembers trust](integration-reference.md#trust-in-codex) and has [the entries to paste by hand](integration-reference.md#codex-hooks-by-hand).

**What Buddy does not look at.** Codex also reads hooks from `[hooks]` in `config.toml`, from trusted projects, from plugins and from the system. The [hooks page](https://learn.chatgpt.com/docs/hooks) lists `hooks.json` first. If you put Buddy's entries into `config.toml` yourself, remove them there before you connect, or each event runs the hook twice. Codex loads both files and warns at startup if both hold hooks. It ignores all of `hooks.json` if it has a top-level key other than `hooks` and `description`. Buddy does not check that.

By the source, Codex runs hooks with your `$SHELL`. The end of the command needs one that understands `2>/dev/null || true`, as `sh`, `bash` and `zsh` do. For another shell, add the entries by hand.

Sessions that are already open may keep their old hooks, so restart them.

### The pane of a Codex session

Buddy needs to know the pane of a session for the [jump](#jump-to-the-pane). By default, interactive Codex sessions share a background server, and it cannot tell which pane a session is in. **So Buddy takes the pane of the one Codex process in the session's folder**, and marks it as inferred. This is what to expect:

- **Two sessions in one folder get no pane**, neither of them, from the next event on. A session keeps the pane it already has until its own next event.
- With `codex -C DIR`, or if the session changes its folder, the process stays in the folder it was started in. So no pane is found, or that of another session which runs alone in that folder.
- **The pane is wrong** for a session without a terminal, for example of the ChatGPT desktop app, if one other Codex runs in a terminal in the same folder. The same goes for a session whose terminal was closed while it still worked.
- With `codex --no-daemon` in every session, nothing is guessed.

With none or several in the folder, or with anything in doubt, no pane is recorded, and opening the bottle only shows the text. The reference tells [how Buddy looks](integration-reference.md#how-the-pane-of-a-codex-session-is-found).

### Known limits of Codex

- `PermissionRequest` fires before Codex decides who reviews the request. With automatic review, or in `codex exec`, which rejects requests by itself, the Buddy waves although nobody is asked. The next tool call or the end of the turn clears it. The payload does not tell these cases apart.
- After an approval, the Buddy waves until the tool has finished. After a refusal, it waves until the next tool call or the end of the turn.
- Questions of MCP servers (elicitations) fire no hook.
- A turn that ends with an error fires no `Stop`, so the session looks busy until it goes stale.
- A `Stop` hook of someone else can make Codex continue. The finished bottle then appears early and goes away with the next tool call.
- Tool calls and permission requests of subagents carry the session ID of their parent and count as its own, with the [same consequences](integration-reference.md#subagents) as in Claude Code.
- In the shared server, `SessionEnd` fires about 60 seconds after nobody has the session open and it is idle. So the session shows as ended about a minute after `/quit`, or later if a turn was still running.
- By the source, a resumed session keeps its ID. A fork gets a new one and is another session.
- The ChatGPT desktop app reviews and runs the same hooks, so its Codex tasks appear too: [a finished one brought a bottle](tried-live.md#hooks). They have no pane or [the wrong one](#the-pane-of-a-codex-session).

## Connect Copilot CLI

```sh
buddy connect copilot
```

This is for [GitHub Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli), the program `copilot` in a terminal, and should also work for [Copilot in VS Code and the GitHub Copilot app](#copilot-in-vs-code). It works like [`buddy connect claude`](#set-it-up), with the same options, the same question and the same care for the file. `buddy disconnect copilot` removes the entries. What differs:

- The file is `hooks/buddy.json` in `COPILOT_HOME`, or in `~/.copilot` if that is not set. It is Buddy's own, so nothing of yours is in it.
- Copilot runs the hooks without asking you to trust them.
- `buddy connect` refuses it on Windows, and [says why](architecture.md#windows).

Restart the sessions that are open. The reference has [what each event means](integration-reference.md#copilot-cli-hook) and [the entries to paste by hand](integration-reference.md#copilot-hooks-by-hand).

### Copilot in VS Code

By [Microsoft's page about hooks](https://code.visualstudio.com/docs/agent-customization/hooks), VS Code, the GitHub Copilot app and Copilot CLI run Copilot and its hooks in the same way. So on macOS and Linux, `buddy connect copilot` should cover all three, with nothing more to set up. Copilot [was tried](tried-live.md#hooks) without a terminal, as an editor runs it, with an approval but not with a question or a plan. Nobody has tried VS Code or the app yet.

- Choose Copilot as the session target in VS Code. The older one, Local, may run the same entries, but it has no event for a request, so the Buddy would not wave. Microsoft removes it in February 2027. Nobody has tried it.
- A session that you hand to the cloud does not run the hooks of your computer.
- On a Mac, a click on the [desktop pet](../desktop/README.md) should [bring the editor or the app to the front](#other-terminals-on-a-mac). You look for the session yourself.

### Known limits of Copilot CLI

- **If you refuse a request or interrupt a turn,** the turn ends without a word to the hooks. The Buddy waves until your next prompt or the end of the session.
- **With several requests open at once, the Buddy stops waving too early:** as soon as the first tool call has ended, although others still wait on the screen. Copilot runs tool calls side by side, so this can happen in an ordinary turn. A plan keeps the Buddy waving until you have decided about it, but an approval that is still open after that does not. If one of two subagents in the background waits, the session can even show as finished.
- In autopilot, each step counts as a turn of its own.
- A turn that ends with an error of the model fires no `Stop`, so the session looks busy until it goes stale.
- After an approval, the Buddy waves until the tool has finished. If a subagent asked that another subagent had started, it waves until the first of the two goes on.
- The tool calls of a subagent count as work of its session. If one works on in the background after the turn, the finished bottle goes away, and comes back when it is done.

## Connect Qwen Code

```sh
buddy connect qwen
```

This is for [Qwen Code](https://github.com/QwenLM/qwen-code), the program `qwen` in a terminal, and for Qwen Code Desktop. The app runs the same program behind its window, with the same file of settings, so one command connects both. It works like [`buddy connect claude`](#set-it-up), with the same options, the same question and the same care for the file. `buddy disconnect qwen` removes the entries. What differs:

- The file is `settings.json` in `QWEN_HOME`, or in `~/.qwen` if that is not set. An app that you open from the Dock or a menu does not see a `QWEN_HOME` from the profile of your shell. If you have one, connect the app with `buddy connect qwen --file ~/.qwen/settings.json` too. Qwen Code can also take the variable from an `.env` file, which Buddy does not read.
- Qwen Code runs the hooks of this file without asking you to trust them. It asks for those of a project, where `--file` can put them.
- `buddy connect` refuses it on Windows, and [says why](architecture.md#windows).
- It was tried with version 0.34.0. By its page about hooks, an older Qwen Code takes the timeout of five seconds for milliseconds and may stop the hooks, so update it first.

Restart the sessions that are open, and quit and open the desktop app. On a Mac, a click on the [desktop pet](../desktop/README.md) should [bring the app to the front](#other-terminals-on-a-mac) for its sessions, and you look for the session yourself. The reference has [what each event means](integration-reference.md#qwen-code-hook) and [the entries to paste by hand](integration-reference.md#qwen-hooks-by-hand). [Tried live](tried-live.md#hooks) says what was seen working.

### Known limits of Qwen Code

- **If you refuse a request or interrupt a turn,** the turn ends without `Stop`. The Buddy waves until your next prompt or the end of the session.
- A turn that ends with an API error fires `StopFailure`, which is not mapped. The session looks busy until it goes stale.
- After an approval, the Buddy waves until the tool has finished.
- **A session that is closed in the desktop app says nothing about it,** whether you close it or the app does that some minutes after you left it. If it was waiting, the Buddy waves until that [expires](domain-model.md#state), also after you quit the app. Only sessions that are open when you quit end with it.
- In a terminal, the session that you leave with `/resume` does not end either, and neither does one of `qwen -p`.
- What subagents do counts as work of their session, with the [same consequences](integration-reference.md#subagents) as in Claude Code.
- With `"disableAllHooks": true` in its settings, or if you switched Buddy's hooks off in `/hooks`, nothing arrives, and `buddy connect qwen` does not see that.

## Connect CodeBuddy Code and WorkBuddy

```sh
buddy connect codebuddy
buddy connect workbuddy
```

[CodeBuddy Code](https://www.workbuddy.ai/docs/cli/hooks) is Tencent's program `codebuddy` in a terminal, and WorkBuddy is its desktop app. They have a folder each, so each needs its own command. Both work like [`buddy connect claude`](#set-it-up), with the same options, the same question and the same care for the file. `buddy disconnect` with the same name removes the entries. What differs:

- **Nobody has tried WorkBuddy with Buddy yet,** and `buddy connect workbuddy` says so before it asks. CodeBuddy Code was [tried](tried-live.md#hooks), also without a terminal, as an app runs it. That WorkBuddy runs the hooks in the folder below comes from [a report of a user](https://cloud.tencent.com/developer/article/2713175) and from the program, which names that folder. Please [say how it went](https://github.com/JinyangWang27/buddy/issues), also if your Buddy does not wave when WorkBuddy waits for you.
- The file is `settings.json` in `CODEBUDDY_CONFIG_DIR`, or in `~/.codebuddy` if that is not set. For WorkBuddy, it is that in `WORKBUDDY_CONFIG_DIR` or `~/.workbuddy`.
- CodeBuddy Code runs the hooks of this file without asking you to trust them. It only asks once whether you trust a folder.
- `buddy connect` refuses them on Windows, and [says why](architecture.md#windows).

Restart the sessions of CodeBuddy Code that are open. Quit WorkBuddy and open it again, because closing its window is not enough. On a Mac, a click on the [desktop pet](../desktop/README.md) should [bring WorkBuddy to the front](#other-terminals-on-a-mac), and you look for the session yourself. The reference has [what each event means](integration-reference.md#codebuddy-code-and-workbuddy-hook) and [the entries to paste by hand](integration-reference.md#codebuddy-hooks-by-hand).

### Known limits of CodeBuddy Code and WorkBuddy

- **If you refuse a request in the terminal,** the turn ends without `Stop`. The Buddy waves until your next prompt or the end of the session. A turn that you interrupt while it works is told, and leaves no bottle.
- A turn that ends with an error of the model counts as finished.
- After an approval, the Buddy waves until the tool has finished.
- Some sessions never tell their end: one of `codebuddy -p`, one that you leave with `/resume`, and perhaps those of WorkBuddy. If one was waiting, the Buddy waves until that [expires](domain-model.md#state).
- **WorkBuddy may ask you a question without telling any hook.** That was so when the program inside it was tried without the app. A request for approval was told.
- If you put Buddy's entries for CodeBuddy Code into the settings of a project with `--file`, WorkBuddy reads them there too, and its sessions appear twice.
- The Buddy may wave for WorkBuddy although nobody is asked, in the mode `auto`.
- What subagents do counts as work of their session, with the [same consequences](integration-reference.md#subagents) as in Claude Code.

## Connect QwenWork

```sh
buddy connect qwenwork
```

QwenWork is a desktop app of Alibaba Cloud for office work. It is not [Qwen Code](#connect-qwen-code), and has hooks of its own. The command works like [`buddy connect claude`](#set-it-up), with the same options, the same question and the same care for the file. `buddy disconnect qwenwork` removes the entries. What differs:

- **Nobody has tried it yet,** and `buddy connect qwenwork` says so before it asks. The entries follow [the page of its maker about hooks](https://www.alibabacloud.com/help/en/qwenwork/hooks), as of December 2026. Please [say how it went](https://github.com/JinyangWang27/buddy/issues).
- The file is `~/.qwenwork/settings.json`, as in the international edition.
- **The Chinese edition may not work.** It [keeps its skills in `~/.qwenworkcn`](https://help.aliyun.com/zh/qwenwork/skills), and no page says whether it reads hooks of yours at all. If you have it, you can try `buddy connect qwenwork --file ~/.qwenworkcn/settings.json`, and `buddy disconnect` with the same `--file` to undo it.
- `buddy connect` refuses it on Windows, and [says why](architecture.md#windows).
- Companies can also set [hooks for QwenWork in its administration](https://help.aliyun.com/zh/qwenwork/hooks). Buddy has nothing to do with those.

Quit QwenWork and open it again, because it reads the hooks only when it starts. On a Mac, a click on the [desktop pet](../desktop/README.md) should [bring it to the front](#other-terminals-on-a-mac). The reference has [what each event means](integration-reference.md#qwenwork-hook) and [the entries to paste by hand](integration-reference.md#qwenwork-hooks-by-hand).

### Known limits of QwenWork

- Its page leaves open whether a question, a refusal or an interrupted turn is told, and whether closing a task or quitting the app ends its session. If not, the Buddy does not wave at a question. A session that waited goes on waving until your next prompt, or until that [expires](domain-model.md#state), and one that worked looks busy until it goes stale.
- After an approval, the Buddy waves until the tool has finished.
- What subagents do counts as work of their session, with the [same consequences](integration-reference.md#subagents) as in Claude Code.

## Connect Hermes Agent

```sh
buddy connect hermes
```

[Hermes Agent](https://hermesagent.com/docs/user-guide/features/hooks) is an open source agent of Nous Research, in a terminal and as a desktop app. The command works like [`buddy connect claude`](#set-it-up), with the same options, the same question and the same backup. `buddy disconnect hermes` removes the entries. What differs:

- The file is `config.yaml` in `HERMES_HOME`, or in `~/.hermes` if that is not set. It holds all your settings, so Buddy replaces only the lines of `hooks` in it, and every other line stays as it is, with its comments. A comment within `hooks` goes, and the preview says so. A file that Buddy cannot change in this way [is refused](integration-reference.md#a-settings-file-in-yaml).
- **You have to allow the entries in Hermes.** Start `hermes` in a terminal, and it asks once for each of the seven, "Allow this hook to run?". Answer `y`. **Buddy cannot do this for you and never records your answer.** `hermes hooks list` shows which ones are allowed.
- The desktop app and the chat apps have no terminal to ask in. They leave out what you have not allowed yet, without a word. So start `hermes` in a terminal first, and then quit the app and open it again.
- A profile of Hermes has a folder of its own. Connect it with `--file` and the path of its `config.yaml`.
- `buddy connect` refuses it on Windows, and [says why](architecture.md#windows).
- **It was tried with versions 1.1.2 and 0.19.0 on Linux,** [without an account](tried-live.md#hooks): 1.1.2 with both of its interfaces in a terminal and as an editor runs it. Nobody has tried the desktop app or a Mac. Please [say how it went](https://github.com/JinyangWang27/buddy/issues). In 0.19.0, `hermes --tui` runs no hooks at all.

**Only sessions that you type into at your computer count:** those in a terminal, in the desktop app and in an editor. Hermes can also answer in Telegram and other chat apps, and work by a schedule. Those sessions leave no bottles, because nobody at the computer waits for them, and they earn nothing.

### The pane of a Hermes session

Buddy needs to know the pane of a session for the [jump](#jump-to-the-pane). From version 1.1 on, Hermes runs all sessions in one background process, its gateway, and that tells a hook neither the folder nor the terminal of a session. **So Buddy looks up which session Hermes shows in which terminal**, and marks the pane as inferred. Several sessions in one folder are no problem. This is what to expect:

- **A session in the desktop app or in an editor is called `unknown`** in place of your project, and has no pane. Hermes tells its folder nowhere that Buddy looks.
- **After `/branch`, the new session is `unknown` too, and after `/resume` the session has no pane.** Hermes does not note these. `/resume` keeps the project that Buddy knows. Once you start `hermes` again, both are right.
- In `hermes --tui`, a session that goes on from before Buddy was connected is `unknown`. It has its pane.
- If you set `session.terminal_continue` to `false` in Hermes, every session of `hermes` is `unknown` and has no pane, because it then notes nothing. Those of `hermes --tui` are found all the same.
- **The jump only works in tmux, Rex and cmux.** In every other terminal, opening the bottle only shows the text, and a click on the pet [brings no app to the front](#other-terminals-on-a-mac). The same is so for a session in the web page of Hermes.
- **The pane can be wrong** after `/resume`: that of the terminal where the session was before, if `hermes` still runs there and its note still names the session.

The reference has [how Buddy looks](integration-reference.md#how-the-pane-of-a-hermes-session-is-found), [what each event means](integration-reference.md#hermes-hook) and [the entries to paste by hand](integration-reference.md#hermes-hooks-by-hand).

### Known limits of Hermes Agent

Of these, the subagent, the interrupted turn, the approval, the shortened conversation and the script were [seen](tried-live.md#hooks). The rest is by the page and the source of Hermes.

- After an approval or a refusal, the Buddy stops waving at once, and not only when the tool has finished.
- **After an update that moves `buddy`,** `buddy connect hermes` changes the path, and Hermes asks you about each entry again.
- A subagent leaves no bottles. Hermes refuses by itself what a subagent would have to ask you for. Once a subagent in the background is done, Hermes goes on with your session by itself, and that is one more finished turn.
- If a model decides about approvals, with `approvals.mode: smart`, the Buddy does not wave for them.
- A turn that you interrupt leaves no bottle.
- In version 0.19.0, a session gets another ID when Hermes shortens a long conversation. A finished bottle from before stays beside that of the next turn. Version 1.1 keeps the ID.
- `hermes chat -q` counts like a session in a terminal. `hermes -z`, which is made for scripts, does not. From version 1.1 on, Buddy tells that by the program that asks. So a turn after `/branch`, or after `/resume` in a session that Buddy does not know as open, is left out as well if such a script runs at that moment.

## What is stored

This is the full list. Nearly everything is in the [data directory](architecture.md#data-directory), and the end of this section names the rest. On macOS and Linux, only you can read what Buddy creates there. What an earlier version left readable for other users of the machine is closed when Buddy next writes to it.

**In the event log** Each event holds its kind, such as `working` or `finished`, the time, a random ID, the random ID and the name of the device, the agent (such as `claude`), the agent's ID of the session, and the name of the folder it works in, without the path. An opened bottle adds the ID of its event. A hatch, a rename and a change of species add the name, the species and the ID of your Buddy. An evolution adds that ID and the key of the form. After [`buddy tokens on`](tokens.md#a-lifetime-of-tokens), there is one more event for each agent and day, with the day, the version of ccusage, the tokens of each model, and for each session a hash of its ID, its tokens and when it was last active on that day. The [domain model](domain-model.md#events) lists the fields. If you set up [sync](sync.md), a copy of this device's log goes to your repository. Nothing else leaves the device.

**Only on this device**

- The [name you gave a session](#name-your-sessions) of Claude Code, up to 32 characters of it
- The [terminal pane](#jump-to-the-pane) of each session, with the address or path of the terminal's socket. That can be a full path below your home directory. On Windows, it is the ID of a process and when that was started. In [Terminal and iTerm2](#terminal-and-iterm2), it is that too, and the device of the tab or the ID that iTerm2 gave the session. In [other terminals on a Mac](#other-terminals-on-a-mac), it is the bundle ID and the name of the app.
- Which [plans of Copilot CLI](integration-reference.md#copilot-cli-hook) waited for you: the IDs of the last 200 such events, and nothing of the plan
- Whether the desktop pet is off
- What [`buddy look`](#one-look-for-every-view) chose
- The folder and the name of the file that you chose for [notes](notes.md#choose-the-folder), and if you chose no folder, the notes themselves. In a folder of yours, the notes are there and not in the data directory. A note holds what you typed and the time, and with `--session` or `/pet-note` the folder and the name of that session. With `--for`, it holds the name of that folder.
- The [folders that you added](notes.md#folders-that-a-note-can-be-for) to the list for notes, as full paths, at most 20
- **For each session of Claude Code, the full path of [the folder it was started in](notes.md#which-session-is-in-which-folder),** with the agent and the ID of the session. That tells which sessions are in which of those folders. It is kept for the 200 sessions that were written down last, also if you added no folder.
- For [each note that comes back](notes.md#files), which are those with `--session` or `/pet-note`: its first line, up to 120 characters of it, the time, the agent and the ID of the session. At most 5 for a session and 200 in all. One that is older than seven days goes with the next such note.
- With [`buddy usage --tee`](#the-limits-of-claude-code) in the status line, how much of its limits Claude Code has used, for each of the 20 latest sessions, with the ID of the session
- After [`buddy tokens`](tokens.md), a file with empty settings for ccusage, and after `buddy tokens on`, that it is on and the version of ccusage
- For each [recipe you have learned](skills.md#what-an-approval-is), its definition, the full path of the repository and that of the program
- The address of your sync repository, which can hold a token or be a local path, a local copy of what is in it, and when the last sync worked or why it failed
- The device's ID and name, and the pets you put there
- Which [logs of other devices were rewritten](sync.md#a-log-that-was-rewritten): the ID and name of the device, when it was noticed, and how many events differ
- After `buddy sync restore`, this device's log from before it
- After `buddy sync keep`, what the repository held of this device's log before it
- Empty files that serve as locks and switches

**Planned, not stored today** [Skills](skills.md#learning) of your own would add to both lists. The IDs of learned skills, your own included, would go to your sync repository. Nothing about the recipes of a repository does.

**Never stored** The host name, prompts, notification text, assistant messages, tool names, tool input and output, and the path of the transcript. The full path of a project is never in an event, so it never leaves the device. Nor are the counts that [`buddy tokens`](tokens.md) shows stored, until you turn that on.

A bottle's text is composed from its kind, agent, project and device name, and on this device [the name of its session](#name-your-sessions). For events of this device, that is always the [current name](sync.md#labels). Beside the data directory, `buddy note` adds to the file in the folder you chose, `buddy connect` writes the hook entries, with the full path of `buddy`, into the settings of your agent, and the desktop pet keeps its settings and its place on the screen in [a folder of its own](../desktop/README.md#settings).

## Several sessions

- Sessions are keyed by device, host and host session ID, and tracked independently. Two sessions in the same directory are two sessions with the same text, until you [give them names](#name-your-sessions). On their own device, the [jump](#jump-to-the-pane) tells them apart too. On other devices, nothing does yet.
- Hooks from several sessions may run at once. Their lines do not interleave.
- Each session has at most one bottle, for its latest news.
- The Buddy waves while any session needs the user. Opening a bottle does not stop the waving, the session has to move on.
- Enter in `buddy watch` opens needs-you bottles first, the longest wait before the others, and then finished ones, the latest first. Every list and [`buddy open`](integration-reference.md#open-from-a-program) follow the [same rule](domain-model.md#state).
- With every bottle opened, Enter shows the session that has waited longest again. Pressed while its text is on screen, it moves on to the next one that waits. This records nothing.
- `A` (a capital letter) in `buddy watch`, `Open all finished` in the menu of the [desktop pet](../desktop/README.md#open-all-finished-bottles) and `buddy open --finished` open every finished bottle at once, on all your devices, and go nowhere. The bottles of sessions that wait for you stay, so that none of them is missed. The mod cannot do it yet.

### Name your sessions

Two sessions of Claude Code in one folder look the same until they have names. Give one with `/rename login` in the session, or start it with `claude --name login`. Buddy then shows it behind the folder, everywhere it names a session:

```text
claude · web · login · studio — waiting for you · 3m ago
claude · web · search · studio — finished · 5m ago
```

- **A new name shows from your next prompt on.** Only with a prompt does Claude Code tell its hooks the name.
- **Only names that somebody gave count.** Claude Code also makes up titles from your first prompt. It does not tell its hooks, except for a `/branch` without a name, and there Buddy leaves out what ends in `(Branch)` or `(Branch 2)`. If you type `/rename` without a name, it picks one from the conversation, and that counts like one of yours.
- **The name stays on this device,** because it can say what you work on. Your other devices show the session without it, and so does this one for theirs.
- A name longer than 32 characters is cut. Where there is little room, as in the bubble of the desktop pet, the name stays the longest, as in `login — waiting for you`. Only if it does not fit there by itself, the folder stands in its place. So keep names short.
- After `/clear`, the session keeps its name. With `/clear NAME`, the old one gets that name, and the new one has none.
- Only Claude Code tells its hooks the name, so sessions of other agents have none here.

Buddy does not show the git branch instead: two sessions in one folder are always on the same one. The reference says [what is recorded](integration-reference.md#the-name-of-a-session).

## Jump to the pane

Opening a bottle goes to the pane of its session if it runs on this device, in Rex, tmux or cmux, in Terminal or iTerm2 on macOS, in Ghostty on Linux, or in Windows Terminal. Otherwise only the text appears, and on a Mac a click on the desktop pet still [brings the app to the front](#other-terminals-on-a-mac). Each needs something:

| Terminal | What the jump needs |
| --- | --- |
| Rex | Remote Control in the app's settings, which is off by default. Without it, the pane gets the focus in its session, but the app may keep showing another session. It also needs exactly one connected app, or `REX_CLIENT` to name one. |
| cmux | Nothing if you jump from a terminal of cmux. From outside, its [Automation mode](#cmux-from-outside). |
| tmux | `tmux` on the `PATH` of `buddy watch`, or of Claude Code for the mod, or where Homebrew or MacPorts put it, and a terminal attached to the same server. With several attached, tmux chooses one. |
| [iTerm2](#terminal-and-iterm2) | iTerm2 3.5 or later |
| [Terminal](#terminal-and-iterm2) of macOS | Your permission, which macOS asks for once. None if you jump from a tab of Terminal. |
| Ghostty, on Linux only | Ghostty 1.4 or later, [Hyprland](#ghostty-on-hyprland) and `busctl` of systemd |
| [Windows Terminal](#windows-terminal), or the plain console window of Windows | Nothing. Windows is [not supported yet](architecture.md#windows). |

- The program inside which the agent runs counts, so a session in tmux inside Rex jumps in tmux. The Rex pane around it does not get the focus.
- The terminal has five seconds, and on Windows its window one more to come to the front. A jump that fails leaves the text.
- After cmux was quit and opened again, its restored tabs have new surface IDs. The jump to a session fails until its next event records the new one.
- A Ghostty window started from a cmux terminal inherits `CMUX_SURFACE_ID` and also says `ghostty`. Its sessions are recorded with that cmux surface, which is wrong.
- By its source, `cmux claude-teams` imitates tmux through `TMUX` and `TMUX_PANE` and removes `TERM_PROGRAM`. Such a session is recorded as a tmux pane, and the jump fails.
- In a `cmux ssh` session, the socket is a network address and no pane is recorded.
- tmux sets `TERM_PROGRAM` since version 3.2. An older one passes on the value of the terminal its server was started from. The pane of that Rex or cmux is then recorded instead of the tmux pane, or none in other terminals.
- Pane IDs of a tmux server start again when it restarts. Until its next event, an old session may then lead to the wrong pane.
- The hook notes the pane with each event, and it [never syncs](#what-is-stored). The reference has [the variables it reads and the commands it runs](integration-reference.md#the-jump).

### Terminal and iTerm2

The jump selects the tab of the session, in iTerm2 also its split, and brings its window to the front, also a minimized one.

- **Terminal needs a permission.** Only AppleScript can select a tab there, and macOS lets no app send that to another one without asking you. At the first jump it asks whether the app you jump from may control Terminal: Buddy for the desktop pet, otherwise the terminal in which `buddy watch` or Claude Code runs. The jump waits five seconds at most, but the question stays. Jump again after you have allowed it. The answer can be changed in System Settings > Privacy & Security > Automation. **The permission is for all of Terminal.** An app that has it could also run commands there. Buddy reads the devices of the tabs, brings back a minimized window, selects the tab and brings Terminal to the front, and [no more](integration-reference.md#the-jump).
- **iTerm2 needs none.** It has [a link that shows a session](https://iterm2.com/documentation-url-scheme.html), since version 3.5. An older one would open a new window for that link, so there Buddy only [brings the app to the front](#other-terminals-on-a-mac).
- **If the tab cannot be selected,** because it is closed or you have not allowed it, a click on the desktop pet still brings the app to the front, and the pet says that it is not the tab.
- **A closed tab never leads to another one.** Terminal gives the device of a closed tab to a new one, so Buddy also compares when the first process in the tab was started.
- The tab is found when the session records an event. After an update of Buddy, that is the next event.
- A session in tmux inside of them [jumps in tmux](#jump-to-the-pane), and not to the tab around it. In `screen`, it is the tab in which it was started, as long as it was never detached.
- After iTerm2 was quit or updated while its sessions went on, no app is above them any more. The jump then fails, although iTerm2 may show the session again, because it can have another ID there. From the next event on, such a session has no pane.
- For a Codex session, it works if Codex runs its hooks itself, as with `codex --no-daemon`. For the shared server, Buddy does not look for [the one Codex in the folder](#the-pane-of-a-codex-session) here.

### Ghostty on Hyprland

The jump selects the tab and the split of the session, and brings their window to the front, also from another workspace.

- **It needs Ghostty 1.4,** the first that tells a shell which surface it runs in. In an older one, only the text appears. `ghostty --version` says which one you have. After an update, close all windows of Ghostty and open them again.
- **It needs Hyprland.** Only the compositor can say which window shows a surface, and Buddy asks no other one. Elsewhere the jump fails and changes nothing.
- **It never picks a window by its title or its order.** Ghostty shows the surface, its window asks for attention, and Hyprland names that window. A bell in another window asks for attention too, so Buddy has Ghostty show the surface again until its window has the focus and none asks any more. If that does not come about, the jump fails. Ghostty may have selected the tab by then.
- **A split that is hidden behind a zoomed one cannot be shown,** and Ghostty does not say so. Then the jump fails, also if you go to a window of Ghostty while Buddy waits. But if a window of the same Ghostty has the focus all the time, or gets it in the first tenth of a second, Buddy takes it for the right one, although nothing changed. It can do the same with one whose bell rings meanwhile.
- In the quick terminal, the jump does not work, because Hyprland does not count it as a window. With another window of Ghostty in front, Buddy does not notice that either.
- It takes about half a second to be sure. The window is in front before that.
- `misc:focus_on_activate` can be on or off.
- If the shell of the session has ended, the jump fails. Its next event records the new place.
- A terminal that was started from Ghostty inherits its variables. Buddy looks whether the shell really is a child of Ghostty, so such a session has no pane.
- A Codex session has a pane only without its shared server, as with `codex --no-daemon`. Buddy does not look for [the one Codex in the folder](#the-pane-of-a-codex-session) here.
- On macOS, a session in Ghostty has no pane yet, [only its app](#other-terminals-on-a-mac).

### Windows Terminal

The jump selects the tab of the session and brings its window to the front, also from the taskbar. A program in a console window of its own, without Windows Terminal, works too.

- **Several tabs may have the same title,** and the title of a tab is all that Windows tells about it. So Buddy puts a mark of characters without a width at the end of the session's title, looks which tab shows it, and takes the mark away again. That takes a moment, and nobody sees it. Buddy never picks a tab because its title looks right.
- **If the mark shows on no tab, only the window comes to the front,** and the jump counts as failed. That happens if you gave the tab a name of its own, if its profile has `suppressApplicationTitle`, and for a split without the focus.
- Buddy cannot give the focus to a split. If the session is in the one that has it, the jump works.
- **A terminal that runs as administrator** can only be reached by a Buddy that does too. Otherwise the jump fails.
- Windows lets a program bring a window to the front only right after the user has used that program. A click on the desktop pet counts. If Windows says no, the jump fails and the button in the taskbar may blink.
- Other terminals, such as the one of VS Code or the window of Git Bash, do not say which window shows a session, so it has no pane. The same holds for a session that an editor or another app runs without a terminal. Neither has a session inside WSL, which the side of Windows does not see at all.
- When the tab is closed, the jump fails.

### Other terminals on a Mac

In a terminal that is not in the table, such as Wave or the one of VS Code, Buddy cannot pick the tab. But it knows the app, so a click on the [desktop pet](../desktop/README.md) brings that to the front. The pet then says which app that is, and that you have to look for the session yourself. The line above names its agent and its folder.

- **There is no list of terminals.** The hook looks which app the session runs in: the first one with a place in the Dock among the processes above it. So a new terminal works at once, and a session that an editor or another app runs without a terminal leads to that app. It was [tried in Terminal and iTerm2](tried-live.md#the-jump).
- **If no app is found, nothing comes to the front,** rather than a wrong one. That is so over SSH, and in `screen` once it was detached, because its server has then left the terminal it was started from. The same should hold for Zellij, and for a tab that iTerm2 took over from before it was restarted.
- **A terminal that you have hidden from the Dock stays behind.** Buddy cannot tell it from a helper of another app.
- If you look at a session through another app than the one it was started in, as with `screen -x` or a web terminal, that first app comes.
- **Which window comes to the front is up to the app.** With several, it can be another one than that of the session.
- An app that you closed is not started again. With two copies of one app, the system chooses which of them comes, which was not tried.
- tmux is in the table, so its sessions have a pane and no app. The terminal around it stays where it is.
- Only the desktop pet does this. In `buddy watch` and in Claude Code, only the text appears.
- For a Codex session, it works if Codex runs its hooks itself, as with `codex --no-daemon`. For the shared server, Buddy looks for [the one Codex in the folder](#the-pane-of-a-codex-session), and only for its pane. The same goes for [Hermes](#the-pane-of-a-hermes-session) from version 1.1 on.

### cmux from outside

By default, cmux only accepts commands from processes started in its own terminals. Others get `Access denied - only processes started inside cmux can connect`, so a jump from `buddy watch` in Rex fails. To allow it, choose "Automation mode" for the Socket Control Mode under Settings > Automation in cmux, or set `"automation": {"socketControlMode": "automation"}` in `~/.config/cmux/cmux.json`. **Every program of the same macOS user can then control cmux.**

cmux can also ask for a password. Its command takes it from `CMUX_SOCKET_PASSWORD` or from cmux's own settings. Buddy never reads, stores or passes on one as an argument. Without the right one, the jump fails.

## The strip

**The strip is gone.** Up to 0.5.0, `buddy strip on` let `buddy watch` open by itself in a small pane below a session in Rex and cmux. The [desktop pet](../desktop/README.md) takes its place: it shows the sessions of all agents alike, whatever terminal they run in, and takes no rows from them. For a pet beside a session, run `buddy watch` in a pane that you open yourself. [Decision 009](decisions/009-strip-beside-sessions.md#removed) has the reasons.

If strips were on when you updated, nothing opens any more. A strip that is still there closes about ten seconds after the last session beside it, or when you press `q` in it. If an agent was killed, its strip stays until the pane of the agent closes, or for 12 hours. To close all of them at once, delete the file `strip-on` in the [data directory](architecture.md#data-directory).

The commands `buddy strip` and `buddy watch --strip` are gone too, so take `buddy strip on` out of a script that sets up your computer. Buddy no longer reads `strip-on`, `strips.json` and `strips.lock`, so you can delete all three. An older Buddy that is still installed opens strips as long as `strip-on` is there.

## One line for a status line

`buddy line` prints how many sessions wait for you, have finished and work, for places where no pet can be drawn:

```text
2 waiting · 1 finished · 3 working
```

- A count of zero is left out. If all are zero, it says `nothing waiting`.
- The counts follow the rules of the views. A session waits until it goes on, also after its bottle was opened. A finished one counts until its bottle is opened. Both [expire](domain-model.md#state) after 12 hours, and work after 10 minutes without an event.
- **It counts all sessions**, on all devices that sync. It does not know which session it is shown in. So inside Claude Code, it also counts the finished bottle of that session, which [the mod](#open-a-bottle) leaves out. The mod also gets at most 200 bottles, so with more than that, `buddy line` can count more finished ones.
- **If part of the logs cannot be read**, the line ends in `some logs unread`, as in `nothing waiting · some logs unread`. Nothing goes to stderr, because a shell prompt would show that every time. `buddy status` [says more](recovery.md#a-log-cannot-be-read).
- **An empty place always means a fault.** If the data directory cannot be worked out or read, also because it is [a link to a disk that is not connected](recovery.md#a-log-cannot-be-read), there is an error on stderr, no line, and exit code 1. One that is not there yet is no fault.
- It prints no names from the logs, no color and no JSON. For programs, there are [`buddy frames`](integration-reference.md#the-stream) and [`buddy status --json`](domain-model.md#the-buddy).
- It writes no files and starts no sync. Events of other devices arrive only while something else [syncs](sync.md#syncing-by-itself), such as an open view.
- It reads all logs each time. That took 2 ms with a few events and 88 ms with 100,000, on a Mac mini.

### In a shell prompt

Tried on macOS with zsh 5.9 and bash 3.2, typed into shells without any other settings. For zsh, in `~/.zshrc`:

```sh
setopt prompt_subst
PROMPT='$(buddy line) %# '
```

For bash, in `~/.bashrc`:

```sh
PS1='$(buddy line) \$ '
```

The single quotes matter. With double quotes, the line is worked out once and never changes. Each prompt waits for the command, and a prompt that is already there does not change.

### In the status line of Claude Code

[Tried](tried-live.md#one-line) in Claude Code 2.1.358 on macOS. In `settings.json` of Claude Code:

```json
{
  "statusLine": {
    "type": "command",
    "command": "buddy line",
    "refreshInterval": 5
  }
}
```

By [its documentation](https://code.claude.com/docs/en/statusline), Claude Code runs the command at events of its own session, and these can stop while that session is idle, which is just when others may wait. So the entry needs `refreshInterval`, in seconds and at least 1. The line stays blank in a folder that is not trusted, after an exit code other than 0 and without output. If you have a status line already, this entry takes its place.

### The limits of Claude Code

Claude Code tells the command of its status line how much of the 5-hour and the weekly limit is used up. `buddy usage --tee` in front of that command notes it, and the menu of the [desktop pet](../desktop/README.md) shows it. [Decision 024](decisions/024-the-limits-of-claude-code.md) explains the design. **Your status line stays as it is**, because everything is passed on, as long as Claude Code finds a `buddy` that has `buddy usage`. Without one, the command behind it gets no input. So take `buddy usage --tee | ` out again before you remove Buddy. With `buddy line` it is:

```json
{
  "statusLine": {
    "type": "command",
    "command": "buddy usage --tee | buddy line",
    "refreshInterval": 5
  }
}
```

If you have another one, put `buddy usage --tee | ` in front of its command, as in `buddy usage --tee | ~/.claude/statusline.sh`. A command that is more than one goes into parentheses.

`buddy usage` prints what is known:

```text
Claude usage: 5 hours 24% · week 41% · 3m ago
```

- **The end says how old the numbers are.** They come with each answer that Claude Code gets on this device. What you use elsewhere meanwhile, on another device or in the Claude app, shows with the next answer here.
- A limit that has reset since is left out until the next answer. If nothing is known, `buddy usage` says so, and the menu has no such line.
- By [its documentation](https://code.claude.com/docs/en/statusline), Claude Code tells the limits only with a Claude subscription, and only after the first answer of a session.
- Nothing is asked over the network, and no token or file of Claude Code is read. `usage.json` in the [data directory](architecture.md#data-directory) holds the numbers. It does not sync.
- If the note fails, for example because the data directory cannot be written, the status line still gets everything. The reason is on stderr. The status line waits for the note, which takes a few milliseconds, or longer if the data directory is on a slow disk.
- With two accounts at the same time, the line shows whichever got an answer last.
- On Windows, the command is made for Git Bash, which Claude Code uses there if it is installed. Without it, Claude Code takes PowerShell, whose pipe can change letters outside ASCII. That is not tried.

Not tried yet in a real Claude Code.

### In tmux

Not tried yet. In `~/.tmux.conf`:

```text
set -g status-right-length 80
set -g status-right '#(/full/path/to/buddy line)'
```

By [its manual](https://man.openbsd.org/tmux.1), tmux shows 40 columns there unless told otherwise, and the longest lines need more. It is drawn anew every 15 seconds. The command runs with `/bin/sh` and the global environment of tmux, so give the full path if `buddy` is not in that `PATH`. This replaces whatever `status-right` shows now.

## Only the tests that failed

`buddy run test-failures` reads the output of `cargo test` and prints the counts and each failure, with its place and message. It is for an agent that should not have to read hundreds of lines, and for anybody else who does not want to:

```sh
set -o pipefail
cargo test --no-fail-fast 2>&1 | buddy run test-failures
```

- **`set -o pipefail`** makes bash and zsh report a failure of cargo too. Without it, the shell only sees the exit code of Buddy.
- Keep `2>&1`. Cargo writes compiler errors, the names of the test binaries and its own word that a target failed to stderr. Without them, a run without failures gets no answer. The same holds with `-q`, `--show-output` or `--nocapture`.
- **Keep `--no-fail-fast`.** It shows the failures of all binaries at once. Without it, cargo stops at the first one that has any, and the answer says so. In [trials](skills.md#whole-tasks) with failures in several binaries, an agent told to use the skill needed 15 requests without the option and 8 with it in the larger project, and 9 and 6 in the smaller one. These are two measurements with different prompts.
- The exit code is 0 if nothing failed, 1 if something failed or did not compile, and 2 if there is no answer, for example because the output was cut off or holds a line that a good run does not have.
- **On exit code 2**, stderr says why there is no answer. `${PIPESTATUS[0]}` in bash or `${pipestatus[1]}` in zsh, right after the pipe, is the exit code of cargo and tells whether the tests passed, if only one cargo ran in the pipe. Give each `cargo test` a pipe of its own, because of several only the last one counts. `pipefail` alone shows 2 for a good and for a failed run then. If a command may not read these variables, run the tests once more without the pipe and read the exit code of that command. In 10 trials with Claude Code 2.1.358, an agent tried once each to read them, and [the host denied it each time](skills.md#when-it-refuses).
- `--json` gives the same for a program.
- **What is left out is gone**, because Buddy keeps nothing. Run the test again without the pipe to see all it printed.
- It works without hooks, without a Buddy and in any directory. No agent is told about it. If yours should use it, give it the command above in its instructions. In Claude Code, allowing `Bash(cargo test:*)` and `Bash(buddy run:*)` was enough for the pipe, tried without `set -o pipefail`.
- **What it brings an agent** is a short answer with every failure named, or a refusal. [Measured over whole tasks](skills.md#whole-tasks), that meant fewer test runs than the agent needed on its own, and a smaller context. That was one model and two small made-up projects, and the smaller one was measured only with the first version of the answer, which was about 7 % shorter there. The answer has at most 8000 bytes, because Claude Code [cut longer results of failed commands](skills.md#what-the-agent-did) down to 10,000 characters in the trials.

[Skills](skills.md#first-skill--test-failures) has the format, the limits and what it does not understand. Tried on macOS with zsh 5.9 and bash 3.2, and by an agent in Claude Code.

**For Python**, the same command reads the output of pytest:

```sh
pytest 2>&1 | buddy run test-failures
```

Use it without `-x`, `-s`, `-qq` and `-rA`. pytest-cov is read too, and a coverage below `--cov-fail-under` counts as a failure. With another plugin that adds a section to the output, a run without failures gets no answer (exit code 2), and failures are read. [Skills](skills.md#the-output-of-pytest) says which options are read. This format is not measured with an agent.

## A command for your agent

If a repository has a [recipe](skills.md#recipes-in-the-terminal) and you have learned it, an agent needs one short command, without a pipe and without a shell variable:

```sh
buddy run unit-tests
```

1. Put the definition into the repository, as `.buddy/skills/unit-tests.json`:

   ```json
   {
     "v": 1,
     "id": "unit-tests",
     "command": ["cargo", "test", "--no-fail-fast"],
     "reducer": "test-failures"
   }
   ```

2. Run `buddy learn unit-tests` in a terminal, in that repository. It shows what will run and asks. An agent cannot do this step for you, and each device and each clone needs it once.
3. Tell the agent in its instructions, for example: "Run the tests with `buddy run unit-tests`. Exit code 0 means that all passed, 1 that something failed, and anything else that there is no result: read stderr. The answer is short already, so read all of it, without `tail` or `head`."

- **Keep the last sentence.** In trials with 15 failures, 5 of 10 agents without it cut the answer with `tail`: 2 of 5 [when the names stood at the top](skills.md#recipe-against-pipe) and 3 of 5 [with the names at the end](skills.md#after-the-fix). With the sentence and the names at the end, none of 5 did. That can be chance: 5 of 10 against 0 of 5 comes about roughly 8 times in 100 without any effect (Fisher's exact test, one-sided). An answer cut with `tail` [usually still has the names and the counts](skills.md#cut-by-the-reader), but not the reason of each failure.
- **Let the agent call it alone, or as the last command of a call.** If the output of another command follows, the host may [cut the middle out of both together](skills.md#cut-by-the-reader), and names with it. This advice was not tried with agents.
- For Python, the command can be `["uv", "run", "pytest"]` or `["./.venv/bin/pytest"]`. [Others are refused](skills.md#what-an-approval-is).
- The [exit codes](skills.md#what-a-run-does) are there without `pipefail`, and 0 also needs the exit code 0 of the command itself.
- **Allowing `buddy run` for good in your agent allows every recipe you have learned or will learn**, wherever it is called, and the environment the agent gives it. Allow the whole command with its name instead, such as `Bash(buddy run unit-tests)` in Claude Code. In [10 trials](skills.md#recipe-against-pipe) that rule was enough for the tests.
- **Its time limit is 10 minutes** if the definition names none. A host can have a shorter one for a command.
- It writes nothing, but the command can write whatever it wants, as when you run it yourself. In a sandbox that keeps Buddy from its data directory, it ends with 3.
- Tried with an agent in Claude Code on macOS, and not on Windows, where recipes are refused.

## Inside Claude Code

A mod is a plugin whose code draws in Claude Code's own interface. Buddy's lives in `claude-mod/`. [Decision 005](decisions/005-pet-inside-claude-code.md) explains the design. It shows what the hooks of [every connected agent](../README.md#where-it-works) recorded, so without the hook entries the pet never waves.

Install the binary first, then the mod, at the prompt of a terminal session:

```text
/plugin install buddy --marketplace JinyangWang27/buddy
```

Every Claude Code config directory needs its own install. To try a checkout without installing, run `claude --plugin-dir /path/to/buddy/claude-mod`.

| Where | What it shows |
| --- | --- |
| Band above the prompt | The pet and one line per unopened bottle, waiting ones first and in bold, then the latest finished ones. What does not fit is counted as `+2 more`. In the rows that are left, [your notes](#take-a-note) stand below their bottles, and those of the session itself at the end. The finished bottle of the session itself is left out. Without bottles, it says how many sessions wait and work. The [level](#the-level) stands beside the button. |
| Side pane, with `/pet` | The same at double size if there is room, and the level with the XP. Fullscreen terminals from 110 columns dock it beside the chat, others place it above the prompt. |

- `/pet-band` hides the band or shows it again. Later sessions keep the choice, and sessions that already run follow within about three seconds.
- `/pet-picture` hides only the picture above the prompt in terminals, or shows it again, and holds for other sessions in the same way. The band is then the one line of text it also has without room: the name, how many sessions wait, have finished and work, how many notes this session has, the level and the button. Which sessions these are is no longer listed there, but still in the pane. The desktop app, VS Code, mobile apps and the pane stay as they are. While `/pet-band` hides the whole band, the choice is saved and counts once the band is back.
- The band becomes one line of text when the pet and 12 columns of text beside it do not fit. For a species that is below 8 rows or 34 columns. [Your own pet](#your-own-pet) takes 10 rows if there is room, else 8, and as many columns as its shape needs at that height. Outside fullscreen, that already happens in terminals with fewer than 16 rows. It gives way to Claude Code's surveys.
- VS Code and mobile apps get one line of text.
- The desktop app gets the same line, with [the pet as a picture](#the-desktop-app) to its left. In the pane, a larger one stands above the text.
- The one line of the band starts with the name of the [hatched Buddy](domain-model.md#the-buddy), or `Buddy` without one. A long name is cut to at most 12 columns, and to 5 where the text needs the room. The pane has the whole name as its title, which Claude Code draws only while more than one pane is open.
- Three options in `/config` set the program (`buddy`), the species (`hatched`) and the ID of [your own pet](#your-own-pet) (empty). The last two hold only for Claude Code. As they are by default, the mod follows [`buddy look`](#one-look-for-every-view) like every other view.

**Which pet appears** Your own pet comes first, if the option names one. Then comes the species set in `/config`. A program from before the dragon does not know that choice. Until you update it, the mod shows the pet as with `hatched`. With `hatched`, the default, it is what [`buddy look`](#one-look-for-every-view) says. Without that, it is [your own pet if there is exactly one](#your-own-pet), else the species of the hatched Buddy, or `sprout` without one.

### Update the mod

The mod has no version number of its own, so every commit to this repository counts as a new version. Claude Code does not fetch it by itself unless you turn on auto-update for the marketplace under `/plugin`. To update by hand:

```sh
claude plugin marketplace update buddy
claude plugin update buddy@buddy
```

Then type `/reload-plugins` in sessions that are open, or start them again. Update the program too. A newer program with an older mod works, and so does the other way round, but each then shows only what both know.

### Open a bottle

`/pet-open` and the button `[ Open ]` do what Enter does in `buddy watch`. They open the most urgent bottle, which then disappears everywhere, and go to its session's [pane](#jump-to-the-pane). The answer says which bottle it was and where it went, or why it did not jump. The command answers in the transcript, the button with a toast. If the pane was [inferred](#the-pane-of-a-codex-session), the answer calls it guessed.

- The button is there while a bottle is unopened or a session still waits. It takes one line from the bottles.
- In a fullscreen terminal, click it. Everywhere in the terminal, `ctrl+x tab` moves the keys to the band or the pane, then Enter or `o` presses it. Outside fullscreen, Claude Code does not read the mouse.
- The desktop app, VS Code and mobile apps get the button too. The jump happens on the machine that runs the session.
- The session you are in does not show its own finished bottle, because you have just read that reply. Opening from that session leaves it out as well. Other sessions and `buddy watch` still have it. If the session itself waits for you, it says so like any other.
- With every bottle opened, it goes to a session that still waits. Used again within a minute, it moves on to the next one.
- A single bottle cannot be chosen yet.

### Take a note

`/pet-note check the lock file` adds the text to [your notes file](notes.md), as `buddy note` does, with the folder and the name of the session if they are known. The answer says where it went.

- **It also runs while Claude works.** The note is in the file at once, but Claude Code shows the answer only after the turn.
- **In a trial, the note was not sent to Claude,** and the transcript showed only `/pet-note`. There is one exception: whenever the note may not have been written, the answer gives you the text back, and Claude reads that answer if you typed the command during a turn. [What was tried](notes.md#what-was-tried) is Claude Code 2.1.358 in a terminal on macOS, with a script in place of the model, and not the desktop app or VS Code.
- `buddy notes` in a terminal says where notes go, and `buddy notes --folder PATH` chooses a folder.
- **It [comes back](notes.md#a-note-that-comes-back) with the next bottle of the session.** Its first line shows below that bottle in the band and the pane of your other sessions, as `note: check the lock file`, and behind the answer of `/pet-open`. In `buddy watch`, Enter shows it behind the text of the bottle.
- **In the session itself, it shows after the turn** and until the session goes on. Where the band has only one line, that ends in `· 1 note`. Bottles come first, so in a small band a note may have no room.
- **`/pet-note-done` ends all notes of the session** and says how many. They stay in your file. Otherwise a note ends once you have opened a finished bottle of the session and gone on there, and [after seven days at the latest](notes.md#a-note-that-comes-back). If you never leave the session, it shows after every turn until then.

### The level

The band shows the [level](progression.md) and a bar of the way to the next one, as `Lv 6 ▰▱▱▱▱▱▱▱`. The pane adds the XP, as `1610 XP, 490 more for level 7`.

- In the band, it stands to the right of the button, or below the one line there is without bottles. The band never gets higher for it, and no bottle loses its line. If the row is too short, the bar goes first, then [the mark of an evolution](#evolve-the-buddy), then the level. The one-line form shows it before the button if there is room, a collapsed band does not.
- In the pane, it takes the rows below the bottles and the button, with the title of the [form](evolution.md#the-forms) as the last one, such as `Evolved`. If there are too few rows, the title goes first, then the XP, then the level.
- On the desktop app, VS Code and mobile apps, the pane has a progress bar in place of the characters.
- When the level rises, `Level 7!` stands in its place for ten seconds, in the color for success. At a [milestone](progression.md#a-form), it is `Level 30 · First Ascension ready`, and without room for the name `Level 30! ✦`. Where no evolution is ready, `ready` and `✦` are missing. Bottles and the waving pet stay as they are. See [the moment](progression.md#where-it-shows).
- `/pet-band` hides it with the band. `/pet-picture` leaves it in the line of text.

### Evolve the Buddy

From level 10 on, some levels make [an evolution](evolution.md#ready-and-evolved) ready. It never comes by itself: you start it.

- **A `✦` stands behind the level while one is ready,** as in `Lv 10 ✦ ▰▰▱▱▱▱▱▱`, in the band and the pane. It does not move.
- **`/pet-evolve` does the next one,** as [`buddy evolve`](evolution.md#evolve) does, and answers with what that says, also why if nothing is ready. If several are ready, each takes a `/pet-evolve` of its own. It takes nothing behind it. Typed while Claude works, it runs after the turn.
- **The name of the evolution stands in the place of the level for ten seconds,** such as `First Ascension`, in every open session on this device, also if you started it elsewhere on the device. The pane then has the title of the new form. No picture or effect plays here. Those are for the [desktop pet](../desktop/README.md).
- **With a `buddy` from before evolutions,** there is no mark and no title, and `/pet-evolve` says that it did not work.

### Your own pet

A pet lives in `pets/<id>/` in the [data directory](architecture.md#data-directory), as `pet.json` and a sprite sheet. The ID is the name of the folder, up to 64 letters, digits, `-` and `_`. [`buddy pet add`](#add-a-pet) makes it. [Decision 006](decisions/006-your-own-pet.md) explains the design.

**Which pet is drawn** `buddy watch` and `buddy frames` decide alike. The first that applies counts:

1. The pet that `--pet ID` names. In the mod, that is the option "Your own pet".
2. The species that `--species` names. In the mod, that is the option "Species".
3. The [look of this device](#one-look-for-every-view), if `buddy look` has set one.
4. Your own pet, if exactly one in `pets/` can be read.
5. The species of the hatched Buddy, else `sprout`.

If the pet that `--pet` or the look names cannot be read, a species stands in for it, and never another pet: that of `--species`, else that of the look, else point 5. With several pets and no choice, a species is drawn.

`buddy status` tells which pet is drawn if a view is asked for nothing, and why it is not your own. `buddy watch` writes that reason to stderr after you leave the view, or at once if its output is no terminal. `buddy frames` sends a notice only about a pet or a look that was chosen. The pets are read when a view starts, when the look changes and when the [form](evolution.md#a-sheet-for-a-form) that is drawn has another sheet, so a new one appears in views that open later, or once you choose it.

#### One look for every view

`buddy look` chooses once for every view on this device: `buddy watch`, the mod and the [desktop pet](../desktop/README.md#change-the-pet), whose menu runs it too. [Decision 021](decisions/021-one-look-per-device.md) explains the design.

| Command | What the views draw |
| --- | --- |
| `buddy look --pet ID` | This pet of your own. If it cannot be read, the command says why, ends with 1 and changes nothing. |
| `buddy look --species SPECIES` | This species, whichever hatched and whatever is in `pets/` |
| `buddy look --hatched` | The species of the hatched Buddy, also beside a pet of your own |
| `buddy look --reset` | What they drew before the first `buddy look`: points 4 and 5 above |
| `buddy look` | Changes nothing and prints the choice |

`buddy look --form KEY` shows [a form that the Buddy has evolved to](evolution.md#choose-a-form), and `--form latest` the one that it has. `buddy look --effects off` and `on` are about [the effects around the pet](evolution.md#the-effects). Neither changes which pet is drawn, but a species [looks different by its form](evolution.md#the-art-of-the-species). They hold for whatever is drawn, also in a view with a choice of its own, and no command above changes them. `buddy watch` and the pet on the desktop draw effects, and `Form` and `Effects` in the menu of that pet run these commands.

- **It is only a look.** The name, the species of the Buddy, the level and the other devices stay as they are. `buddy status` then leaves the species out of the name and says ``Drawn as the dragon, which `buddy look` chose``.
- Views that are open follow within about half a second, and so do Claude Code sessions. They also read a pet again if you choose the same one again, so do that after you have changed its files. Those that a version from before `buddy look` started have to be started again.
- A view with a choice of its own keeps it: one that was started with `--species` or `--pet`, and the mod if "Species" or "Your own pet" is set in `/config`. So if Claude Code does not follow, set "Species" to `hatched` and empty "Your own pet".
- If `look.json` in the data directory is damaged, a link or no file, or a newer version wrote it, the species of the Buddy is drawn and the reason is told as for a pet that cannot be read. Any of the commands above that change the look replaces it. Only a folder with that name you have to remove yourself.

#### Add a pet

`buddy pet add FILE` copies a pet into `pets/<id>/` and then does the same as `buddy look --pet ID`. `FILE` is a sprite sheet, or a folder with a `pet.json` that names one, such as a pet from Codex. It stays as it is. If you have none, [an agent can make one](make-a-pet.md).

- **The sheet is checked first,** by the same rules as when it is drawn. If it is refused, the command says why, ends with 1 and changes nothing.
- **The ID** is the name of the file or folder. Whatever an ID cannot have becomes a hyphen, so `Levey (1).png` becomes `Levey-1`. If nothing is left, it is `my-pet`. `--id ID` sets another one.
- **Two files are written:** the sheet, unchanged, as `spritesheet.png` or `spritesheet.webp`, and a `pet.json` that names it. Nothing else is taken over from a folder.
- **A pet with this ID is only replaced after a yes** in a terminal, or with `--yes`. Without a terminal and without `--yes`, the command ends with 1 and changes nothing. Other files in its folder stay, also an old sheet with another name. The new `pet.json` keeps the `forms` and the `aura` of the old one. If the pet has the same sheet already, nothing is written and nothing is asked.
- **`buddy pet add FILE --id ID --form KEY`** adds [a sheet for one form](evolution.md#a-sheet-for-a-form) to a pet that is there, as `<key>.png` or `<key>.webp`, such as `evolved.png`. It asks before it replaces a file, and never replaces the main sheet or that of another form.

#### The files of a pet

Of `pet.json`, Buddy needs only `spritesheetPath`, a path inside the folder, as in `{ "spritesheetPath": "spritesheet.png" }`. Two more fields are optional: `forms` names [more sheets](evolution.md#a-sheet-for-a-form), by the key of the form from which each shows, and `aura` [the color of the effects](evolution.md#the-color-of-its-effects). Whoever makes the folder by hand runs `buddy look --pet ID` afterwards. The sheet is a PNG or a lossless WebP, 1536 pixels wide, with a transparent background and 9 to 17 rows of 208 pixels. Each row holds up to 8 frames of 192 pixels and ends at its first empty one.

It waits, naps, reviews, runs or idles with your sessions. The reference tells [which row of the sheet shows when](integration-reference.md#rows-of-a-sprite-sheet).

- If the pet named in the option of the mod or by `buddy look` cannot be read, a species appears, and a line beside it says why. Where the whole line does not fit, only the reason is shown. The one-line form of the band leaves it out. The pet is read when the stream starts and when the look changes. To try again, run `buddy look --pet` again, or change an option or start a new session if the option names it.
- Where Claude Code can draw images, the pet is a picture, elsewhere a mosaic of block characters of the same size. The types name kitty, Ghostty and, in fullscreen, iTerm2 3.5. In Rex, Claude Code 2.1.357 draws no images. tmux needs `allow-passthrough` and `focus-events`.

#### In `buddy watch`

A pet of your own is a real image there if the terminal says that it can show images. Else it is drawn in blocks, two pixels to a cell. [Decision 030](decisions/030-images-in-the-live-view.md) explains the design.

| Terminal | The pet |
| --- | --- |
| Ghostty, kitty, Konsole | An image, [as tried](tried-live.md#a-pet-of-your-own-in-buddy-watch) |
| iTerm2 3.6 | Should be an image, by its source. Nobody has tried it. |
| cmux on macOS | An image, [as tried](tried-live.md#a-pet-of-your-own-in-buddy-watch) |
| Rex | An image if it answers as Ghostty does, whose code it is said to use. Nobody has tried it. |
| tmux and screen, whatever they run in | Blocks |
| Terminal.app, Windows Terminal | Blocks |

- `buddy watch --blocks` draws blocks in every terminal.
- In blocks, a smaller font helps: the pet has twice the pixels in each direction from 44 rows on, and three times from 66.
- The species, the beach and all on it are blocks everywhere.

### The desktop app

The desktop app shows the same pet in the same poses as the terminal, a species or [your own pet](#your-own-pet).

- The picture is up to 6 rows high in the band and up to 12 in the pane, as wide as the pet's shape needs.
- The pet never cuts the news in the band. If the news and the button do not fit beside 6 rows, the pet gets 4, and if they still do not fit, it is left out. So in a narrow window it can come and go with the length of the news. For a species beside `1 waiting for you · 1 finished · 1 working` and the button, 6 rows need 75 columns and 4 rows need 70. The name and the level do give way to the pet.
- It changes at most four times a second, because the app replaces the whole picture each time. A new pose appears within a quarter of a second. The text beside it changes at once.
- Where the app cannot draw a picture, the place stays empty and the text says everything. By the types of the mod API, that is so in a cloud session and for a remote viewer.
- If the pet named in the option or by `buddy look` cannot be read, there is no picture. The reason is shown only in the terminal. `buddy status` gives it for a pet that is not named.
