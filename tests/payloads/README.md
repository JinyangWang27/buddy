# Payloads of real agent programs

What the hooks of an agent program got on stdin during one session, one file per hook, numbered in the order in which they came. `tests/payloads.rs` plays them to the real binary.

| Folder | Program | Recorded |
| --- | --- | --- |
| `claude` | Claude Code 2.1.358 | 2026-12-27, Linux |
| `codex` | Codex CLI 0.180.0, with `--no-daemon` | 2026-12-27, Linux |

- **The program is the real one, the model is not.** `model.py` answers in place of a model, on the same machine, so it takes no account, no subscription and no network. What the model says is made up. What the program does with it, and what it tells its hooks, is not.
- In each session, the agent is asked to run `touch new`, it asks for approval, the script approves, the turn ends, and the session is closed.
- The home folder, the IDs and the times are replaced by made-up ones. Nothing else is changed, except for white space at both ends. **Do not write or edit a payload by hand.** What was never recorded, such as a question of the agent or a turn that was interrupted, is tested in `tests/hook.rs` with payloads that follow the documentation.
- Nothing in this folder is in the published package.

## After a new release of an agent

No test and no CI job runs the script. It needs Linux, Python 3, git and tmux, and takes about half a minute:

```sh
npm install --prefix /some/empty/folder @anthropic-ai/claude-code @openai/codex
python3 tests/payloads/record.py claude /some/empty/folder/node_modules/.bin/claude
python3 tests/payloads/record.py codex /some/empty/folder/node_modules/.bin/codex
git diff tests/payloads
```

Read the difference, run `cargo test --test payloads`, and name the new version here.
