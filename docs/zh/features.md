# 更多功能

## 命令

| 命令 | 作用 |
| --- | --- |
| `buddy watch` | 实时的沙滩。按 Enter 打开最紧急的漂流瓶：先是等你最久的会话，没有会话在等你时，则是最后完成的那个。`A` 一次打开所有已完成会话的漂流瓶。在管道里使用时，每只未打开的漂流瓶输出一行。 |
| `buddy status`、`buddy level` | 你的 Buddy 是谁，以及它怎样获得 XP |
| `buddy rename NAME` | 改名，在你的所有设备上生效 |
| `buddy species SPECIES` | 更换物种，在你的所有设备上生效。只能换一次，从 10 级起可用，并且会先询问。不带 `SPECIES` 时，它会告诉你 Buddy 是否还能更换。 |
| `buddy evolve` | 当等级让你的 Buddy 准备就绪后，开始下一次[进化](evolution.md#evolve)：分别在 10、20、30、50、75 和 100 级。`buddy level` 会说明哪些进化已就绪。 |
| `buddy look` | 显示或设置 [Buddy 的外观](#your-own-pet)，只影响这台设备，所有视图同时生效。它还是同一个 Buddy。`--form evolved` 显示它已经进化到的[某个形态](evolution.md#choose-a-form)，`--form latest` 恢复为最新的形态。Buddy 进化后，`buddy watch` 和桌面宠物会在它周围绘制[特效](evolution.md#the-effects)，`--effects off` 可以关闭。 |
| `buddy pet add FILE` | 用精灵图添加[你自己的宠物](#your-own-pet)，并在这台设备上显示。加上 `--id my-pet --form evolved`，则是给已有的宠物添加[该形态的精灵图](evolution.md#a-sheet-for-a-form)。 |
| `buddy desktop on`、`buddy desktop off` | 在桌面宠物的应用打开时，显示或隐藏[宠物](desktop.md#on-and-off) |
| `buddy note TEXT` | 在这台设备上的一个 Markdown 文件里添加一条[笔记](notes.md)。`buddy notes` 告诉你文件在哪里，`buddy notes --folder PATH` 把笔记改存到你指定的文件夹。加上 `--session ID`，笔记会随那个 Claude Code 会话的下一只漂流瓶[再次出现](notes.md#a-note-that-comes-back)。 |
| `buddy sync` | 与你的其他设备[同步](#on-several-devices)。`buddy sync setup` 开始设置，`buddy sync status` 显示上次成功同步的时间。 |
| `buddy device-name [NAME]` | 显示或设置这台设备在漂流瓶里的名字。Buddy 从不记录主机名。 |
| `buddy line` | 用一行显示有多少会话在等你、已完成和正在工作，可放进[状态栏或 shell 提示符](status-line.md) |
| `buddy usage` | Claude Code 的 5 小时限额和每周限额用了多少，前提是它的[状态栏](status-line.md#the-limits-of-claude-code)已把这些数据传过来 |
| `buddy tokens` | 在仍保留着的会话里，你的智能体用了多少 [token](tokens.md)，按智能体和模型列出。运行 `buddy tokens on` 之后，每一天的用量都会留下来，即使会话已被删除，而且你所有设备的日子会加在一起。由 [ccusage](https://github.com/ccusage/ccusage) 离线统计，它要你自己安装。 |
| `cargo test --no-fail-fast 2>&1 \| buddy run test-failures`、`pytest 2>&1 \| buddy run test-failures` | 只显示[失败的测试](test-results.md)，每个都带位置和错误信息 |
| `buddy skills`、`buddy learn NAME`、`buddy run NAME`、`buddy forget NAME` | [给智能体用的一条短命令](test-results.md#a-command-for-your-agent)：由仓库提供、经你批准的测试命令，返回同样简短的结果 |

`buddy learn` 会在终端里把命令显示给你看，并征求你的同意。你同意之后，`buddy run` 会以你的全部权限运行这条命令，不在沙箱里。

在装了 [mod](claude-code.md) 的 Claude Code 里，可以在输入框中使用这些命令：

| 命令 | 作用 |
| --- | --- |
| `/pet-open` | 打开最紧急的漂流瓶，并在[支持跳转的终端](where-it-works.md)里跳转到它的会话 |
| `/pet` | 在侧边窗格里显示宠物 |
| `/pet-band` | 隐藏或显示输入框上方的宠物 |
| `/pet-picture` | 只隐藏或显示那里的宠物图像，仅限终端。那行文字会保留。 |
| `/pet-note TEXT`、`/pet-note-done` | 前者为这个会话记一条[笔记](#notes)，Claude 工作时也可以用。后者结束这个会话的所有笔记，它们仍留在文件里。 |
| `/pet-evolve` | 如果有就绪的[进化](evolution.md#evolve)，就开始下一次进化 |

## 笔记

智能体还在工作，你忽然想到一件事。在 Claude Code 里输入 `/pet-note check the lock file too`，它就会写进这台设备上的一个 Markdown 文件。等这个会话下次需要你或完成时，笔记会在这台设备上再次出现：在 Claude Code 里，它显示在漂流瓶旁边；在 `buddy watch` 里和桌面上，要等你打开那只漂流瓶才会显示。

`buddy note TEXT` 可以从任何终端添加笔记；桌面宠物菜单里的 [`Take a note…`](desktop.md#take-a-note)（记笔记）可以从任何应用添加。这两种笔记都只写进文件，除非你在桌面上为笔记选了一个 Claude Code 会话，那样它也会随该会话再次出现。文件是你的：可以用任何编辑器打开，也可以[换一个文件夹](notes.md#choose-the-folder)存放。`buddy sync` 从不发送笔记。详见[笔记](notes.md)。

## 多台设备

借助一个**私有** git 仓库，你的所有设备可以共用一个 Buddy，每台设备都能看到全部设备上的会话。一条命令就能设置好，在每台设备上都运行一次：

```sh
buddy sync setup
```

在第一台设备上，它会先询问，再在你的 GitHub 账号里创建私有仓库 `buddy-events`。在其他设备上，它会找到这个仓库。你需要 git 2.31 或更高版本，以及 GitHub 官方的命令行程序 [`gh`](https://cli.github.com)，并用 `gh auth login` 登录。没有 `gh` 时，它会告诉你怎样手动操作。

要用其他仓库，请自己建一个空的私有仓库，然后在每台设备上带着它的地址运行：

```sh
buddy sync git git@github.com:you/buddy-events.git
```

之后它会自动同步。仓库里会有这些内容：每个会话做了什么、在什么时候，它的 ID、智能体和文件夹名；你打开过哪些漂流瓶；设备的名字和 ID；你的 Buddy 的名字、物种和进化；运行过 [`buddy tokens on`](tokens.md#a-lifetime-of-tokens) 之后，还有你每天用了多少 token。所以请保持仓库私有。详见[同步哪些内容，以及丢失数据时怎么办](sync.md)。

## 你自己的宠物

**[你的编程智能体可以画一只宠物](make-a-pet.md)**，并把它添加进来，你只需要复制一段提示词。

Buddy 也可以显示你已有的宠物，只要它采用 ChatGPT 和 Codex 宠物的精灵图布局。在 ChatGPT 里，可以从 Pets（宠物）页面下载精灵图。然后用一条命令检查它，把它复制到 Buddy 的数据目录，并在这台设备的所有视图里显示：

```sh
buddy pet add ~/Downloads/spritesheet.png
```

- **它的名字**就是文件名，这里是 `spritesheet`。用 `--id my-pet` 可以另起一个。
- **如果宠物是一个文件夹**，里面有 `pet.json` 和一张精灵图，比如来自 Codex 的宠物，添加方法也一样：`buddy pet add path/to/folder`。
- **给同一只宠物换新图**，用同样的命令和同样的名字。替换宠物之前，它会先询问。
- **它可以在进化时改变样子**，只要有[更多精灵图](evolution.md#a-sheet-for-a-form)，每张对应一个形态：`buddy pet add evolved.png --id my-pet --form evolved`。
- **请使用你有权使用的图**。Buddy 从不把它发送到任何地方，同步时也不会。所以每台设备都要由你自己添加。

[精灵图](claude-code.md#the-files-of-a-pet)是透明背景的 PNG 或无损 WebP，宽 1536 像素，有 9 到 17 行，每行高 208 像素。如果 Buddy 画不出来，`buddy pet add` 会说明原因。

**以后想换外观**，用 `buddy look --pet my-pet` 显示那只宠物，用 `buddy look --species dragon` 显示某个物种，用 `buddy look --hatched` 显示你的 Buddy 本来的物种，用 `buddy look --reset` 撤销选择。如果 Claude Code 没有跟着变，说明它的 `/config` 里设置了“Your own pet”（你自己的宠物）或“Species”（物种），[那里的设置优先](claude-code.md#your-own-pet)。

**画面有多精细**，取决于在哪里显示。如果终端能显示图片，`buddy watch` 会把你自己的宠物显示成清晰的图片，在 macOS 的 cmux 和 Linux 的 Ghostty、kitty、Konsole 里都是这样。在其他终端里，它用大像素来画，所以窗格小的时候很难看清脸。在输入框上方则由 Claude Code 决定：在 cmux 里显示的是精细的图片，在 Rex 里是彩色方块拼成的马赛克。

## 等级与日子

你的智能体完成工作时，以及你回应它们时，你的 Buddy 会获得 [XP](progression.md)。它的沙滩随[一天中的时间](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#time-of-day)变化。沙堡是今天的工作，贝壳是之前的七天。点击桌面宠物打开已完成会话的漂流瓶时，宠物身上会升起 `+5 XP`。

**从 10 级起，你的 Buddy 可以进化**。进化在 10、20、30、50、75 和 100 级就绪，由你来开始：用 `buddy evolve`，用桌面宠物的菜单，或在 Claude Code 里用 `/pet-evolve`。物种起初是幼年外观，10 级的那次进化带来进化外观，30 级的那次带来飞升外观。每只宠物，包括你自己的，都会有光晕，之后还会有更多[特效](evolution.md#the-effects)，显示在 `buddy watch` 里和桌面上。桌面宠物可以[重播一次进化](evolution.md#play-it-again)。这些都只是外观，用 [`buddy look --form`](evolution.md#choose-a-form) 可以回到之前的形态。

桌面宠物还会[随等级长大](desktop.md#the-size)。刚开始很小，5 级有中号，10 级有大号，从 20 级起可以选小号和大号之间的任意大小。如果小号看不清，可以一次解锁所有大小。

## 技能

`buddy run` 是给你的智能体用的。它把 `cargo test` 或 `pytest` 的测试失败整理成简短的形式，拿不准时宁可拒绝回答，也不猜测。仍有[少数情况](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#when-it-refuses)能骗过它。用一个模型和两个虚构的项目做过小规模[测量](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#whole-tasks)：智能体这样获取 `cargo test` 的输出时，通常需要运行两次测试，自己来则需要三四次。这个差距很大一部分来自 `--no-fail-fast`。

[计划中还有更多技能](https://github.com/JinyangWang27/buddy/blob/main/docs/roadmap.md)，你的 Buddy 会逐个学会。
