# 在 Claude Code 里

mod 是一种插件，它的代码直接在 Claude Code 自己的界面里绘制。Buddy 的 mod 在 `claude-mod/` 里。[决策 005](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/005-pet-inside-claude-code.md) 解释了它的设计。它显示的是[每个已接入的智能体](where-it-works.md)的钩子（hook）所记录的内容，所以没有配置钩子的话，宠物永远不会招手。

先安装程序，再在终端会话的输入框里安装 mod：

```text
/plugin install buddy --marketplace JinyangWang27/buddy
```

Claude Code 的每个配置目录都要单独安装。想不安装就试用一份检出的代码，请运行 `claude --plugin-dir /path/to/buddy/claude-mod`。

| 位置 | 显示什么 |
| --- | --- |
| 输入框上方的横条 | 宠物，以及每只未打开的漂流瓶各一行：先是在等你的，用粗体；然后是最近完成的。放不下的只显示数量，例如 `+2 more`（还有 2 个）。剩下的行里，[你的笔记](#take-a-note)显示在各自的漂流瓶下方，当前会话自己的笔记在最后。当前会话自己已完成的漂流瓶不显示。没有漂流瓶时，显示有多少会话在等你、多少在工作。[等级](#the-level)在按钮旁边。 |
| 侧边窗格，用 `/pet` 打开 | 内容相同，有空间时放大一倍，并显示等级和 XP。全屏终端从 110 列起把它停靠在对话旁边，其他终端把它放在输入框上方。 |

- `/pet-band` 隐藏横条，或重新显示。之后的会话沿用这个选择，正在运行的会话大约三秒内跟上。
- `/pet-picture` 只隐藏终端里输入框上方的图，或重新显示，对其他会话的作用方式相同。这时横条就是空间不够时的那一行文字：名字，有多少会话在等你、已完成和在工作，当前会话有几条笔记，等级和按钮。那里不再列出具体是哪些会话，但窗格里仍然有。桌面应用、VS Code、移动应用和窗格都不变。`/pet-band` 隐藏整个横条期间，这个选择会保存下来，等横条重新显示后生效。
- 如果放不下宠物和旁边 12 列文字，横条就变成一行文字。对物种来说，是不足 8 行或 34 列时。[你自己的宠物](#your-own-pet)有空间时占 10 行，否则占 8 行，列数取决于它的形状在这个高度下需要多宽。不在全屏模式时，终端少于 16 行就会这样。Claude Code 显示调查问卷时，横条会让位。
- VS Code 和移动应用显示一行文字。
- 桌面应用显示同样的一行，左边是[宠物的图片](#the-desktop-app)。在窗格里，更大的图片在文字上方。
- 横条的那一行以[已孵化的 Buddy](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#the-buddy) 的名字开头，没有的话就是 `Buddy`。长名字最多保留 12 列，文字需要空间时缩到 5 列。窗格用完整的名字作标题，但 Claude Code 只在打开了多个窗格时才绘制标题。
- `/config` 里有三个选项：程序（`buddy`）、物种（`hatched`）和[你自己的宠物](#your-own-pet)的 ID（空）。后两个只对 Claude Code 有效。保持默认值时，mod 和其他视图一样，遵循 [`buddy look`](#one-look-for-every-view)。

**显示哪只宠物** 如果选项指定了你自己的宠物，就用它；其次是 `/config` 里设置的物种。如果设的是龙（dragon），而程序的版本早于龙，它就不认识这个物种，在你更新程序之前，mod 会像设为 `hatched` 时那样显示宠物。设为默认的 `hatched` 时，以 [`buddy look`](#one-look-for-every-view) 为准。没有设置它时，[如果你自己的宠物恰好只有一只](#your-own-pet)，就用它；否则用已孵化的 Buddy 的物种，还没有孵化就用 `sprout`。

## 更新 mod

mod 没有自己的版本号，所以这个仓库的每次提交都算一个新版本。Claude Code 不会自动获取，除非你在 `/plugin` 里为这个插件市场打开自动更新。[桌面宠物](desktop.md#updates)菜单里的 `Check for updates…`（检查更新…）会把它和程序一起更新，前提是它是为你这个用户安装的，而不是只为某个项目，并且在默认的配置目录里。手动更新适用于任何配置目录：

```sh
claude plugin marketplace update buddy
claude plugin update buddy@buddy
```

然后在已打开的会话里输入 `/reload-plugins`，或者重新启动它们。程序也要更新。新程序配旧 mod 可以用，反过来也可以，但都只显示双方都认识的内容。

## 打开漂流瓶

`/pet-open` 和按钮 `[ Open ]`（打开）的作用，与 `buddy watch` 里的 Enter 相同：打开最紧急的漂流瓶，让它在所有地方消失，并跳到它的会话所在的[窗格](jump.md)。答复会说明是哪只漂流瓶、跳到了哪里，或者为什么没有跳转。命令的答复显示在对话记录里，按钮的答复是一条弹出提示。如果窗格是[推断出来的](agents.md#the-pane-of-a-codex-session)，答复会说明这是猜的。

- 只要有漂流瓶未打开，或者有会话仍在等你，按钮就在。它会占用漂流瓶的一行。
- 在全屏终端里，可以点击它。在终端的任何模式下，都可以用 `ctrl+x tab` 把键盘焦点移到横条或窗格，再按 Enter 或 `o` 触发按钮。不在全屏模式时，Claude Code 不读取鼠标。
- 桌面应用、VS Code 和移动应用也有这个按钮。跳转发生在运行会话的那台机器上。
- 你所在的会话不显示它自己已完成的漂流瓶，因为你刚刚读过那条回复。从这个会话里打开时，也会跳过它。其他会话和 `buddy watch` 里仍然有。如果这个会话自己在等你，它会和其他会话一样显示出来。
- 所有漂流瓶都打开后，它会跳到仍在等你的会话。一分钟内再用一次，就跳到下一个。
- 目前还不能指定打开某一只漂流瓶。

## 记一条笔记

`/pet-note check the lock file` 把文字加到[你的笔记文件](notes.md)里，作用和 `buddy note` 一样；如果知道文件夹和会话的名字，也会一并记下。答复会说明写到了哪里。

- **Claude 工作时也能运行**。笔记马上写入文件，但 Claude Code 要等这一轮结束才显示答复。
- **在一次试验中，笔记没有发送给 Claude**，对话记录里只显示 `/pet-note`。有一个例外：只要笔记有可能没写进去，答复就会把文字还给你；如果你是在一轮进行中输入的命令，Claude 会读到这条答复。[试过的环境](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#what-was-tried)是 macOS 终端里的 Claude Code 2.1.358，用脚本代替模型；没有试过桌面应用和 VS Code。
- 在终端里运行 `buddy notes`，会告诉你笔记写到哪里；`buddy notes --folder PATH` 用来选择文件夹。
- **笔记会随这个会话的下一只漂流瓶[回来](notes.md#a-note-that-comes-back)**。在你其他会话的横条和窗格里，它的第一行显示在那只漂流瓶下方，形如 `note: check the lock file`；也会附在 `/pet-open` 的答复后面。在 `buddy watch` 里，按 Enter 后，它显示在漂流瓶的文字后面。
- **在会话自己那里，笔记在这一轮结束后显示**，直到会话继续。横条只有一行时，行尾是 `· 1 note`（1 条笔记）。漂流瓶优先，所以横条较小时，笔记可能没有位置。
- **`/pet-note-done` 结束这个会话的所有笔记**，并说明有几条。它们仍留在你的文件里。不用这个命令时，你打开这个会话的一只已完成的漂流瓶，并在那里继续之后，笔记就结束了；[最迟七天后](notes.md#a-note-that-comes-back)也会结束。如果你一直不离开这个会话，在那之前每一轮结束后它都会显示。

## 等级

横条显示[等级](progression.md)和到下一级的进度条，形如 `Lv 6 ▰▱▱▱▱▱▱▱`。窗格还显示 XP，形如 `1610 XP, 490 more for level 7`（1610 XP，再得 490 升到 7 级）。

- 在横条里，它在按钮右边；没有漂流瓶、只有一行文字时，在那一行下面。横条不会因此变高，也没有漂流瓶会因此少一行。如果一行放不下，先去掉进度条，再去掉[进化标记](#evolve-the-buddy)，最后去掉等级。单行形式在有空间时把它显示在按钮前面，折叠的横条不显示。
- 在窗格里，它占用漂流瓶和按钮下面的几行，最后一行是[形态](evolution.md#the-forms)的称号，例如 `Evolved`（进化）。如果行数不够，先去掉称号，再去掉 XP，最后去掉等级。
- 在桌面应用、VS Code 和移动应用里，窗格用真正的进度条代替这些字符。
- 升级时，原处会显示 `Level 7!` 十秒钟，用表示成功的颜色。到达[里程碑](progression.md#a-form)时，显示 `Level 30 · First Ascension ready`（30 级 · 第一次飞升已就绪）；放不下名称时，显示 `Level 30! ✦`。没有进化就绪时，不显示 `ready` 和 `✦`。漂流瓶和招手的宠物保持不变。参见[升级的那一刻](progression.md#where-it-shows)。
- `/pet-band` 会把它连同横条一起隐藏。`/pet-picture` 会在那一行文字里保留它。

## 让 Buddy 进化

从 10 级起，有些等级会让[一次进化](evolution.md#ready-and-evolved)就绪。它从不自动发生，要由你来启动。

- **有进化就绪时，等级后面会有一个 `✦`**，形如 `Lv 10 ✦ ▰▰▱▱▱▱▱▱`，横条和窗格里都有。它不会动。
- **`/pet-evolve` 执行下一次进化**，和 [`buddy evolve`](evolution.md#evolve) 一样，并用后者的输出答复；没有进化就绪时，也会说明原因。如果有多次进化就绪，每一次都要单独运行 `/pet-evolve`。它后面不带任何参数。在 Claude 工作时输入，它会在这一轮结束后运行。
- **进化的名称会在等级的位置显示十秒钟**，例如 `First Ascension`。本设备上每个打开的会话里都会显示，即使你是在本设备的其他地方启动的。之后，窗格里会有新形态的称号。这里不播放画面或特效，那些属于[桌面宠物](desktop.md)。
- **如果 `buddy` 的版本早于进化功能**，就没有标记和称号，`/pet-evolve` 会说明它没有成功。

## 你自己的宠物

宠物存放在[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)的 `pets/<id>/` 里，由 `pet.json` 和一张精灵图组成。ID 就是文件夹的名字，最多 64 个字母、数字、`-` 和 `_`。[`buddy pet add`](#add-a-pet) 会创建它。[决策 006](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/006-your-own-pet.md) 解释了它的设计。

**绘制哪只宠物** `buddy watch` 和 `buddy frames` 的判断方式相同，以第一个符合的为准：

1. `--pet ID` 指定的宠物。在 mod 里，对应选项“Your own pet”（你自己的宠物）。
2. `--species` 指定的物种。在 mod 里，对应选项“Species”（物种）。
3. [本设备的外观](#one-look-for-every-view)，如果用 `buddy look` 设置过。
4. 你自己的宠物，如果 `pets/` 里恰好只有一只可以读取。
5. 已孵化的 Buddy 的物种，没有则用 `sprout`。

如果 `--pet` 或外观指定的宠物无法读取，会用一个物种代替，绝不会换成另一只宠物：先用 `--species` 的物种，没有就用外观的物种，再没有就按第 5 条。有多只宠物而你没有选择时，绘制物种。

`buddy status` 会告诉你，视图没有收到任何指定时绘制哪只宠物，以及为什么不是你自己的。`buddy watch` 会在你离开视图后把这个原因写到 stderr；如果它的输出不是终端，就马上写。`buddy frames` 只在选定的宠物或外观有问题时才发出通知。视图启动时、外观改变时，以及绘制的[形态](evolution.md#a-sheet-for-a-form)换用另一张精灵图时，会读取宠物。所以新宠物会出现在之后打开的视图里，或者在你选择它之后出现。

### 所有视图共用一个外观

`buddy look` 一次为本设备上的所有视图做出选择：`buddy watch`、mod 和[桌面宠物](desktop.md#change-the-pet)，桌面宠物的菜单也会运行它。[决策 021](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/021-one-look-per-device.md) 解释了它的设计。

| 命令 | 视图绘制什么 |
| --- | --- |
| `buddy look --pet ID` | 你自己的这只宠物。如果无法读取，命令会说明原因，以 1 退出，并且什么也不改变。 |
| `buddy look --species SPECIES` | 这个物种，不管孵化的是哪个，也不管 `pets/` 里有什么 |
| `buddy look --hatched` | 已孵化的 Buddy 的物种，即使你有自己的宠物 |
| `buddy look --reset` | 第一次运行 `buddy look` 之前绘制的内容：上面的第 4 条和第 5 条 |
| `buddy look` | 什么也不改变，只输出当前的选择 |

`buddy look --form KEY` 显示 [Buddy 已经进化到的某个形态](evolution.md#choose-a-form)，`--form latest` 显示它现在的形态。`buddy look --effects off` 和 `on` 控制[宠物周围的特效](evolution.md#the-effects)。两者都不改变绘制哪只宠物，但物种[会随形态改变样子](evolution.md#the-art-of-the-species)。不管绘制的是什么，它们都有效，在有自己选择的视图里也一样；上面的命令都不会改变它们。`buddy watch` 和桌面宠物会绘制特效，桌面宠物菜单里的 `Form`（形态）和 `Effects`（特效）运行的就是这些命令。

- **这只是外观**。名字、Buddy 的物种、等级和其他设备都不变。这时 `buddy status` 不会在名字里写出物种，而是说 ``Drawn as the dragon, which `buddy look` chose``（按 `buddy look` 的选择，绘制成龙）。
- 已打开的视图大约半秒内跟上，Claude Code 会话也是。再次选择同一只宠物时，它们也会重新读取它，所以改过宠物的文件后，请再选一次。如果视图是由 `buddy look` 出现之前的版本启动的，就需要重新启动。
- 有自己选择的视图会保留自己的选择：用 `--species` 或 `--pet` 启动的视图，以及在 `/config` 里设置了“Species”或“Your own pet”的 mod。所以，如果 Claude Code 没有跟上，请把“Species”设为 `hatched`，并清空“Your own pet”。
- 如果数据目录里的 `look.json` 已损坏、是链接或不是文件，或者由更新的版本写入，就绘制 Buddy 的物种，并像宠物无法读取时那样说明原因。上面任何一个会改变外观的命令都会替换它。只有当它是同名的文件夹时，需要你自己删除。

### 添加宠物

`buddy pet add FILE` 把宠物复制到 `pets/<id>/`，然后执行与 `buddy look --pet ID` 相同的操作。`FILE` 是一张精灵图，或者一个文件夹，其中的 `pet.json` 指定了精灵图，例如来自 Codex 的宠物。原文件保持不变。如果你还没有，[可以让智能体做一个](make-a-pet.md)。

- **先检查精灵图**，规则和绘制时相同。如果不合格，命令会说明原因，以 1 退出，并且什么也不改变。
- **ID** 是文件或文件夹的名字。ID 里不能用的字符会变成连字符，所以 `Levey (1).png` 变成 `Levey-1`。如果什么也没剩下，就用 `my-pet`。`--id ID` 可以另外指定。
- **写入两个文件**：精灵图，内容不变，保存为 `spritesheet.png` 或 `spritesheet.webp`；以及指向它的 `pet.json`。文件夹里的其他内容都不会带过来。
- **如果已有这个 ID 的宠物，你在终端里确认或者使用 `--yes` 之后才会替换**。既没有终端也没有 `--yes` 时，命令以 1 退出，什么也不改变。它的文件夹里的其他文件会保留，包括名字不同的旧精灵图。新的 `pet.json` 保留旧文件里的 `forms` 和 `aura`。如果宠物已经使用同一张精灵图，就不写入，也不询问。
- **`buddy pet add FILE --id ID --form KEY`**，为已有的宠物添加[某个形态的精灵图](evolution.md#a-sheet-for-a-form)，保存为 `<key>.png` 或 `<key>.webp`，例如 `evolved.png`。替换文件之前会询问，并且从不替换主精灵图或其他形态的精灵图。

### 宠物的文件

在 `pet.json` 里，Buddy 只需要 `spritesheetPath`，即文件夹内的一个路径，例如 `{ "spritesheetPath": "spritesheet.png" }`。另有两个可选字段：`forms` 指定[更多精灵图](evolution.md#a-sheet-for-a-form)，键是每张图从哪个形态开始显示；`aura` 是[特效的颜色](evolution.md#the-color-of-its-effects)。如果你手动创建文件夹，之后请运行 `buddy look --pet ID`。精灵图是 PNG 或无损 WebP，宽 1536 像素，背景透明，有 9 到 17 行，每行高 208 像素。每行最多 8 帧，每帧宽 192 像素，到第一个空帧为止。

它会随着你的会话等待、打盹、审阅、奔跑或闲着。参考文档说明了[什么时候显示精灵图的哪一行](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#rows-of-a-sprite-sheet)。

- 如果 mod 的选项或 `buddy look` 指定的宠物无法读取，会显示一个物种，旁边有一行说明原因。整行放不下时，只显示原因。横条的单行形式不显示这一行。数据流启动时和外观改变时会读取宠物。要重试，请再运行一次 `buddy look --pet`；如果宠物是由选项指定的，就改一个选项，或启动新会话。
- 在 Claude Code 能绘制图像的地方，宠物是图片；在其他地方，是同样大小的块状字符拼图。类型定义里列出了 kitty、Ghostty，以及全屏模式下的 iTerm2 3.5。在 Rex 里，Claude Code 2.1.357 不绘制图像。tmux 需要 `allow-passthrough` 和 `focus-events`。

### 在 `buddy watch` 里

如果终端表明自己能显示图像，你自己的宠物在这里就是真正的图像。否则用色块绘制，每个字符格两个像素。[决策 030](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/030-images-in-the-live-view.md) 解释了它的设计。

| 终端 | 宠物 |
| --- | --- |
| Ghostty、kitty、Konsole | 图像，[已实测](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#a-pet-of-your-own-in-buddy-watch) |
| iTerm2 3.6 | 从源码看，应该是图像。还没有人试过。 |
| macOS 上的 cmux | 图像，[已实测](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#a-pet-of-your-own-in-buddy-watch) |
| Rex | 如果它的应答和 Ghostty 一样，就是图像；据说它用的是 Ghostty 的代码。还没有人试过。 |
| tmux 和 screen，不管在什么终端里运行 | 色块 |
| Terminal.app、Windows Terminal | 色块 |

- `buddy watch --blocks` 在所有终端里都用色块绘制。
- 用色块绘制时，调小字体会有帮助：从 44 行起，宠物在每个方向上的像素是原来的两倍，从 66 行起是三倍。
- 物种、沙滩和沙滩上的一切，在所有终端里都是色块。

## 桌面应用

桌面应用显示的宠物和姿势与终端相同，可以是物种，也可以是[你自己的宠物](#your-own-pet)。

- 图片在横条里最高 6 行，在窗格里最高 12 行，宽度取决于宠物的形状。
- 在横条里，宠物从不挤掉消息。如果消息和按钮在 6 行高的宠物旁边放不下，宠物就缩到 4 行；仍然放不下，就不显示宠物。所以在窄窗口里，宠物可能随着消息的长短时隐时现。对于旁边是 `1 waiting for you · 1 finished · 1 working`（1 个在等你 · 1 个已完成 · 1 个在工作）和按钮的物种，6 行需要 75 列，4 行需要 70 列。名字和等级则会给宠物让位。
- 它每秒最多变化四次，因为应用每次都要替换整张图片。新姿势会在四分之一秒内出现。旁边的文字马上就会变。
- 在应用无法绘制图片的地方，图片的位置留空，文字会说明一切。从 mod API 的类型定义看，云端会话和远程查看者就是这种情况。
- 如果选项或 `buddy look` 指定的宠物无法读取，就没有图片。原因只在终端里显示。对于没有指定的宠物，`buddy status` 会给出原因。
