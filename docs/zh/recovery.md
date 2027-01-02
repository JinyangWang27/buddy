# 故障恢复

出了问题该怎么办，以及怎样更新或移除 Buddy。除了[同步仓库里的日志版本不同](#keep-the-log-as-it-is-here)这种情况，Buddy 没有能自行诊断或修复的命令。本页告诉你该看哪里，也说明哪些事目前还做不到。

## 看看 Buddy 知道什么

| 命令 | 能看出什么 |
| --- | --- |
| `buddy --version` | 你的 shell 找到的程序是哪个版本。不同提交构建出来的程序，版本号可能相同。 |
| `buddy status` | 你的 Buddy、它的等级，以及当前画的是哪只宠物。如果没有 Buddy，它会说明[这台设备的日志是否丢了事件](#a-log-cannot-be-read)。如果[有事件日志读不了](#a-log-cannot-be-read)，它会显示 `incomplete`（不完整）并指出文件名，退出码为 1。 |
| `buddy watch \| cat` | 每个未打开的漂流瓶一行，不进入实时视图 |
| `buddy connect claude`，你用的[其他智能体](where-it-works.md)也各有一条同样的命令 | 钩子条目是否齐全。它会先列出要改什么，再问你是否同意，所以回答 no 就什么都不会改。 |
| `buddy sync status` | 同步是否已设置、上次成功是什么时候、失败的原因是什么 |
| `buddy desktop status` | 是否允许[桌面宠物](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#the-switch-of-the-desktop-pet)显示，但看不出它的应用是否开着 |
| `buddy skills` | 这个仓库有哪些配方，其中哪些已在这里学过 |

Buddy 知道的一切都在它的数据目录里：

| 系统 | 数据目录 |
| --- | --- |
| macOS | `~/Library/Application Support/buddy` |
| Linux | `$XDG_DATA_HOME/buddy`，没有设置这个变量时是 `~/.local/share/buddy` |
| Windows，[尚不支持](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows) | `%LOCALAPPDATA%\buddy` |

**如果设置了 `BUDDY_HOME`，就改用它指定的目录**。钩子会从所属的智能体继承这个变量。如果你的 Buddy 只在某个终端里不见了，先在那里看看 `echo "$BUDDY_HOME"`。

## 没有漂流瓶出现

按顺序逐项检查：

1. **钩子装好了吗？** 运行 `buddy connect claude`，或换成[你的智能体的名字](where-it-works.md)。它应该回答“Buddy is already connected”（Buddy 已经接好）。每个 Claude Code 配置目录都需要自己的条目，见 [`CLAUDE_CONFIG_DIR`](agents.md#set-it-up)。
2. **你允许这些钩子运行了吗？** 在你允许之前，Codex 和 Hermes 会跳过它们，而 Buddy 看不到你有没有允许。在 Codex 里，打开 `/hooks` 并[信任它们](agents.md#add-the-codex-hooks)。对于 Hermes，`hermes hooks list` 会显示哪些已经允许。在终端里启动 `hermes`，就可以[允许其余的](agents.md#connect-hermes-agent)。
3. **会话是不是之前就开着？** 重启它。
4. **等得够久吗？** Claude Code 请求权限时，要等你大约六秒没有输入，才会通知 Buddy。
5. **Buddy 本身能正常工作吗？** 手动给它发一份数据：

   ```sh
   echo '{"hook_event_name":"Stop","session_id":"test","cwd":"/tmp/test"}' | buddy hook claude
   buddy watch | cat
   ```

   应该会出现一行带 `test` 的内容。如果钩子输出的是错误，那就是原因。`buddy connect` 写入的条目会隐藏这类错误，以免干扰会话，只有写给 Hermes 的条目不会隐藏。Buddy 不会留下这些错误的记录。这次测试会算作一个已完成的轮次，而且没有命令可以撤销。不想动自己的数据，就在单独的目录里试：

   ```sh
   (export BUDDY_HOME="$(mktemp -d)"
   echo '{"hook_event_name":"Stop","session_id":"test","cwd":"/tmp/test"}' | buddy hook claude
   buddy watch | cat)
   ```

**没有会话在等你，Buddy 却在招手**。轮次被中断或请求被拒绝之后，有些智能体不会通知任何钩子。下一条提示词或会话结束会清除这个状态，否则它会在 12 小时后停止。各智能体的限制见：[Claude Code](agents.md#known-limits-of-claude-code)、[Codex](agents.md#known-limits-of-codex)、[Copilot CLI](agents.md#known-limits-of-copilot-cli)、[Qwen Code](agents.md#known-limits-of-qwen-code)、[CodeBuddy Code 和 WorkBuddy](agents.md#known-limits-of-codebuddy-code-and-workbuddy)、[QwenWork](agents.md#known-limits-of-qwenwork)、[Hermes Agent](agents.md#known-limits-of-hermes-agent)。

**漂流瓶打开了，窗格却没有出现**。[跳转指南](jump.md)写明了每种终端需要什么。Rex 需要 Remote Control。如果从 cmux 外面跳转，cmux 需要 Automation 模式。Terminal 需要[一项 macOS 权限](jump.md#terminal-and-iterm2)。如果 Buddy 无法在某个终端里跳转，桌面宠物就[只能把那个终端的应用](jump.md#other-terminals-on-a-mac)带到最前面，而且仅限 Mac。更新 Buddy 之后，要等会话的下一个事件到来，这个功能才会生效。

## 有日志读不了

这时所有视图显示的内容都比实际少，并且会说明这一点。`buddy level`、`buddy open` 和 `buddy watch` 会输出一行：

```text
buddy level: part of the event logs cannot be read, so this may be incomplete. `buddy status` says more
```

`buddy line` 的那一行会以 `some logs unread`（部分日志未读取）结尾。`buddy watch` 的视图会在等级上方显示同样的内容，Claude Code 里宠物旁边的文字也一样。`buddy status` 会列出每个有问题的文件，退出码为 1：

```text
buddy status: incomplete, cannot read the event log "….jsonl": Permission denied (os error 13)
buddy status: incomplete, cannot read all of the event log "….jsonl": line 7 is damaged
```

其余各行来自能读到的部分。如果里面没有提到 Buddy，不必担心。在所有日志都能读取之前，`buddy hatch`、`buddy rename`、`buddy species` 和 `buddy evolve` 会拒绝做任何事。

**文件打不开**，是因为你没有读取它的权限。重新给自己授权，一切就都回来了。如果是另一台设备的日志，下次同步会替换它，问题随之解决。

**日志所在的链接指向了不存在的位置**。如果数据目录或 `events/` 是一个链接，指向一块没有连接的磁盘，就会这样：

```text
buddy status: incomplete, cannot read the event logs: the link "/…/buddy" leads to something that is not there, such as a disk that is not connected
```

接上磁盘，一切就都回来了。已打开的视图会自行恢复。在那之前，`buddy hatch`、`buddy sync` 之类的命令会拒绝执行。这段时间里智能体做的事不会被记录，因为 Buddy 绝不会在原处另建一份历史。

如果磁盘再也回不来了，就删除这个链接。Buddy 会从头开始。如果你用了同步，已发送的内容可以找回来：

- **只有 `events/` 是链接**：运行 `buddy sync restore`，和日志丢失时一样，见下文。
- **整个数据目录是链接**：`device-id` 和 `sync.json` 也一起没了，所以 `buddy sync restore` 会说同步没有设置。用同一个仓库重新运行 [`buddy sync git URL`](sync.md#use-a-git-repository)。这台设备会算作一台新设备，它的旧日志会作为另一台设备的日志传回来，你的 Buddy 和会话都在其中。

Buddy 只有在遇到链接时才能看出这种情况。如果 `BUDDY_HOME` 直接指定了磁盘上的文件夹，或者链接指向的挂载点在磁盘断开后仍是一个空文件夹，那么缺少磁盘看起来就和全新开始一样。

**损坏的行**不再算作事件，比如文件被编辑过，或者磁盘出了故障。如果一行只是提前断掉，Buddy 不会报告：那是崩溃[打断了这一个事件的写入](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#interrupted-writes)，你什么都不用做。每一行都是独立的，所以其他行仍然有效。处理步骤是：先关闭智能体会话，再复制一份文件作备份，然后用不会改动其他行的文本编辑器删掉这一行。之后 Buddy 就不再提示了。如果这一行之前已经发送过，`buddy sync` 会发现它不见了，`buddy sync restore` 可以把它找回来，见下文。后者也会清掉损坏的行。

**如果整个文件都变成了别的内容**，就用备份替换它，或者把它移走。如果是另一台设备的日志，下次同步会把它取回来。如果是这台设备自己的日志（它的名字写在文件 `device-id` 里），请继续往下看。

**这台设备自己的日志丢失、被截断，或者来自旧备份**。如果你用了同步，仓库里仍有所有已发送的事件，Buddy 会拒绝用更少的内容覆盖它们：

```text
This device's log was not sent: the repository holds 2 events of this device that its log here lacks. Take them back with `buddy sync restore`.
```

```sh
buddy sync restore
```

这条命令会取回那些事件，并把此后记录的事件接在后面，所以两边都不会丢。原来的日志会保存为数据目录里的 `log-before-restore.jsonl`。然后它会进行同步。详见[怎样才算丢失](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-lost-something)。

如果差别不只是缺少事件，命令会显示差别，并[先问你](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#before-something-is-replaced)。

**如果整个数据目录来自较旧的备份**，提示会不一样：它说仓库里的副本 `is not the one that was sent from here last`（不是上次从这里发送的那份）。这没有错，因为这个目录不知道备份之后发送过什么。这时同样用 `buddy sync restore`，它会先问你。如果你没有用过备份，请先[查看可能的原因](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-copy-that-is-not-what-this-device-sent)。

**在此期间不要再孵化一只 Buddy**。如果你的 Buddy 在丢失的日志里，`buddy status` 会说明，`buddy hatch`、`buddy rename`、`buddy species` 和 `buddy evolve` 会拒绝执行：

```text
No Buddy here, but this device's log lacks events that the sync repository holds, and your Buddy may be among them. Take them back with `buddy sync restore`.
```

它们依据的是[上次同步的记录](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-lost-something)，不会去查询仓库。如果仓库里的副本不是这台设备发送的那份，它们会说 `the sync repository may hold your Buddy`（同步仓库里可能有你的 Buddy），并给出原因。如果它确实再也找不回来了，运行 `buddy sync off` 之后就可以重新孵化。

如果没有用同步，或者事件从未发送过，就只能靠你自己的备份。

### 这台设备的 ID 丢了

数据目录里的文件 `device-id` 不见了或已损坏。没有它，Buddy 就不知道哪份日志是自己的，本地和仓库里都一样。这时 `buddy sync restore` 和 `buddy sync keep` 什么都不会改，并会说明这一点。请在智能体记录任何内容之前，从下面两种办法里选一种，因为如果这个文件不见了，下一个事件就会生成新的 ID：

- **把 ID 写回去**。它就是这台设备的日志 `events/<ID>.jsonl` 的名字，也是仓库里它的分支 `device/<ID>` 的名字。如果有好几个，看日志各行里的设备名就知道是哪个。把 ID 写进 `device-id`，只写 ID，不加引号，然后运行 `buddy sync`。
- **或者作为新设备继续**。如果 `device-id` 已损坏，先删除它，然后运行 `buddy sync`。旧日志会算作另一台设备的日志，你的 Buddy 和等级都在其中。如果仓库里的副本比较旧，旧日志中从未发送过的内容就会丢失，所以优先用第一种办法。

### 保留这里的日志

如果你确实想要较短的那份日志，或者是你有意改动了它，又或者是别人改动了仓库里的副本：

```sh
buddy sync keep
```

它会显示两者的差别，并[先问你](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#before-something-is-replaced)，然后用这里的日志替换仓库里的副本。只存在于仓库里的内容会从仓库和你的其他设备上消失，不过那份副本会保存在这台设备上，文件名是 [`copy-before-keep-1.jsonl`](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#keep-the-log-of-this-device)。在你的其他设备上，[`buddy status` 会在 30 天内提示](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-was-rewritten)这份日志被重写过。

如果托管平台[拒绝推送](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#if-the-host-refuses-the-forced-push)，仓库里就什么都没有变。请允许对 `device/*` 强制推送。不允许的话，Buddy 根本无法同步。

## 同步失败

`buddy sync status` 会在最后几行给出原因，`buddy sync` 会立即重试。

| 提示 | 解决办法 |
| --- | --- |
| `Sync is not set up`（同步没有设置） | [`buddy sync setup`](sync.md#set-it-up-with-github)，或者用你自己的仓库运行 `buddy sync git <URL>` |
| `sync.json is damaged`（这个文件已损坏） | 再运行一次当初设置同步的命令。它会重新设置好一切，你的日志不受影响。 |
| `git was not found`（找不到 git） | 安装 git 2.31 或更高版本 |
| `git fetch failed` 或 `git push failed`（拉取或推送失败） | 在终端里试试 `git ls-remote <URL>`。Buddy 使用同样的凭据助手和 ssh 配置，但[不使用 `GH_TOKEN` 这类环境变量里的登录信息](sync.md#use-a-git-repository)。在后台运行时，没有办法向你询问密码。 |
| `its log here lacks`（这里的日志缺少事件） | [`buddy sync restore`](#a-log-cannot-be-read)，如果想保留这里的日志，就用 [`buddy sync keep`](#keep-the-log-as-it-is-here)。运行之前，先看看有没有别的设备提示[这份日志被重写过](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-was-rewritten)。 |
| `the log here may lack events`（这里的日志可能缺少事件） | `buddy sync`。它会[比较两者](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#between-two-syncs)，并告诉你属于哪种情况。 |
| `but some are not there equally often`（有些事件在两边出现的次数不同） | `buddy sync restore` 或 `buddy sync keep`。[什么都没有丢](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#lines-that-only-repeat-an-event)。 |
| `the ID of this device is gone`（这台设备的 ID 丢了） | [把它写回去](#the-id-of-this-device-is-gone) |
| `the log here was changed since this device sent it`（这里的日志在发送之后被改动过） | 如果想取回已发送的内容，用 `buddy sync restore`。否则用 [`buddy sync keep`](#keep-the-log-as-it-is-here)。 |
| `the repository's copy of this device's log` … `Possible causes`（仓库里这台设备的日志副本……可能的原因） | [先查明原因](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-copy-that-is-not-what-this-device-sent)。`buddy sync restore` 采用仓库里的版本，[`buddy sync keep`](#keep-the-log-as-it-is-here) 采用这里的版本。 |
| `git push failed` 之后出现 `(non-fast-forward)`、`protected branch` 或类似内容 | 托管平台[禁止强制推送](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#if-the-host-refuses-the-forced-push)到这个分支。请对 `device/*` 放行，因为每次同步都需要强制推送。 |
| `there is no terminal to ask in`（没有终端可以用来询问） | 在终端里运行这条命令，或者用 `--yes` [事先同意](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#before-something-is-replaced) |
| `changed after you were shown the difference`（显示差别之后又有变化） | 看看新的数字，再运行一次这条命令 |
| `The local repository seems damaged`（本地仓库似乎已损坏） | 用同一个地址运行 `buddy sync git <URL>`，就会重建它。你的日志不受影响。在那之前，提示中提到的那份日志不会传过来。如果那是这台设备自己的日志，就什么都不会发送。 |
| `the copy of this device's log cannot be read`（读不了这台设备的日志副本），但没有上一行那句提示 | 这台设备的分支 `device/<ID>` 上放着别的东西。到仓库里看看。[`buddy sync keep`](#keep-the-log-as-it-is-here) 会先问你，再用这里的日志替换它。如果不行，就[手动删除这个分支](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#if-the-branch-may-not-be-deleted)。 |
| `cannot read the event log`（读不了事件日志） | 如果是这台设备自己的日志，[恢复对文件的访问权限](#a-log-cannot-be-read)。如果是另一台设备的日志，说明它的位置被别的东西占了，比如一个文件夹。把那个东西移走，下次同步就会把日志取回来。 |
| `buddy sync` 显示 `skipped the log of …`，或状态里显示 `The log of … was skipped`（某台设备的日志被跳过） | 那台设备的日志没有被接收，提示里有原因。[其他日志都已同步](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-is-skipped)。 |

同步失败期间什么都不会丢。事件留在设备上，[下一次成功的同步](sync.md#syncing-by-itself)会发送它们。

**让一台设备停止同步**：在那台设备上运行 `buddy sync off`。已经收到的日志会留在那里，它自己的日志也会留在仓库和其他设备上。

**地址填成了别的仓库**，比如打错了字。按下面的顺序处理。先在每台用这个地址设置过的设备上运行 `buddy sync off`。然后在那个仓库里删除每台设备的分支 `device/<ID>`，命令是 `git push <URL> --delete device/<ID>`。如果那个仓库原本是空的，Buddy 还会在里面放一个 [`main`](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#the-default-branch)，所以你自己第一次推送 `main` 时会被拒绝。把它也删掉。如果托管平台不让你删，就在你的项目里用 `git push --force <URL> main` 替换它。如果仓库里没有别的东西，也可以把仓库删掉重建。最后用正确的地址设置同步。

**让其他设备忘掉某台设备**。没有命令可以做这件事。等那台设备停止同步之后，你可以用 `git push <URL> --delete device/<ID>` 删除它在仓库里的分支。如果仓库比较旧，可能要先[把另一个分支设为默认分支](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#if-the-branch-may-not-be-deleted)才能删。不过，已经有它日志的设备会继续保留这份日志，所以在那些设备上也要删除文件 `events/<ID>.jsonl`。它的 XP 会随之消失，如果 Buddy 是在那台设备上孵化的，Buddy 也会消失。

**两台设备用了相同的数据目录**，比如把它复制到了新电脑上，就会算作同一台设备。后同步的那台会收到提示，说[副本不是它发送的那份](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-copy-that-is-not-what-this-device-sent)。在那台上运行 `buddy sync restore` 之后，就轮到另一台收到这个提示。要把它们分开，在新设备上这样做：

1. 运行 `buddy sync restore` 并同意。它会发送那台设备上记录的内容，这些内容别处都没有。
2. [从头开始](#start-over)，再重新设置同步。此后它就是一台独立的设备。

旧设备还会再收到一次提示，说副本不是它发送的那份。在旧设备上也运行 `buddy sync restore`，它就有了两边的事件。

## 另一个命令正在运行

如果一个命令发现另一个命令正在工作，它会等一会儿，多数命令最多等五秒。之后它什么都不改，并给出下面的某条提示。稍等片刻再试。

| 提示 | 正在运行的是什么 |
| --- | --- |
| ``another `buddy hatch`, `buddy rename`, `buddy species` or `buddy evolve` is running`` | 其中一个命令，在另一个终端里 |
| ``another `buddy look` is running``、``another `buddy pet add` is running`` 或 ``another `buddy learn` or `buddy forget` is running`` | 对应的那个命令，在另一个终端里 |
| ``another `buddy tokens` is at work`` | 通常是另一个终端里的 `buddy tokens on`，它在等 ccusage。`buddy tokens off` 会为它等一分多钟，第二个 `buddy tokens on` 则完全不等。 |
| ``another `buddy sync` is running`` | 一次同步，可能是自动开始的 |
| ``events are being added to this device's log all the time`` | 智能体，它们写入得太频繁，`buddy sync restore` 一直轮不上 |
| `` `buddy sync restore` is replacing this device's log `` | 就是这条命令 |

钩子也可能说 `panes.lock is busy`（这个文件正被占用）。只有手动运行钩子时你才会看到它。[这个钩子所属的会话](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)会保留原来的窗格。

## 配方运行不了

`buddy run` 会在 stderr 上说明原因，[退出码](test-results.md#what-a-run-does)也能说明。

- **3，没有在这里学过**。在终端里进入这个仓库，运行 `buddy learn <name>`。换一个克隆、移动过仓库，或换一个 `BUDDY_HOME`，都需要各学一次。
- **3，`recipes.json` 已损坏或来自更高的版本**。如果这里运行的是较旧的 Buddy，就更新它。否则删除[数据目录](#see-what-buddy-knows)里的 `recipes.json`。这会忘掉这台设备上的所有配方，你需要重新学习。
- **4，定义不同**。有人改了文件，或者这个工作树里的定义不一样。`buddy learn <name>` 会显示新旧两份定义。
- **4，程序指向了另一个文件**。通常是因为那个程序更新了。`buddy learn <name>` 会显示它原来指向哪里、现在指向哪里。
- **5，`.git` 指向的仓库没有登记这个文件夹**。如果工作树是手动移动的，用 `git worktree repair` 修复。
- **6，程序不在原来的位置了**。`buddy learn <name>` 会重新查找它。
- **8，超过时间限制**。调大定义里的 `timeout_seconds`，之后要重新学习这份定义。或者直接运行那条命令，看看是什么卡住了。
- **2，没有可信的答案**。自己运行定义里的命令。[技能文档说明了它看不懂哪些内容](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#what-it-reads)。

如果 Buddy 被 SIGKILL 杀掉，它启动的程序会继续运行，直到自行结束。

## Claude Code 里的宠物只剩一行文字

| 显示的内容 | 含义 |
| --- | --- |
| `buddy not found, install it or set its path in /config`（找不到 buddy，请安装，或在 `/config` 里设置路径） | mod 在 `PATH` 和 `~/.cargo/bin/buddy` 都没有找到程序。安装它，或者在 `/config` 里设置完整路径。mod 至少每分钟重试一次。横条只在第一分钟显示这句话，之后就是空的，而 `/pet` 会一直显示。 |
| `` `buddy frames` stopped, trying again (is buddy up to date?) ``（这条命令停止了，正在重试，buddy 是最新版吗？） | 程序运行了，但和 mod 配合不上。把两者都[更新](#update)。要查看它的错误，在终端里运行 `buddy frames \| head -1`。 |
| `waking up`（正在醒来） | mod 正在等程序启动。只有窗格会显示这句话。如果超过十秒，就会换成本表中的另一行。 |
| `some logs unread`（部分日志未读取） | 有一部分事件日志[读不了](#a-log-cannot-be-read)。 |
| 有多少会话在等你或在工作 | 一切正常。只是空间太小，或者 `/pet-picture` 隐藏了图像。 |
| 什么都没有 | 可能是 `/pet-band` 隐藏了横条，再用一次这个命令。也可能是程序不见了，见第一行。 |

VS Code 和移动应用始终只显示一行文字。

下面这些内容会以弹出提示的形式显示几秒，或者作为 `/pet-open` 的回答出现：

| 显示的内容 | 含义 |
| --- | --- |
| `Claude Code refused these commands of Buddy: …`（Claude Code 拒绝了 Buddy 的这些命令） | Claude Code 自己有同名的命令。宠物和 Buddy 的其他命令都能用。 |
| `Went to a guessed pane, which can be the wrong one.`（跳到了猜测的窗格，可能不对），以及 `buddy watch` 中漂流瓶文字后面的 ` · guessed pane`（猜测的窗格） | 这是一个 Codex 或 Hermes 会话。对 Codex，Buddy 选的是[会话所在文件夹里唯一那个 Codex 进程的窗格](agents.md#the-pane-of-a-codex-session)；对 Hermes，选的是[按 Hermes 自己的记录正在显示该会话的终端的窗格](agents.md#the-pane-of-a-hermes-session)。 |
| `Rex did not bring its pane to the front. Is Remote Control on in its settings?`（Rex 没有把窗格带到最前面。它的设置里打开 Remote Control 了吗？） | 看看[每种终端需要什么](jump.md)。如果窗格是猜测的，这行会说 `the guessed pane`。 |
| `Its terminal did not bring the pane to the front.`（终端没有把窗格带到最前面） | 同上。Terminal 需要[一项 macOS 权限](jump.md#terminal-and-iterm2)。也可能是标签页已经关闭。 |

## 缺少新功能

你的 shell 或钩子启动的 `buddy`，可能不是你以为的那个。

1. `which -a buddy` 会列出 `PATH` 上的每一个，以第一个为准。`cargo install --list` 会告诉你 cargo 安装的那个来自哪里。
2. `buddy connect claude` 以及其他各智能体的同类命令，会显示钩子运行的是不是另一个路径上的程序，并询问是否要改过来。改完之后，Codex 会要求你重新信任它的钩子，Hermes 会就每个钩子重新询问你。
3. 已经在运行的程序仍是旧的。关闭 `buddy watch` 再重新打开，并重启装了 mod 的 Claude Code 会话。

## 更新

**程序**：当初怎么安装的，就怎么更新。`which buddy` 会告诉你它在哪里：

| 安装方式 | 通常的位置 | 更新 |
| --- | --- | --- |
| npx | `~/.local/bin/buddy` | `npx buddy-pet@latest` |
| Homebrew | `/opt/homebrew/bin/buddy`，Intel Mac 上是链接 `/usr/local/bin/buddy`，Linux 上是 `/home/linuxbrew/.linuxbrew/bin/buddy` | `brew upgrade buddy` |
| cargo | `~/.cargo/bin/buddy` | `cargo install buddy-cli`。如果当初用了 `--git` 或 `--path`，就再运行一次同样的命令。 |
| [手动](install.md#1-install-the-program) | `/usr/local/bin/buddy`，不是链接 | 再运行一次同样的命令，换成新版本 |

**Claude Code 里的 [mod](claude-code.md#update-the-mod)**：

```sh
claude plugin marketplace update buddy
claude plugin update buddy@buddy
```

然后重启打开的会话和 `buddy watch`。由 0.5.0 及更早版本打开的[窄条](https://github.com/JinyangWang27/buddy/blob/main/docs/agent-integration.md#the-strip)，会在它的会话结束后关闭，也可以按 `q` 关闭。你的数据不受影响。如果程序的路径变了，再运行一次 `buddy connect`。**在 Linux 上用 Homebrew 时，每次升级之后都要这样做**，因为钩子里写的是某个版本的文件夹。在你这样做之前，一旦 Homebrew 删除了旧版本，钩子就什么都不做。钩子改动之后，Codex 和 Hermes 会重新询问你。在 macOS 上，钩子里写的是 Homebrew 一直保留的链接。

**[桌面宠物](desktop.md#install)**：不管当初是怎么安装的，都用 `npx buddy-pet@latest` 更新。Homebrew 和 cargo 不会更新它。从 0.6.0 起，在 Mac 上点一下它菜单里的 [`Check for updates…`](desktop.md#updates)（检查更新）就能更新，`~/.local/bin` 里如果有 `buddy`，也会一起更新。在 Linux 和 Windows 上，这个菜单项会给出要运行的命令。没有 Node.js 的话，用[手动安装的命令](desktop.md#without-nodejs)，换成新版本。

## 装了两份

如果你既用 cargo 又用 Homebrew 安装了 Buddy，或者用了任意两种方式，两份都会留着，而一次更新只会更新其中一份。

- **在你的 shell 里**，运行的是 `PATH` 中排在最前面的那个。`which -a buddy` 会按这个顺序列出它们。npx 装的是 `~/.local/bin/buddy`，cargo 装的是 `~/.cargo/bin/buddy`，Homebrew 在 Apple 芯片的 Mac 上通常是 `/opt/homebrew/bin/buddy`，手动装的是 `/usr/local/bin/buddy`。
- **钩子**运行的是你当初用来执行 `buddy connect` 的那个，写的是完整路径，与 `PATH` 中谁在前面无关。对每个智能体，用另一个程序执行 `buddy connect`，它会显示改动并询问你。
- **mod** 使用 Claude Code 的 `PATH` 上的第一个，除非 `/config` 指定了别的。
- **你的 Buddy 是同一只**，因为它们都用同一个[数据目录](#see-what-buddy-knows)。

最好只留一份：按不想保留的那种安装方式[移除程序](#remove-everything)，只做那里的第 6 步，然后对每个智能体再运行一次 `buddy connect`。

## 更新后等级下降了

**什么都没有丢**。从[规则集 2](progression.md#rule-set-2) 起，有些内容不再获得 XP：不到 5 秒的轮次，日志里没有开头的轮次，超出单日上限的部分，所代表的轮次或回应没有计入的漂流瓶，以及同一轮次或回应已有另一个计入的漂流瓶。这些规则对旧事件同样有效，所以等级可能会随这次更新下降一次。所有事件都还在日志里。`buddy level` 会说明哪些没有计入，以及原因。

在你的所有设备都更新到同一版本之前，它们显示的等级可能不同。如果 `buddy level` 解释不了，就看看是不是[有日志读不了](#a-log-cannot-be-read)。

## 更新后宠物变小了

**什么都没有丢**。在 0.6.0 之后的版本里，不管等级多高，在你让 Buddy 进化之前，它的物种都画成幼年外观。从 10 级起，`buddy level` 会说明哪些进化已就绪。`buddy evolve` 每次进化一步，第一步就会恢复 0.6.0 的外观。不到 10 级时，它会一直是幼年外观，直到可以进化。你自制的宠物外观不变。详见[进化](evolution.md#ready-and-evolved)。

## 从头开始

Buddy 只孵化一次。从 10 级起，它可以[变成另一个物种](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#another-species)，只有一次机会。[`buddy look`](claude-code.md#one-look-for-every-view) 则随时可以让这台设备显示另一种外观。没有命令可以撤销物种的改变、放走 Buddy 或重置等级。唯一的办法是删除数据目录，而这会删除这台设备上的一切：历史、等级、Buddy、设备的名字和同步设置、你放进 `pets/` 的宠物、它学过的配方，以及 `notes/` 里的[笔记](notes.md#the-file)。如果你从未另选过笔记文件夹，这就是全部笔记，否则只是另选之前的那些。

**删除任何东西之前**，先把文件夹 `events/`、`pets/` 和 `notes/` 复制到数据目录以外的地方，除非你确定不要它们了。

**会自动回来的**，只有同步仓库里还有的内容。`buddy sync git <URL>` 会取回每台在仓库里有分支 `device/<ID>` 的设备的日志，也包括这台设备以前的日志。历史、等级和 Buddy 会随之回来。这台设备此后算作一台新设备。`pets/`、`notes/` 和设备的设置从来不在仓库里。

**不会回来的**，是分支已经不在的日志。如果仓库丢了，就是所有日志。每台设备只发送自己的日志，从不发送收到的日志。所以，别的设备上的副本不会通过同步传给你，换一个新仓库也不行。

**手动操作**时，这样的副本仍然有用。从你的备份或另一台设备的 `events/` 里，把缺少的 `<ID>.jsonl` 文件复制到新数据目录的 `events/` 里。不要复制文件 `device-id`，也绝不要覆盖已有的文件。Buddy 会立即读取它们，但不会发送它们，所以每台缺少这些文件的设备都要这样做一遍。

**要在所有地方彻底清除**，先在每台设备上运行 `buddy sync off`，再删除仓库，最后在每台设备上删除数据目录。

动手之前，先关闭 `buddy watch` 和智能体会话，因为每个事件都会重新创建这个目录。

## 全部移除

1. 移除钩子条目，你接入过的每个配置目录都要做：

   ```sh
   buddy disconnect claude
   buddy disconnect codex
   buddy disconnect copilot
   buddy disconnect qwen
   buddy disconnect codebuddy
   buddy disconnect workbuddy
   buddy disconnect qwenwork
   buddy disconnect hermes
   ```

   如果你把 `buddy line` 或 `buddy usage` 放进了 Claude Code 的状态栏，请自己从它的 `settings.json` 的 `statusLine` 里去掉。程序没了以后，`buddy usage --tee | ` 会让后面的命令得不到输入。

2. 停止同步：

   ```sh
   buddy sync off
   ```

3. 移除 mod：

   ```sh
   claude plugin marketplace remove buddy
   ```

4. 关闭 `buddy watch`，如果装了桌面宠物就[移除它](desktop.md#remove-it)，然后重启智能体会话。还开着的会话可能仍在用旧的钩子。
5. 删除[数据目录](#see-what-buddy-knows)。这会删除这台设备上的历史、等级和 Buddy，以及目录里你自己的宠物和[笔记](notes.md#the-file)。所以，想保留笔记就先复制 `notes/`。同步仓库和其他设备上的副本还在，但[只有仓库里的会自动回来](#start-over)。如果不需要仓库了，请自己删除它。
6. 移除程序：

   ```sh
   cargo uninstall buddy-cli
   ```

   用 npx 安装的，运行 `npx buddy-pet@latest remove`，它也会完成第 1 步。用 Homebrew 安装的，先运行 `brew uninstall buddy`，再运行 `brew untap JinyangWang27/buddy`。手动安装的，运行 `sudo rm /usr/local/bin/buddy`。

第 1 步要在最后一步之前做。如果程序已经没了，就手动删除这些条目：命令里运行的程序叫 `buddy`，后面跟着 `hook` 和智能体的名字，比如 `hook claude`，末尾可能有 `2>/dev/null || true`，也可能没有。如果路径里有空格或其他特殊字符，路径会加引号，比如 `'/My Tools/buddy' hook claude 2>/dev/null || true`。由 `buddy connect` 写入的条目留着也没有害处，因为程序不存在时它们会直接忽略。Hermes 只会往它的日志里写一行。

会留下的有：设置文件旁边的备份 `settings.json.buddy-backup`、`hooks.json.buddy-backup`、`buddy.json.buddy-backup` 和 `config.yaml.buddy-backup`，Copilot 的 `hooks/buddy.json`（里面已没有任何钩子），Codex 的 `config.toml` 里你信任过这些条目的记录，以及 Hermes 的 `shell-hooks-allowlist.json` 里你允许过这些条目的记录。

## 0.1.0 之前的安装

这一节只针对在 Buddy 首个发行版之前就安装了它的人。

**cargo 因为 `buddy` 已存在而拒绝安装**。这个包在改名为 `buddy-cli` 之前叫 `buddy`。先移除旧的，再重新[安装](install.md)。你的数据不受影响。

```sh
cargo uninstall buddy
```

**mod 或检出的仓库无法更新**。仓库在 2026-12-25 [转换过](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/013-sha-1-objects.md)，在那之前的副本属于旧仓库。检出的仓库需要重新克隆。mod 则需要移除插件市场再重新添加，只需做一次：

```sh
claude plugin marketplace remove buddy
claude plugin marketplace add JinyangWang27/buddy
claude plugin install buddy@buddy
```

这会重置 mod 保存的内容，比如它的选项，以及横条或其中的图像是否隐藏。Buddy 自己的数据不受影响。
