# The pictures

**These are pictures of made-up work, not recordings of a real session.** Two of them are [captures of Claude Code](#captured-in-claude-code), also with made-up events. [One](../make-a-pet.md) was drawn by an agent. All others are generated: `make.py` runs the real program against an event log that it invents, and writes down what the program draws. Nothing is drawn by hand but the letters.

```sh
cargo build --release
uv run --no-project docs/images/make.py --buddy target/release/buddy
```

It takes about half a minute and needs only Python and the program. It runs on macOS, and on Linux, where only the still pictures were tried. **It needs a `buddy` up to 0.3.0:** a newer `buddy watch` first asks the terminal whether it can show images, which the script does not understand yet, and the beach comes out black. Make the pictures again when the drawing changes, and not more often: each new `demo.gif` adds almost 2 MB to the repository.

| File | What it shows |
| --- | --- |
| `demo.gif` | 19 seconds of `buddy watch` with 80 columns and 24 rows, see [below](#the-film) |
| `beach-day.png`, `beach-night.png` | The same view at 15:00 and at 22:30: one session works, one needs you, and one has finished |
| `dragon-poses.png` | The dragon as it stands, looks, waves and naps |
| `species.png` | The dragon, and the five species of the elements, all in their evolved looks. They were drawn before there were forms. After 0.6.0, `buddy` draws infants in such a picture. |
| `band-picture.png` | The picture that the mod for Claude Code gets for the band above the prompt: 20 by 16 pixels, which fill 20 columns and 8 rows. It is only the pet. What Claude Code draws around it is not shown. |
| `pet-by-an-agent.png` | Four frames of the sheet that an agent drew from [the prompt for a pet](../make-a-pet.md), one of each row that Buddy uses. `make.py` does not make it. |
| `strip.png` | The quiet beach of a low pane, with 80 columns and 10 rows. `make.py` no longer makes it. No page here uses it, but it must stay: the pages of versions up to 0.5.0 on crates.io show it from here. |
| `beach.png` | An older picture with the sprout. `make.py` does not make it. No page here uses it, but it must stay: the page of version 0.1.0 on crates.io shows it from here. |
| `claude-code-band.gif`, `claude-code-band.png` | The band above the prompt [in a real Claude Code](#captured-in-claude-code). `make.py` cannot make them. |

## Captured in Claude Code

`claude-code-band.gif` (8 seconds) and `claude-code-band.png` are real captures of Claude Code 2.1.358 in Rex on macOS. The script cannot make them again.

- **The program, the mod and the window are real, and the work is not.** Claude Code was started with a temporary data directory of Buddy, and the mod was loaded from the checkout. The Buddy was hatched as the dragon and named Long, and the device was named `studio`.
- **The events are made up:** `harbor` needs you, `kite` has finished, and `atlas` and `meadow` work.
- **They are cropped** to the band and the prompt. The sidebar of the terminal program, the header of Claude Code and its status line are left out.
- In the first seconds the band says "Level 2!", because the made-up events earned XP.

## How the generated ones are made

- **The log is made up:** a Buddy called Long, a device called `studio`, and the sessions `harbor`, `kite` and `lantern`. A week of finished turns is written into the log, for the shells, the sandcastle and the level. What happens in the pictures goes through `buddy hook`, with the input that Claude Code would send.
- **Nothing of yours is used.** The data directory and the home directory are temporary, and the program gets none of the variables of your shell.
- **The beach** comes from `buddy watch` in a pseudo-terminal. `make.py` reads the cells that it writes and turns each into two pixels. The few letters are drawn with [`font.py`](font.py), so they look different from those in your terminal.
- **The pet alone** comes from `buddy frames`, the stream that the mod reads.
- [`files.py`](files.py) writes PNG and GIF with the standard library.

## The film

- **It shows real time until the day begins to pass.** What happens is in `STORY` in `make.py`: a session needs you, its bottle is opened, and it goes on working. Then another one finishes, its bottle is opened too, and it starts again.
- **The day at the end is put together.** `BUDDY_TIME` sets the light and cannot change while a view is open. So one view for each time of day is opened at the same moment, all on the same log, and the film goes from one to the next.
- A GIF has at most 256 colors in a frame, so some shades of the sky are a little off. `--apng` also writes `demo.png`, an animated PNG with all colors.

## What varies

- `species.png`, `dragon-poses.png` and `band-picture.png` are the same, byte for byte, as long as the drawing is.
- The beach moves with the clock of the program, so a picture of it can differ in a few pixels of the water or in the light of a star. Of two runs in a row, `beach-day.png` was the same and `beach-night.png` was not.
- Each frame of `demo.gif` is taken some milliseconds earlier or later than the last time. What happens and when is the same.
