# What Buddy says to other programs

What the real binary wrote, one JSON object per line. `tests/contract.rs` runs it again and compares every byte of what is left after [a few things are made fixed](#what-is-made-fixed). `desktop/core/tests/contract.rs` reads the same files with the parsers of the desktop pet, so neither side can change alone. The third reader is the mod for Claude Code: `claude-mod/tests/record.py` makes `claude-mod/tests/recorded.ts` from the files, which the tests of the mod replay.

| File | What it holds |
| --- | --- |
| `stream.jsonl` | `buddy frames`, from before there is a data directory until a log is damaged, with every type of message but the three of `stream-own-pet.jsonl`. At the end, a note shows with a bottle. |
| `stream-from.jsonl` | `buddy frames --from` for a session that has finished and has notes, and then goes on |
| `stream-own-pet.jsonl` | `buddy frames` with `notice`, `picture` and `show`: a pet that cannot be drawn, and then one that can |
| `again.jsonl` | `buddy frames --again` for a species whose look changes with the evolution |
| `again-own-pet.jsonl` | The same for a pet of the user's own that has one sheet, with the effects off |
| `open.jsonl` | One answer of `buddy open` per line, in the order of the calls in `tests/contract.rs` |
| `note-sessions.jsonl` | `buddy notes --sessions` without a data directory, and then with sessions that wait, work, have finished and are idle. Two of them read alike, and show their IDs. One of another device and one that has ended are left out. In the third line, there are folders too, and two of the sessions are in one. |
| `status.jsonl` | `buddy status --json` with no Buddy, with one that looks like the user's own pet, with a pet that cannot be drawn and a damaged `form.json`, which `forms.why_not` explains and is `null` for the others, with a Buddy that has evolved once and can do so again, and with the same one while another form is chosen |

The folder `mod/` holds what only the tests of the mod need: whole scenes with real frames. They have no type of message and no field that the files above lack, so the tests of the desktop pet do not read them.

| File | What it holds |
| --- | --- |
| `mod/calm.jsonl` | The start of `buddy frames` with two sessions that work |
| `mod/waiting.jsonl` | The same with a session that waits, one that has finished and one that works. A second frame at the end has the arm in its other place. |
| `mod/notes.jsonl` | With `--from`: this session has finished and another one waits, and both have a note |
| `mod/hatched.jsonl` | The first one with a Buddy that has a name and a species of its own |
| `mod/own-pet.jsonl` | The sessions of the second one with `--pet=block`, a pet of two pictures, until each was shown twice |
| `mod/no-pet.jsonl` | The first one with `--pet=nobody`, a pet that is missing |
| `mod/answers.jsonl` | `buddy open` twice, with one session that waits |
| `mod/no-answer.jsonl` | `buddy open` with nothing to open |

The mod also replays the answer without an ID in `open.jsonl`, and from `stream.jsonl` the lines about an evolution that gets ready and is done.

## What the programs share

`shared.json` is the one file that nobody records. It is written by hand, and holds the values and rules that more than one of the programs has in code of its own. They share no code, so each has a test that compares its own with this file. Whoever changes one here has to change every program that it names.

| Field | What it says | Who is held to it |
| --- | --- | --- |
| `visible_alpha` | The least alpha with which a pixel of the pet counts as drawn | The CLI for sheets, naps and the beach in `src/appearance/alpha.rs`, the desktop pet for the mouse and the icon in `desktop/core/src/alpha.rs`, and its page in `desktop/ui/effects.js` |
| `double_click_ms`, `presses` | Two clicks that are closer than this many milliseconds are one. And which of some clicks count, by their times. | The desktop pet in `desktop/core/src/open.rs`, and the mod in `claude-mod/hooks/press.ts` |
| `longest_line` | The most bytes in a line of the stream, without its end. A reader ends the stream at a longer one. | The desktop pet in `desktop/core/src/stream/message.rs`, and the mod in `claude-mod/hooks/stream.ts`. The CLI is held to stay far below it in `tests/frames.rs`. |
| `largest_picture`, `most_picture_bytes`, `most_bottles` | The largest picture, the most bytes of pixels that a reader keeps at once, and the most bottles in a `state` | The same two readers, the desktop pet also in `desktop/core/src/stream.rs`. The CLI for the size in `src/appearance/sheet.rs`, and for the bottles in `tests/frames.rs`. |
| `levels` | Numbers of a `level` line that a reader takes, and some that it refuses because the XP is not in that level | The same two readers |

Why each value is what it is says [decision 039](../../docs/decisions/039-what-the-programs-share.md).

## Writing the recorded files

The tests of the mod read `shared.json` through the same recording, so write that anew after a change of it too. They need Claude Code, which CI does not have, so there `tests/mod_rules.test.mjs` runs the two files of the mod that `shared.json` is about.

**Do not edit them by hand.** After a change that is meant, write them anew and look at the difference:

```sh
BUDDY_WRITE_CONTRACT=1 cargo test --test contract
python3 claude-mod/tests/record.py > claude-mod/tests/recorded.ts
```

CI runs `python3 claude-mod/tests/record.py --check`, which fails if you forget the second line.

The files are the same on every system. `open.jsonl` is written and compared only on Linux and macOS, because the stand-in for `tmux` is a shell script. The desktop pet reads all of them everywhere.

## What is made fixed


- The test chooses the IDs and the names of the devices, and the bottles are 90 minutes old, so that their text says `1h ago` for the next half hour. In `note-sessions.jsonl`, the work began half a minute before the minute that its text tells.
- `at` counts from 1800000000000 in place of the moment at which the test began.
- Outside `mod/`, only the first `frame` is kept, because their number depends on the machine. It has the pixels of the `still` in place of its own, because the pet moves. So those files do not hold what a frame looks like, or where later frames come among the other messages. `tests/frames.rs` does.
- `data_directory` is `/data/buddy` in place of a temporary folder.

In `mod/`, the frames are real, but which poses come, when and after which others depends on the machine:

- **A species** The test waits until the program has sent certain poses, which takes about seven seconds: the one at rest, and for the pet that waves the two places of the arm, both while it breathes in without wind and with open eyes. The first of them stands in place of the first frame. The other follows the first state, as all later frames do. So the program sent every line, but not these two frames in a row.
- **A pet of the user's own** After the first state, only `picture` and `show` are kept, in the order in which they came. A mood starts with its first picture, and a picture is only named after another one. So two pictures always take turns.
- **Ages** The events are 5 seconds older than the 2 and 7 minutes that their texts tell. That holds for 55 seconds, and the test waits no more than 30 for the start.
