# Have an agent make your pet

You don't have to draw to get a [pet of your own](agent-integration.md#your-own-pet). A coding agent can write a small script that draws one, look at the result and add it to Buddy. The one in the picture came out of [the prompt](#the-prompt) below, but for a few sentences that were changed since, and from the words "a grumpy little cactus in a clay pot, with a pink flower on its head. Secretly kind."

![The cactus in four poses: at rest, shaking two maracas because it waits for you, watering its own flower at work, and holding out a flower in a pot when it has finished.](images/pet-by-an-agent.png)

You need `buddy`, an agent that can run commands and look at pictures, and Python with [Pillow](https://pypi.org/project/pillow/). The agent asks before it installs anything.

1. Start your agent in an empty folder.
2. Copy the prompt, replace the two texts in square brackets, and send it. A sentence about your pet is enough. Say what it holds or does if you care, else the agent decides.
3. Look at the GIF that it made, and at your Buddy. Say what you want to change, such as "make the flag bigger and let it wave more". The script then draws every frame anew. The agent asks before it replaces the pet that you have by then, so say yes, or give the new one another name.

Use an idea of your own, and not a character that belongs to somebody else.

## The prompt

```text
Make a pet for Buddy (the command line program `buddy`): draw a sprite sheet with a script, check it by eye, and add it.

My pet: [what it is, its colors, what makes it special]
Its name: [letters, digits and hyphens, such as tea-dragon]

THE SHEET
- A PNG with a transparent background, 1536 pixels wide and 1872 high. That is 9 rows of 8 cells, each 192 wide and 208 high, with no gaps and no lines between them.
- Buddy draws only four of the rows, counted from 0 at the top. Fill these with 6 frames each, starting at the left:
  - Row 0, idle: nothing to do. Buddy holds the first frame for 4 seconds, then plays the row once at 4 frames a second. The first frame is also the icon in the menu bar and the pet asleep, so make it a calm pose that shows the whole pet, with open, relaxed eyes.
  - Row 6, waiting: it needs me. It looks at me and waves, rings or hops, with a movement so large that I notice it from the corner of my eye. Loops at 4 frames a second.
  - Row 7, working: it is busy with something that suits it. Loops at 4 frames a second.
  - Row 8, review: it has finished and proudly shows the result. Loops at 2 frames a second.
- Leave every other cell fully transparent. A row ends at its first empty cell.

HOW TO DRAW IT
- Write one Python script with Pillow that draws all frames with the same functions. All colors and sizes, also of the things it holds, are constants at the top, and a frame is a pose: a few numbers such as the angle of an arm. Do not use an image generator, because it changes the pet from frame to frame.
- Draw each cell at least 4 times as large and scale it down, for smooth edges.
- The pet is shown small: 64 to 128 pixels high on the desktop, and only 24 by 26 pixels in some terminals. So use a big head, few and simple shapes, strong colors and a dark outline. Tell the rows apart by the pose and by what it holds, not only by the face.
- It stands on any background, light or dark. No background, no text, and no "z"s for sleep, because Buddy adds those.
- Keep the body at the same size and on the same ground line in all rows, except while it hops. Fill the height of the cell, but leave at least 4 pixels free at every edge, also around raised arms and things it holds.
- Buddy cuts the same empty margin off all frames that it draws. One thing that sticks out far makes the pet smaller everywhere, so keep arms and things close to the body.
- Move it a little in every frame, by 3 pixels or more where it should be seen, and let the last frame lead back to the first.

MORE SHEETS, ONLY IF I ASKED FOR THEM
- My Buddy evolves as I work, and the pet can look different in each form. The forms are evolved, awakened, ascended, ascended-2, ascended-3 and legendary, in this order. One or two more sheets are enough, such as evolved and ascended, because each shows until the next form that has one. The sheet above is the pet as a hatchling.
- Each is a whole sheet of its own with the same layout. Draw it with the same script and other constants: the same pet, recognizable at a glance, but grown, with something new such as wings or a crown, and still inside the free edges.
- Buddy draws a glow and rising light around the pet in the later forms, in a color that it takes from the pet. So do not draw any yourself. If I want another color, add the field "aura": "#66ccff" to the pet's `pet.json` once the pet is added, but only after you asked me. The file is `pets/NAME/pet.json` in Buddy's data directory, which is `data_directory` in the answer of `buddy status --json`. Leave its other fields as they are, and then run `buddy look --pet NAME`, or open views do not show the color.

CHECK IT BEFORE YOU SAY THAT IT IS DONE
1. Let a script check the size, the transparent background, 6 filled cells in rows 0, 6, 7 and 8, empty cells elsewhere, and the free edges.
2. Make a picture with the frames of each row side by side, on a light and on a dark background, and look at it yourself. Look for parts that are cut off, float or lie in front of the wrong thing, and for anything that jumps where it should not.
3. Shrink the frames to 64 and to 26 pixels high and look again. Can you still tell what it is, which row it is, and that it moves?
4. Fix what you find and look again, until you find nothing more. If you cannot look at pictures, tell me so.

ADD IT
- Save the sheet as NAME.png with the name from above and run `buddy pet add NAME.png`. It checks the sheet too, and then shows the pet in every view on this device.
- Add a sheet for a form after that with `buddy pet add SHEET.png --id NAME --form evolved`, with the key of the form. It shows once my Buddy has that form.
- If there is a pet with that name already, the command stops, or asks whether to replace it. Do not answer yes and do not use `--yes` before I agreed. Ask me whether to replace it, which `--yes` does, or to add this one under another name with `--id OTHER-NAME`. Do the same when you add a changed sheet later.
- At the end, make a GIF with the four rows side by side at their real speed, on a light and a dark background, and tell me where it, the sheet and the script are, so that I can ask for changes.
- Ask me before you install anything.
```

## Afterwards

- **A pet that you add is shown at once,** in every view on this device. `buddy look --hatched` brings back your hatched Buddy, and `buddy look --pet NAME` shows the new pet again. If Claude Code does not follow, see [one look for every view](agent-integration.md#one-look-for-every-view).
- **To let it change with its form later,** ask the agent for a sheet for a form, such as "make an evolved one with small wings". [Evolution](evolution.md#a-sheet-for-a-form) says which sheet shows when, and [how to set the color](evolution.md#the-color-of-its-effects) of its effects.
- **To add the pet on another device,** copy the sheets there and run the same `buddy pet add` commands. Sync does not send it.
- **To use it in ChatGPT or Codex too,** the sheet needs all nine rows. Tell the agent: "Instead of leaving rows 1 to 5 empty, fill them for Codex: row 1 runs to the right and row 2 to the left, with 8 frames each, row 3 waves with 4, row 4 jumps with 5, and row 5 looks sad about a failure with 8. Then also put the pet into `~/.codex/pets/NAME`, as `spritesheet.png` and a `pet.json` with `id`, `displayName`, `description` and `spritesheetPath`. Ask me first if that folder is there already." The rows and the files are from [OpenAI's skill for pets](https://github.com/openai/skills/tree/main/skills/.curated/hatch-pet/references). An agent filled the rows [as told](tried-live.md#one-look-for-every-view), and Buddy took the sheet. Nobody has tried one in ChatGPT or Codex yet.

## With ChatGPT or Codex

ChatGPT's desktop app can make a pet with generated images instead. By [OpenAI's page about pets](https://learn.chatgpt.com/docs/pets), choose `Create pet` in Settings > Pets and describe it. It uses [this skill](https://github.com/openai/skills/tree/main/skills/.curated/hatch-pet), which saves the pet as a folder in `~/.codex/pets`. Buddy takes such a folder as it is:

```sh
buddy pet add ~/.codex/pets/NAME
```

Nobody has tried that with a pet from there yet. If Buddy cannot draw the sheet, it says why and changes nothing.
