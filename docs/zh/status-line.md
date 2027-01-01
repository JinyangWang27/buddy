# 状态栏里的一行

`buddy line` 会显示有多少会话在等你、已完成和在工作，用在画不了宠物的地方：

```text
2 waiting · 1 finished · 3 working
```

- 数量为零的项会省略。如果全是零，就显示 `nothing waiting`（没有会话在等你）。
- 计数规则和各个视图一样。在等你的会话会一直计入，直到它继续工作，漂流瓶打开过也一样。已完成的会话则计入到它的漂流瓶被打开为止。这两种状态 12 小时后[过期](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#state)，工作状态则在 10 分钟没有事件后过期。
- **它统计所有会话**，包括所有参与同步的设备。它不知道自己显示在哪个会话里。所以在 Claude Code 里，它也会算上当前会话已完成的漂流瓶，而 [mod](claude-code.md#open-a-bottle) 不算。另外，mod 最多拿到 200 个漂流瓶，超过这个数时，`buddy line` 统计的已完成会话可能更多。
- **如果有一部分日志读不了**，这一行会以 `some logs unread`（部分日志未读取）结尾，例如 `nothing waiting · some logs unread`。stderr 上不会有任何输出，否则 shell 提示符每次都会显示它。`buddy status` 会[给出更多信息](recovery.md#a-log-cannot-be-read)。
- **什么都没显示，就一定是出了故障**。如果数据目录无法确定或无法读取，包括它是[指向未连接磁盘的链接](recovery.md#a-log-cannot-be-read)的情况，stderr 上会有错误，不输出这一行，退出码为 1。数据目录还不存在不算故障。
- 它不输出日志里的名称，不带颜色，也没有 JSON。程序可以用 [`buddy frames`](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#the-stream) 和 [`buddy status --json`](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#the-buddy)。
- 它不写文件，也不启动同步。只有别的东西在[同步](sync.md#syncing-by-itself)时，例如有打开的视图，其他设备的事件才会到达。
- 它每次都读取全部日志。在一台 Mac mini 上，只有几个事件时用了 2 毫秒，有 100,000 个事件时用了 88 毫秒。

## 在 shell 提示符里

在 macOS 上用 zsh 5.9 和 bash 3.2 试过，是在没有任何其他设置的 shell 里键入的。zsh 写在 `~/.zshrc` 里：

```sh
setopt prompt_subst
PROMPT='$(buddy line) %# '
```

bash 写在 `~/.bashrc` 里：

```sh
PS1='$(buddy line) \$ '
```

单引号很重要。用双引号的话，这一行只计算一次，之后不再变化。每次显示提示符都要等这个命令运行完，已经显示出来的提示符不会再变。

## 在 Claude Code 的状态栏里

在 macOS 上的 Claude Code 2.1.358 里[试过](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#one-line)。写在 Claude Code 的 `settings.json` 里：

```json
{
  "statusLine": {
    "type": "command",
    "command": "buddy line",
    "refreshInterval": 5
  }
}
```

根据[它的文档](https://code.claude.com/docs/en/statusline)，Claude Code 在自己会话的事件发生时运行这个命令。会话空闲时可能没有事件，而这恰恰是其他会话可能在等你的时候。所以这个条目需要 `refreshInterval`，单位是秒，最小为 1。在不受信任的文件夹里、退出码不是 0 时，或者没有输出时，状态栏是空白的。如果你已经有状态栏，这个条目会取代它。

## Claude Code 的限额

Claude Code 会告诉状态栏命令，5 小时限额和每周限额各用掉了多少。把 `buddy usage --tee` 放在那个命令前面，它就会记下来，并显示在[桌面宠物](desktop.md)的菜单里。设计思路见[决策 024](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/024-the-limits-of-claude-code.md)。**你的状态栏保持原样**，因为所有内容都会原样传下去，前提是 Claude Code 找得到带有 `buddy usage` 的 `buddy`。找不到的话，后面的命令就收不到输入。所以移除 Buddy 之前，请先把 `buddy usage --tee | ` 去掉。和 `buddy line` 一起用时是这样：

```json
{
  "statusLine": {
    "type": "command",
    "command": "buddy usage --tee | buddy line",
    "refreshInterval": 5
  }
}
```

如果你用的是别的命令，就在它前面加上 `buddy usage --tee | `，例如 `buddy usage --tee | ~/.claude/statusline.sh`。如果由多个命令组成，要放进圆括号里。

`buddy usage` 显示目前已知的用量：

```text
Claude usage: 5 hours 24% · week 41% · 3m ago
```

- **末尾表示这些数字是多久以前的**。Claude Code 在本设备上每收到一次回答，数字就随之更新。这期间你在别处的用量，不管是在另一台设备上还是在 Claude 应用里，要等这里的下一次回答才会显示。
- 如果某个限额在那之后已经重置，它会被省略，直到下一次回答。如果什么都不知道，`buddy usage` 会直接说明，菜单里也没有这一行。
- 根据[它的文档](https://code.claude.com/docs/en/statusline)，只有订阅了 Claude，Claude Code 才会提供限额，而且要等会话的第一次回答之后。
- 不会通过网络查询，也不会读取 Claude Code 的令牌或文件。数字存在[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)的 `usage.json` 里，它不参与同步。
- 如果记录失败，例如数据目录无法写入，状态栏仍然能收到全部内容，原因会写到 stderr。状态栏会等记录完成，这需要几毫秒；如果数据目录在慢速磁盘上，会更久。
- 同时使用两个账号时，显示的是最近收到回答的那一个。
- 在 Windows 上，这个命令是为 Git Bash 写的。装了 Git Bash，Claude Code 就会用它；没装就用 PowerShell，而 PowerShell 的管道可能会改变 ASCII 以外的字符。这一点没有试过。

还没有在真实的 Claude Code 里试过。

## 在 tmux 里

还没有试过。写在 `~/.tmux.conf` 里：

```text
set -g status-right-length 80
set -g status-right '#(/full/path/to/buddy line)'
```

根据[它的手册](https://man.openbsd.org/tmux.1)，tmux 在这个位置默认只显示 40 列，而最长的一行放不下。它每 15 秒重绘一次。命令用 `/bin/sh` 和 tmux 的全局环境运行，所以如果 `buddy` 不在那个 `PATH` 里，请写完整路径。这会取代 `status-right` 现在显示的内容。
