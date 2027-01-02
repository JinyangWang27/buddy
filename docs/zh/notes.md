# 笔记

**九个[开发阶段](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#slices)已完成八个**：`buddy note`（包括带 `--session`、`--for` 和 `--done` 的用法）、`buddy notes`、Claude Code 里的 `/pet-note` 和 `/pet-note-done`，让笔记在 `buddy open`、`buddy watch`、Claude Code 和桌面宠物里再次出现，以及桌面宠物菜单里的 `Take a note…`（记笔记），在那里也可以选择会话或文件夹。为文件夹记的笔记也会再次出现，这一点还只是提议。[路线图](https://github.com/JinyangWang27/buddy/blob/main/docs/roadmap.md#the-slices-of-notes)简要列出了这些阶段，[决策 037](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/037-notes-that-come-back.md) 和关于文件夹的[决策 044](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/044-folders-that-a-note-can-be-for.md) 记录了理由，以及哪些事由谁决定。

智能体干活时，你突然想到一件事。Buddy 先替你记下，等它所属的会话需要你时再拿给你看。分两步：

1. **记下**。`buddy note`、Claude Code 里的 `/pet-note`，或桌面宠物菜单里的 `Take a note…`，把文字追加到一个 Markdown 文件，文件夹由你选。
2. **会话的笔记**。为某个会话记的笔记（`/pet-note` 记的就是，桌面宠物也可以这样记），还会随该会话的下一个漂流瓶一起显示。

文件是你的，用什么编辑器打开都行。Buddy 只会往里追加。

## 命令

| 命令 | 作用 |
| --- | --- |
| `buddy note TEXT…` | 记一条笔记。多个单词用空格连接，所以只有 shell 会改动的内容才需要加引号。 |
| `buddy note --session ID TEXT…` | 同上，但记给这个 ID 的 Claude Code 会话。mod 和桌面宠物用的就是它。 |
| `buddy note --for PATH TEXT…` | 等同于 `buddy note`，但记给[一个文件夹](#folders-that-a-note-can-be-for)，条目里会写明它 |
| `buddy note` 或 `buddy note -`，配合管道 | 从 stdin 读取文字 |
| `buddy note --done --session ID` | 立即[结束该会话的所有笔记](#end-the-notes-of-a-session)。Markdown 文件保持不变。 |
| `buddy notes` | 显示笔记写到哪里。不做任何改动。 |
| `buddy notes --folder PATH` | 在这台设备上，笔记写入这个文件夹 |
| `buddy notes --file NAME` | 笔记写入该文件夹里的这个文件 |
| `buddy notes --reset` | 忘掉以上两项选择 |
| `buddy notes --add-folder PATH` | 把一个文件夹加进[可以为其记笔记的文件夹列表](#folders-that-a-note-can-be-for)。笔记仍然写入同一个文件。 |
| `buddy notes --remove-folder PATH` | 把它从列表里去掉。不删除任何笔记和文件。 |
| `buddy notes --sessions` | 以 JSON 列出[可以为其记笔记的会话和文件夹](#list-the-sessions)，供其他程序使用。不做任何改动。 |
| `/pet-note TEXT` | 在装了 mod 的 Claude Code 里：等同于 `buddy note`，记给输入它的那个会话 |
| `/pet-note-done` | 在装了 mod 的 Claude Code 里：结束输入它的那个会话的所有笔记 |
| `Take a note…` | 在桌面宠物的菜单里：打开[一个小窗口](#from-the-desktop-pet)记笔记，可以记给某个会话或文件夹，也可以不指定 |

`buddy note` 没有子命令，因为 `buddy note folder` 就是一条内容为“folder”的笔记。所以设置另用一个命令。

**有两个选项都和文件夹有关，意思却不同**。`--folder` 是存放全部笔记的那个文件所在的地方。`--add-folder` 是笔记可以记给谁。

### 记一条笔记

```console
$ buddy note check the lock file too
Noted in Buddy.md.
```

带 `--session` 时，回答里会写出会话。万一 ID 填成了别的会话，你一眼就能看出来：

```console
Noted in Buddy.md. It comes back with the next bottle of web · login.
```

如果该会话的文件夹和名称都不知道（比如它还没有收到第一条提示词），结尾就是 `the next bottle of this session`。

带 `--for` 时，回答里会写出文件夹：

```console
$ buddy note --for ~/code/web check the lock file too
Noted in Buddy.md. It is for the folder web.
```

| 情况 | stderr | 退出码 |
| --- | --- | --- |
| 没有文字或只有 `-`，而 stdin 是终端；或者文字为空、只有空白 | `buddy note: there is nothing to note` | 1 |
| 超过 8192 字节 | `buddy note: the note has 9001 bytes, and at most 8192 fit. Nothing was noted` | 1 |
| 不是 UTF-8 | `buddy note: the note is not valid UTF-8. Nothing was noted` | 1 |
| [文件无法写入](#if-the-file-cannot-be-written) | 原因，以及笔记的文字 | 1 |
| 带 `--for`，但文件夹[不能用](#folders-that-a-note-can-be-for) | `buddy note: the folder "/home/you/wbe" is not there. Nothing was noted. The text was:` 加上笔记的文字 | 1 |
| 文件已写入，但没能为会话保留这条笔记 | `buddy note: it does not come back with its session: ` 加上原因 | 0 |
| 未知选项，`--session` 后面不是 UUID，或 `--for` 和 `--session` 或 `--done` 一起用 | 用法说明 | 2 |

- **如果只是没能为会话保留**，笔记仍照常写进了文件。所以 stdout 显示 `Noted in Buddy.md.`，不提会话；原因写到 stderr，退出码是 0。
- **只有参数里没有文字或只有一个 `-`，并且 stdin 不是终端时，才读 stdin**。如果在终端上读，命令看起来就像卡住了。参数里有文字时，不碰 stdin。最多只读到上限再加一个字节，所以这时文字过长的报错写的是 `at least 8193 bytes`。上限按传入的原文计算，包括首尾的空白。
- **过长的笔记会被拒绝，不会截断**。截断等于不声不响地丢掉文字。
- **如果第一个词以 `-` 开头，而且不止这一个字符，前面就要加 `--`**。否则拼错的选项会变成一条笔记。第一个词之后全都算文字，`--help` 也不例外。所以选项要写在文字前面。

  | 命令 | 结果 |
  | --- | --- |
  | `buddy note -x is broken` | 什么都不记：stderr 显示用法说明，退出码 2 |
  | `buddy note -- -x is broken` | 记下 `-x is broken` |
  | `buddy note "- buy milk"` | 什么都不记，退出码也是 2，因为引号让它成了一个词。请写 `buddy note -- "- buy milk"`，或者去掉引号。 |
  | `buddy note - buy milk` | 记下 `- buy milk` |
  | `buddy note -` | 从 stdin 读取文字，和不带文字时一样。`buddy note -- -` 也是如此。 |

- **文字会留在 shell 的历史记录里**，和其他命令一样。用管道、`/pet-note` 或[桌面宠物](#from-the-desktop-pet)则不会。

### 用桌面宠物记

[桌面宠物](desktop.md#take-a-note)的菜单里有 `Take a note…`，右键点击宠物和点击图标打开的菜单里都有。它打开一个带输入框的小窗口。输入框下面的 `For:`（记给）说明这条笔记给谁。选 `General notes`（通用笔记）时，记下的是**普通笔记**：它不属于任何会话，只写入文件，不在别处显示。如果从列表里选了一个会话，笔记还会随它的下一个漂流瓶[再次出现](#a-note-that-comes-back)，和 `/pet-note` 一样。选了文件夹时，文件里的条目会写明它，笔记不会再次出现。

- **Enter 保存，Shift+Enter 换行，Esc 关闭窗口**。`Save`（保存）和 `Cancel`（取消）的作用与 Enter 和 Esc 相同。输入法正在组字时，这两个键归输入法用。
- **列表里是这台设备上的 Claude Code 会话**：在等你的、在工作的、有已完成的漂流瓶的，以及空闲的。每个会话都写明它此刻在做什么，例如 `web · login — waiting for you · 5m ago`。`General notes` 排在第一位，默认选中。有哪些会话、按什么顺序排列，由 [`buddy notes --sessions`](#list-the-sessions) 决定。
- **你加的文件夹**紧跟在它后面，写作 `web — folder`（文件夹），下面缩进列出[它的会话](#which-session-is-in-which-folder)。不在你任何文件夹里的会话排在最后。
- **列表旁边的 `+` 用来加文件夹**。它打开系统的对话框，你选的文件夹会加进列表并被选中。**`−` 把选中的文件夹从列表里去掉**。它不会询问，因为不会删除任何笔记和文件。之后选中的是 `General notes`，那个文件夹的会话仍在列表里。没有选中文件夹时，`−` 不能按。对话框开着时什么都不能保存，你的文字会留着。如果其中一个操作失败，窗口会说明原因，和保存笔记时一样。
- **窗口每次打开时都会查询会话，但从不等结果**。所以输入框马上就能输入。`For:` 从一开始就在它下面，起初只有 `General notes` 一项，会话稍后才出现在列表里。窗口已经显示时再选一次 `Take a note…`，也会重新查询，光标、文字和选择都保持不变。没有会话时，列表里始终只有 `General notes`。查不到会话时也是这样，比如 `buddy` 版本太旧、运行失败或超过十秒。这不会另外告诉你，普通笔记照常可以记。如果 `buddy` 还不支持文件夹，或者[读不了文件夹列表](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#files)，就没有 `+` 和 `−`，其余照常。
- **选择属于草稿**。关闭窗口或保存失败时，选择都会保留；保存之后，下一条笔记又回到 `General notes`。如果选中的会话不在新的列表里，它仍然是选中的，并带有标记，例如 `web · login — not active now`（现在不活跃）。这样的笔记仍然会为它保留，[会话继续后就会显示](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#cases)。选中的文件夹如果已经不在列表里，也会留着，写作 `web — no longer in the list`（已不在列表里），笔记仍然可以记给它。如果查不到会话，两者也都会留着，只是没有这样的标记。
- **在列表里按 Enter 不会保存**；列表展开时，Esc 先关闭列表，而不是窗口。键盘焦点在列表里时，列表保持不变，等你离开后才换成更新的。只有列表里仅有 `General notes` 时，最先查到的内容才会立即出现。
- **应用运行 `buddy note`，并通过 stdin 传入文字**，用的程序和数据目录与它的其他命令相同。所以文字不会出现在进程列表里，开头的 `-` 也不用特别处理。会话以 `--session=ID` 传入，不是 UUID 的会被应用拒绝。文件夹以 `--for=PATH` 传入，整个是一个参数，也不经过 shell，所以名字里的任何内容都不会被当成选项。
- **记下之后，窗口关闭**，宠物说出回答，例如 `Noted in Buddy.md. It comes back with the next bottle of web · login.`。退出码是 0 而 stderr 有内容时，也会一并说出。宠物隐藏或关闭时，如果笔记顺利写进了文件，它什么都不说，因为那样要弹出一个窗口，还得你去点掉。这时如果 stderr 有内容，仍会用窗口告诉你。
- **如果失败，窗口和文字都留着**，并显示原因，但不重复文字。它不会自动重试。

  | 情况 | 窗口显示的内容 |
  | --- | --- |
  | `buddy note` 以 1 退出 | 它给出的原因，见[上面的表格](#take-a-note) |
  | 它以 2 退出，没有这个命令的旧版 `buddy` 就是这样 | `This buddy cannot take notes yet. Update it. Nothing was noted.` |
  | 没有 `buddy` | `buddy is not installed, or cannot run.` |
  | 超过十秒，被结束 | `buddy note took too long. The note may be in your file or not, so look there before you save it once more.` |
  | 以其他方式结束 | 说明它中断了或没有给出原因，最后一句同上 |

- **关闭窗口后，你输入的文字还在**，用窗口自己的关闭按钮也一样。下次打开时它仍在那里，直到保存或[应用结束](#limits)。它只在应用的内存里，不在任何文件或日志里。如果笔记正在写入时你关闭了窗口，而写入失败了，宠物会说明原因。
- **不会重复保存**。笔记正在写入时，输入框、列表和 `Save` 都不接受操作。如果输入框是空的或只有空格，`Save` 什么都不做。

### 列出会话

```console
$ buddy notes --sessions
{"v":1,"sessions":[{"id":"00000000-0000-4000-8000-000000000001","text":"web · login","state":"waiting for you · 5m ago","folder":"/home/you/code/web"}],"folders":[{"path":"/home/you/code/web","text":"web"}]}
```

它供那些让用户选择会话或文件夹的程序使用，例如[桌面宠物的窗口](#from-the-desktop-pet)。它是 `buddy notes` 的选项，因为 `buddy note` 会把其他词都当作文字，而且这里只列出能有笔记的会话。

| 字段 | 含义 |
| --- | --- |
| `v` | 回答的版本，目前是 1 |
| `sessions` | 按顺序排列的会话，或空列表 |
| `id` | 传给 `buddy note --session` 的 ID |
| `text` | 文件夹和[你给它起的名称](agents.md#name-your-sessions)，各自最多 32 个字符，超出的截断并以 `…` 结尾。文件夹取自该会话的最后一个事件，和 [`buddy note` 的回答](#take-a-note)以及文件里写的一样。如果会话后来换了文件夹，它的漂流瓶上写的可能是另一个。 |
| `state` | 它此刻在做什么、从什么时候开始，是可以直接显示的文字：`waiting for you · 5m ago`（在等你），`working for 12m`（在工作），`finished · 2h ago`（已完成）或 `idle for 2h`（空闲）。第一分钟内只写 `working` 或 `idle`。 |
| `folder` | [该会话所在的、你加的那个文件夹](#which-session-is-in-which-folder)的 `path`。没有时不出现。 |
| `folders` | 你加的[文件夹](#folders-that-a-note-can-be-for)，按显示的文字排序，或空列表。列表读不了时不出现，这时 stderr 会说明原因，会话照常列出。 |
| `path` | 完整路径，用于 `buddy note --for` 和 `buddy notes --remove-folder`。它和你给出的一样，可能含有路径允许的任何字符。 |
| 文件夹的 `text` | 路径的最后一部分，例如 `web`。两个看起来一样时，会带上前面的部分，直到能区分为止，例如 `own/web` 和 `work/web`。超过 32 个字符的部分会截断，除非这样就看不出区别。[会控制终端或文字方向的字符](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#events)换成 `?`。 |

版本仍是 1，因为还不知道文件夹的读取方会跳过这两个字段。

- **只列出这台设备上的 Claude Code 会话**，因为[只有它们的笔记会再次出现](#limits)，并且只列出 `buddy note` 接受其 ID 的会话。
- **在等你的排在最前面**，等得最久的在先。然后是在工作的，最晚开始的在先，因为那是你刚刚交代过的会话。再然后是有已完成但未打开的漂流瓶的，最近的在先。什么算在等你、在工作和已完成，[和其他地方一样](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#state)。空闲的排在最后，最后一个事件最近的在先。
- **其他没有结束的会话都算空闲**，只要最后一个事件距今不到三天：已完成且漂流瓶已打开的，等你或完成得太久、漂流瓶已经[过期](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#state)的，以及工作过但十分钟没有消息的。空闲了多久，从最后一个事件算起。三天足够跨过一个周末。如果没有期限，被强行终止的会话会永远留在列表里，因为它不会报告自己已结束。
- **从未收到过提示词的会话不在列表里**，因为 Buddy 没有它的任何事件。已结束、后来又恢复的会话，在收到下一条提示词之前也不在，除非它已完成的漂流瓶还没打开。在这样的会话里用 `/pet-note` 仍然可以。
- **工作了多久**，从提示词或回应之后的第一个事件算起；如果十分钟没有事件，就重新计算。所以会话继续工作时，顺序不变。
- **最多列出 20 个**，和[数据流](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#the-stream)里的列表一样，因为再长就不好选了。所以最先舍去的是空闲得最久的会话。
- **同一个文件夹里的两个会话**，状态通常不同。如果状态也相同，两个都会加上各自 ID 的开头，例如 `web · 3f2a`，长度以能区分它们为准，至少四个字符。
- **它只读取**，什么都不写，也不请求同步。没有数据目录时，列表为空。如果其他设备的日志读不了，或者某份日志只有几行读不了，stderr 会说明，其余的照常列出。如果这台设备的日志、日志文件夹或这台设备的 ID 读不了，命令以 1 失败，不输出列表，因为空列表的意思是没有会话。`buddy notes` 的其他选项不能和它一起用。

### 可以为其记笔记的文件夹

```console
$ buddy notes --add-folder ~/code/web
Notes can be for "/home/you/code/web" from now on. They still go to the same file.
$ buddy notes --remove-folder ~/code/web
"/home/you/code/web" is no longer in the list. No note and no file was deleted.
```

这个列表归你管：只有你能加或去掉文件夹，在这里或[在桌面宠物里](#from-the-desktop-pet)都行，Buddy 不会推荐。最多 20 个。它只在这台设备上，存在 [`note-folders.json`](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#files) 里，从不同步。

| 情况 | 回答 | 退出码 |
| --- | --- | --- |
| 文件夹已经在列表里，哪怕是用另一条路径加的 | `Notes can be for "/home/you/code/web" already.` | 0 |
| `--remove-folder` 的文件夹在列表里，但磁盘上已经没有了 | `"/home/you/code/web" is no longer in the list. No note and no file was deleted.` | 0 |
| `--remove-folder` 的文件夹不在列表里 | `"/home/you/code/web" is not in the list.` | 0 |
| `--add-folder` 的文件夹不存在 | stderr 显示 `buddy notes: the folder "/home/you/wbe" is not there. The list stays as it is`。`is not there` 的位置也可能是 `is no folder`、`has a path that is not valid UTF-8`、`has a path of more than 1024 bytes`，或 `cannot be used: ` 加上系统给出的原因。 | 1 |
| 已经有 20 个 | stderr 显示 `buddy notes: there are 20 folders in the list, and no more fit. The list stays as it is` | 1 |
| [列表读不了](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#files) | stderr 显示 `buddy notes: note-folders.json not used: it is damaged, or a newer version of Buddy wrote it. The list stays as it is`，或别的原因 | 1 |
| 一秒内没等到锁，或文件无法替换 | 原因写到 stderr，结尾相同 | 1 |
| 和 `buddy notes` 的其他选项一起用 | 用法说明写到 stderr | 2 |

- **保存的是完整路径，和你给出的一样**，其中的链接保留。判断两条路径是不是同一个文件夹，以及哪些东西在它里面时，会先解析链接。在不区分大小写的磁盘上，大小写不同也算同一个。末尾有没有斜杠都一样。
- **`buddy note --for` 也接受不在列表里的文件夹**，这样脚本不需要事先设置。但这时它必须存在，否则写错了名字也没人发现。在列表里的文件夹可以暂时不在，比如它所在的磁盘没接上。
- **为文件夹记的笔记只在文件里，不在别处显示**。让它再次出现还只是[提议](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#slices)。
- 去掉文件夹，不会改动以前为它记的笔记。

#### 哪个会话在哪个文件夹里

**会话属于它启动时所在的文件夹**，Claude 后来换了目录也不变。Claude Code 的钩子把它记在这台设备上的 [`session-folders.json`](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#files) 里。它来自 Claude Code 给出的 [`CLAUDE_PROJECT_DIR`](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#the-folder-of-a-session)；没有的话，就用钩子看到的第一个事件的工作目录。

- **它归入你加的文件夹中包含那个目录的最深的一个**，正好是那个目录也算。列表里有 `~/code` 和 `~/code/web` 时，`~/code/web/src` 里的会话在 `web` 里。只比较路径中完整的部分，所以 `~/code/web-old` 里的会话不算。
- **如果 Buddy 不知道会话是在哪里启动的，它就没有文件夹**，比如自 Buddy 开始记录以来还没有过事件的会话。它的下一个事件（结束除外）会补上。
- 会话的文字里写的可能是另一个文件夹，因为那取自[它的最后一个事件](#list-the-sessions)。

### 结束一个会话的笔记

```console
$ buddy note --done --session 00000000-0000-4000-8000-000000000001
2 notes of web · login are done. They stay in your file.
```

它在同一把锁的保护下，把该会话的所有笔记从 [`session-notes.json`](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#files) 里取走，它们就不再显示。它不动 Markdown 文件，也不读 stdin。如果没有为该会话保留任何笔记，它什么都不写，也不加锁。

| 情况 | 回答 | 退出码 |
| --- | --- | --- |
| 一条笔记 | `1 note of web · login is done. It stays in your file.` | 0 |
| 没有笔记，或只有[已经结束](#a-note-that-comes-back)的 | `web · login has no notes.` | 0 |
| 会话的文件夹和名称都不知道 | 同上，但写成 `this session`，例如 `This session has no notes.` | 0 |
| `session-notes.json` 能打开，但内容无法理解 | 当作空文件，也就是没有笔记 | 0 |
| `session-notes.json` 太长、不是普通文件，或打不开（比如没有权限） | 原因写到 stderr。文件保持不变，反正其中的笔记也都不会显示。 | 1 |
| 一秒内没等到锁，或文件无法替换 | 原因写到 stderr。笔记保留。 | 1 |
| 带了文字，或没有 `--session` | 用法说明写到 stderr | 2 |

只统计尚未结束的笔记。回答里不写文件名，因为这些笔记可能在以前选过的另一个文件里。

### 选择文件夹

```console
$ buddy notes
Notes go to "/home/you/.local/share/buddy/notes/Buddy.md". No folder is chosen on this device.
$ buddy notes --folder ~/vault --file Chat.md
Notes go to "/home/you/vault/Chat.md" from now on. Earlier notes stay where they are.
```

- **什么都没选时**，笔记写入[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)下的 `notes/Buddy.md`。所以第一条笔记直接就能记，文件夹和文件会一并创建。
- **选择文件夹时，它必须已经存在**。否则命令会说明这一点，以 1 退出，不做任何改动。Buddy 从不创建你选的文件夹，因为磁盘或云端文件夹可能只是暂时不在。保存的是完整路径。
- **其他不能选的情况**也以同样方式拒绝，例如 `buddy notes: the folder "/home/you/vault" is not there. Notes go where they went`。`is not there` 的位置也可能是别的说法：如果是文件，写 `is no folder`；此外还有 `leads into the data directory`、`has a path that is not valid UTF-8`，或 `cannot be used: ` 加上系统给出的原因，比如上层某个文件夹不允许你访问。
- **数据目录里的文件夹会被拒绝**。那里的东西归 Buddy 管，而且 `events/` 可能会离开这台设备。检查前会先解析链接，并且[每记一条笔记都会再查一次](#how-it-is-written)。数据目录里只有默认文件夹 `notes` 例外，用 `--reset` 可以回到它。
- **文件名**最多 64 个字符，以 `.md` 结尾，不以点开头，不含斜杠、反斜杠或控制字符。
- **这个选择只对本设备有效**，不会同步，和 [`buddy look`](claude-code.md#one-look-for-every-view) 一样。它存在 `notes.json` 里。如果这个文件损坏，`buddy note` 什么都不写，并会告诉你。它不会改用默认位置，因为你会去另一个文件夹里找笔记。用上面任一选项或 `--reset` 都会替换掉损坏的文件。

## 文件

每条笔记是列表中的一项，带 24 小时制的本地时间：

```markdown
#### 31 December, Thursday
- [ ] `14:05` check the lock file too
  from web · login
- [ ] `16:40` ask about the flag
  It has two meanings:

  - in the hook
  - in the view
```

- **日期标题**写在当天第一条笔记之前，在哪里都用英文。要知道标题是否已经有了，Buddy 会读文件的最后 64 KiB，比对其中最后一个这样的标题。只有形如日期的才算，所以你自己的 `#### Ideas` 不算。同一时刻的两条笔记可能都写一遍标题，这没有坏处。
- **文字的后续各行**缩进两个空格。这样它们就属于该项，文字里的 `#### x` 或 `- [ ] x` 这样的行也不会另起一条。空行仍是空行。
- **`from`** 开头的最后一行写明会话：它的文件夹，以及[你给它起的名称](agents.md#name-your-sessions)（如果有）。没有会话的笔记，或者对会话一无所知时，没有这一行。
- **`for`** 开头的最后一行写明带 `--for` 的笔记是为哪个文件夹记的，例如 `for web`。写的是[列表里的文字](#list-the-sessions)，不是完整路径，因为这个文件可能放在你与人共享的文件夹里。
- **文字里的 Markdown 原样保留**。Windows 换行符改为普通换行符，整段文字首尾的空白会去掉。除制表符外，其他控制字符一律换成 `?`，这样用 `cat` 查看文件是安全的。
- **时间**采用[这台设备的时区](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/012-local-time.md)。如果查不到时区（在 Windows 上总是如此），就用 UTC。

### 如何写入

- **Buddy 只追加，一次写完，从不替换文件**，因为编辑器可能正开着它。如果文件末尾没有换行符，新条目就以换行符开头。同时记的两条笔记不会混在一起。
- **编辑器如果拿着旧内容，可能会覆盖笔记**。如果它在记笔记之前读了文件，之后又保存自己的内容，这条笔记就从文件里消失了。Buddy 看不到这种情况。很多编辑器会发现文件有变化，然后询问你或重新加载。
- **如果磁盘满了**，条目可能只有一部分写进了文件。这时命令会失败，报错在笔记文字前写的是 `That part is in the file`，而不是 `Nothing was noted`。
- **Buddy 创建的文件只有你能访问**。已有的文件保留原来的权限。它可以是链接，因为它是你的。如果最终指向的不是普通文件，比如是管道，就会被拒绝。
- **每次记笔记前，Buddy 都会解析文件夹和文件的链接**，如果结果落在数据目录里，就拒绝写入，默认文件夹除外。否则，要是文件夹变成了指向 `events/` 的链接，笔记就会混进要同步的内容。这项检查只看路径，所以[并非什么都能发现](#limits)。遇到这种情况，命令会[失败并把文字还给你](#if-the-file-cannot-be-written)。

### 如果文件无法写入

可能是文件夹不存在、所在磁盘不在、文件不可写，也可能是文件夹或文件现在成了通向数据目录的链接。**这时什么都不会记下，命令把文字还给你**：

```console
$ buddy note check the lock file too
buddy note: cannot write "/home/you/vault/Chat.md": the folder is not there. Nothing was noted. The text was:
check the lock file too
```

它以 1 退出，也不会为会话保留任何内容。Buddy 不会改写到默认文件夹：那样笔记就分散在两处，而你只会去一处找。`/pet-note` 同样会显示原因和文字。还给你的文字就是本来要[写入](#the-file)的样子：首尾没有空白，换行符是普通的，除制表符外的其他控制字符都换成了 `?`。

### 与 files.md 一起用

[files.md](https://github.com/zakirullin/files.md) 把随手的想法记在它文件夹顶层的 `Chat.md` 里。**按它 2026-12-30 的源码（提交 `bcda0c6`），它会把上面的条目当作自己的来读**。这是读源码得出的，没有实际试过：

| 内容 | 在它的源码里 |
| --- | --- |
| 如何写条目 | 网页应用在文件末尾追加 `` - [ ] `14:05` text ``，前面有一个空行，没有标题（`web/chat.js` 里的 `sendToChat`）。机器人写同样的一行；如果文件里没有当天的标题，会先写一个 `#### 31 December, Thursday` 这样的标题（`server/chat.go` 里的 `appendToChat`）。所以最新的在最后。 |
| 如何读条目 | 以 `- [ ] ` 或 `- [x] ` 开头的每一行开始一个条目，以 `#### ` 开头的每一行开始一天。其他行都接在前一个条目后面。时间可有可无（`parseMessagesFromChat` 和 `readChatMsgs`）。 |
| 如何处理文件 | 勾选、移动或删除条目时，它会替换整个文件。勾选前它会先读一遍文件。机器人每追加一个条目，也会在刚读完文件后替换整个文件（`appendToChat`）。 |

所以，用 `buddy notes --folder PATH --file Chat.md` 指定 files.md 的文件夹后，每条笔记应该都会在那里显示为一条消息，多行的也一样。`from web · login` 这一行也就成了消息的一部分。如果你用了它的同步功能，你的笔记会和其他内容一起发到同一个地方。

默认文件名是 `Buddy.md`，不是 `Chat.md`。在放着其他笔记的文件夹里，这个名字说明了是谁写的；而且只有你明确要求，Buddy 才会往别的程序的文件里追加。

## 笔记属于哪个会话

**只有 `--session ID` 能给笔记指定会话**。它指的是这台设备上的一个 Claude Code 会话，和 `buddy open` 的 [`--from`](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#open-from-a-program) 一样。`/pet-note` 传入的是自己所在会话的 ID，桌面宠物传入的是[你选择的会话](#from-the-desktop-pet)的 ID。Buddy 不检查自己是否认识这个会话，因为会话在收到第一条提示词之前没有任何事件。

不带这个选项时，比如在普通终端里，记的就是普通笔记：只写入文件，不在别处显示。

## 会再次出现的笔记

带 `--session` 时，`buddy note` 还会把笔记存进 `session-notes.json`：智能体、会话 ID、时间和第一行文字。第一行最多 120 个字符，超出的截断并以 `…` 结尾。全文只在 Markdown 文件里。

**笔记会随该会话中晚于它的每个漂流瓶一起显示**。在会话自身里，[会话已完成且没有继续时](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#in-the-stream)，笔记也会显示。

**以下任何一种情况一发生，笔记就结束**：

- 该会话有一个晚于笔记、已完成的漂流瓶被打开过，并且会话在那个漂流瓶之后又开始工作。
- 笔记已满七天。
- 被更晚的笔记挤掉：该会话有五条更晚的，或者总共有 200 条更晚的。只统计仍然保留着的笔记。
- 你用 [`buddy note --done`](#end-the-notes-of-a-session) 或 `/pet-note-done` 结束它。

除此之外，什么都不会让它结束。无论哪种情况，Markdown 文件里都还有它。这些数字只是提议。

- **只打开漂流瓶，笔记不会结束**，因为你随后就到了那个会话，笔记在那里还要显示。
- **会话只是又开始工作，笔记也不会结束**，因为提示词不一定都是人敲的。从 API 类型看，Claude Code 也有[机器生成的提示词](https://github.com/JinyangWang27/buddy/blob/main/docs/progression.md#what-the-logs-can-tell)，比如后台任务完成时的那种，而事件里没写是谁发的。这样的话，可能还没有人看过这条笔记。
- **一条笔记可以随多个漂流瓶显示**，比如先随同一轮里的每个批准请求显示，再随已完成的漂流瓶显示。打开请求不会结束任何笔记。

**用事件的说法**：该会话有一个 `finished` 事件晚于笔记，以这台设备的时钟为准，两个时间都是它写的。任意一份日志里有一个 `opened` 事件，其 `bottle` 是那个 `finished` 事件的 ID。并且在这台设备的日志里，该会话有一个 `working` 事件排在那个 `finished` 事件之后。这一点由日志中的位置决定，不比较其他设备的时间。所以，在另一台设备上打开的漂流瓶也算，只要同步已经把那台设备的日志带过来。什么时候打开的无所谓。

每个读取方都根据日志和 `session-notes.json` 自行得出结果，不为此改动任何文件。只有 `buddy note` 会写 `session-notes.json`。

## 在哪里显示

显示的是第一行，其中[会控制终端或文字方向的字符](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#events)换成 `?`。制表符也算这类字符。

| 位置 | 显示方式 |
| --- | --- |
| [`buddy open`](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#open-from-a-program) | 字段 `notes`，见下文 |
| `buddy watch` | 在已打开的漂流瓶的文字后面：`login — finished · check the lock file too`。有多条笔记时，显示最早的一条，加上 ` · +2 more`。先缩短漂流瓶的文字，再缩短笔记。如果放不下 20 个字符的笔记和后面的 `…`，就不显示笔记。沙滩上的漂流瓶有没有笔记看起来都一样。 |
| 输出到管道的 `buddy watch` | 在漂流瓶那一行的末尾，写成 ` · note: check the lock file too`，所以每个漂流瓶仍只占一行。有多条笔记时，同样以 ` · +2 more` 结尾。 |
| mod 的横条和窗格 | 在漂流瓶下面单独一行，写成 `  note: check the lock file too`。会话自身的笔记排在最后，不缩进。漂流瓶优先：笔记只能用剩下的行，其中会话自身的笔记先于其他笔记；在窗格里，笔记排在等级之前。如果漂流瓶的笔记多于可用的行，最后一行以 ` · +2 more` 结尾。这一行不说明如何结束笔记。 |
| 桌面应用、VS Code 和移动应用里的窗格 | 它不列出漂流瓶，所以只有会话自身的笔记，每条写成 `note: check the lock file too` |
| 单行的横条，包括桌面应用和 VS Code 里的 | 末尾有 `· 1 note` 或 `· 2 notes`，只针对会话自身的笔记 |
| `/pet-open` | 在回答后面，写成 `Note: check the lock file too`，或 `Notes: check the lock file too · ask about the flag` |
| [桌面宠物](desktop.md) | 在点击后出现的气泡里，位于漂流瓶文字下方，写成 `note: check the lock file too`。无论笔记多长、有多少条，都只占一行，且不超过气泡的最大宽度：太长就用 `…` 截断；有多条时显示最早的一条，后面加 ` · +2 more`。鼠标指向宠物时不显示笔记。宠物隐藏时，提示跳转失败的窗口也不显示。提醒里不显示笔记，因为系统可能会保存提醒。 |

### 在 `buddy open` 里

`opened` 和 `waiting` 多了一个字段 `notes`，是一组文字，最早的在前。没有笔记时，这个字段不出现。**它不属于 `lines`**：`lines` 是同一段文字的几个版本，读取的一方只显示其中一个。`buddy open` 只读取笔记。

## 局限

- [拿着旧内容的编辑器](#how-it-is-written)可能覆盖笔记。如果笔记恰好在 [files.md 的机器人](#with-filesmd)读取和写入之间记下，机器人也可能覆盖它。
- **[笔记写到哪里](#how-it-is-written)是按路径检查的**，所以，如果笔记文件是指向某份日志的硬链接，或者文件夹在写入的瞬间被换掉，是发现不了的。这两种情况都需要有人已经能写你的文件夹，而这样的人本来也能写那些日志。
- **读过的笔记可能再次出现**。如果你没打开漂流瓶就回到会话，或者从未离开会话，每一轮之后笔记都会显示，因为会话自身[不能打开自己的已完成的漂流瓶](claude-code.md#open-a-bottle)。用 `/pet-note-done` 可以结束它。宁可这样，也不要不声不响地丢掉笔记。
- **笔记仍可能没被看到就结束**：会话已完成的漂流瓶在不显示笔记的地方被打开，随后会话在你到达之前又继续了。漂流瓶可能是在另一台设备上打开的，可能是由旧版的桌面宠物或 mod 打开的，也可能是和其他漂流瓶一次全部打开的。让会话继续的，可能是一条没有人敲过的提示词，也可能是[在一轮结束后仍在工作](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#subagents)的后台子智能体。笔记还在文件里。
- 如果没有人打开过漂流瓶，这样的子智能体不会结束任何笔记：漂流瓶会消失，笔记随下一个漂流瓶出现。
- 如果设备的时钟被往回拨，笔记可能要等更久，或错过一个漂流瓶；紧接着记的笔记可能立刻就结束，因为它的时间要和事件的时间比较。
- 在桌面宠物的窗口里输入但没有保存的文字，应用一结束就没了：选了 `Quit Buddy`（退出 Buddy），在 Mac 上在那个窗口里按了 `Cmd+Q`，更新（它会结束应用，再启动新版本），或者应用崩溃。窗口里的页面崩溃时，文字也会丢失。它没有写到任何地方，应用也不会询问。菜单里的 `Restart`（重启）会保留它，因为那只是重新启动 `buddy frames`。
- 智能体可以像运行其他命令一样运行 `buddy note`，Buddy 分辨不出来。这样的笔记看起来和你记的一样。
- 只有 Claude Code 会话的笔记会再次出现。对其他智能体，笔记只是普通笔记。它们的会话也不在列表的任何文件夹里。
- **移动或改名后的文件夹算另一个**。列表里仍是旧路径。请去掉它，再加上新的。
- **所在磁盘没有响应的文件夹**（比如断开的网络磁盘），最多查找一秒，之后直接按它的路径处理，不再解析链接。它仍然可以选择和去掉，也不会拖住其他文件夹。要添加的文件夹则必须能访问。
- **窗口打开期间，桌面宠物里的列表不会自己变化**，所以它对会话的描述可能已经过时。再选一次 `Take a note…` 可以得到新的列表。这对笔记没有影响。还没收到过提示词（包括恢复之后还没收到），或最后一个事件已过去三天的会话，[不在列表里](#list-the-sessions)。在那个会话里用 `/pet-note` 仍然可以。
