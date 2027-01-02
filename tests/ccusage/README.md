# What ccusage answers

`daily.json`, the `day-*.json` and `version.txt` are the answers of a real [ccusage](https://github.com/ccusage/ccusage) 20.1.8, recorded on 2027-01-02 on Linux, without a network. `tests/tokens.rs` has a stand-in give them to the real binary of Buddy.

- **The sessions are made up.** `home/` holds them: two of Claude Code, of which one goes past midnight in UTC, one of Codex and one of Qwen Code. Nothing in them comes from a real session. Never put one here.
- **`question.txt` is what Buddy asks**, in one line, and `question-day.txt` what it asks for a single day with its sessions, which `day-2026-12-31.json` and the two like it answer. The test fails if Buddy asks for anything else, and the script below asks the same.
- The session of Qwen Code has 60 tokens of reasoning that are in its total and in none of the four parts.
- Claude Code writes an answer in several lines with the same numbers, as here. Each counts once.
- Nothing in this folder is in the published package.

**After a new release of ccusage**, or a change of the question, record the answers anew and look at the difference. No test and no CI job does that.

```sh
npm install --prefix /some/empty/folder ccusage
sh tests/ccusage/record.sh /some/empty/folder/node_modules/.bin/ccusage
```
