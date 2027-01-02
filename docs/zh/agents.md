# 把 Buddy 接入编程智能体

本页介绍怎么接入 Claude Code、Codex、GitHub Copilot CLI、Qwen Code、CodeBuddy Code、WorkBuddy、QwenWork 和 Hermes Agent，怎么跳转到会话，以及 Claude Code 里的宠物能做什么。[README](install.md) 按顺序讲完整的安装步骤，出了问题看[故障恢复](recovery.md)。

格式、命令和具体规则见[集成参考](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md)。哪些在真实程序里验证过、哪些没有，见[实测记录](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md)。

## 接入 Claude Code

### 设置

先[安装程序](install.md)，然后运行：

```sh
buddy connect claude
```

它会列出要改的文件，以及要添加或修改的每个条目，写入之前先问你，默认回答是“否”。重复运行是安全的：没有要改的，它会直接说明，不再询问。`buddy disconnect claude` 用同样的方式移除这些条目。

| 选项 | 作用 |
| --- | --- |
| `--yes` | 预先同意，供脚本使用。如果没有这个选项，又不在终端里，两个命令都只显示改动，什么也不写，并以失败退出。 |
| `--file PATH` | 改写这个文件，例如某个项目的 `.claude/settings.json`。 |

不带 `--file` 时，改的是 `CLAUDE_CONFIG_DIR` 里的 `settings.json`；没有设置这个变量，就是 `~/.claude` 里的。每个 Claude Code 配置目录都需要自己的条目，除非它们通过链接共用同一个文件。

