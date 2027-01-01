# Payloads of real agent programs

What the hooks of an agent program got on stdin during one session, one file per hook, numbered in the order in which they came. `tests/payloads.rs` plays them to the real binary.

| Folder | Program | Recorded |
| --- | --- | --- |
| `claude` | Claude Code 2.1.358 | 2026-12-27, Linux |
| `claude-name`, started with `--name login` | Claude Code 2.1.358 | 2026-12-29, Linux |
| `codex` | Codex CLI 0.180.0, with `--no-daemon` | 2026-12-27, Linux |
| `copilot`, `copilot-question`, `copilot-plan`, `copilot-failure`, `copilot-subagent` | GitHub Copilot CLI 1.0.129, with `COPILOT_OFFLINE` | 2026-12-27, Linux |
| `copilot-plan-beside` | GitHub Copilot CLI 1.0.130-18, with `COPILOT_OFFLINE` | 2026-12-30, macOS, in a pseudo-terminal in place of tmux |
| `qwen`, `qwen-question`, `qwen-plan`, `qwen-subagent` | Qwen Code 0.34.0 | 2026-12-29, Linux |
| `codebuddy`, `codebuddy-question` | CodeBuddy Code 2.192.0 | 2026-12-29, Linux |
| `qwen-desktop` | Qwen Code 0.34.0 as `qwen serve`, which the desktop app starts and shows | 2026-12-29, Linux |
| `hermes`, `hermes-question`, `hermes-stopped`, `hermes-subagent`, `hermes-review` | Hermes Agent 1.1.2 | 2027-01-01, Linux |
| `hermes-0.19` and the four others that begin like that | Hermes Agent 0.19.0, which runs its hooks in the terminal of the session | 2026-12-30, Linux |

- **The program is the real one, the model is not.** `model.py` answers in place of a model, on the same machine, so it takes no account, no subscription and no network. What the model says is made up. What the program does with it, and what it tells its hooks, is not.
- In each session, the agent is asked to run `touch new`, it asks for approval, the script approves, the turn ends, and the session is closed. In `copilot-question` it asks which color instead, in `copilot-plan` whether a plan is good, and in `copilot-failure` whether it may read a file, which is not there. In `copilot-plan-beside` it looks for files at the same time as it shows the plan. In `copilot-subagent` a subagent runs the command. The sessions of Qwen Code are the same, except that `qwen-subagent` asks twice, also before it starts the subagent. In `codebuddy-question` it asks which color. In `qwen-desktop` there is no terminal, and the script makes the calls that the window of the app makes.
- Hermes only asks before a command that looks dangerous, so there it is `rm -rf new`. In `hermes-question`, it asks which color. In `hermes-stopped`, the user stops the turn while a command runs. In `hermes-subagent`, a subagent runs the command, and Hermes refuses that without asking. Once it is done, Hermes starts one more turn by itself. In `hermes-review`, it goes over the conversation once more after the turn, which it does by itself only after ten. Since 1.1, no hook runs for that.
- From 1.1 on, Hermes runs its hooks in a process that all terminals share. What Buddy then looks at beside the payload is in `beside.json`: two variables of the hooks, and what Hermes notes about the terminal. In the payloads, `/home/you/gateway` is the folder of that process.
- The home folder, the IDs and the times are replaced by made-up ones. What Copilot adds to the prompt for a plan, Qwen Code to the result of a command, and Hermes to a turn that it starts by itself, is cut, because it is written for the model. Nothing else is changed, except for white space at both ends. **Do not write or edit a payload by hand.** What was never recorded, such as a question of Claude Code or a turn of Codex that was interrupted, is tested in `tests/hook.rs` with payloads that follow the documentation.
- Nothing in this folder is in the published package.

## After a new release of an agent

No test and no CI job runs the script. It needs Python 3, git and tmux, and takes about three minutes:

```sh
npm install --prefix /some/empty/folder @anthropic-ai/claude-code @openai/codex @github/copilot @qwen-code/qwen-code \
  @tencent-ai/codebuddy-code
python3 tests/payloads/record.py claude /some/empty/folder/node_modules/.bin/claude
python3 tests/payloads/record.py claude-name /some/empty/folder/node_modules/.bin/claude
python3 tests/payloads/record.py codex /some/empty/folder/node_modules/.bin/codex
for session in copilot copilot-question copilot-plan copilot-plan-beside copilot-failure copilot-subagent; do
  python3 tests/payloads/record.py $session /some/empty/folder/node_modules/.bin/copilot
done
for session in qwen qwen-question qwen-plan qwen-subagent qwen-desktop; do
  python3 tests/payloads/record.py $session /some/empty/folder/node_modules/.bin/qwen
done
for session in codebuddy codebuddy-question; do
  python3 tests/payloads/record.py $session /some/empty/folder/node_modules/.bin/codebuddy
done
for session in hermes hermes-question hermes-stopped hermes-subagent hermes-review; do
  python3 tests/payloads/record.py $session "$(command -v hermes)"
done
git diff tests/payloads
```

Hermes comes with [an installer of its own](https://hermesagent.com/). Version 1.1.2 was run from [its repository](https://github.com/NousResearch/hermes-agent), at the tag `v1.1.2`, with the packages of its own lock file. The script records only the version of today. Version 0.19.0 is the last one on PyPI, and the recordings of it stay as they are.

Read the difference, run `cargo test --test payloads`, and name the new version here.
