# What Buddy says to other programs

What the real binary wrote, one JSON object per line. `tests/contract.rs` runs it again and compares every byte of what is left after [a few things are made fixed](#what-is-made-fixed). `desktop/core/tests/contract.rs` reads the same files with the parsers of the desktop pet, so neither side can change alone.

| File | What it holds |
| --- | --- |
| `stream.jsonl` | `buddy frames`, from before there is a data directory until a log is damaged, with every type of message but the three below |
| `stream-own-pet.jsonl` | `buddy frames` with `notice`, `picture` and `show`: a pet that cannot be drawn, and then one that can |
| `open.jsonl` | One answer of `buddy open` per line, in the order of the calls in `tests/contract.rs` |
| `status.jsonl` | `buddy status --json` with no Buddy, with one that looks like the user's own pet, and with a pet that cannot be drawn |

**Do not edit them by hand.** After a change that is meant, write them anew and look at the difference:

```sh
BUDDY_WRITE_CONTRACT=1 cargo test --test contract
```

The files are the same on every system. `open.jsonl` is written and compared only on Linux and macOS, because the stand-in for `tmux` is a shell script. The desktop pet reads all of them everywhere.

## What is made fixed


- The test chooses the IDs and the names of the devices, and the bottles are 90 minutes old, so that their text says `1h ago` for the next half hour.
- `at` counts from 1800000000000 in place of the moment at which the test began.
- Only the first `frame` is kept, because their number depends on the machine. It has the pixels of the `still` in place of its own, because the pet moves. So these files do not hold what a frame looks like, or where later frames come among the other messages. `tests/frames.rs` does.
- `data_directory` is `/data/buddy` in place of a temporary folder.
