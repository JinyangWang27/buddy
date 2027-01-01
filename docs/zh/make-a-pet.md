# 让智能体画你的宠物

不会画画，也能有一只[自己的宠物](claude-code.md#your-own-pet)。编程智能体可以写一个小脚本来画它，检查效果，再把它加进 Buddy。图中这一只就来自下面的[提示词](#the-prompt)（其中几句后来改过），以及这句话："a grumpy little cactus in a clay pot, with a pink flower on its head. Secretly kind."（陶盆里一棵爱生气的小仙人掌，头上开着一朵粉色的花。其实心地善良。）

![仙人掌的四个姿势：休息；因为在等你而摇着两个沙槌；工作时给自己的花浇水；完成后递出一盆花。](../images/pet-by-an-agent.png)

你需要 `buddy`、一个能运行命令也能看图片的智能体，以及装有 [Pillow](https://pypi.org/project/pillow/) 的 Python。智能体在安装任何东西之前都会先问你。

1. 在一个空文件夹里启动智能体。
2. 复制提示词，替换方括号里的两处文字，然后发送。用一句话描述你的宠物就够了。如果你在意它拿着什么、做什么，就写出来，否则由智能体决定。
3. 看看它做的 GIF，再看看你的 Buddy。告诉它你想改什么，例如“把旗子画大一点，挥得更明显一些”。脚本会重新画出每一帧。这时你已经有这只宠物了，智能体在替换之前会先问你，你可以同意，也可以给新的起另一个名字。

请用你自己的创意，不要用属于别人的角色。

## 提示词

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

## 之后

- **加进来的宠物会立刻显示**在这台设备的每个视图里。`buddy look --hatched` 换回你孵化的 Buddy，`buddy look --pet NAME` 再次显示新宠物。如果 Claude Code 没有跟着变，见[所有视图用同一个外观](claude-code.md#one-look-for-every-view)。
- **想让它以后随形态变化**，就让智能体为某个形态画一张精灵图，例如“画一张进化后的，带小翅膀”。[进化](evolution.md#a-sheet-for-a-form)说明了哪张精灵图在什么时候显示，以及[怎样设置特效的颜色](evolution.md#the-color-of-its-effects)。
- **想在另一台设备上添加这只宠物**，把精灵图复制过去，运行同样的 `buddy pet add` 命令。同步不会传送它。
- **想在 ChatGPT 或 Codex 里也用它**，精灵图需要全部九行。告诉智能体：“不要让第 1 到 5 行空着，为 Codex 填满它们：第 1 行向右跑，第 2 行向左跑，各 8 帧；第 3 行招手，4 帧；第 4 行跳跃，5 帧；第 5 行因为失败而难过，8 帧。然后把宠物也放进 `~/.codex/pets/NAME`，包括 `spritesheet.png` 和一个含有 `id`、`displayName`、`description` 和 `spritesheetPath` 的 `pet.json`。如果那个文件夹已经存在，先问我。”这些行和文件的要求来自 [OpenAI 的宠物技能](https://github.com/openai/skills/tree/main/skills/.curated/hatch-pet/references)。有一个智能体[照着这段话](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#one-look-for-every-view)填好了这些行，Buddy 也接受了那张精灵图。还没有人在 ChatGPT 或 Codex 里试过。

## 用 ChatGPT 或 Codex

ChatGPT 的桌面应用也能做宠物，用的是生成的图片。按照 [OpenAI 关于宠物的页面](https://learn.chatgpt.com/docs/pets)，在 Settings > Pets 里选择 `Create pet`（创建宠物），然后描述它。它使用[这个技能](https://github.com/openai/skills/tree/main/skills/.curated/hatch-pet)，把宠物存成 `~/.codex/pets` 里的一个文件夹。Buddy 可以直接使用这样的文件夹：

```sh
buddy pet add ~/.codex/pets/NAME
```

还没有人用那里做出的宠物试过。如果 Buddy 画不了那张精灵图，它会说明原因，什么都不改。
