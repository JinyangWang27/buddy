# 039 — What the programs share

**Status** Accepted, and built as decided here.

The CLI, the desktop pet and the mod share no code. [Recorded lines](../../tests/contract/README.md) hold what one of them says to the others. But a few values and rules exist in more than one program without being said in any line: from which alpha on a pixel counts as drawn, for example. Comments said that they were the same, and they were not. Nothing noticed that.

## Who decided

**The owner, on 2026-12-31:** that the open faults are fixed, and that each fix is systematic and not made for the one case.

**On the owner's behalf on the same day, and the owner may overrule it:** everything else on this page, also which of two values holds.

## Decision

1. **One file holds what more than one program goes by,** [`tests/contract/shared.json`](../../tests/contract/shared.json). Each program keeps its own constant, and a test of each compares it with the file. So a value that is changed in one program fails a test there, and one that is changed in the file fails in every program that was forgotten.
2. **Where two programs differed, the value holds that the documentation or the other places already had:**

| What | Before | Now | Why |
| --- | --- | --- | --- |
| The least alpha of a pixel that counts as drawn | 16 in the CLI and for the icon, 17 for the mouse and the effects of the page | 16 | What is seen as part of the pet should not let a click through. The CLI cuts sheets by this value, so it decides what the pet is. |
| How close two clicks are one | 400 ms on the desktop pet, 500 ms in the mod | 500 ms | [The desktop pet's page](../../desktop/README.md#a-key-for-the-next-session) says half a second. That is also the usual time of Windows and macOS for a double click, and a slow one should not open two bottles. |

## What was not chosen

- **A crate that the CLI and the desktop pet share.** The CLI is published alone, and [decision 036](036-modules-by-what-they-are-for.md) wants no new crate. The mod could not use it either.
- **The CLI says the values in the stream.** Then a reader would depend on a newer CLI for something that never changes while it runs.
- **Constants that are read from the file when a program is built.** The package on crates.io holds only `src/`, and the desktop pet and the mod are built without the CLI's folder of tests.
