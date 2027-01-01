# 039 — What the programs share

**Status** Accepted, and built as decided here.

The CLI, the desktop pet and the mod share no code. [Recorded lines](../../tests/contract/README.md) hold what one of them says to the others. But a few values and rules exist in more than one program without being said in any line: from which alpha on a pixel counts as drawn, for example. Comments said that they were the same, and they were not. Nothing noticed that.

## Who decided

**The owner, on 2026-12-31:** that the open faults are fixed, and that each fix is systematic and not made for the one case.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page, also which of two values holds.

## Decision

1. **One file holds what more than one program goes by,** [`tests/contract/shared.json`](../../tests/contract/shared.json). Each program keeps its own constant or rule, and a test of each compares it with the file. So a value that is changed in one program fails a test there, and one that is changed in the file fails in every program that was forgotten. All of these run in CI. The tests of the mod need Claude Code and do not, so `tests/mod_rules.test.mjs` runs in Node the two files of the mod that hold its rules, which import nothing for that reason.
2. **A rule is one function in each program, and not only one number.** The two thresholds for the alpha were 16 all along. One place compared with `>` and the others with `>=`. So nobody but that function sees the number, and the tests ask it about every value.
3. **Where two programs differed, the value holds that the documentation or the other places already had:**

| What | Before | Now | Why |
| --- | --- | --- | --- |
| The least alpha of a pixel that counts as drawn | 16 in the CLI and for the icon, 17 for the mouse and the effects of the page | 16 | What is seen as part of the pet should not let a click through. The CLI cuts sheets by this value, so it decides what the pet is. |
| How close two clicks are one | 400 ms on the desktop pet, for its key and wherever the system does not count clicks itself. 500 ms in the mod | 500 ms | [The desktop pet's page](../../desktop/README.md#a-key-for-the-next-session) says half a second. That is also the usual time of Windows and macOS for a double click, and a slow one should not open two bottles. |
| Which of many quick clicks count | The first on the desktop pet, every second or third in the mod | The first | Each click belongs to the one before it, also if that one did not count. |
| The longest line of the stream | 512 KiB on the desktop pet. 1 MiB in the mod, by characters and only while the end of the line had not come | 512 KiB in bytes, for every line | [Decision 020](020-the-pet-on-the-desktop.md) names it, and the CLI is tested to stay below half of it. The largest picture takes about 213 KB. |
| Pictures over 192 by 208, more than 48 MiB of them, or more than 200 bottles | Refused by the desktop pet, taken by the mod | Refused | The [stream](../integration-reference.md#the-stream) names the first and the last, and decision 020 all three. The issue did not know of these. |
| A `level` whose XP is not between its bounds | Taken by the desktop pet, refused by the mod | Refused | Buddy never writes one. A reader that takes it shows a level and a way to the next one that do not fit. |

## What this leaves open

- **The page of the desktop pet also goes by the double click of the system,** on macOS and Windows. Who has set a slower one there gets that, so it can only join more clicks and never fewer.
- **A click right after the answer of the last one counts on the desktop pet, and not in the mod.** In the mod, the answer is a text that nobody has read by then. On the desktop pet it is the terminal that comes, and whoever sees it may press the key for the next session at once.
- **The two readers still differ about lines that Buddy never writes.** A `form` without a `key`, a line without a `type`, or a bottle whose time is no whole number ends the stream of the desktop pet, and the mod goes on. The mod checks nothing that it does not use, such as `still`. Only the limits above are the same.
- **More values are the same in several programs without being held together,** such as the pauses before a stream starts again, the time for which the last bottle counts, and the longest name. They agree today.

## What was not chosen

- **A crate that the CLI and the desktop pet share.** The CLI is published alone, and [decision 036](036-modules-by-what-they-are-for.md) wants no new crate. The mod could not use it either.
- **The CLI says the values in the stream.** Then a reader would depend on a newer CLI for something that never changes while it runs.
- **Constants that are read from the file when a program is built.** The package on crates.io holds only `src/`, and the desktop pet and the mod are built without the CLI's folder of tests.
