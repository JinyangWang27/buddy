# 006 — Your own pet

**Status** Accepted

The user can bring a pet made elsewhere, such as one from ChatGPT or Codex. It appears inside Claude Code and in `buddy watch` instead of a species. Buddy never draws, changes or shares its artwork. It only reads the files, except where the user has it [copy a pet](#later-changes) into place. It ships no artwork it does not own.

## Reading it

- **One known layout.** Frames of 192×208 pixels in 8 columns, one row for each action, 9 to 17 rows. Any other size is refused. That also bounds the memory before anything is unpacked.
- **Frames are detected.** The number per row differs between sheets, so a row ends at its first empty frame. Newer sheets keep a single pose behind such a gap in the idle row.
- **The common margin is cut off.** The pet gets as large as its space allows, and all frames stay aligned.
- **A pet folder is untrusted.** Its ID is no path, its files must be inside its folder also after following links, and their size is limited. Nothing in it becomes a command or an argument. A pet that cannot be read costs one line of text, never the stream.

## Dependencies

| Crate | Why |
| --- | --- |
| `png` | Decodes PNG, which ChatGPT offers for download |
| `image-webp` | Decodes WebP, which Codex writes. Lossy and animated files are refused. |

Both are written in Rust and need no C compiler. The `image` crate would bring its own types and more formats around the same two decoders.

## Sending it

The stream stays at version 1 and gains three types of messages: `picture`, `show` and `notice`. A picture has up to 213,000 characters, so it crosses the pipe once and is then named by its ID.

- An older mod never asks for a pet, so it gets the stream it knows.
- An older binary refuses `--pet` and exits, which the mod reports as "is buddy up to date?".
- A reader that does not know the new types skips them.

## Drawing it

**A mosaic of block characters** is what most terminals get. For every cell the mod tries 22 characters, the quarter blocks and the wider eighth blocks, with two colors or one color on the terminal's background. It takes the one closest to the pixels under the cell.

- Half blocks, as the species use, make a painted pet a blob at this size.
- Sextants and octants would be finer, but a `Raster` accepts only characters up to U+FFFF, and both lie beyond that. Many fonts lack them too.
- All characters used are from Block Elements (U+2580 to U+259F), like the half blocks before.
- Colors are moved a little away from their surroundings, or small eyes fade.
- The mosaic is made in the mod, because the size depends on the room there, and once per picture and size.

**An image** replaces it where Claude Code can draw one. Nothing says so in advance. Where it cannot, it draws the `alt` text and refuses repaints of the image. So the mod starts with the mosaic, draws one transparent image of a single cell in the gap next to it, and repaints that. Once a repaint is taken, the picture replaces the mosaic. After eight refused repaints in a row the mosaic returns. Nobody sees the `alt` text on the way.

**Ten rows** above the prompt instead of eight, where there is room. The face is hard to read at eight. In the pane it takes up to twenty. Both together have fewer than 1,024 cells, so they cannot exceed the pairs of colors that Claude Code paints at once.

## Limits

- Reading a sheet leaves the process at about 25 MB of memory instead of 3 MB.
- Where images are shown, Claude Code sends every frame to the terminal again, about 0.7 MB per second for each moving picture. That can matter over SSH.
- An image needs a pet that moves. Without a second frame the mod never asks the terminal, and the mosaic stays.
- `buddy watch` draws about 13 by 16 pixels of a pet in a strip. The shape and the colors are recognizable, a face hardly is.

## Later changes

**`buddy watch` draws it too,** and so did the [strip](009-strip-beside-sessions.md#removed) until it was removed. At first they showed the species, so two different pets were on one screen.

- **One rule for every view.** What was asked for comes first, then the only readable pet, then the species. Hooks start the strip without options, so it needs a rule that works without a choice. Two pets have no natural order, so neither is taken.
- **`buddy frames` follows the rule too,** without a new version of the stream. Every mod that does not know `picture` always asks for a species, and that still wins.
- **Half blocks here, not the mosaic.** Since [decision 030](030-images-in-the-live-view.md), that is for terminals without images, and for the strip. The pet stands in a scene of half blocks, whose pixels are square. The mosaic is made in the mod and has only two colors for a cell, which the beach behind the pet would need as well.
- **Shrunk by averaging, enlarged by whole factors.** Averaging keeps thin lines from flickering between frames. Whole factors keep the pixels of small pixel art equal.
- **`buddy status` tells the reason.** A view that nobody asked for a pet does not complain about one, and the desktop app has no room for the reason.

**`buddy pet add` puts a pet in place.** At first the user made the folder and `pet.json` by hand, in a directory that macOS hides. The files are still the user's, so the command does no more than those steps did.

- **It copies and never converts.** The sheet arrives byte by byte. One that Buddy cannot draw is refused before anything is written, and nothing is scaled or repaired, because that would make other artwork of it.
- **A file or folder to add is as untrusted as a pet in place.** The same code checks both. Of a folder, only the main sheet is taken, and it has to be inside. Buddy writes a `pet.json` of its own, so nothing else gets in. If it replaces a pet, that holds `spritesheetPath` and, from the `pet.json` that was in place, `forms` and `aura`. All other fields go.
- **A pet that is there is only replaced after a yes,** because it may be the only copy. Then each file is replaced as a whole, the sheet before the `pet.json` that names it, so a view never meets half a pet. No other file is removed. Emptying the folder first would lose what the user kept there. If the folder is a link, the question names the place it leads to. Two runs at the same moment take turns, or one of two sheets for forms would not be named.
- **It also chooses the look.** Whoever adds a pet wants to see it, and a second pet would otherwise not appear. [Decision 021](021-one-look-per-device.md) holds: the look is set only once the pet can be read, and the Buddy stays who it is.
- **`buddy pet` has room for more,** such as a list. `buddy look --add FILE` would have been shorter, but one command would then both choose and write artwork.

**A pet can have more sheets, for its forms,** since [decision 035](035-forms-by-level.md). [Evolution](../evolution.md#a-sheet-for-a-form) describes them. Each is read and checked like the first, by the same code, and a view keeps only the one that it draws. A pet whose main sheet cannot be drawn is not drawn in any form, because that sheet is the pet and the others only change its shape. `buddy pet add --form` changes only `forms` in the `pet.json` and keeps all other fields, also those that Buddy does not know.
