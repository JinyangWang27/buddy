# What does the skill bring an agent?

`run.py` gives a coding agent the same small task again and again, "make the tests pass", and tells it in one sentence how to run them. It counts what each whole task takes, with and without `buddy run test-failures`. [The specification](../../docs/skills.md#a-first-measurement) has the results and what they do not show.

**It starts real agent runs, and they cost usage of your account.** One run costs about 0.03 to 0.13 dollars at list prices. The three measurements took 24, 30 and 5 runs, about 2.01, 2.79 and 0.41 dollars. `--cap` is the most runs a directory will ever get, and without it none starts. No test and no CI job runs this.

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

It needs `claude`, logged in, and `cargo`. Use a directory outside every repository. The sentences of the arms are in `ARMS`.

## How it keeps to itself

- Each run gets a fresh copy of the project with everything built, always at the same path, and a data directory of Buddy of its own.
- The agent may read, edit, and run `cargo test`, `cargo build`, `buddy run` and `echo`. It has at most 25 turns and 10 minutes.
- **The settings of the user are off.** With them, a hook that shortens output rewrote the commands of the agent in the dry run. That run is in `runs.csv` as `1 (dry)` and in no table of the specification.
- After each run, the script compares the tests and manifests with the originals and runs `cargo test` itself. Only then is a run `correct`.
- The first two measurements used one build of Buddy, from before the text answer was limited to 8000 bytes. The third used the first build with that limit.

## The columns

- `input`, `cache_creation`, `cache_read`, `output`, `cost_usd` and `turns` are what `claude -p` reports for the run. The total input is the sum of the first three.
- `first_context` and `last_context` are the input tokens of the first and the last request. The table calls their difference the new context.
- `test_runs`, `buddy_runs` and `no_fail_fast_runs` come from scripts in front of `cargo` and `buddy` that note each call.
- `denied` counts commands that the host did not allow, and `refused` those where the skill gave no answer.
- `test_result_bytes` has the size of each result with a `cargo test` in it, as the agent saw it. An agent often puts other commands beside it, and their output counts too.
- `cut_with` says what the output of that `cargo test` went through, and `-` means nothing.
- `first_bytes` is the size of the first result that names a failure, `first_named` how many failing tests it names, and `first_told` of how many it also shows where they failed.

**The even cost** corrects the reported one. Runs share the cache of the host. The first run of a series finds it cold and pays more. Buddy's answer is the same byte for byte each time, so a later run can find its beginning in the cache and pays less. That would not happen in real work. So the even cost counts all new context as new and the rest as cached, with prices worked out from the reported costs.
