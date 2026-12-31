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
| The longest line of the stream | 512 KiB on the desktop pet. 1 MiB in the mod, by characters and only while the end of the line had not come | 512 KiB in bytes, for every line | [Decision 020](020-the-pet-on-the-desktop.md) names it, and the CLI is tested to stay below half of it. The largest picture takes about 213 KB. |
| Pictures over 192 by 208, more than 48 MiB of them, or more than 200 bottles | Refused by the desktop pet, taken by the mod | Refused | The [stream](../integration-reference.md#the-stream) names the first and the last, and decision 020 all three. The issue did not know of these. They were found when the two readers were compared rule by rule. |
| A `level` whose XP is not between its bounds | Taken by the desktop pet, refused by the mod | Refused | Buddy never writes one. A reader that takes it shows a level and a way to the next one that do not fit. |

## What was not chosen

- **A crate that the CLI and the desktop pet share.** The CLI is published alone, and [decision 036](036-modules-by-what-they-are-for.md) wants no new crate. The mod could not use it either.
- **The CLI says the values in the stream.** Then a reader would depend on a newer CLI for something that never changes while it runs.
- **Constants that are read from the file when a program is built.** The package on crates.io holds only `src/`, and the desktop pet and the mod are built without the CLI's folder of tests.
