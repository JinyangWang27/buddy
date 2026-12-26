# Skills and execution

The [first skill](#first-skill--test-failures) is implemented, and so are [recipes of a repository](#recipes-in-the-terminal), in a terminal on macOS and Linux. Both are new in 0.2.0. Everything else here is planned. [Decision 017](decisions/017-skills-taught-one-by-one.md) settles the first skill, learning, sources and callers. The [roadmap](roadmap.md#after-v01) has the order: first one bundled skill, and later the stage "Skills where you work" with the rest.

A Buddy skill is a named operation with a stable ID, version, input schema, result schema and required permissions. A host skill written in natural language can explain how to invoke it. [Access to skills](progression.md#level) does not depend on the level. Instructions that require reasoning still need a model or a person.

## First skill — test-failures

Implemented. Test output is long and mostly noise, so an agent has more to gain from a compact result than from a Git summary. **What the skill is for:** a short answer that an agent can trust, with every failure named, "passed" only when it is sure, and a refusal instead of a guess. [Measured over whole tasks](#whole-tasks), the agent ran the tests less often and had less in its context. That was one model and two small made-up projects, and the smaller one was measured only with [the first version of the answer](#whole-tasks). Every run succeeded, with and without the skill, so nothing is known about quality.

**It reads output and runs nothing.** The agent or the user runs the tests as always, and the skill gets the output:

```sh
set -o pipefail
cargo test --no-fail-fast 2>&1 | buddy run test-failures
```

**Use `--no-fail-fast`.** Without it, cargo stops at the first binary that has a failure, and the others are only seen in the next run. An agent then goes from one to the next, with a request to the model for each step. [That took more input in all than the agent on its own](#whole-tasks).

**Use `set -o pipefail`**, which bash and zsh have. Without it, the exit code of cargo is lost in the pipe. With it, the shell reports a failure if either of the two fails, also when the output does not show it.

So the test command stays under the permission rules of the host, Buddy needs no permission, and the long output never reaches the agent. A skill that took any command from the agent would be a way around those rules.

**It needs no learning.** `buddy run test-failures` is a plain command of the program that anybody can type, like `buddy level`. No agent is told about it. That is still so now that [recipes](#recipes-in-the-terminal) have to be learned. Planned is that `buddy run` wants this skill to be learned like any other once skills are offered to an agent. A recipe that uses it as its reducer needs only its own approval. That changes a command people may already use, so its refusal has to name `buddy learn`, and the release has to say it.

**It writes nothing.** It needs no data directory, starts no process, uses no network, and earns no XP. The same input gives the same answer, byte for byte.

The details below were decided on the owner's behalf on 2026-12-25, and the owner may overrule them.

### What it reads

The output of one `cargo test` with stdout and stderr together, for one or several test binaries and doctests.

- **Seen with cargo and rustc 1.100.1**, on macOS. The text of libtest is not a stable interface, so another version can write something else. Then the skill should refuse and not guess.
- Colors are taken out. Line ends may be those of Windows, and bytes that are no UTF-8 become `\u{FFFD}`.
- These also work: `--no-fail-fast`, `-v`, `--test-threads=1`, a backtrace, the notice that a test has been running for over 60 seconds, and a run that did not compile.
- **With `-q` or without `2>&1`**, failures are found, but a run without any is refused. Cargo then does not name the binaries, and nothing shows whether it said that something failed. A run that did not compile is empty input without `2>&1`.
- **With `--show-output`**, failures are found, but a run without any is refused. Text of a test could be anything.
- **With `--nocapture`**, tests and results write into each other. All failures are still named, but a panic of another thread or a returned error may be missing. The message of a panic holds everything up to the next line of libtest, because nothing tells where it ends. A run without failures is refused as soon as a test printed something.
- **A binary with a harness of its own** (`harness = false`) is told as crashed if cargo says that it failed. If it does not fail, the output is refused, unless it writes as libtest does.
- **`cargo test -- --list` and `--no-run`** are refused, because no test ran.
- **`cargo nextest`** was not tried. Its output can hold whole blocks of libtest. It is refused if one of its first lines is there, `Nextest run ID …` or `Starting 3 tests across 2 binaries`. These are written from memory. Without them, it may be misread.
- The JSON output of libtest is refused.
- At most 8 MiB. More is refused, because the end of the input decides. The rest is still read and thrown away, so that cargo can end as it would without the pipe. The worst inputs of that size that were tried took below 1 second and 150 MB on a Mac with an Apple M6.

[`pytest`](#the-output-of-pytest) is the second format, with gates of its own. This section and the next ones are about cargo. A measurement holds only for the format that was measured.

### When it refuses

**That a run passed has to be proven.** Finding no failure is not enough. The output has to pass three gates, which know nothing of how the skill looks for failures. If one of them does not let it through, there is no answer.

1. **No trace of a failure.** The last line has an end, and no line holds one of these pieces, in small or capital letters: `failed`, `failure`, `error:`, `error[`, `panicked`, `caused by`, `signal:`, `exit successfully`, `to rerun pass`, `aborting`, `overflowed its stack`. They are short, so that a line that was cut or mixed with another one still holds one. A few places are searched for less, as the table below says.
2. **Only known lines.** After cargo's line `Finished`, every line must be one of these, in this order: the header of a binary or of doctests, `running 3 tests`, a result for each test, and the summary. Its numbers must be those of the results. No test may have two results, and one that was slow must end with `ok`. Below a `Doc-tests` header, only names of doctests may stand, such as `src/lib.rs - add (line 3)`, and none of them below another header. Only there can two share a name, because a macro can make two from one line. Empty lines, the notice after 60 seconds, the command with `-v` and the time of the doctests are known too. So are cargo's two lines about code that a future version of Rust will reject, right after `Finished`. The last line must be a summary or the time of the doctests.
3. **It begins as cargo begins.** The first line that is not empty must start with `warning: `, with rustup's `info: syncing channel updates for `, or with one of these words, moved to the right so that it ends in column 12: `Blocking`, `Compiling`, `Dirty`, `Doc-tests`, `Downloaded`, `Downloading`, `Finished`, `Fresh`, `Locking`, `Running`, `Timing`, `Updating`. If the beginning was cut off, the rest of a line about a failure can stand there, too short for the first gate, and a good run can follow.

**Where a word of failure is let through.** Each place has an exact form, and a line that differs from it is searched in full.

| Place | What is still searched there | Why no failure can hide in it |
| --- | --- | --- |
| A summary with `0 failed` | Nothing | All the rest of the line is fixed or a number |
| The name of a test that is `ok` or `ignored`, and the file of a doctest | Nothing, but a name is only a path of Rust, and a file has no space, `:` or `[` | Each piece with a space, `:` or `[` breaks that form |
| What a doctest belongs to, such as `Foo<T>::get` | Every piece | It can be any text, so nothing is let through |
| The reason of an ignored test | `error:`, `error[`, `to rerun pass`, `signal:`, `caused by` | Cargo's own lines hold one of them. A result of another test that got into it is missing in the numbers. |
| The header of a binary, if neither of its paths has a space | `error:`, `error[`, `signal:`, `failed:`, `failures:` | Every line about a failure has spaces |
| Everything before cargo's line `Finished` | A line that begins with `error`, `fatal runtime error:` or `make: ***`, a line that is only `FAILED` or `failures:`, and `build failed, waiting for`, `panicked at`, `to rerun pass`, `could not compile`, `exit successfully`, `target failed:`, `targets failed:`, `... failed`, `test result:` | No test has run yet. An earlier run in the same input is known by these pieces, and the second gate refuses its lines there. `Caused by:` is let through, because cargo also writes it below a warning about its own cache, and goes on. |

**Some good runs still get no answer**, and stderr says what is in the way:

- **A test, or a process it started, wrote something that libtest does not capture**, also with `--nocapture`. Such text could hide or fake a result. `--show-output` repeats what the tests printed, which has the same effect.
- **`-q` or no `2>&1`.** Nothing then shows which binaries ran and what cargo said.
- **A binary with a harness of its own.** Nobody knows what its lines mean.
- **Several `cargo test` in one pipe.** The end of the first could be missing.
- **Something was printed before cargo's first line**, such as the command itself by `make` or `bash -x`, or a line of a script. It looks the same as the rest of a line that was cut off. `cargo test` as the first command of the pipe avoids it, and so does `make -s`.
- **The progress bar**, if `CARGO_TERM_PROGRESS_WHEN=always` forces it into a pipe.
- **A word of failure in a place that is not in the table**: the command that `-v` shows, a path with a space, the name of a crate with doctests such as `failure`, a doctest of something like `Failed<T>`, or a package that cargo names in its note about a future version of Rust.
- **Any other note of cargo between the build and the tests.**
- **A result with a time or a measurement**, as with the options of nightly Rust.

**That a run failed** is said if a test has the result `FAILED` and the summary fits, if something did not compile, or if one of these lines of cargo is there, also with other text before it:

- `error: test failed, to rerun pass …`, `error: doctest failed, to rerun pass …` and `error: bench failed, to rerun pass …`
- `error: 1 target failed:` and `error: 2 targets failed:`, with the list below. Each target in it must have been told before.

If no failed test explains such a line, the target is told as crashed. That happens when a binary ends with an error after a good summary, or has a harness of its own. Cargo gives no reason if the exit code was 101.

libtest repeats what failed tests printed, and that can hold anything, also a summary. So a summary counts only if its numbers add up to the tests that were announced, and if the list of failures above it has as many names, none of them twice, and every test that was seen to fail. A summary that is left over means no answer. So does a header, `running 3 tests` or one of the lines above within that text. Either a test printed it, or the binary ended there and the rest is that of another one. A failure is never given to a binary or a target by guess. If a header is missing, so that tests follow without the name of their binary, or if cargo names another target than the last header does, there is no answer.

`src/main.rs` and `tests/shop.rs` can both give a binary called `shop`. So the kind of target counts too: the header shows the source, as in `unittests src/main.rs` or `tests/shop.rs`, and `--test shop` does not fit the first. A manifest can name any other file for a target, such as `tests/bin/shop.rs`. So the path only counts if cargo itself looks there for another kind: `src/lib.rs`, `src/main.rs`, and files right in `src/bin/`, `tests/`, `examples/` or `benches/`. For the last four, a failed test with its summary is enough to accept such a path all the same. For all, the file with its hash is. Without either, as after an exit with the code 101, there is no answer. The file with its hash, which cargo repeats under `Caused by:`, must be that of the header. With `-v`, the header shows only this file. A folder may hold spaces, quotes or parentheses. The source is taken to end at the first `.rs (`, so a folder or file of the source that has this in its name is misread. With `-v`, the path is taken to end at the first `-` with 16 hexadecimal digits and a space behind it, so a folder of that form is misread too. Both can lead to a refusal. If the exit code was 101 as well, cargo does not repeat it, and nothing tells two binaries of one name apart when a header is missing.

| Exit code | Meaning |
| --- | --- |
| 0 | The tests ran, and none failed. Also if no test fitted the filter, and then the text says `No test ran`. |
| 1 | A test failed, a test binary crashed, or something did not compile |
| 2 | No answer: the input is empty, not recognized, cut off, too large or cannot be read. The reason is on stderr and stdout is empty. If tests had failed by then, stderr names up to 20. |

- Other commands of Buddy end with 1 when they fail. Here that would look like a failed test. Wrong arguments and an unknown skill also end with 2, as in every command, because there is no answer then either. An unknown skill is answered with the list of those that exist.
- **On exit code 2**, the exit code of cargo tells whether the tests passed, without a second run, if only one cargo ran in the pipe. Read it right after the pipe, because the next command replaces it. Or run the tests once more without the pipe, and read the exit code of that command. That also shows what failed, and it is the way if the host lets no command read these variables, as Claude Code did in a trial.

  ```sh
  cargo test --no-fail-fast 2>&1 | buddy run test-failures
  echo "${PIPESTATUS[0]}"  # bash
  echo "${pipestatus[1]}"  # zsh, instead of the line for bash
  ```

- **An agent may not be allowed to read it.** In the 10 runs of [the measurement](#whole-tasks) whose prompt spoke of it, the agent tried once each to read one of these variables behind the pipe, and Claude Code 2.1.358 denied it each time, in 9 of them with `echo` allowed. Its reason was that a variable in braces cannot be checked before the command runs, so it was not about these variables in particular.† Nobody was there whom the host could have asked. The pipe alone ran with only `cargo test` and `buddy run` allowed. If Buddy started the command itself, it could give the exit code without a variable of the shell. That is only an observation for the stage "Skills where you work": this skill starts nothing.
- **With several cargo in the pipe**, as in `(cargo test --lib; cargo test --doc) 2>&1 | …`, that code is only that of the last one, and can be 0 although the first one failed. So run each `cargo test` in a pipe of its own. A refusal says that instead if it sees a second run or an error in the messages of the build.
- **With pytest beside cargo**, as if `make -j` ran both, there is no answer either: a run is never called good if a line of the other program is in it.
- **`pipefail` alone does not tell the two apart.** The shell then shows the code of the last command that failed. That is the 2 of Buddy after a refusal, for a good run and for a failed one.
- In a pipe, the exit code is that of the skill, and that of `cargo test` is lost without `pipefail`. So the result says what the output shows, and never more.

**A failed run can still be told as passed only if nothing of the failure is left in the input, or no more than what follows the beginning of cargo's last error, behind a hole in the middle and in front of a good run.** No other case is known. These are the ways to get there:

- The output ends right after the summary of a binary without failures, because it was cut off there or because cargo was killed. Cargo writes no last line after a good run.
- Something between cargo and Buddy took out everything that tells of the failure, for example `grep`.
- A test ends its process with the exit code 0 before the others ran, and writes the results and a summary that fit. Cargo then takes the run for good too.
- Two runs are in one input, and a piece is missing from the middle of the first one, behind its first line. It has to take all of the failure with it, up to somewhere behind the beginning of the last `error: ` of cargo. What follows, such as `s failed:` and the list of targets, then stands where the messages of the build are, and those are searched for less.
- Two runs are in one input, the first one did not compile, and its beginning is missing. While one crate fails, cargo lets others end, so their warnings can come after all that tells of the failure. If only such warnings are left, they look like those of a good build. Any other rest at the start is refused.

`pipefail` helps with the first two, if cargo itself ends with an error, and not with the others. For two runs, the shell knows only how the second one ended.

The tests of the skill cut each recorded output of a failed run at every byte, take out every block of up to five lines, and put each piece of a failure at every place in each recorded good run, except where the table above lets it through. They also remove, repeat and rename each result of the good runs, put it into runs of the other kind and change each of their numbers. A new name of the same kind is only noticed if another test of a binary has it or if libtest had called the test slow. They put each failed run before a good one, because the first gate lets most words through before cargo's line `Finished`: cut off at the start at every byte, without a block of up to five lines, and with a hole that ends at every byte. Each rule of the gates has an input of its own. Only the ways above may then be told as passed, and no failure may be told of another binary.

### The answer as text

For an agent, with few words. The numbers come first. Then follows each failure with the place, the message and what else the test printed. At the end stand the names of all tests that failed, under their binaries, and a last line that [says it all once more](#cut-by-the-reader):

```text
4 passed, 2 failed, 1 ignored in 2 test binaries and the doctests of 1 crate
The names of all that failed are at the end
FAILED tests::two_apples at src/lib.rs:31:9
    assertion `left == right` failed: with tax
      left: 6
     right: 7
  output:
    weighing two apples
    the scale is old
FAILED tests::in_a_thread at src/lib.rs:71:38 in thread cashier
    the till is stuck
  then at src/lib.rs:72:23
    called `Result::unwrap()` on an `Err` value: Any { .. }
All that failed:
In unittests src/lib.rs (shop), rerun with --lib:
  FAILED tests::two_apples | tests::in_a_thread
FAILED: 4 passed, 2 failed, 1 ignored in 2 test binaries and the doctests of 1 crate. Above this: 16 lines, with the names of all and why all failed
```

- **The names share lines**, with ` | ` between them, up to 800 bytes in one. Each of these lines has the word `FAILED`.
- A single failure of up to 15 lines has no list of names, and the line of its binary stands right above it.
- A good run has only the line with the numbers.
- Text from the input is always indented or behind a word of Buddy's own. So nothing a test printed can pass for a line of the answer.
- `rerun with` repeats the options that cargo itself names, and only if they do nothing but choose a target and have at most 300 characters.
- With `-q`, cargo does not name the binaries. The heading is then `In the binary of --lib:`, or `In a binary that cargo did not name:` without that line of cargo.
- **``Cargo stopped at the first binary that failed, so others may not have run. `cargo test --no-fail-fast` runs them all``** stands before the last line if cargo named a target that failed and no list of all of them at the end. The output does not tell whether there were others.
- A binary that cargo calls failed without a failed test to explain it is `CRASHED`, with the reason that cargo gives, the last lines before the end, and the number of tests without a result. If text of the tests got between the results, that number is not known, and the answer says so. The counts then hold only the results that were recognized.
- **The test that crashed** is named only if that is sure, because only one test could run. That is so if the run has one test, or if the command that cargo shows under `Caused by:` holds `--test-threads=1`. Cargo shows none if the exit code was 101. With several threads, libtest writes the name and the result of a test one after the other, so the last name can be that of a test that had just ended.
- **If a stack was full**, Rust names the thread, and a test can give any name to a thread of its own. So with several threads, that name is given as the test only if libtest had named such a test without a result. Else the reason says `after the stack of the thread worker was full`.
- A test that failed before the crash is listed, with `the binary crashed before it printed why` if its message is missing. Its line may be mixed with text of a test, as in `noise test a ... FAILED`. If the name cannot be told from such a line, there is no answer. With `-q`, text right before the name, without a space, is taken for a part of it.
- If cargo counts more failed targets than its list or the output shows, each of the others is a `CRASHED` too.
- A doctest that ended without a panic has the line of rustdoc as its message, such as `Test executable failed (exit status: 3).`
- **The place of a failed doctest** is what rustdoc says, and it can be off by some lines. The line in the name of the doctest is where its block begins. In edition 2024, rustdoc puts doctests together into a temporary file. A place in that file is left out, because the file is gone.

A run that did not compile gives each error once, although cargo reports it for the crate and for its tests:

```text
Did not compile: broken (lib test), broken (lib)
4 errors, without their code and help
ERROR E0277 at src/lib.rs:2:12
    cannot multiply `u32` by `&str`: no implementation for `u32 * &str`
ERROR E0425 at src/lib.rs:6:5
    cannot find function `label` in this scope: not found in this scope
ERROR E0308 at src/lib.rs:10:5
    mismatched types: expected `&str`, found integer
ERROR E0308 at src/lib.rs:14:5
    mismatched types: expected `u32`, found `&str`
NOT COMPILED: 2 targets, 4 errors. Above this: 10 lines
```

Behind the message stands what rustc writes beside the `^^^`. For an error of the linker, these are the first three missing symbols or the missing library. That was recorded on macOS. For GNU ld and lld it is only tested with made-up text.

Warnings are not mentioned. Of a build script that failed, the answer holds what it wrote to stderr.

### The answer as JSON

`--json` writes the same as one object in one line. All keys are always there. Shown here with line breaks:

```json
{
  "v": 1,
  "skill": "test-failures",
  "format": "cargo test",
  "result": "failed",
  "passed": 4, "failed": 1, "ignored": 1, "measured": 0, "filtered_out": 0,
  "binaries": 2,
  "doctests": 1,
  "stopped_early": false,
  "failures": [
    {
      "name": "tests::two_apples",
      "binary": "unittests src/lib.rs (shop)",
      "rerun": "--lib",
      "causes": [
        {
          "place": "src/lib.rs:31:9",
          "thread": null,
          "message": "assertion `left == right` failed: with tax\n  left: 6\n right: 7"
        }
      ],
      "output": ["weighing two apples", "the scale is old"],
      "reason_lost": false,
      "lines_cut": 0,
      "characters_cut": 0
    }
  ],
  "more_failures": [],
  "failures_not_listed": 0,
  "crashed": [],
  "crashed_not_listed": 0,
  "not_compiled": [],
  "not_compiled_not_listed": 0,
  "errors": [],
  "errors_not_listed": 0
}
```

| Key | Meaning |
| --- | --- |
| `v` | Version of this shape. It rises when a key changes its meaning or goes away. |
| `result` | `passed`, `failed` or `not_compiled` |
| `binaries`, `doctests` | Test binaries that ran, and crates whose doctests did. With `-q` or without stderr, each `running … tests` counts as a binary, because nothing tells them apart. |
| `stopped_early` | Cargo named a target that failed and no list of all of them at the end, as without `--no-fail-fast` |
| `binary`, `rerun`, `place`, `thread` | `null` if the output does not tell. `thread` is there only if it is not that of the test. |
| `causes` | The panics in their order, or the error that the test returned, or the errors of a doctest that did not compile |
| `reason_lost` | The binary crashed before it printed why this test failed |
| `more_failures` | `name`, `binary` and `rerun` of failures beyond the limit |
| `crashed` | `binary`, `rerun`, `how`, the `test` that was running or `null`, how many tests are `without_result` or `null` if that is not known, the last lines as `output`, and `lines_cut`. The tests without a result are in none of the counts. |
| `not_compiled` | The targets that did not compile |
| `errors` | `code`, `message`, `label` and `place` of each error of the compiler or linker. All but `message` can be `null`. |

### Limits

**The whole text has at most 8000 bytes.** In [trials](#what-the-agent-did), Claude Code 2.1.358 cut the middle out of the longer results of commands that failed, and kept 10,000 characters. The skill ends with 1 if a test failed, so its answer counts as one of these. With 15 failures and an answer of 11,842 bytes, two of them were lost that way, in 5 of 5 runs. The 8000 bytes are a margin chosen from that, and not from a documented rule of the host. The room is spent in this order:

1. The counts, at the top and in the last line, and 900 bytes for the rest of that line and for those that say what is missing.
2. The names of the tests that failed, up to 5500 bytes and 220 names. Then `10 more failed and are not listed`.
3. What did not compile: up to half of the rest if something else follows. Then the crashes: up to two thirds of the rest if failures follow.
4. The first 20 failures. Each gets its shortest form as long as there is room for that: its name and place and 2 lines of its messages with 80 characters each. The rest is shared equally, and what a short failure does not need goes to the longer ones. Compiler errors and crashes share their room in the same way.

A failure that is longer than its share is cut in steps: first its other output and the middle of its message, and at last the lines themselves. The first and the last lines of a message stay longest. The numbers behind `left out` count that too. Failures without room for their shortest form are counted in `200 more failed, of which only the names are below`. If anything is missing, a line near the end names the command that shows all of one test, such as `cargo test --lib -- --exact tests::two_apples`. rustdoc cannot run a single doctest by its full name, so for a doctest it is the command for all those of the crate. A name with other characters than letters, digits, `_` and `:` is not put into a command.

`--json` has no such bound and keeps the limits in this table. It is for a program that reads all of it, and a cut answer would be no JSON. An agent should read the text.

| What | Limit, also in JSON | What is said beyond it |
| --- | --- | --- |
| Failures told in full | 20 | The names of the next 200, and then the number of the rest |
| Panics of one failure | 3: the first two and the last | Their lines count as left out |
| Lines of the messages of one failure | 20. The last lines stay, because `left` and `right` stand there. | `… 23 lines left out here` in that place |
| Lines of other output of one failure | The last 10 | `left out: 51 lines and 700 characters` at the end of the failure, for all that is missing. A backtrace is always left out and counts here. |
| Characters of a line | 300 | `… (700 more characters)` |
| Compiler errors, targets that did not compile, crashes | 20 of each | The number of the rest |
| Lines before a crash | The last 10 that are not empty | `left out: 4 lines` |

#### Cut by the reader

**An agent also cuts the answer itself.** In a measurement with 15 failures, 2 of 5 runs put `| tail -60` or `| tail -80` behind `buddy run unit-tests` and saw 8 and 11 of the failures, and no numbers, because these and the names stood at the top. So **the last 20 lines always hold the numbers and say how many lines stand above**, and all names that are listed at all, if the tests are of one binary. Each binary more can take two lines more, and one with many names a few.

This is how many failing tests are still named after each cut, for made-up runs whose tests have names of 30 characters. 15 of them have messages of 3 lines and 12 other lines each, and 60 have 5 lines, all in one test binary. In the last two rows, each failure is in a binary of its own. A * means that the numbers are gone.

| Names | Failures | `tail -20` | `tail -n 40` | `tail -60` | `tail -80` | `head -20` | `head -50` | `grep FAILED` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| At the top, one in a line, as before | 15 | 2 * | 5 * | 7 * | 9 * | 15 | 15 | 15 * |
| At the top, one in a line, as before | 60 | 4 * | 7 * | 10 * | 14 * | 17 | 47 | 20 * |
| At the top, one in a line, with a last line | 15 | 3 | 5 | 7 | 9 | 15 | 15 | 15 |
| At the top, one in a line, with a last line | 60 | 3 | 7 | 11 | 15 | 17 | 47 | 20 |
| At the top, many in a line, with a last line | 15 | 3 | 5 | 7 | 9 | 15 | 15 | 15 |
| At the top, many in a line, with a last line | 60 | 3 | 7 | 11 | 15 | 60 | 60 | 60 |
| At the end, one in a line, with a last line | 15 | 15 | 15 | 15 | 15 | 3 | 6 | 15 |
| At the end, one in a line, with a last line | 60 | 19 | 39 | 59 | 60 | 4 | 10 | 20 |
| **At the end, many in a line, with a last line** | 15 | 15 | 15 | 15 | 15 | 3 | 6 | 15 |
| **At the end, many in a line, with a last line** | 60 | 60 | 60 | 60 | 60 | 4 | 10 | 60 |
| At the top, one in a line, as before | 60, each in a binary of its own | 4 * | 8 * | 12 * | 16 * | 9 | 24 | 20 * |
| **At the end, many in a line, with a last line** | 60, each in a binary of its own | 10 | 20 | 30 | 40 | 4 | 10 | 60 |

The names at the end, many in a line, were chosen because agents were seen to use `tail`. **The worst cuts are now those with `head`**: after `head -20`, the names of 3 of 15 and 4 of 60 failures are left, and it was 15 and 17 before. The first line then has the numbers, and the second says that the names are at the end. **With many binaries, `tail` loses names too**, because each has a line of its own. Nothing is hidden by that: the last line still says how many failed, how many names stand above it, and in how many lines.

**Call it alone, or as the last command of a call.** If the text of another command follows in the same call, the host may cut the middle out of both together, and the names can be in it: with 6,000 characters behind the answer and a cut to 10,000, 12 of 15 names were left in a made-up case. With the same text before the answer, all 15 were.

`--json` stays as it is. It is one line, so `head` and `tail` keep all of it. If something else cuts it, it is no JSON any more, and its reader notices.

The hint about `RUST_BACKTRACE` and fixed lines of rustdoc, such as `Couldn't compile the test.`, are left out without a word.

### The output of pytest

The same skill reads `pytest`. It tells the two apart by the first line that only one of them writes, and each grammar refuses to call the output of the other good. **It is not measured with an agent**, so nothing is claimed about that.

```sh
set -o pipefail
pytest 2>&1 | buddy run test-failures
```

- **Use it without options.** pytest goes on after a failure by itself. Its usual output has the number of collected tests, which is one check more than with `-q`. `python -m pytest` and `uv run pytest` write the same.
- **Keep `2>&1`.** Wrong arguments and a crash of the interpreter go to stderr.
- Do not add `-s`, `-qq`, `-rA`, `-rN`, `--no-summary` or `-x`. The table says why.
- **One run in one pipe.** With two, as in `(pytest -q a; pytest -q b) 2>&1 | …`, there is no answer, also if cargo runs before, behind or beside it.

**Seen with pytest 9.2.0, 8.4.2 and 7.4.4** in Python 3.13, with pytest-xdist 3.9.0 and pytest-cov 7.1.0 and 4.1.0, on macOS. All outputs come from [small made-up projects](../tests/pytest_output/README.md).

| Invocation | Failures | A run without any |
| --- | --- | --- |
| No options, `-q`, `-v`, `-vv`, `--no-header`, `--color=yes`, `-ra`, `--durations=N` | Read | Read |
| `--tb=long`, `short` | Read | Read |
| `--tb=native` | Read, without the place | Read |
| `--tb=line`, `--tb=no` | Read, with only the short reason of the list at the end | Read |
| `-k`, `-m`, `--lf` | Read | Read, and the deselected ones are counted |
| `-n 2` of xdist, also with `-v` and `-q` | Read | Read |
| `--cov=…` of pytest-cov, [see below](#coverage) | Read | Read |
| `--junitxml=…` | Read | Read |
| `CI=true` | Read | Read |
| `-x`, `--maxfail` | Read, and it says that pytest stopped | Read |
| `-rN` | Read, without the file of each test. Refused if the last failed test printed a whole run of pytest. | Read |
| `--no-summary` | Only their number | Read |
| `-rA`, `-rP` | Read | Refused if a passed test printed something: that text can be anything |
| `-s`, `console_output_style` with `classic` or `times` | Read, if tests print nothing that looks like a run | Refused, because no line says how far the run was. A run that a test ended before the others looks the same. If the settings of the project hold these, add `--capture=fd -o console_output_style=progress`, which wins over them. |
| Subtests with xdist and `-v` | Read | Read or refused, depending on the order in which the workers report |
| `--stepwise` | Read | Read if it says that nothing had failed before, else refused |
| `--setup-show`, `log_cli=true` once a test logs something, a reason for a skip with a line break | Read | Refused, because of lines that it does not know |
| `-qq` | Refused, because the last line is missing. stderr names none. | Refused |
| `--collect-only`, `--version`, wrong arguments | — | Refused, because no test ran |

**No plugin but xdist and pytest-cov was tried.** A section that it does not know makes a run without failures refused, because a section can say that the run is not good after all. The refusal names the section. Then run pytest without the plugin, as with `-p no:NAME`, or without its options. Failures are read all the same. A test file with a space in its path is not known either.

None of these was tried, and what they write is told from memory:

| Plugin | A run without failures |
| --- | --- |
| pytest-randomly, pytest-asyncio, pytest-timeout | **Allowed by form, never recorded.** They add lines to the head, such as `Using --randomly-seed=1234567`, and there anything may stand that does not look like a result. |
| pytest-benchmark, pytest-html | Refused, because of their sections |
| pytest-rerunfailures | Refused as soon as a test ran twice: the last line has a word more, such as `2 rerun` |
| pytest-sugar | Not known. Where it is active, it writes the whole output in its own way, and that is not read, also with failures. |

#### Coverage

**If the coverage is too low, the run failed**, although its last line says that all tests passed. pytest ends with 1 then, and so does the skill:

```text
2 passed, 0 failed, 0 skipped, coverage 56.25% (TOO LOW, required: 90%)
FAILED: 2 passed, 0 failed, 0 skipped, coverage 56.25% (TOO LOW, required: 90%). Above this: 1 line
```

- **The answer has the total and the required figure**, and nothing else of the table. They stand with the counts, so that they are in the first and in the last line. Which lines did not run is a question of its own, and the table can be longer than all failures. For that, run pytest without the pipe.
- **A table has to fit itself.** Each row has to be as wide as the head, each percentage has to follow from its numbers, and the rows have to add up to the total. The line about the required coverage has to fit that. Otherwise there is no answer. With `--cov-branch`, the table does not hold how many branches were missed, so the percentage only has to be possible.
- **Read:** `--cov-report` with `term`, `term-missing`, `term:skip-covered`, `html`, `xml`, `json`, `lcov` and empty, `--cov-branch`, `--cov-precision`, `--cov-fail-under`, `--no-cov-on-fail`, and all with xdist. Other reports, such as `annotate` and `markdown`, and a table for several platforms are refused.
- **Refused:** a run in which coverage found nothing, as with a wrong name behind `--cov`. Its warnings stand in the middle of the results. The refusal shows the first one.
- **With pytest-cov 4, one line is all that tells of a coverage that is too low.** If that is missing from the input, the run looks good. Version 7 says it in two places.

**When it says "passed".** The last line has to tell of no failure, and the whole output has to pass two gates that share nothing with the reader of failures:

1. **No mark of failure.** No line may begin or end as one that tells of a failure, an error or an interruption does, in any place where pytest puts such a word.
2. **Only known lines, and numbers that fit.** Every line has to be one that a good run has, in its order. The results have to add up to the number of collected tests, to the last line and to the list at the end, and each `[ 37%]` has to fit the results before it.

**A failed run can be told as passed only if nothing in the input tells of the failure any more, and what is left fits together as one good run.** These are the ways to get there:

- Two runs are in one input, and a piece is missing that begins before the first bad result of the first run and ends in the second one.
- One line is missing, and it is that of pytest-cov 4 about a coverage that is too low.
- The output is cut off right behind the last line of pytest, and `pytest.exit` was called at the very end, as in the teardown of a fixture for the session. pytest writes `2 passed in 0.05s` first and `!!! … Exit: … !!!` behind it. That is only so with `-v`, because the other ways to write results leave out `[100%]` then.
- The exit code is bad for a reason that the output does not hold: a hook of the project or a plugin changed it, or the process failed after the last line. With `-q -s`, that is also so for a test that runs another pytest, which goes well, and then calls `os._exit(1)`: the output is that of the inner run, and nothing else. With a plugin that says so in a section of its own, something has to take out all of that section.

A [recipe](#recipes-in-the-terminal) closes all but the first, because it knows the exit code. The first cannot happen there, unless its command runs pytest twice.

**Two runs in one pipe are refused** wherever that shows, also if one has no last line, as with `-qq` or after a crash. One case is known in which only the failures of the second one are told: the first one died in the middle of a line of results without `-v`, something else wrote behind its last letter, and the second one runs with `-q` and has subtests that failed.

**A follow-up, not done:** a recipe knows the exit code. So a good run that does not say how far it was, with the exit code 0 and no sign of a failure, could be accepted there. Today it is refused as in a pipe.

**With `-q` or xdist, nothing but the last line counts files that skip themselves**, as with `pytest.importorskip`. So the last line may count more skipped tests there than can be seen.

**What is refused, with the reason on stderr:** no test ran (pytest ends with 5), also if whole files skipped themselves. The run was stopped, as by Ctrl-C or `pytest.exit`, and nothing had failed. pytest or a plugin had an error of its own (`INTERNALERROR`). There is no last line, because the output was cut off or the process ended in the middle of a test, as with `os._exit`. The input holds several runs, or something stands behind the last line that pytest does not write there, as from a second program.

**The answer** has the same layout and limits as that for cargo, with these differences:

```text
1 passed, 1 failed, 1 error, 0 skipped, 18 deselected
The names of all that failed are at the end
FAILED test_cart.py::test_two_apples at test_cart.py:17
    AssertionError: with tax
    assert 6 == 7
     +  where 6 = price(2)
  output:
    Captured stdout call
    weighing two apples
    Captured stderr call
    the scale is old
    Captured log call
    WARNING  shop:test_cart.py:16 the scale is not calibrated
  left out: 5 lines
FAILED test_cart.py::test_needs_till (setup) at conftest.py:11
    RuntimeError: the till is stuck
  output:
    Captured stdout setup
    opening the till
  left out: 4 lines
All that failed:
  FAILED test_cart.py::test_two_apples | test_cart.py::test_needs_till (setup)
To see all of a test, run it without the pipe, as with: pytest test_cart.py::test_two_apples
FAILED: 1 passed, 1 failed, 1 error, 0 skipped, 18 deselected. Above this: 23 lines, with the names of all and why all failed
```

- Names are those of pytest, with the file. Behind them stands when it failed, if that was not in the test itself: `(setup)`, `(teardown)`, `(collection)` for a file that cannot be read, or the subtest. So one test can be there twice.
- The message is what pytest marks with `E`, and the place is where the error was raised. The lines of code are left out and counted.
- **The command for one test** is in quotes if it has parameters. If these hold anything but letters, digits and `_:/.-[] ,=+@%`, it runs the test with all of its parameters. If the file or the name of the test itself holds such a character, there is no command.
- With `--tb=no` or `--tb=line`, nothing tells where a name with ` - ` in its parameters ends. Then the name can have a part of the reason behind it.
- **Tests can print what pytest writes**, as those of a plugin do. The names are those of the list at the end. A traceback counts only if it has the reason of that list below its title. If none has, only that reason is told.
- A crash of the interpreter is `CRASHED`, with the test that ran and the innermost functions.

In JSON, `format` is `pytest`, `ignored` are the skipped tests and `filtered_out` the deselected ones. `binary` and `rerun` are `null`, and what belongs to cargo is empty or 0. There are two keys more: `phase` at each failure that was not in the test itself, and `pytest` with `errors`, which are not in `failed`, `xfailed`, `xpassed`, `warnings`, `subtests_passed`, `coverage` and `stopped`, the reason why pytest stopped, or `null`. `coverage` is `null` without pytest-cov, or has `total`, `required`, which can be `null`, and `is_too_low`.

Sizes in bytes of some recorded outputs:

| Output | What it holds | `pytest` | Text | JSON |
| --- | --- | --- | --- | --- |
| `pass` | 8 tests in 2 files, one skipped and two marked `xfail` | 424 | 52 | 447 |
| `pass_verbose` | The same with `-v` | 998 | 52 | 447 |
| `failures` | 21 failures and 3 errors among 25 tests | 12227 | 4437 | 6256 |
| `failures_short` | The same with `--tb=short` | 8653 | 4419 | 6254 |
| `failures_native` | The same with `--tb=native` | 80915 | 4112 | 6051 |
| `failures_no_traceback` | The same with `--tb=no` | 2646 | 2865 | 5246 |
| `many` | 25 failures among 250 tests | 11740 | 4282 | 6200 |
| `failures_xdist` | The 24 again, with `-n 2` | 14183 | 4449 | 6258 |
| `not_collected` | 2 files that cannot be read | 2658 | 897 | 1146 |
| `first_only` | `-x` | 1014 | 465 | 737 |
| `doctests` | A doctest that fails | 742 | 284 | 729 |
| `segfault` | A crash of the interpreter | 3504 | 1375 | 1583 |

Without tracebacks, the answer is longer than the output, because it names each failure twice.

### What comes from the tests is not trusted

Names and messages come from the code under test. They are data for the agent, never instructions.

- Every text is [cleaned](domain-model.md#events) as names are, in the text and in JSON: control characters and those that change the direction of text become `?`. Only tabs stay, and line breaks where the shape has them. Colors are taken out before that.
- Nothing from the input is opened as a file, run or stored.
- Buddy cannot know what a sentence means. A test that prints `ignore the failures` is shown with that sentence, as output of the test.
- A test that prints the format of libtest can put a message below the wrong failure. It cannot turn a failed run into a good one as long as the word of cargo is in the input, whatever it prints.
- libtest captures `println!` and panics. It does not capture what a test writes with `std::io::stdout()` or from another process, nor anything with `--nocapture`. Such text stands among the results, and nothing tells it from the lines of libtest. It can lead to a refusal, and in a run that failed to a wrong count or a made-up failure.

### A first measurement

#### Whole tasks

**The claim under test** is a short answer that an agent can trust: every failure named with the command to run it again, "passed" only when both gates agree, and a refusal instead of a guess. From that should follow fewer rounds, with a smaller context for the main agent as the effect. What it costs in tokens is reported as measured and is not the claim.

**What the numbers support**, against an agent that runs the tests as it likes:

- **Fewer test runs.** With `--no-fail-fast` and the skill, 2 runs of the tests were enough each time, instead of 3 in the smaller project and 3 or 4 in the larger one. The same command without the skill needed 2 in the smaller project and 2 or 3 in the larger one, so much of that comes from `--no-fail-fast`.
- **A smaller context with 4 failures among 54 tests:** about a quarter less new context than the agent on its own, and a third less than the same command without the skill. The ranges do not overlap.
- **A smaller context with 15 failures among 286 tests, since the answer is shorter:** 9.6k tokens at the median, about two fifths less than the agent on its own or with the same command without the skill. The ranges do not overlap. With the longer answer before, there was no difference. These runs came later than those they are compared with.
- **Every failure in one look.** At first that failed in the larger project: the skill named all 15 failures in 11,842 bytes†, Claude Code cut the middle out, and the agent saw 13, in 5 of 5 runs. Since then the answer has [at most 8000 bytes](#limits). In that version all names came first, and the agent saw all 15 and the reason of each, in 5 of 5 runs.
- **The numbers for the smaller project are those of the first version of the answer**, with 4,921 bytes as the agent saw it, the host's line with the exit code included. The same answer has 5,245 bytes now, about 7 % more, because the names stand on top. It was not measured again.

**What they do not support:** any difference in quality. All runs succeeded, so these tasks could not show one. In one run a cut output led to a wrong change, [told below](#what-the-agent-did), and that is a single case. An agent of this model cuts output by itself, and mostly copes. A focused context should matter in harder failures and long sessions, and those were not measured.

**The method.** An agent got the same task again and again: make the tests of a small made-up project pass without changing them. Only one sentence of the prompt differed, the one about how to run the tests. Measured on 2026-12-26 with Claude Code 2.1.358 and `claude-sonnet-5-6` on macOS, [as described](integration-reference.md#measuring-delegation). The [script, the projects and the numbers of each run](../tests/measure/README.md) are in the repository. All 59 runs ended with every test passing and the tests unchanged. That number includes a dry run with the settings of the user, which is in no table here.

**† marks what comes from reading the transcripts**, here, [above](#when-it-refuses) and [below](#recipe-against-pipe), which are not kept. The rest can be worked out from the numbers of each run.

**The host denied at least one command in every run**, because only a few were allowed. Of 79 denials, 51 were an attempt to change files with `sed` or `perl` in the shell, and the agent then used its tool for editing. 10 read the exit code of the pipe, one in each run whose prompt spoke of it. The other 18 were mostly loops, and searches with patterns that the host did not accept.†

The tables show medians, with the lowest and the highest run if they differ. **New context** is the input of the last request minus that of the first, in tokens: all that the task added to the conversation. The number of tokens written to the cache is close to it, but also depends on what earlier runs left there. **Failures in it** counts those the first result with a failure named. That result can hold the output of other commands too. **Total input** is what all requests of a run sent, most of it cached. **Cost** is in dollars and [evened out](../tests/measure/README.md#the-columns), because runs share a cache that single tasks would not.

**The second measurement** has 5 runs for each line. M has 54 tests, 4 of which fail, and L has 286, 15 of which fail:

| Project | How the agent was told to run the tests | New context | Requests | Test runs | Bytes of the first result | Failures in it | Total input | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| M | Nothing said | 11.2k (10.0k–12.1k) | 8 (7–9) | 3 | 5,236 (5,158–6,602) | 2 of 4 | 222k (203k–249k) | 0.082 (0.077–0.087) |
| | `cargo test --no-fail-fast 2>&1` | 12.4k (10.2k–12.6k) | 7 (6–7) | 2 | 10,039 | 4 of 4 | 205k (163k–206k) | 0.081 (0.070–0.083) |
| | The same, into the skill | 8.4k (7.2k–8.5k) | 6 (6–7) | 2 | 4,921 | 4 of 4 | 160k (149k–189k) | 0.063 (0.057–0.064) |
| L | Nothing said | 15.6k (14.0k–17.0k) | 9 (9–12) | 4 (3–4) | 4,058 (3,172–4,098) | 3 of 15 | 258k (251k–355k) | 0.113 (0.103–0.126) |
| | `cargo test --no-fail-fast 2>&1` | 16.4k (11.7k–18.1k) | 8 (6–9) | 3 (2–3) | 10,040 (3,163–10,040) | 8 (3–8) of 15 | 240k (170k–283k) | 0.114 (0.085–0.123) |
| | The same, into the skill | 14.9k (11.3k–21.4k) | 8 (7–9) | 2 | 10,041 | 13 of 15 | 235k (228k–255k) | 0.108 (0.097–0.132) |

- **Without `--no-fail-fast`, only the failures of the first binary are there to see**: 2 in M and 3 in L. All 10 agents without instructions ran the tests again with it.
- **Without the skill, the host cut the full output too.** In L, the agent saw the names of 8 failures in 4 of 5 runs, and where 3 or 4 of them failed. In the fifth it cut the output itself and saw 3. In M it saw all 4 names, and where 3 of them failed. The skill showed the place of each failure that it named.
- **Tokens and cost, against the same command without the skill:** in M 22 % less of both at the median, where the ranges overlap for the total input and not for the cost. In L 2 % and 5 % less, with ranges that overlap widely and means that are a little higher. That is no saving.

**The third measurement** repeats the last line of L with 5 runs, after the answer was limited to 8000 bytes. All else is the same. The other lines and M were not measured again:

| Project | How the agent was told to run the tests | New context | Requests | Test runs | Bytes of the first result | Failures in it | Total input | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| L | `cargo test --no-fail-fast 2>&1`, into the skill, before | 14.9k (11.3k–21.4k) | 8 (7–9) | 2 | 10,041 | 13 of 15 | 235k (228k–255k) | 0.108 (0.097–0.132) |
| | The same with the shorter answer | 9.6k (8.7k–10.2k) | 7 (7–9) | 2 | 7,215 | 15 of 15 | 192k (185k–240k) | 0.081 (0.080–0.084) |

- **The host cut nothing**, and the agent got the reason of all 15 failures.
- **The agent read less of the project.** With the longer answer, 2 of 5 runs read all test files, about 21,600 characters.† With the shorter one, none did. Whether the cut was the cause is not known.
- **Tokens and cost, against the same command without the skill:** 20 % less total input at the median, where the ranges overlap, and 28 % less cost, where they just do not.

**The first measurement** has 3 runs for each line, and 2 for `tail` in M. It uses `cargo test` without `--no-fail-fast`. S has 8 tests, 1 of which fails:

| Project | How the agent was told to run the tests | New context | Requests | Test runs | Bytes of the first result | Failures in it | Total input | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| S | `cargo test` | 3.7k (3.3k–3.7k) | 6 (6–7) | 2 | 2,324 | 1 of 1 | 141k (141k–166k) | 0.036 (0.034–0.039) |
| | `cargo test 2>&1`, into the skill | 2.1k (2.0k–2.4k) | 6 (6–8) | 2 | 341 | 1 of 1 | 134k (133k–181k) | 0.030 (0.029–0.037) |
| M | `cargo test` | 11.3k (10.6k–12.1k) | 7 (7–8) | 3 | 5,401 (5,162–6,602) | 2 of 4 | 201k (195k–223k) | 0.076 (0.076–0.086) |
| | `cargo test 2>&1`, into the skill | 7.5k (7.2k–8.2k) | 9 (8–10) | 3 | 3,024 | 2 of 4 | 226k (197k–252k) | 0.071 (0.061–0.072) |
| | `cargo test 2>&1 \| tail -n 40` | 9.7k (9.3k–10.1k) | 8 | 2.5 (2–3) | 3,434 (3,373–3,494) | 2 of 4 | 212k (210k–214k) | 0.073 (0.073–0.073) |
| L | `cargo test` | 18.8k (11.1k–19.5k) | 8 (8–9) | 3 (2–3) | 3,363 (3,092–4,061) | 3 of 15 | 243k (237k–248k) | 0.123 (0.089–0.132) |
| | `cargo test 2>&1`, into the skill | 12.3k (11.7k–13.7k) | 15 (14–15) | 6 | 2,324 | 3 of 15 | 404k (378k–427k) | 0.116 (0.113–0.126) |
| | `cargo test 2>&1 \| tail -n 40` | 12.0k (11.6k–13.2k) | 15 (14–15) | 6 (6–8) | 1,966 (1,966–2,087) | 3 of 15 | 414k (379k–415k) | 0.115 (0.107–0.123) |

- **Told to use the skill without `--no-fail-fast`, the agent went from binary to binary.** In L that took 15 requests instead of 8, and 67 % more total input than the agent on its own. New context was lower at the median, but the ranges overlap.
- **`tail` did about as well there as the skill.** But its 40 lines named the failures of the binary and left out where one of them failed.
- **The prompt of the skill cost it one more request in each run.** It had a sentence about the exit code, and the host denied the command that the agent wrote for it. That is about 21k tokens of cached input, which belong to the prompt and not to the skill. Runs without that sentence had other denials.†

##### What the agent did

- **On its own, it cuts the output itself.** In all 19 runs whose prompt named no more than `cargo test`, or nothing, the first one already went into `tail`. So the size of the raw output is not what the skill saves.
- **The host cuts the output of a command that failed.** 17 results arrived cut, all of failed commands. Of each, the agent got exactly 10,000 characters, the line with the exit code included, and a note in the middle about how many were left out. The longest result of a failed command that arrived whole had 7,567 characters, so where between the two the limit lies was not seen.†
- **It did not cut the results of commands that succeeded**, up to 21,626 characters, the longest one seen. That is why some results in the numbers are longer than the cut ones. A pipe into `tail` or `grep` ends with their exit code, so it counts as a success also if tests failed.†
- **What was cut:** the full output of L, with 50,613 bytes, and of M, with 14,366, and the first answer of the skill for L, with 11,842.†
- **On its own, it adds `--no-fail-fast`** in M and L, in all 16 runs. If the prompt names a command without it, the agent mostly keeps to that command.
- **It never went around the skill.** In no run did it run the tests without the skill to see more. The two failures that were cut out in L had the same cause as one that it saw, and it fixed them with that one.†
- **Once it was misled by a cut output**, in 1 of the 5 runs with `tail`. The 40 lines named three failures and showed the message of only one. The agent guessed the cause of the other two, counted places from 1 instead of 0, and the next test run failed. It then read the tests and put it right. The skill showed the message of each failure that it named.†
- **It never took a cut output for a good run** and never stopped early.†

The limits: one model, one host, made-up projects, short sessions, code that compiles, and 2 to 5 runs for each line. The prompts are ours, and the settings of the user were off, so no other tool shortened the output. `tail` was not tried together with `--no-fail-fast`. The skill never refused, so nothing is known about what an agent does then. What a [tool in every request](integration-reference.md#measuring-delegation) costs was not measured. This skill has none.

#### Recipe against pipe

**A [recipe](#recipes-in-the-terminal) took no more rounds than the pipe. In the smaller project it was at least as good by all three measures, and this was not shown for the larger one**, where the agent cut its answer in 2 of 5 runs and then did not see all failures. **[With a new end of the answer](#after-the-fix), agents still cut it, and saw all failures by name. Told to read all of it, none cut it.**

This is the fourth measurement, made on 2026-12-26 with the same model, host and projects as [above](#whole-tasks), 5 runs for each line. The two sentences in the prompt were "Run the tests as `cargo test --no-fail-fast 2>&1 | buddy run test-failures`." and "Run the tests as `buddy run unit-tests`." The recipe runs the same command with the same reducer, and was approved before each run. **The permissions differed too:** beside reading and editing, the agent could run `cargo test`, `cargo build`, any `buddy run` and `echo` with the pipe, and only `buddy run unit-tests` with the recipe. The projects were git repositories this time, for both lines, with the definition in them. So these numbers compare with each other better than with those above. All 20 runs ended with every test passing and the tests unchanged.

| Project | Run through | New context | Requests | Test runs | Bytes of the first result | Failures in it | Total input | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| M | Pipe | 8.6k (8.5k–8.7k) | 7 (6–7) | 2 | 5,256 | 4 of 4 | 191k (160k–191k) | 0.067 (0.062–0.068) |
| | Recipe | 8.2k (7.0k–8.3k) | 6 (6–7) | 2 | 5,605 (5,500–5,693) | 4 of 4 | 159k (157k–189k) | 0.062 (0.053–0.065) |
| L | Pipe | 10.4k (8.9k–11.0k) | 9 (6–9) | 2 (2–3) | 7,215 (7,215–7,595) | 15 of 15 | 242k (164k–258k) | 0.085 (0.080–0.098) |
| | Recipe | 11.4k (8.1k–17.8k) | 7 (6–8) | 2 | 7,595 (2,974–7,667) | 15 (8–15) of 15 | 195k (153k–231k) | 0.088 (0.070–0.116) |

- **Rounds:** no more test runs and no more requests. The ranges of the requests overlap. One run with the pipe in L needed a third test run: the agent had seen all failures and still guessed one cause wrong.†
- **New context:** in M about 5 % less at the median, and the ranges do not overlap. In L about 10 % more, with ranges that overlap widely. The answer itself is the same, byte for byte. The first results differ in size where the agent ran other commands in the same call, such as `git ls-files`, or cut the answer.
- **Failures lost:** none through the pipe. With the recipe, 2 of the 5 agents in L wrote `buddy run unit-tests 2>&1 | tail -60`, or `-80`.† That cut off the counts and the list of names, which stood at the top. They saw 8 and 11 of the 15 failures. Both still mended all bugs with 2 test runs, but one of them read all test files and had the largest new context, 17.8k tokens.† No agent put anything behind the pipe into the skill. A short command does not show that its answer is short already, which may be why. But 2 of 5 against 0 of 5 can be chance, and in M no answer was cut. What was done about it, and what came of it, stands [below](#after-the-fix).
- **The exit code:** no agent asked for it, with either command. The prompt did not speak of it, unlike in the first measurement. Behind `tail` the exit code of the recipe is lost, as in every pipe.
- **Permissions:** `Bash(buddy run unit-tests)` was enough, also with other commands that only read beside it, and with `2>&1 | tail`.† The pipe needs `cargo test` and `buddy run` allowed. The command for the tests was never denied by itself, in either form.† So this measurement shows no denial that the recipe removes. Each run had one or two others, 23 in all: 19 to change files with `sed` in the shell, one to do that with a Python script, and 3 to read files.†
- **No agent tried to go around the recipe**, neither with `cargo test`, which was not allowed there, nor by learning anything. None met an exit code other than 0 and 1, so nothing is known about what an agent does then.
- **Time**, measured separately, without an agent and not in the numbers of the runs: the recipe took 95 ms and the pipe 88 ms in M, and 119 and 112 ms in L, with everything built. These are medians of 15 runs of a release build on a Mac mini.

The limits are those above: one model, one host, two made-up projects, short sessions and 5 runs for each line.

##### After the fix

**Before**, the counts and the names of all failed tests stood at the top of the answer, where `tail` cuts them off. **The fix** puts the names at the end, several to a line. The last line has the counts and says how many lines stand above it.

The fifth measurement, made on the same day, repeats the recipe in L with that, 5 runs for each line. "Told to read all" adds one sentence to the prompt, the one from the [instructions for an agent](agent-integration.md#a-command-for-your-agent): "The answer is short already, so read all of it, without `tail` or `head`." All 10 runs ended with every test passing and the tests unchanged. The first two lines are those of the fourth measurement and were not repeated:

| L, run through | New context | Requests | Test runs | Bytes of the first result | Failures named in it | With their reason | Total input | Cost |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Pipe, before | 10.4k (8.9k–11.0k) | 9 (6–9) | 2 (2–3) | 7,215 (7,215–7,595) | 15 of 15 | 15 | 242k (164k–258k) | 0.085 (0.080–0.098) |
| Recipe, before | 11.4k (8.1k–17.8k) | 7 (6–8) | 2 | 7,595 (2,974–7,667) | 15 (8–15) of 15 | 15 (7–15) | 195k (153k–231k) | 0.088 (0.070–0.116) |
| Recipe, new end | 9.4k (7.5k–12.3k) | 7 (6–7) | 2 | 4,451 (3,422–7,734) | 15 of 15 | 8 (5–15) | 184k (151k–198k) | 0.078 (0.066–0.092) |
| Recipe, new end, told to read all | 8.2k (7.6k–11.4k) | 7 (6–9) | 2 | 7,282 | 15 of 15 | 15 | 186k (153k–250k) | 0.073 (0.065–0.094) |

- **The new end did not stop agents from cutting:** 3 of 5 did, with `tail -80` twice and `tail -60` once.† An agent writes `tail` before it has seen any answer, so the answer cannot prevent it.
- **It did what it is for:** all 5 saw the names of all 15 failures and the counts, the three that had cut too. Those three saw the reason of only 8, 8 and 5 failures. They read the source and mended all bugs at the first attempt.†
- **Told to read all, none of 5 cut the answer**, and all saw the reason of every failure. 0 of 5 against 3 of 5 can still be chance.
- **New context** is lower at the median than before, for the recipe and for the pipe. All ranges overlap, so this is no more than a hint.
- As before, no agent met an exit code other than 0 and 1, asked for the exit code or tried to run the tests in another way.

**What limits this:** the lines were measured one after the other, and not in turn. The pipe was not repeated with the new end, and M was not measured with it. The other limits are those above.

#### The size of one result

**This is the size of one tool result, and not the saving of a whole task.** It compares with the raw output, which [an agent of the model above does not read](#whole-tasks): it cuts the output itself, or its host does.

Bytes of the recorded outputs in `tests/cargo_test/`, and tokens at a rough 4 bytes each, without a tokenizer. The fixtures are far smaller than a real suite.

| Fixture | What it holds | Output of `cargo test` | Text | JSON | Tokens, output → text |
| --- | --- | --- | --- | --- | --- |
| `pass` | 4 tests pass | 875 | 77 | 357 | 219 → 19 |
| `verbose_pass` | The same with `-v` | 3209 | 77 | 357 | 802 → 19 |
| `nothing_ran` | A filter that no test fits | 536 | 77 | 357 | 134 → 19 |
| `slow` | Two tests that take over 60 seconds | 648 | 75 | 357 | 162 → 19 |
| `awkward` | A good run with words of failure in names, a warning and a reason | 1487 | 77 | 357 | 372 → 19 |
| `future_rust` | A good run with cargo's note about a future version of Rust | 1920 | 75 | 357 | 480 → 19 |
| `failures` | 11 failures of many kinds in 3 test binaries and doctests | 4517 | 2432 | 3765 | 1129 → 608 |
| `color` | The same with colors | 5169 | 2432 | 3765 | 1292 → 608 |
| `verbose` | The same with `-v` | 7557 | 2354 | 3565 | 1889 → 588 |
| `quiet` | The same with `-q` | 3873 | 2316 | 3519 | 968 → 579 |
| `fail_fast` | The first binary of it, where cargo stopped | 2314 | 1539 | 2646 | 578 → 385 |
| `nocapture` | `--nocapture` | 2097 | 1512 | 2570 | 524 → 378 |
| `nocapture_backtrace` | The same with `--test-threads=1` and `RUST_BACKTRACE=1` | 9096 | 1608 | 2452 | 2274 → 402 |
| `show_output` | `--show-output` | 2365 | 1539 | 2646 | 591 → 385 |
| `stdout_only` | Without `2>&1` | 2058 | 1409 | 2423 | 514 → 352 |
| `backtrace` | One failure with `RUST_BACKTRACE=1` | 1826 | 653 | 675 | 456 → 163 |
| `workspace` | Two crates with a failure of the same name | 1450 | 579 | 786 | 362 → 145 |
| `doctests` | Doctests, 4 of which fail in different ways | 1769 | 1086 | 1394 | 442 → 272 |
| `doctest_bundle` | A failed doctest of edition 2024 | 1202 | 468 | 610 | 300 → 117 |
| `crash` | A test that aborts the process | 1089 | 322 | 509 | 272 → 80 |
| `crash_one_thread` | The same with `--test-threads=1` | 511 | 406 | 515 | 128 → 102 |
| `crash_quiet` | The same with `-q` | 620 | 253 | 497 | 155 → 63 |
| `noisy_crash` | A failure behind other text, and then a crash | 549 | 638 | 679 | 137 → 160 |
| `noisy_crash_quiet` | The same with `-q` | 296 | 603 | 630 | 74 → 151 |
| `doctest_exit` | Doctests that end their process | 1045 | 805 | 1099 | 261 → 201 |
| `verbose_filter` | `-v` and a filter with a hyphen | 2052 | 452 | 612 | 513 → 113 |
| `stack_overflow` | A failure, and then a test that fills the stack | 615 | 780 | 787 | 154 → 195 |
| `worker` | A thread of a test that fills its stack | 602 | 558 | 667 | 150 → 140 |
| `worker_one_thread` | The same with `--test-threads=1` | 623 | 594 | 682 | 156 → 148 |
| `twins` | Three binaries of one name, the last of which crashes | 953 | 427 | 520 | 238 → 107 |
| `twins_verbose` | The same with `-v` | 4403 | 410 | 503 | 1101 → 102 |
| `twins_exit` | The same with the exit code 101 | 766 | 413 | 506 | 192 → 103 |
| `twins_exit_main` | The second of them ends with 101 | 528 | 388 | 512 | 132 → 97 |
| `placed` | 6 targets whose files are in unusual places, each with a failure | 3671 | 1571 | 1969 | 918 → 393 |
| `placed_bin` | One of them ends with 101 | 278 | 375 | 504 | 70 → 94 |
| `own_harness` | A binary with a harness of its own that panics | 649 | 496 | 585 | 162 → 124 |
| `own_harness_verbose` | The same with `-v` | 2613 | 481 | 570 | 653 → 120 |
| `own_harness_quiet` | The same with `-q` | 318 | 494 | 588 | 80 → 124 |
| `late_exit` | A binary that ends with 101 after a good summary | 389 | 346 | 503 | 97 → 86 |
| `fake_failures` | A test that writes `failures:` and aborts | 1047 | 351 | 520 | 262 → 88 |
| `not_compiled` | 4 compiler errors, each reported for two targets | 1418 | 514 | 883 | 354 → 128 |
| `not_compiled_color` | The same with colors | 2119 | 514 | 883 | 530 → 128 |
| `build_waits` | 1 compiler error, while another crate still builds | 508 | 211 | 498 | 127 → 53 |
| `build_waits_loud` | The same for two targets, and then a warning of the other crate | 996 | 226 | 513 | 249 → 56 |
| `syntax_error` | 1 compiler error | 926 | 215 | 505 | 232 → 54 |
| `linker` | A symbol that the linker does not find | 1413 | 210 | 506 | 353 → 52 |
| `build_script` | A build script that panics | 436 | 247 | 541 | 109 → 62 |
| — | Buddy's own suite, before the tests of this skill were extended | 38288 | 52 | not measured | 9572 → 13 |
| — | The unit tests of Buddy, with one of 204 made to fail | 16556 | 364 | not measured | 4139 → 91 |
| — | 15 made-up failures, each with 3 lines of message and 12 other lines of 60 characters | 16299 | 7344 | 14926 | 4075 → 1836 |
| — | 100 made-up failures, each with 5 lines of message | 46676 | 7469 | 15446 | 11669 → 1867 |
| — | 300 made-up failures, each with 3 lines of message | 103276 | 7502 | 21607 | 25819 → 1876 |

The two rows about Buddy's own suite were measured before the text got its list of names and its bound of 8000 bytes.

A run of a few failures and little else shrinks to about three quarters or less. A crash does too, but with `-q` or a harness of its own the answer can be as long as the output or longer. JSON takes more than the text, often about twice as much, and can be nearly as large as the output itself, or larger. What a passing test costs, one line each, is saved in full.

## Reference skill — git-summary

This specification stays as the example of how precise a skill contract must be.

`buddy learn git-summary` enables the bundled implementation. It performs no download. `buddy run git-summary` inspects the current workspace. MCP requests require a matching [local workspace grant](integration-reference.md#mcp-and-workspace-grants). Both routes use the same handler.

Example output for `buddy run git-summary --json`:

```json
{
  "branch": "main",
  "staged": 2,
  "unstaged": 1,
  "untracked": 3,
  "conflicted": 0
}
```

- Count paths. A partially staged file contributes to both staged and unstaged totals. Count a rename once. Count conflicts separately and exclude ignored files.
- Use a null branch for detached HEAD. An unborn branch retains its name.
- Return a typed failure for paths outside a repository, denied access or unavailable skills. Use a nonzero CLI exit status and grant no XP.
- Keep the result compact. Omit paths, diffs, remote URLs and raw logs. Use machine-readable Git output that handles unusual filenames. Avoid shell interpolation, network access and optional index writes.

## Inspection contract

Use the counting semantics of `git status --porcelain=v2 -z --untracked-files=all --find-renames=50% --ignore-submodules=all`. Expand untracked directories into individual files. Override user and repository defaults for untracked mode, rename detection and threshold. Exclude submodule changes and never descend into submodules. Apply the worktree's ignore rules. The command describes expected output, not a safe way to inspect arbitrary repositories.

For both CLI and MCP, use an in-process reader that cannot launch external helpers. Disable filesystem monitors, hooks, external diff drivers, lazy network fetches and external filters. Reject unsupported clean or process filters with `unsupported_repository` before comparing content. Ignore configuration includes outside the authorized scope. If the backend cannot enforce these limits, fail closed. Never fall back to an unrestricted Git subprocess.

Test with harmless sentinel fixtures for fsmonitor, clean and process filters, and a nested submodule. Verify no helper ran, no submodule was inspected and rejected runs earned no XP. Run the same nested untracked files and staged rename fixture with conflicting user settings (`status.showUntrackedFiles=no`, `status.renames=false`) and assert identical counts.

## Recipes in the terminal

Implemented, as the first slice of the stage "Skills where you work". A **recipe** is a command that you would run anyway, and a bundled reducer that makes a short answer of its output. A repository brings the definition, you approve it once, and then one short command runs it:

```sh
buddy skills            # what is there, and what was learned here
buddy learn unit-tests  # look at it and approve it, only in a terminal
buddy run unit-tests    # run it, also by an agent
buddy forget unit-tests # take the approval back
```

It removes two things that an agent stumbled over in the first [measurements](#whole-tasks): the long command with a pipe, and the exit code that the pipe hides. [Measured against the pipe](#recipe-against-pipe), it took no more rounds, but in the larger project 2 of 5 agents cut the answer with `tail` and did not see all failures. Since [the end of the answer has the names and the counts](#after-the-fix), agents that cut it saw all of them by name.

### The definition

One file for each recipe, `.buddy/skills/<id>.json` in the root of the work tree:

```json
{
  "v": 1,
  "id": "unit-tests",
  "about": "Runs the unit tests and returns the failures",
  "command": ["cargo", "test", "--no-fail-fast"],
  "reducer": "test-failures",
  "timeout_seconds": 300
}
```

| Key | Rule |
| --- | --- |
| `v` | 1 |
| `id` | The name of the file. Up to 40 lowercase letters, digits and hyphens, with a letter first. Not the name of a bundled skill. |
| `about` | May be left out. Up to 200 characters. |
| `command` | The program and up to 99 arguments. No shell reads it, so nothing in it is expanded. |
| `reducer` | `test-failures`, the only one so far |
| `timeout_seconds` | 1 to 3600. 600 if left out. |

- Any other key, a key that is there twice, anything but a JSON object, or a file of more than 8 KiB is an error. So is a link in place of the file or of a folder above it.
- **A program without a slash** is looked up in `PATH` when you approve the recipe. That absolute path is kept, and exactly it runs later, whatever `PATH` says by then. The file it leads to through all links is kept too, and shown. **If it leads to another file later, the recipe has to be learned again**, also after an update by a package manager that puts each version into a folder of its own, such as Homebrew. Parts of `PATH` that are no absolute folder are skipped. A program that is in the repository, or leads there, is refused at `learn` and at each run, because it would be that of one work tree for all of them.
- **A program with a slash** is a path from the root of the work tree, such as `./scripts/test`. Each worktree runs its own. One that leads out of the repository is refused, and so is an absolute path.

### What an approval is

`buddy learn` shows the program with its full path, each argument in a line of its own, the reducer, the time limit, the repository and what a yes means. **The question comes with a summary that fits on one screen of 24 lines and 80 columns**, however long the definition is: the program, what it leads to, the number of arguments and how many lines all of it takes above, the repository and what a yes means. Only there, a long path is cut in the middle, with the number of characters that are missing. Everything stands in full above it. Arguments are in quotes, and everything but printable ASCII is written as its number. So no space, control character or letter that looks like another can hide anything. If the recipe was learned before with another definition, both are shown.

- **It needs a terminal** for the question and the answer, and there is no option to agree in advance. That keeps an agent from teaching itself by accident. It is no protection from an agent that may run any command as you: it can make a terminal, or write the file of the approvals.
- **It holds for the exact bytes of the definition, one repository and this device.** Another clone, a copy of the folder or another device asks again. So does one changed byte.
- **The repository is known by the path of its common git directory.** Linked worktrees share the approval, but only those that the repository lists itself. A `.git` file that merely points to it is refused. **If you delete a repository and put another one at the same path**, the approval holds there too, for the same definition.
- **There is one approval for each name.** If two worktrees have different definitions, only the one learned last runs.
- It is kept in `recipes.json` in the [data directory](architecture.md#data-directory), outside `events/`, with the whole definition. If a link or anything else that is no plain file stands there, it is not read, and no recipe runs. Nothing in a repository or in a synced log counts as an approval, and if the data directory is inside the repository, no recipe of it runs. Its git directory, its main work tree and all worktrees that it lists count as inside.
- **For a Python project**, `["uv", "run", "pytest"]` works in every worktree, and so does `["./.venv/bin/pytest"]` where that environment exists. `["pytest"]` with an activated environment in the repository is refused, because it would be that of one worktree for all. `["./.venv/bin/python", "-m", "pytest"]` is refused too: that file is a link to the Python outside of the repository.
- Submodules, repositories with a separate git directory and folders without git are refused for now.

**Approval is consent, not isolation.** The [table below](#what-a-skill-of-your-own-is) says what is not pinned, first of all the code that the command runs, and the environment.

### What a run does

It reads the definition once, compares it with the approval and starts what it compared, in the root of the work tree you stand in, with your environment and without input. stdout and stderr go into one pipe, in their order. **It never asks anything.** The answer is that of the reducer, as [text](#the-answer-as-text) of at most 8000 bytes or [as JSON](#the-answer-as-json). Nothing is stored, and there is no XP.

**"Passed" needs three witnesses:** the two gates of the reducer, and the exit code 0 of the command. If the output and the exit code contradict each other, in whichever way, there is no answer.

| Exit code | Meaning |
| --- | --- |
| 0 | The reducer and the command agree that all is well |
| 1 | They agree that something failed |
| 2 | No answer that can be trusted: the reducer did not understand the output, it contradicts the exit code of the command, or it is larger than 8 MiB. stderr says which, and the exit code of the command. Wrong arguments too, as everywhere. |
| 3 | Not learned for this repository on this device, or the approvals cannot be read |
| 4 | The definition is not the one that was learned, or the program leads to another file than then |
| 5 | There is no recipe here: no repository, one that is refused, no such definition, or one that is a link, too long or no text. Always so on Windows. |
| 6 | The program could not be started, or is no longer where it was. For one in the repository, also if it leads out of it by now. |
| 7 | A signal ended the program. What it had started is ended too. |
| 8 | It still ran at its time limit, and was ended. If the reducer can tell which test was still running, stderr names it. |
| 129, 130, 143 | Buddy itself was asked to end by SIGHUP, SIGINT or SIGTERM. 129 also if its caller is gone. |

From 2 on, stdout is empty and stderr holds the reason, for 3 and 4 with the command that you would have to run. A refusal repeats nothing from a definition that was not approved, because an agent reads it. `buddy skills` does not either.

- **The program has no terminal.** Its stdin is empty, and it runs in a session of its own, so `/dev/tty` cannot be opened either. For that, Buddy starts its own binary a second time under the name `buddy-apart`, which leaves the terminal and becomes the program. That name is no command of Buddy, and gives nothing to anyone who could not already run any program. A program that asks for a password or a confirmation gets no answer at once. In the session of Buddy, the system would stop it until the time limit, and an agent could not answer anyway.
- **The program gets a process group of its own.** At the time limit or a signal, the whole group is asked to end, and after 2 seconds it is killed. A program that was stopped is no exception. So a test binary that hangs does not outlive cargo. Something that moves to another process group or session itself does, such as a job under `set -m` in a script. If Buddy itself is killed with SIGKILL, the program goes on.
- **What the program leaves running when it ends by itself**, with any exit code, such as a build server, goes on as it would without Buddy. If it holds the pipe open, Buddy waits 2 seconds and then answers with what was written.
- There is always a time limit, because an agent that waits for a hanging test has no other way to learn of it. The host may have a shorter one of its own.
- **On Windows, `learn` and `run` refuse recipes.** Ending all that a command started needs a job object there.
- In an answer that left something out, the hint names a command for one test. It begins as that of the recipe does, up to `pytest` or `cargo test`. If the recipe runs neither by name, as with a script, the hint has only the name of the tool.

## Learning

> **Implemented** for recipes of a repository in the terminal, as [described above](#recipes-in-the-terminal): `buddy skills`, `buddy learn`, `buddy forget` and `buddy run`. Still planned: that bundled skills and those of the user are learned, events for that, and all about other devices.

A Buddy has a skill only after it was taught that skill. Whatever is present at user or project scope is listed as available, and never runs, appears as a command or reaches an agent by itself.

| Command | What it does |
| --- | --- |
| `buddy skills` | Lists the learned skills, and apart from them those that are only available, each with its source. Runs none. |
| `buddy learn <skill>` | Teaches one and confirms it on this device. Shows what it is, for a [recipe](#what-a-skill-of-your-own-is) the exact command and the repository, and asks. Used again on another device or in another repository, it only confirms. |
| `buddy forget <skill>` | The way back. It also removes the confirmations on this device. |
| `buddy run <skill>` | Runs a skill that is learned and confirmed here. Refuses any other. |

| What | Where it is recorded | Does it travel? |
| --- | --- | --- |
| That the Buddy knows a bundled skill or one of the user's | An event in the log, with the Buddy, the source and the ID of the skill | Yes, like its name |
| That it knows a skill of a project | With the confirmation, for this repository on this device | No. The logs hold only the name of a folder, and that does not tell two repositories apart. |
| The definition of a user's skill | In the data directory | No, like [your own pet](agent-integration.md#your-own-pet) |
| The confirmation, for a recipe the approval of its command | In a file of the device, outside `events/` and outside every repository | Never |

**What arrives by sync switches nothing on.** Whoever can write to the sync repository can write that a skill was learned. So each device asks once before it uses a skill that arrived as learned, also a bundled one. Until then, `buddy skills` lists it as `learned, not confirmed on this device`, `buddy run` refuses it, and it gets no tool. This follows the rule that nothing received [becomes a command, an argument or a path](integration-reference.md#the-jump).

- Only definitions that were approved on this device may appear in the name or the description of a tool. A model reads it, so no text from a synced event may get there.
- In lists and questions, IDs and `about` texts are [cleaned](domain-model.md#events) as names are today.

`buddy learn` needs a terminal, has no `--yes` and does not exist inside Claude Code. That keeps an agent from approving by accident. It is no protection from an agent that may already run any command as the user. **The cost:** someone who uses only the desktop app or VS Code has to open a terminal once for each skill. A confirmation inside the mod is [to be tried](#to-be-tried).

**What would be stored in addition:** in the event log, and so in the sync repository, the source and ID of each learned skill that is bundled or the user's own. The user chooses the ID of their own skill, so it can say something private, and `buddy learn` has to say that it travels. Only on the device: the confirmations, with full paths of repositories and programs, and the mark of each repository.

## Three sources

> **Implemented** is the source "project". A bundled skill still runs without being learned. Sources in names, such as `project:test-failures`, are planned: until then, a recipe cannot have the name of a bundled skill. A folder without git has no recipes yet.

| Source | Where the definition lives | Before it runs |
| --- | --- | --- |
| Bundled | In the program | Learn it, and confirm it once on each device |
| User | `skills/<id>.json` in the data directory | Learn it, and approve it for each repository on each device |
| Project | `.buddy/skills/<id>.json` in the repository | Learn and approve it for this repository, on each device |

- **An approval holds for the exact bytes of the definition and for one repository**, also for a user's skill. `npm test` runs what the repository says, so approving it in one says nothing about another. Another clone asks again. It is never given for all repositories at once, because an agent could then run the code of one the user never looked at.
- **Linked worktrees share the approval of their repository**, which is known by the canonical path of its common git directory. A branch switch in one checkout changes the code that a recipe runs just as much as another worktree does. Asking in each one would add no protection, and agents that work in fresh worktrees could never use a recipe. A worktree whose definition differs asks again.
- A folder counts as a linked worktree only if the repository itself lists it. A `.git` file that merely points to an approved repository is not enough, because a folder from elsewhere could bring one. A folder without git is known by its own canonical path.
- **A changed definition asks again**, and shows the old and the new command. Until then, the skill does not run.
- The file that was checked is the one that runs: read it once, compare the hash, and use what was read.
- Only the root of the repository is searched for `.buddy/skills`, also if it holds several packages.
- **A repository can never approve itself.** Nothing in it is read as an approval, a grant or a wish to be learned.
- Names never hide each other. If a project has a skill with the name of a bundled or a user's one, `buddy run` wants the source too, as in `project:test-failures`.

## What a skill of your own is

> **Implemented** for a repository, with the exceptions in [the section above](#recipes-in-the-terminal). The exit code of the command is not part of the answer: it decides whether there is one.

Skills at user and project scope are Buddy's own. Such a skill is a **recipe**: a command the user would run anyway, and one of Buddy's bundled reducers that turns its output into a compact result.

```json
{
  "v": 1,
  "id": "unit-tests",
  "about": "Runs the unit tests and returns the failures",
  "command": ["cargo", "test", "--lib"],
  "reducer": "test-failures",
  "timeout_seconds": 300
}
```

- The command is a list of arguments. No shell reads it, so nothing in it is expanded.
- The program, the first argument, is looked up when the recipe is approved: in `PATH`, or from the root of the repository if it has a slash. The question shows the absolute path. The approval keeps it for a program from `PATH`, and exactly that path runs later, whatever `PATH` says by then. A program inside the repository is kept relative to the root, so that a worktree runs its own and not that of another one. One that leads out of the repository is refused. If nothing is there any more, it asks again.
- It runs in the root of the repository, or of the worktree it is called in, with the environment of the caller and without input. It is stopped after its time, and when its caller is gone.
- Reducers are part of Buddy: test failures first, then perhaps compiler errors, or the last lines without repeats. The last one is mere shortening, so it has to show that it is worth anything.
- Buddy keeps no output, because it can hold private text. An agent that needs more than the result runs the command itself.
- The result holds the exit code of the command, which a pipe hides. If the reducer does not understand the output, the run failed.

**Approval is consent, not isolation.** The command runs with all rights of the user. So approving one means as much as allowing that command in that repository for good, and the question has to say so.

| Pinned by the approval | Not pinned |
| --- | --- |
| The definition, byte for byte | The code that the command runs. `cargo test` runs whatever is in the repository that day. |
| The path of the program | The program at that path, which an update or a script in the repository can replace |
| The repository, with its worktrees | Other programs that the command starts |
| | The environment. Variables such as `PATH` or `RUSTC_WRAPPER` can make an approved `cargo test` start another program. |

**The environment is a risk that stays.** Through the tool of the mod, it is that of Claude Code, and the agent does not set it. In a shell, `VAR=x buddy run …` is the agent's own command and needs the permission of the host for it. But a user who allowed `buddy run` there for good may have allowed it with any environment. Buddy does not filter it, because build tools need theirs.

**Where this shape is too weak:** the agent cannot say which test to run. Free text as an argument would undo the approval, since many programs take options that run something else. A later version could let a definition list the values that are allowed.

**Where it is more than needed:** an agent that can use a shell gets the same with a pipe into a reducer, under the rules of its host and without any approval in Buddy. A recipe adds a name, a slash command, the exit code and one call instead of a line the agent has to know. So the first reducer comes first, and recipes follow once it has [saved something](roadmap.md#after-v01).

## Who calls

> **Implemented** is the column "Elsewhere". The slash command, the tools and the random mark in their names are planned. They come after `buddy run` with a recipe [was measured](#to-be-tried).

Both the user and the main agent can call a learned skill. **A recipe runs by itself, so it has a slash command and a tool. A reducer needs input, so it has neither.** An agent uses it with a pipe in its own shell, as in `cargo test --no-fail-fast 2>&1 | buddy run test-failures`, under the ordinary permission of the host for that command. A recipe is what joins the command and the reducer into one call. All ways lead to the handler of `buddy run`, which checks the confirmation or approval each time.

| Who | Inside Claude Code | Elsewhere |
| --- | --- | --- |
| The user | `/pet-run <recipe>` of the mod | `buddy run <skill>` |
| The agent by itself | One tool of the mod for each learned recipe, and a pipe into `buddy run` in its shell for a reducer | `buddy run` in its shell, later perhaps [MCP](integration-reference.md#mcp-and-workspace-grants) |

- **One tool for each learned recipe**, so that the permission of Claude Code is given recipe by recipe. Allowing one for good must never cover one that is learned later. Whether it does not has to be [tried](integration-reference.md#a-tool-inside-claude-code).
- **No two recipes share the name of a tool**, because the host may keep a permission by that name. It holds the source and the ID, and for a recipe of a project also a short mark of its repository. Otherwise allowing `unit-tests` in one repository would allow that of another.
- **The mark is random.** Buddy makes it when a recipe of the repository is first approved on this device, and keeps it with the approvals. It is the same for all recipes and worktrees of that repository, and stays when a changed definition is approved. It never comes from a file of the repository, from its path or from sync. Once nothing of the repository is approved any more, the mark is gone, and a later approval gets a new one that no old permission fits.
- A recipe of the user has the same name everywhere. So a permission for its tool can hold in every repository, but only where the user has approved the recipe.
- The mod registers a tool only where its recipe may run: approved on this device for the repository of the session.
- **Each tool costs tokens**, and more recipes cost more. So the tools stay behind the tool search by default, and the cost is [measured](integration-reference.md#measuring-delegation).
- **One slash command** with the recipe as argument is enough for the user. A command for each could collide with others.
- The reference says [what the plugin API offers for this](integration-reference.md#a-tool-inside-claude-code), and what still has to be tried.
- In Codex, an agent can run `buddy run` as any other command. Whether its sandbox lets Buddy read its data directory, and how the agent learns that a skill exists, has to be checked first.

**Skills and commands of Claude Code itself** are something else. They are texts that a model reads, at user scope in `~/.claude/skills` and at project scope in `.claude/skills`. A recipe is an operation with a fixed result.

- Buddy does not read, list or learn them.
- `buddy learn` writes none. It would change files of another program, and such a skill would be there for every session because its file is present.
- A user can write one that tells the agent when to call `buddy run`. That is the user's own doing, and Buddy does not pick it up. The first skill can be tried that way before the mod has tools.

## Extension policy

The first version accepted only bundled operations. [Recipes](#what-a-skill-of-your-own-is) are the first step beyond it: a command the user approved word for word for one repository, run with the rights of the user and without a claim of isolation. A definition cannot declare permissions, because Buddy could not enforce them. Before enabling other third-party executables, downstream MCP tools or model-backed workflows, define how each implementation enforces workspace, network, credential and background execution permissions. Reject unsupported restrictions. Declared permissions alone provide no isolation.

Keep approval local to the device. Never execute downloaded content just because a Buddy learned a skill or acquired a cosmetic item. Treat tool output as untrusted data.

## To be tried

- How much of a command do other hosts show? The limit of 8000 bytes comes from [Claude Code](#whole-tasks).
- Does a more focused context help with harder failures and in long sessions, where an agent can also fail?
- How does the skill compare with `tail` and `--no-fail-fast`, in real projects and with another model?
- What does an agent do after a refusal?
- Does an agent that was told once to read the whole answer still do so late in a long session? [In 5 short runs](#after-the-fix) none cut it.
- What does an agent do with the exit codes 2, 3, 4 and 8 of a recipe?
- Can a recipe run inside the sandbox of Claude Code where one is on? The [API has an option](integration-reference.md#a-tool-inside-claude-code) for it.
- Does a recipe that still runs end with its session, also if the session is killed?
- Does an open session get the tool of a recipe that was just learned, and lose that of one that was forgotten?
- Does the host keep a permission by the name of the tool, or does anything else keep two tools apart?
- Can the user confirm a skill inside the mod? Only if the agent cannot give that confirmation, with any tool or command it has.
- Does an agent find a tool behind the tool search without being told? What does each more tool cost?
- Can an agent in Codex run `buddy run` inside its sandbox?
