# Outputs of `cargo test`

`tests/run.rs` gives each `.txt` here to `buddy run test-failures` and compares the answer with the files beside it: `.out` for the text, `.json` for the JSON, or `.err` for what is on stderr if the skill refuses.

- **Recorded with cargo and rustc 1.100.1** on macOS (arm64), from the small made-up crates in `crates/`. Most of these crates fail on purpose.
- `record.py` has the list of outputs, each with its crate and its arguments.
- Cargo builds copies of the crates in a temporary folder, without network. In the outputs, that folder is `/work`, the home folder is `/home/dev` and the folder for temporary files is `/tmp`. The script stops if a user name or another such path is left.
- **Do not tidy the outputs.** Cargo and rustc write spaces at the ends of some lines. `.gitattributes` keeps git from complaining about them and from changing line ends.
- The crates are no part of Buddy's build, and nothing in this folder is in the published package. Each crate has its own `[workspace]`, so that cargo does not look for one above it.

## After a new Rust release

No test and no CI job runs the script. Run it by hand, from the top of the repository. It takes about two minutes, one of them for a test that sleeps:

```sh
cargo build
uv run --no-project tests/cargo_test/record.py
git diff tests/cargo_test
```

1. Read the difference. Hashes, thread numbers, times and the order in which tests end change every time.
2. If the format changed, change `src/skills/test_failures/cargo.rs` or its parts, build, and write only the answers again with `record.py --answers`.
3. Never keep an answer that says less than cargo did. The script prints how cargo ended for each output.
4. Name the new version here, in `tests/run.rs` and in [the specification](../../docs/skills.md#what-it-reads).

`record.py crash late_exit` records only these two. The script ends with a table of sizes for [the measurement](../../docs/skills.md#the-size-of-one-result).