这些条目用完整路径运行 Buddy，绝不会干扰会话，即使 Buddy 已经不在了也一样。其他设置和钩子（hook）保持不变，原来的文件备份在旁边，名为 `settings.json.buddy-backup`。如果更新后程序换了位置，请重新运行 `buddy connect claude`。参考文档里有[关于这个文件的全部规则](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#what-connect-changes)，以及[可以手动粘贴的条目](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#by-hand)。

已经打开的会话可能要重启，或者打开一次 `/hooks`，改动才会生效。

### Claude Code 的已知限制

- 在终端会话里，`permission_prompt` 和各种 elicitation 类型要等大约六秒没有键入，才会送达。
- `idle_prompt` 会被忽略。Claude 完成后，如果大约 60 秒没有人在那个会话里键入，它就会送达。要是处理它，每个已完成的漂流瓶都会变成需要你的漂流瓶。Buddy 招手，表示会话在工作中途被卡住了。
- 中断一轮时，既不触发 `Stop`，也不触发工具事件。于是“需要你”的状态会一直保留，直到下一条提示词、会话结束或状态过期。
- 一轮因 API 错误而结束时，触发的是 `StopFailure`，Buddy 没有处理它。会话会一直显示为忙碌，直到状态失效。
- `cwd` 跟随会话变化。Claude 切换目录后，项目标签也会跟着变。
- 子智能体做的事算作父会话的工作，这有[一些副作用](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#subagents)。

### Claude 桌面应用里的聊天和 Cowork 任务

就目前试过的情况，**Buddy 看不到它们**。这里说的不是同一个应用里的 Claude Code，在那里 mod 会[显示宠物](claude-code.md#the-desktop-app)。

- **聊天**会忽略插件的钩子，依据是 [Anthropic 的说明页面](https://claude.com/docs/plugins/platform-support)。
- **Cowork 任务**可以在 Anthropic 的云端运行，应用里一个普通的新对话也可能是这种任务。[试过的那一个](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)就是。插件的钩子也在云端运行，没有一个在 Buddy 所在的电脑上运行。在电脑本机运行的任务还没有试过。

调用 MCP 工具的钩子同样到不了电脑。根据[一份提交给 Anthropic 的报告](https://github.com/anthropics/claude-code/issues/111902)，这类钩子在这些任务里从不运行。只有 Claude 自己发起的工具调用能通过。Buddy 不走这条路：每一轮都要多花一步，而且 Claude 可能会忘记。

## 接入 Codex

### 添加 Codex 钩子

```sh
buddy connect codex
```

它和 [`buddy connect claude`](#set-it-up) 一样：选项相同，也会先问你，对文件同样小心。`buddy disconnect codex` 移除这些条目。不同之处：

- 文件是 `CODEX_HOME` 里的 `hooks.json`；没有设置这个变量，就是 `~/.codex` 里的。备份是 `hooks.json.buddy-backup`。
- Buddy 自己的条目带有参数 `hook codex`。
- 你必须在 Codex 里信任这些条目，见下文。

**信任**。Codex 只运行你审查并信任过的钩子。下次启动时，Codex 会显示“Hooks need review”（钩子需要审查）。选“Review hooks”（审查钩子）可以先看内容；选“Trust all and continue”（全部信任并继续），也会一并信任别人新加的钩子。选“Continue without trusting”（不信任并继续），它们就不会运行。你也可以随时打开 `/hooks`。**Buddy 不能替你做这一步，也绝不会写入信任记录**。Codex 把信任记录放在 `config.toml` 里，Buddy 从不打开这个文件，所以看不到你有没有信任这些条目。因此即使条目都已经在了，`connect` 也会提醒你去看 `/hooks`。

如果某个改动会让 Buddy 的条目或别人的钩子失去信任，`buddy connect codex` 会在询问之前说明。参考文档解释了 [Codex 怎么记录信任](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#trust-in-codex)，也有[可以手动粘贴的条目](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#codex-hooks-by-hand)。

**Buddy 不检查的地方**。Codex 还会从 `config.toml` 的 `[hooks]`、受信任的项目、插件和系统读取钩子。它的[钩子页面](https://learn.chatgpt.com/docs/hooks)把 `hooks.json` 列在第一位。如果你自己把 Buddy 的条目写进了 `config.toml`，接入之前请先从那里删掉，否则每个事件都会运行两次钩子。Codex 两个文件都会加载，如果两边都有钩子，启动时会警告。如果 `hooks.json` 的顶层有 `hooks` 和 `description` 以外的键，Codex 会忽略整个文件。Buddy 不检查这一点。

从源码看，Codex 用你的 `$SHELL` 运行钩子。命令的结尾要求 shell 能理解 `2>/dev/null || true`，`sh`、`bash` 和 `zsh` 都可以。用其他 shell 的话，请手动添加条目。

已经打开的会话可能还在用旧钩子，请重启它们。

### Codex 会话的窗格

要[跳转](jump.md)到会话，Buddy 必须知道它在哪个窗格。默认情况下，交互式 Codex 会话共用一个后台服务器，而这个服务器分不清会话在哪个窗格里。**所以 Buddy 会在会话的文件夹里找唯一的那个 Codex 进程，取它的窗格**，并标记为推断得来。你会遇到这些情况：

- **同一个文件夹里有两个会话时，两个都得不到窗格**，从下一个事件开始就是这样。已经有窗格的会话，会保留到它自己的下一个事件。
- 用 `codex -C DIR` 启动，或者会话中途换了文件夹时，进程仍留在启动时的文件夹里。这样就找不到窗格，或者找到的是另一个独自在那个文件夹里运行的会话的窗格。
- 会话没有终端（例如来自 ChatGPT 桌面应用），而同一个文件夹里恰好有另一个 Codex 在终端里运行时，**窗格是错的**。会话还在工作、终端却已经关掉时，也是如此。
- 如果每个会话都用 `codex --no-daemon`，就不需要任何猜测。

文件夹里一个进程都没有、有好几个，或者有任何疑问时，都不会记录窗格，打开漂流瓶只显示文字。参考文档说明了 [Buddy 怎么查找](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#how-the-pane-of-a-codex-session-is-found)。

### Codex 的已知限制

- `PermissionRequest` 在 Codex 决定由谁审查请求之前就触发。使用自动审查时，或者在会自行拒绝请求的 `codex exec` 里，其实没有问任何人，Buddy 也会招手。下一次工具调用或这一轮结束会清除它。事件数据区分不了这些情况。
- 你批准后，Buddy 会一直招手，直到工具运行完。你拒绝后，它会招手到下一次工具调用或这一轮结束。
- MCP 服务器的提问（elicitation）不触发任何钩子。
- 因错误而结束的一轮不触发 `Stop`，所以会话会一直显示为忙碌，直到状态失效。
- 别人的 `Stop` 钩子可以让 Codex 继续工作。这时已完成的漂流瓶会出现得过早，到下一次工具调用时消失。
- 子智能体的工具调用和权限请求带的是父会话的 ID，算作父会话自己的，[后果和 Claude Code 里一样](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#subagents)。
- 在共用的服务器里，会话空闲且没有人打开它，大约 60 秒后才触发 `SessionEnd`。所以 `/quit` 之后约一分钟，会话才显示为已结束；如果当时还有一轮在运行，就会更晚。
- 从源码看，恢复的会话保留原来的 ID。分叉出来的会话有新 ID，是另一个会话。
- ChatGPT 桌面应用会审查并运行同样的钩子，所以它的 Codex 任务也会出现：[有一个任务完成后送来了漂流瓶](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)。这些任务没有窗格，或者[窗格是错的](#the-pane-of-a-codex-session)。

## 接入 Copilot CLI

```sh
buddy connect copilot
```

这个命令用于 [GitHub Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli)，也就是终端里的 `copilot` 程序，应该也适用于 [VS Code 里的 Copilot 和 GitHub Copilot 应用](#copilot-in-vs-code)。它和 [`buddy connect claude`](#set-it-up) 一样：选项相同，也会先问你，对文件同样小心。`buddy disconnect copilot` 移除这些条目。不同之处：

- 文件是 `COPILOT_HOME` 里的 `hooks/buddy.json`；没有设置这个变量，就是 `~/.copilot` 里的。这是 Buddy 自己的文件，里面没有你的内容。
- Copilot 直接运行这些钩子，不会要求你信任它们。
- 在 Windows 上，`buddy connect` 会拒绝接入，并[说明原因](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows)。

请重启已经打开的会话。参考文档里有[每个事件的含义](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#copilot-cli-hook)和[可以手动粘贴的条目](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#copilot-hooks-by-hand)。

### VS Code 里的 Copilot

根据 [Microsoft 关于钩子的页面](https://code.visualstudio.com/docs/agent-customization/hooks)，VS Code、GitHub Copilot 应用和 Copilot CLI 以同样的方式运行 Copilot 及其钩子。所以在 macOS 和 Linux 上，`buddy connect copilot` 应该能覆盖这三者，不用再做别的设置。Copilot 已经按编辑器运行它的方式，在没有终端的情况下[试过](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)，包括一次批准，但没有试过提问或计划。VS Code 和 GitHub Copilot 应用还没有人试过。

- 在 VS Code 里，会话目标请选 Copilot。旧的 Local 可能也会运行同样的条目，但它没有表示请求的事件，所以 Buddy 不会招手。Microsoft 会在 2027 年 2 月移除它。这一项没有人试过。
- 你交给云端的会话不会运行你电脑上的钩子。
- 在 Mac 上，点击[桌面宠物](desktop.md)应该会[把编辑器或应用带到最前面](jump.md#other-terminals-on-a-mac)。会话要你自己找。

### Copilot CLI 的已知限制

- **如果你拒绝请求或中断一轮**，这一轮会直接结束，不通知钩子。Buddy 会一直招手，直到你的下一条提示词或会话结束。
- **同时有多个请求时，Buddy 会过早停止招手**：第一个工具调用一结束它就停了，哪怕屏幕上还有别的请求在等你。Copilot 会并行运行工具调用，所以普通的一轮里也可能发生。如果有计划在等你，Buddy 会一直招手到你做出决定；但如果之后还有批准请求没处理，它就不再招手了。如果后台有两个子智能体，其中一个在等你，会话甚至可能显示为已完成。
- 在 autopilot 模式下，每一步都算单独的一轮。
- 因模型错误而结束的一轮不触发 `Stop`，所以会话会一直显示为忙碌，直到状态失效。
- 你批准后，Buddy 会一直招手，直到工具运行完。如果提出请求的子智能体是由另一个子智能体启动的，它会招手到两者中有一个继续工作为止。
- 子智能体的工具调用算作所属会话的工作。如果一轮结束后还有子智能体在后台工作，已完成的漂流瓶会消失，等它做完再回来。

## 接入 Qwen Code

```sh
buddy connect qwen
```

这个命令用于 [Qwen Code](https://github.com/QwenLM/qwen-code)，也就是终端里的 `qwen` 程序，也用于 Qwen Code Desktop。桌面应用的窗口背后运行的是同一个程序，用的也是同一个设置文件，所以一个命令就能接入两者。它和 [`buddy connect claude`](#set-it-up) 一样：选项相同，也会先问你，对文件同样小心。`buddy disconnect qwen` 移除这些条目。不同之处：

- 文件是 `QWEN_HOME` 里的 `settings.json`；没有设置这个变量，就是 `~/.qwen` 里的。从 Dock 或菜单打开的应用看不到 shell 配置文件里的 `QWEN_HOME`。如果你设置了它，请再用 `buddy connect qwen --file ~/.qwen/settings.json` 接入桌面应用。Qwen Code 还能从 `.env` 文件读取这个变量，Buddy 不读那个文件。
- Qwen Code 直接运行这个文件里的钩子，不会要求你信任它们。项目里的钩子则会先问你，用 `--file` 可以把条目写到项目里。
- 在 Windows 上，`buddy connect` 会拒绝接入，并[说明原因](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows)。
- 试过的版本是 0.34.0。根据 Qwen Code 关于钩子的页面，旧版本会把五秒的超时当成毫秒，可能会中止钩子，所以请先更新。

请重启已经打开的会话，桌面应用要退出后重新打开。在 Mac 上，如果会话在桌面应用里，点击[桌面宠物](desktop.md)应该会[把应用带到最前面](jump.md#other-terminals-on-a-mac)，会话要你自己找。参考文档里有[每个事件的含义](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#qwen-code-hook)和[可以手动粘贴的条目](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#qwen-hooks-by-hand)。[实测记录](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)说明了哪些已经验证过。

### Qwen Code 的已知限制

- **如果你拒绝请求或中断一轮**，这一轮结束时不触发 `Stop`。Buddy 会一直招手，直到你的下一条提示词或会话结束。
- 一轮因 API 错误而结束时，触发的是 `StopFailure`，Buddy 没有处理它。会话会一直显示为忙碌，直到状态失效。
- 你批准后，Buddy 会一直招手，直到工具运行完。
- **在桌面应用里关闭会话时，不会有任何通知**，不管是你关的，还是你离开几分钟后应用自己关的。如果它当时在等你，Buddy 会一直招手到状态[过期](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#state)，你退出应用后也一样。只有退出时还打开着的会话，才会随应用一起结束。
- 在终端里，你用 `/resume` 离开的会话也不会结束，`qwen -p` 的会话同样不会。
- 子智能体做的事算作所属会话的工作，[后果和 Claude Code 里一样](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#subagents)。
- 如果设置里有 `"disableAllHooks": true`，或者你在 `/hooks` 里关掉了 Buddy 的钩子，就什么也收不到，而 `buddy connect qwen` 看不出来。

## 接入 CodeBuddy Code 和 WorkBuddy

```sh
buddy connect codebuddy
buddy connect workbuddy
```

[CodeBuddy Code](https://www.workbuddy.ai/docs/cli/hooks) 是腾讯的终端程序 `codebuddy`，WorkBuddy 是它的桌面应用。两者各有自己的文件夹，所以要分别运行各自的命令。两个命令都和 [`buddy connect claude`](#set-it-up) 一样：选项相同，也会先问你，对文件同样小心。`buddy disconnect` 加上同样的名称，就会移除条目。不同之处：

- **还没有人试过把 WorkBuddy 和 Buddy 一起用**，`buddy connect workbuddy` 在询问之前也会说明。CodeBuddy Code [试过了](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)，也按应用运行它的方式，在没有终端的情况下试过。说 WorkBuddy 会运行下述文件夹里的钩子，依据是[一位用户的文章](https://cloud.tencent.com/developer/article/2713175)和程序本身，程序里写着那个文件夹的名称。请[告诉我们结果如何](https://github.com/JinyangWang27/buddy/issues)，如果 WorkBuddy 在等你而 Buddy 没有招手，也请告诉我们。
- 文件是 `CODEBUDDY_CONFIG_DIR` 里的 `settings.json`；没有设置这个变量，就是 `~/.codebuddy` 里的。WorkBuddy 用的是 `WORKBUDDY_CONFIG_DIR` 或 `~/.workbuddy` 里的同名文件。
- CodeBuddy Code 直接运行这个文件里的钩子，不会要求你信任它们。它只会问一次你是否信任某个文件夹。
- 在 Windows 上，`buddy connect` 会拒绝接入这两者，并[说明原因](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows)。

请重启已经打开的 CodeBuddy Code 会话。WorkBuddy 要退出后重新打开，只关窗口不够。在 Mac 上，点击[桌面宠物](desktop.md)应该会[把 WorkBuddy 带到最前面](jump.md#other-terminals-on-a-mac)，会话要你自己找。参考文档里有[每个事件的含义](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#codebuddy-code-and-workbuddy-hook)和[可以手动粘贴的条目](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#codebuddy-hooks-by-hand)。

### CodeBuddy Code 和 WorkBuddy 的已知限制

- **如果你在终端里拒绝请求**，这一轮结束时不触发 `Stop`。Buddy 会一直招手，直到你的下一条提示词或会话结束。如果你在它工作时中断一轮，钩子会收到通知，也不会留下漂流瓶。
- 因模型错误而结束的一轮算作已完成。
- 你批准后，Buddy 会一直招手，直到工具运行完。
- 有些会话结束时从不通知：`codebuddy -p` 的会话、你用 `/resume` 离开的会话，可能还有 WorkBuddy 的会话。如果其中一个当时在等你，Buddy 会一直招手到状态[过期](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#state)。
- **WorkBuddy 向你提问时，可能不通知任何钩子**。不打开应用、单独试它内部的程序时，就是这样。批准请求则有通知。
- 如果你用 `--file` 把 CodeBuddy Code 的 Buddy 条目写进了项目设置，WorkBuddy 也会在那里读到它们，它的会话就会出现两次。
- 在 `auto` 模式下，即使没有问任何人，Buddy 也可能为 WorkBuddy 招手。
- 子智能体做的事算作所属会话的工作，[后果和 Claude Code 里一样](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#subagents)。

## 接入 QwenWork

```sh
buddy connect qwenwork
```

QwenWork 是阿里云的桌面办公应用。它不是 [Qwen Code](#connect-qwen-code)，有自己的一套钩子。这个命令和 [`buddy connect claude`](#set-it-up) 一样：选项相同，也会先问你，对文件同样小心。`buddy disconnect qwenwork` 移除这些条目。不同之处：

- **还没有人试过**，`buddy connect qwenwork` 在询问之前也会说明。条目依据的是[厂商关于钩子的页面](https://www.alibabacloud.com/help/en/qwenwork/hooks)在 2026 年 12 月的内容。请[告诉我们结果如何](https://github.com/JinyangWang27/buddy/issues)。
- 文件是 `~/.qwenwork/settings.json`，这是国际版的位置。
- **中国版可能用不了**。它[把技能放在 `~/.qwenworkcn`](https://help.aliyun.com/zh/qwenwork/skills)，而且没有页面说明它到底会不会读取你的钩子。如果你用的是中国版，可以试试 `buddy connect qwenwork --file ~/.qwenworkcn/settings.json`，要撤销就用 `buddy disconnect` 加上同样的 `--file`。
- 在 Windows 上，`buddy connect` 会拒绝接入，并[说明原因](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows)。
- 企业还可以[在 QwenWork 的管理后台设置钩子](https://help.aliyun.com/zh/qwenwork/hooks)。那些钩子和 Buddy 无关。

请退出 QwenWork 再重新打开，因为它只在启动时读取钩子。在 Mac 上，点击[桌面宠物](desktop.md)应该会[把它带到最前面](jump.md#other-terminals-on-a-mac)。参考文档里有[每个事件的含义](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#qwenwork-hook)和[可以手动粘贴的条目](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#qwenwork-hooks-by-hand)。

### QwenWork 的已知限制

- 它的页面没有说清楚：提问、拒绝或中断一轮时会不会通知，关闭任务或退出应用时会话算不算结束。如果不会，遇到提问时 Buddy 就不招手。原来在等你的会话会让它一直招手，直到你的下一条提示词或状态[过期](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#state)；原来在工作的会话会一直显示为忙碌，直到状态失效。
- 你批准后，Buddy 会一直招手，直到工具运行完。
- 子智能体做的事算作所属会话的工作，[后果和 Claude Code 里一样](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#subagents)。

## 接入 Hermes Agent

```sh
buddy connect hermes
```

[Hermes Agent](https://hermesagent.com/docs/user-guide/features/hooks) 是 Nous Research 的开源智能体，有终端版，也有桌面应用。这个命令和 [`buddy connect claude`](#set-it-up) 一样：选项相同，也会先问你，备份方式也相同。`buddy disconnect hermes` 移除这些条目。不同之处：

- 文件是 `HERMES_HOME` 里的 `config.yaml`；没有设置这个变量，就是 `~/.hermes` 里的。你的所有设置都在这个文件里，所以 Buddy 只替换其中 `hooks` 的那些行，其他每一行连同注释都保持原样。`hooks` 内部的注释会丢失，预览里会说明。无法这样改动的文件，Buddy [会拒绝处理](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#a-settings-file-in-yaml)。
- **你必须在 Hermes 里允许这些条目**。在终端里启动 `hermes`，它会就七个条目各问一次“Allow this hook to run?”（允许运行这个钩子吗？）。请回答 `y`。**Buddy 不能替你做这一步，也绝不会写入你的回答**。`hermes hooks list` 会显示哪些已经允许。
- 桌面应用和聊天应用没有可以询问你的终端。你还没有允许的条目，它们会直接跳过，不给任何提示。所以请先在终端里启动 `hermes`，再退出桌面应用并重新打开。
- Hermes 的每个 profile（配置档案）都有自己的文件夹。接入时请用 `--file` 加上它的 `config.yaml` 的路径。
- 在 Windows 上，`buddy connect` 会拒绝接入，并[说明原因](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows)。
- **试过的是 Linux 上的 1.1.2 和 0.19.0 版本**，[没有账号](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)：1.1.2 试了终端里的两种界面，也按编辑器运行它的方式试过。桌面应用和 Mac 还没有人试过。请[告诉我们结果如何](https://github.com/JinyangWang27/buddy/issues)。在 0.19.0 里，`hermes --tui` 完全不运行钩子。

**只有你在自己电脑上键入内容的会话才算**：终端里的、桌面应用里的和编辑器里的。Hermes 还可以在 Telegram 等聊天应用里回答，也可以按计划定时工作。那些会话不会留下漂流瓶，因为电脑前没有人在等它们，它们也得不到 XP。

### Hermes 会话的窗格

要[跳转](jump.md)到会话，Buddy 必须知道它在哪个窗格。从 1.1 版本起，Hermes 在一个后台进程（它的 gateway）里运行所有会话，而钩子从这个进程那里既得不到会话的文件夹，也得不到会话的终端。**所以 Buddy 会查找 Hermes 在哪个终端里显示哪个会话**，并把窗格标记为推断得来。同一个文件夹里有多个会话也没有问题。你会遇到这些情况：

- **桌面应用或编辑器里的会话叫作 `unknown`**，而不是你的项目名，而且没有窗格。在 Buddy 查找的地方，Hermes 都没有写明它的文件夹。
- **用过 `/branch` 之后，新会话也是 `unknown`；用过 `/resume` 之后，会话没有窗格**。Hermes 不会记下这两种操作。用 `/resume` 时，会保留 Buddy 已经知道的项目。等你重新启动 `hermes`，两者就都正确了。
- 在 `hermes --tui` 里，如果接着用一个接入 Buddy 之前就有的会话，它会是 `unknown`，但有窗格。
- 如果你在 Hermes 里把 `session.terminal_continue` 设为 `false`，它就什么都不记录，所以 `hermes` 的每个会话都显示为 `unknown`，也没有窗格。`hermes --tui` 的会话仍然能找到。
- **跳转只在 tmux、Rex 和 cmux 里可用**。在其他所有终端里，打开漂流瓶只显示文字，点击宠物也[不会把任何应用带到最前面](jump.md#other-terminals-on-a-mac)。Hermes 网页里的会话也是如此。
- 用过 `/resume` 之后，**窗格可能是错的**：如果会话之前所在的终端里还运行着 `hermes`，而且它的记录仍然指向这个会话，得到的就是那个终端的窗格。

参考文档里有 [Buddy 怎么查找](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#how-the-pane-of-a-hermes-session-is-found)、[每个事件的含义](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#hermes-hook)和[可以手动粘贴的条目](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#hermes-hooks-by-hand)。

### Hermes Agent 的已知限制

在这些限制里，子智能体、中断的一轮、批准、压缩对话和脚本这几项是[实际看到的](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)。其余的依据是 Hermes 的页面和源码。

- 你批准或拒绝后，Buddy 会立刻停止招手，不会等到工具运行完。
- **如果更新后 `buddy` 换了位置**，`buddy connect hermes` 会改掉路径，Hermes 会就每个条目重新询问你。
- 子智能体不会留下漂流瓶。子智能体需要问你才能做的事，Hermes 会自行拒绝。后台的子智能体做完后，Hermes 会自己接着进行你的会话，这会多算一个完成的轮次。
- 如果用 `approvals.mode: smart` 让模型决定是否批准，Buddy 不会为这些请求招手。
- 你中断的一轮不会留下漂流瓶。
- 在 0.19.0 版本里，Hermes 压缩很长的对话时，会话会换一个 ID。之前已完成的漂流瓶会留着，和下一轮的漂流瓶并存。1.1 版本会保留原来的 ID。
- `hermes chat -q` 和终端里的会话一样算数。为脚本准备的 `hermes -z` 不算。从 1.1 版本起，Buddy 靠发出提示词的程序来判断这一点。所以，如果当时正好有这样的脚本在运行，那么用过 `/branch` 之后的一轮也不算；用 `/resume` 回到某个会话，而 Buddy 不知道这个会话开着，之后的一轮同样不算。

## 存储了什么

这是完整的清单。几乎所有内容都在[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)里，其余的在本节末尾列出。在 macOS 和 Linux 上，Buddy 在那里创建的东西只有你能读。如果早期版本留下了本机其他用户也能读的文件，Buddy 下次写入时会收紧权限。

**在事件日志里**：每个事件都包含类型（如 `working` 或 `finished`）、时间、一个随机 ID、设备的随机 ID 和名称、智能体（如 `claude`）、智能体给会话的 ID，以及会话所在文件夹的名称，不含路径。打开漂流瓶时，会加上对应事件的 ID。孵化、改名和更换物种时，会加上名字、物种和你的 Buddy 的 ID。进化时，会加上这个 ID 和形态的键。运行过 [`buddy tokens on`](tokens.md#a-lifetime-of-tokens) 之后，每个智能体每天多一个事件，包含日期、ccusage 的版本、每个模型的 token，以及每个会话的 ID 的哈希、它的 token 和当天最后活动的时间。[领域模型](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#events)列出了所有字段。如果你设置了[同步](sync.md)，本设备日志的一份副本会进入你的仓库。除此之外，没有任何东西离开设备。

**只在本设备上**：

- 你给 Claude Code [会话起的名字](#name-your-sessions)，最多 32 个字符
- 每个会话的[终端窗格](jump.md)，以及终端套接字的地址或路径，它可能是你主目录下的完整路径。在 Windows 上，是进程的 ID 和启动时间。在 [Terminal 和 iTerm2](jump.md#terminal-and-iterm2) 里也是这些，再加上标签页的设备名，或者 iTerm2 给会话的 ID。在 [Mac 上的其他终端](jump.md#other-terminals-on-a-mac)里，是应用的 bundle ID 和名称。
- 哪些 [Copilot CLI 的计划](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#copilot-cli-hook)等过你：最近 200 个这类事件的 ID，不含计划的任何内容
- 桌面宠物是否已关闭
- [`buddy look`](claude-code.md#one-look-for-every-view) 选了什么
- 你为[笔记](notes.md#choose-the-folder)选的文件夹和文件名；如果没有选文件夹，还有笔记本身。选了自己的文件夹，笔记就在那里，不在数据目录里。一条笔记包含你键入的内容和时间，用了 `--session` 或 `/pet-note` 时，还有那个会话的文件夹和名字。用了 `--for` 时，还有那个文件夹的名字。
- 你为笔记加进列表的[文件夹](notes.md#folders-that-a-note-can-be-for)，存的是完整路径，最多 20 个
- **每个 Claude Code 会话[启动时所在文件夹](notes.md#which-session-is-in-which-folder)的完整路径**，以及智能体和会话的 ID。靠它才知道哪些会话在上面哪个文件夹里。只保留最近写下的 200 个会话，你没有加过文件夹时也会保存。
- [每条会再次出现的笔记](https://github.com/JinyangWang27/buddy/blob/main/docs/notes.md#files)，也就是用 `--session` 或 `/pet-note` 记的笔记：第一行（最多 120 个字符）、时间、智能体和会话的 ID。每个会话最多 5 条，总共最多 200 条。超过七天的，会在下次记这类笔记时删除。
- 状态栏里用了 [`buddy usage --tee`](status-line.md#the-limits-of-claude-code) 时：最近 20 个会话中，每个会话记录的 Claude Code 限额用量，以及会话的 ID
- 运行过 [`buddy tokens`](tokens.md) 之后：一个给 ccusage 用的空设置文件；运行过 `buddy tokens on` 之后，还有“已打开”这一点和 ccusage 的版本
- 你[学会的每个配方](test-results.md#what-an-approval-is)：它的定义、仓库的完整路径和程序的完整路径
- 同步仓库的地址（可能含有令牌，也可能是本地路径）、仓库内容的本地副本，以及上次同步成功的时间或失败的原因
- 设备的 ID 和名称，以及你放在那里的宠物
- 哪些[其他设备的日志被改写过](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-was-rewritten)：设备的 ID 和名称、发现的时间，以及有多少事件不同
- 运行 `buddy sync restore` 后，本设备在此之前的日志
- 运行 `buddy sync keep` 后，仓库在此之前保存的本设备日志
- 用作锁和开关的空文件

**计划中，目前不存储**：你自己的[技能](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#learning)会让两份清单都增加内容。已学会的技能的 ID，包括你自己的技能，会进入你的同步仓库。仓库配方的任何信息都不会进去。

**从不存储**：主机名、提示词、通知文字、助手消息、工具名称、工具的输入和输出，以及对话记录文件的路径。项目的完整路径从不写进事件，所以不会离开这台设备。[`buddy tokens`](tokens.md) 显示的计数也不存储，除非你打开了它。

漂流瓶的文字由类型、智能体、项目和设备名称拼成，在本设备上还有[会话的名字](#name-your-sessions)。对于本设备的事件，设备名称用的总是[当前的名称](sync.md#labels)。在数据目录之外，`buddy note` 会往你所选文件夹里的文件追加内容，`buddy connect` 会把钩子条目连同 `buddy` 的完整路径写进智能体的设置，桌面宠物则把设置和屏幕上的位置存在[自己的文件夹](desktop.md#settings)里。

## 多个会话

- 会话按设备、宿主和宿主的会话 ID 区分，各自独立跟踪。同一目录里的两个会话就是两个会话，只是文字相同，直到你[给它们起名字](#name-your-sessions)。在它们自己的设备上，[跳转](jump.md)也能区分它们。在其他设备上，目前还没有办法区分。
- 多个会话的钩子可以同时运行，它们写的行不会混在一起。
- 每个会话最多有一个漂流瓶，装着它的最新消息。
- 只要有会话需要你，Buddy 就会招手。打开漂流瓶不会让它停下，要等会话继续才行。
- 在 `buddy watch` 里按 Enter，先打开需要你的漂流瓶，等得最久的在前；然后打开已完成的，最新的在前。所有列表和 [`buddy open`](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#open-from-a-program) 都遵循[同一规则](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#state)。
- 漂流瓶全部打开后，按 Enter 会再次显示等得最久的会话。它的文字还在屏幕上时再按，就转到下一个在等你的会话。这不会留下任何记录。
- `buddy watch` 里的 `A`（大写字母）、[桌面宠物](desktop.md#open-all-finished-bottles)菜单里的 `Open all finished`（打开所有已完成的）和 `buddy open --finished`，会一次打开你所有设备上全部已完成的漂流瓶，不跳转到任何地方。在等你的会话，它们的漂流瓶会留着，免得你漏掉。mod 还不支持这个操作。

### 给会话起名字

同一个文件夹里的两个 Claude Code 会话，没有名字时看起来一样。你可以在会话里用 `/rename login` 起名字，或者用 `claude --name login` 启动会话。之后凡是 Buddy 提到这个会话的地方，名字都会显示在文件夹后面：

```text
claude · web · login · studio — waiting for you · 3m ago
claude · web · search · studio — finished · 5m ago
```

- **新名字从你的下一条提示词开始显示**。Claude Code 只有在收到提示词时，才把名字告诉钩子。
- **只有人起的名字才算**。Claude Code 也会根据你的第一条提示词自动拟标题，但不会告诉钩子。例外是不带名字的 `/branch`，这时 Buddy 会略去以 `(Branch)` 或 `(Branch 2)` 结尾的名字。如果你键入 `/rename` 而不带名字，它会根据对话选一个，这和你自己起的一样算数。
- **名字只留在本设备上**，因为它可能透露你在做什么。你的其他设备显示这个会话时不带名字，本设备显示它们的会话时也一样。
- 超过 32 个字符的名字会被截断。空间不够时，例如在桌面宠物的气泡里，名字会保留到最后，如 `login — waiting for you`。只有单独放名字也放不下时，才改为显示文件夹。所以名字要短。
- 用 `/clear` 之后，会话保留原来的名字。用 `/clear NAME` 时，旧会话得到这个名字，新会话没有名字。
- 只有 Claude Code 会把名字告诉钩子，所以其他智能体的会话在这里没有名字。

Buddy 不用 git 分支来代替名字：同一个文件夹里的两个会话总在同一个分支上。参考文档说明了[会记录什么](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#the-name-of-a-session)。
