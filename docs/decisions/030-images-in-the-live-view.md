# 030 — Images in the live view

**Status** Accepted. Extends [decision 006](006-your-own-pet.md).

`buddy watch` has two pixels to a cell. A frame of a pet of your own has 192 by 208, and about 24 by 26 of them are left in a usual pane. A smaller font helps, but a face stays hard to read. Many terminals can show real images.

## Decision

**Where the terminal says that it can show images, a pet of your own is one, on the beach of half blocks.** It has the same place and size as before, down to the pixel row. The beach, bottles, boats and the species stay as they are, and every other terminal shows what it did.

- **The terminal is asked, by [the graphics protocol of kitty](https://sw.kovidgoyal.net/kitty/graphics-protocol/).** There is no list of names, so a terminal that learns it works at once. kitty, Ghostty, iTerm2 and Konsole have it.
- **Nobody waits for the answer.** The pet is drawn in blocks until it comes, which is a moment. No answer means blocks for good, so there is no time limit, and a slow connection only takes longer to get sharp.
- **The answer comes on the way of the keys.** It is told from them by how it starts and ends, however late it comes, so it neither presses anything nor costs a key. Only if a slow connection holds back the rest of an answer for more than half a second does that rest count as keys, and the pet stays in blocks. Whoever leaves in the first two seconds, before there is an answer, waits up to 0.15 seconds for it, so that the shell does not get it. One that takes longer still shows up in the prompt.
- **A terminal that refuses a picture gets blocks again.** Buddy asks to be told of errors only.
- **`buddy watch --blocks` never asks.**

## What it costs

**Each picture is sent once and then only placed.** A new frame of the pet takes about 100 bytes. Measured on 2026-12-28 on Linux with a drawn test pet, with a program in place of the terminal that answers yes, over 22 seconds each after the first 8:

| Pane, and the pet | In blocks | As an image | Sent once |
| --- | --- | --- | --- |
| 80 by 24, idle | 157 kB/s | 168 kB/s | 3 pictures, 73 kB |
| 80 by 24, waving | 167 kB/s | 166 kB/s | 3 pictures, 77 kB |
| 120 by 50, idle | 373 kB/s | 371 kB/s | 3 pictures, 73 kB |
| 60 by 10, idle | 17 kB/s | 15 kB/s | 3 pictures, 72 kB |
| 60 by 10, waving | 27 kB/s | 15 kB/s | 3 pictures, 76 kB |

- What costs is the beach, whose waves change all the time. The differences in the first three rows are chance: the waves are not at the same point in both runs. In a small pane, the image takes less, because the pet no longer changes any cells.
- A pet with more colors takes more once. The most is about 215 kB for a picture, and no pet has more than 32. Only those that are shown are sent.
- After a new size of the pane, they are sent again. While somebody drags its edge, the pet is in blocks, and the image follows once the size has stayed the same for a quarter of a second.

## How it is drawn

- **The image is over all cells.** Under the text it would be behind the half blocks, which fill every cell. So the beach leaves the pet out, and its transparent parts show the beach.
- **What is in front of the pet is cut out of the image,** by whole cells: the text of a bottle in a low pane, a bottle in a narrow one, and what a "z" of a nap covers of the pet. The image is then shown in several parts. A cell with a bottle or a "z" looks as it does without images, so the pet goes on beside them in blocks.
- **An image fills whole cells,** because the terminal does not always tell how large a cell is. The pet may start in the middle of one, so its picture has empty rows above and below. No pixel of the pet is changed for that, apart from the calmer colors of a quiet pane.
- **The shape follows the cells,** as it did in blocks. In a font whose cells are not exactly twice as high as wide, the pet is a little slimmer or wider than in the desktop pet, like everything on the beach.
- **A small pet is enlarged by whole factors first,** because terminals blur what they enlarge.
- A frame and its images are written as one update, so no half of it is seen where the terminal supports that.

## Nothing stays behind

iTerm2 3.6 would go on showing an image over the shell after the view is gone. So all pictures are taken away before the full-screen view is left: with `q`, by a signal, also while the loop waits for the rest of a key, and in a panic. After a `kill -9`, or in a terminal that has stopped reading and does not go on within two seconds after a signal, nothing can clean up, as for the full-screen view itself.

Two more things about iTerm2 3.6.11 are known from its source. One number for a place holds for all images together, so no two parts of a frame share one. An image that is taken away without the number of its place is forgotten, although the protocol says it stays. So Buddy always names the place.

## Where nobody is asked

- **In tmux and screen.** tmux takes the question for the title of the pane, and passes no images on. `TMUX`, `STY` and `TERM` tell, the last one also over SSH.
- **On Windows,** where the answer would look like keys, `Esc` first, and that leaves the view.
- **In a strip,** which was [deprecated](009-strip-beside-sessions.md#deprecated) then and has since been [removed](009-strip-beside-sessions.md#removed).

## Another way, another picture

What a terminal has to be told is behind the trait `Protocol` in `view::images`, and `kitty` below it is the only file that knows this one. A terminal that keeps pictures by name and answers in the same form is one more file, and the line in `view::watch::gallery` that chooses it. `view::images` takes a list of pictures with a name and the cells they fill, and knows nothing about pets, so other things on the beach can become images without a change there. Sixel would need more: its answer has another form, and a picture has to be sent again each time it moves.

## What was not chosen

- **The beach as an image.** It moves ten times a second, so each time a whole picture would have to be sent. That is possible later, and would need another way to move the waves.
- **iTerm2's own images and sixel.** Both send a picture again for each frame. iTerm2 3.6 has the protocol of kitty too, and Terminal.app is not known to have any of them.
- **A picture as a file or in shared memory,** which only works on the same machine.
- **Waiting for the answer before the first frame.** It would need a time limit, and a terminal that never answers would start later each time.
- **The animations of the protocol.** iTerm2 3.6 does not have them.
