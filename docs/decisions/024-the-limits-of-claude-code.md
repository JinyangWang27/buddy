# 024 — The limits of Claude Code, from its status line

**Status** Accepted.

Whoever runs several sessions wants to see how much of the 5-hour and the weekly limit is left, and the desktop pet is where they look. Claude Code gives these numbers to one place only: the command of its status line gets them on stdin, as `rate_limits`, by [its documentation](https://code.claude.com/docs/en/statusline).

## Decision

**`buddy usage --tee` stands in front of the command of the status line.** It passes on what it reads, byte for byte, and notes the limits. So a user keeps whatever status line they have, and `buddy line` stays as it was: it reads no input and writes no file. A shell prompt runs it too, and there it would wait for input that never comes.

- **It is set up by hand.** Claude Code has one status line, and it belongs to the user. `buddy connect` does not touch it.
- **It asks nobody.** No request to Anthropic, no token, and no file of Claude Code is read. What Claude Code does not say, Buddy does not know.
- **The note is `usage.json` in the data directory** and never leaves the device. The limits belong to an account and not to the work, so they are no events. The file holds the numbers, when they came and the ID of the session, and nothing else of the input.
- **A session that repeats itself does not count.** Claude Code runs the command again and again, also for an idle session, which then still has the numbers of its last answer. So the last report of each of the 20 latest sessions is kept, and only another one than that is news. Of all news, the latest holds. The first report of a session may be an old one as well, as right after the setup. If less is used in it of the same window than the latest report says, or its window is an earlier one, it does not count either. "The highest number holds" was not chosen: a limit can be reset early, and the user can change the account. With two accounts at the same time, the line shows whichever got an answer last.
- **The line tells its age**, as `Claude usage: 5 hours 24% · week 41% · 3m ago`, since the numbers are only as new as the last answer of a session on this device. A window that has reset since is left out. Without any, there is no line.

## What was not chosen

- **`buddy line` that reads the input itself.** It could not stand beside another status line, and would do one thing in a prompt and another in Claude Code.
- **A line of the stream.** Only the menu of the desktop pet shows the limits, and the app asks `buddy status --json` once a minute, and when the cursor comes near the menu. The stream would send them to every Claude Code session as well.
- **The spend limit** of a gateway, which the input may hold too. Nobody has asked for it.
