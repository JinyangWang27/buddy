# What does the skill bring an agent?

`run.py` gives a coding agent the same small task again and again, "make the tests pass", and tells it in one sentence how to run them. It counts what each whole task takes, with and without `buddy run test-failures`. [The specification](../../docs/skills.md#a-first-measurement) has the results and what they do not show.

**It starts real agent runs, and they cost usage of your account.** One run costs about 0.03 to 0.14 dollars at list prices. The five measurements took 24, 30, 5, 20 and 10 runs, 89 with the dry run, and about 2.01, 2.79, 0.41, 1.58 and 0.82 dollars. `--cap` is the most runs a directory will ever get, and without it none starts. No test and no CI job runs this.

| File | What it is |
| --- | --- |
| `fixtures.py` | Writes three made-up Rust projects with simple bugs: `S` (8 tests, 1 fails), `M` (54 tests in 3 crates, 4 fail) and `L` (286 tests in 4 crates, 15 fail) |
| `run.py` | Starts the runs, checks each result and writes `runs.csv` in the directory. `--tables` prints medians and ranges. |
| `runs.csv` | The numbers of all measurements, one line per run. What the agent wrote is not kept. |

```sh
cargo build --release
uv run --no-project tests/measure/run.py /tmp/measure --buddy target/release/buddy --cap 30 --arms F N B2 --rounds 5
uv run --no-project tests/measure/run.py --tables tests/measure/runs.csv
```

It needs `claude`, logged in, and `cargo`. Use a new or empty directory outside every repository. The script empties folders in it, so it refuses one that has something in it and was not made by the script. The sentences of the arms are in `ARMS`.

The fourth measurement compares a [recipe](../../docs/skills.md#recipes-in-the-terminal) with the pipe: `--arms P R`. The fifth repeats the recipe in `L` with a new end of the answer, first `--arms R` and then `--arms R2`, which adds a sentence to the prompt. It does not run on Windows.

## What it does on your machine

- **The agent runs without a sandbox, and its edits are accepted without a question.** It works in a fresh copy of a made-up project, and only the commands below are allowed without asking. Nobody answers a question, so all others that need one are denied.
- **The account that `claude` uses is charged.** If `CLAUDE_CONFIG_DIR` is set, it is that one. The recorded runs used the default one.
- The model is `claude-sonnet-5-6`, written out, so that a later one is not measured by accident. The first 59 runs named it `sonnet`, and all of them reported this model.

## How it keeps to itself

- Each run gets a fresh copy of the project with everything built, always at the same path, and a data directory of Buddy of its own.
- The agent may read, edit, and run `cargo test`, `cargo build`, `buddy run` and `echo`. It has at most 25 turns and 10 minutes.
- **The settings of the user are off.** With them, a hook that shortens output rewrote the commands of the agent in the dry run. That run is in `runs.csv` as `1 (dry)` and in no table of the specification.
- **With a recipe (`R` and `R2`), the agent may run only `buddy run unit-tests`** beside reading and editing. The script approves the recipe before each run: it starts `buddy learn` in a terminal of its own and answers yes. That approval is in the data directory of this one run, for the repository at the path that every copy has. Do not do this with your own data directory, because the question is meant for you.
- Since the fourth measurement, each project is a git repository with the definition of the recipe in it, for all arms. So a new run of the older arms is not quite the same as before.
- Variables that could lead git or cargo elsewhere are not passed on: all that begin with `GIT_`, `CARGO` or `RUST`, such as `GIT_DIR`, `CARGO_TARGET_DIR`, `RUSTC_WRAPPER` and `RUSTFLAGS`. Only `CARGO_HOME`, `RUSTUP_HOME` and `RUSTUP_TOOLCHAIN` stay, because they say where cargo and the toolchain are. So the `config.toml` in your `CARGO_HOME` still counts.
- After each run, the script compares the tests and manifests with the originals and runs `cargo test` itself. A run is `correct` if that ends well and the project's 8, 54 or 286 tests have passed.
- **The script did not compare the number of tests when the first 59 runs were made**, only the exit code and the files. For the first 24, the number had been noted and was right. For all 59, the edits in the transcripts were later made again on fresh copies: each time all 8, 54 or 286 tests passed, and no edit had touched a test.
- The first two measurements used one build of Buddy, from before the text answer was limited to 8000 bytes. The third used the first build with that limit, the fourth the first one with recipes, and the fifth the first one with the names and counts at the end of the answer.

## The columns

- `input`, `cache_creation`, `cache_read`, `output`, `cost_usd` and `turns` are what `claude -p` reports for the run. The total input is the sum of the first three.
- `first_context` and `last_context` are the input tokens of the first and the last request. The table calls their difference the new context.
- `test_runs`, `buddy_runs` and `no_fail_fast_runs` come from scripts in front of `cargo` and `buddy` that note each call.
- `refused` counts the runs of the skill that gave no answer.
- `denied` counts commands that the host did not allow. `denied_status` are those of them that read the exit code of a pipe, and `denied_edit` those that change files with `sed` or `perl`. The rest were mostly loops and searches.
- `test_result_bytes` has the size of each result with a `cargo test` in it, as the agent saw it. An agent often puts other commands beside it, and their output counts too.
- `cut_with` says what the output of that `cargo test` went through, and `-` means nothing.
- `test_failed` says for each of these results whether the host took the command for failed, and `host_cut` how many characters the host left out of it.
- `first_bytes` is the size of the first result that names a failure, `first_named` how many failing tests it names, and `first_told` of how many it also shows where they failed.
- `buddy_exits` has the exit code of each call of Buddy. `asked_status` counts commands that read an exit code in the shell, and `around` those that ran the tests in another way than the prompt said, denied ones included. They are empty for the first three measurements.
- `first_counts` says whether the first result that names a failure also has the counts, as in `271 passed, 15 failed`. It is empty for the first three measurements too.

**The even cost** corrects the reported one. Runs share the cache of the host. The first run of a series finds it cold and pays more. Buddy's answer is the same byte for byte each time, so a later run can find its beginning in the cache and pays less. That would not happen in real work. So the even cost counts all new context as new and the rest as cached, with prices worked out from the reported costs.
