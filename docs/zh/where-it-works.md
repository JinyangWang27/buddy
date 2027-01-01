# 支持哪些环境

| 智能体 | 需要什么 |
| --- | --- |
| Claude Code | [`buddy connect claude`](agents.md#set-it-up)。想让宠物出现在输入框上方或侧边窗格里，还需要 [mod](install.md#5-bring-it-into-claude-code)。 |
| Codex | [`buddy connect codex`](agents.md#add-the-codex-hooks)，并信任它的钩子（hook） |
| GitHub Copilot CLI | [`buddy connect copilot`](agents.md#connect-copilot-cli)。[实测过](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)两种情况：Linux 上没有登录账号，macOS 上在 Rex 里登录了账号。 |
| Qwen Code | [`buddy connect qwen`](agents.md#connect-qwen-code)，终端里的程序和 Qwen Code Desktop 都用它。只在 Linux 上、[没有账号的情况下](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)试过，没有在桌面应用的窗口里试过。 |
| CodeBuddy Code | [`buddy connect codebuddy`](agents.md#connect-codebuddy-code-and-workbuddy)。只在 Linux 上、[没有账号的情况下](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)试过。 |
| WorkBuddy | [`buddy connect workbuddy`](agents.md#connect-codebuddy-code-and-workbuddy)。还没有人试过。 |
| QwenWork | [`buddy connect qwenwork`](agents.md#connect-qwenwork)。还没有人试过。 |
| Hermes Agent | [`buddy connect hermes`](agents.md#connect-hermes-agent)，还要在 Hermes 里允许这些钩子运行。用 1.1.2 版本在 Linux 的终端里[试过](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#hooks)，没有账号。 |

`buddy watch` 可以在任何支持 24 位色的终端里运行，任何终端里的会话都会送来漂流瓶。跳转到会话则只在这些终端里可用：

| 终端 | 跳转需要什么 |
| --- | --- |
| Rex | Rex 的 [Remote Control](jump.md)（远程控制），默认关闭 |
| cmux | 从 cmux 内部跳转，什么都不需要。从外部跳转，包括从桌面宠物跳转，需要 [cmux 的 Automation 模式](jump.md#cmux-from-outside)，它允许你这个 macOS 用户的所有程序控制 cmux。 |
| tmux | 什么都不需要。只在 Linux 上实测过。点击宠物会切换 tmux，但不会把它所在的终端带到最前面。 |
| iTerm2 | iTerm2 3.5 或更高版本 |
| macOS 的“终端” | [你授予权限](jump.md#terminal-and-iterm2)，macOS 会询问一次 |
| Linux 上的 Ghostty | [Ghostty 1.4 和 Hyprland](jump.md#ghostty-on-hyprland) |
| Windows Terminal | 什么都不需要。它还在试用阶段，和 [Windows 上的其他功能](#platforms)一样。 |

在 Mac 上，点击[桌面宠物](desktop.md)也能把其他终端带到最前面，比如 Wave 或 VS Code 的终端。但 Buddy 无法在那里选中标签页，所以宠物会报出会话的名字，[由你自己去找](jump.md#other-terminals-on-a-mac)。

对于 Codex 会话，Buddy 通常认定[会话文件夹里唯一的那个 Codex](agents.md#the-pane-of-a-codex-session) 所在的窗格。如果一个文件夹里有两个 Codex，就只显示文字。在 Ghostty 里，只有不使用共享服务器的 Codex 才有对应的窗格。

对于 1.1 及以上版本的 Hermes 会话，跳转只在 tmux、Rex 和 cmux 里可用。在桌面应用里、在编辑器里，以及用过 `/branch` 之后，Hermes 不会透露会话的文件夹，所以会话名里显示的是 [`unknown`](agents.md#the-pane-of-a-hermes-session)，而不是你的项目。

**同一个文件夹里的多个会话**看上去都一样，除非你给它们起名字。在 Claude Code 里输入 `/rename login`，等你发出下一条提示词，宠物就会把这个会话叫作 [`claude · web · login`](agents.md#name-your-sessions)。

## 平台

| 系统 | 状态 |
| --- | --- |
| macOS | 每天都在使用，并在 CI 中测试。桌面宠物需要 macOS 11 或更高版本。 |
| Linux | 在 CI 中用 Ubuntu 测试。桌面宠物需要[类似 Hyprland 的 Wayland 合成器](desktop.md#on-linux)。在用户自己的电脑上，只试过桌面宠物和它到 Ghostty 的跳转，用的是 Omarchy。 |
| Windows | 尚未支持。处于试用阶段的有[桌面宠物](desktop.md#on-windows)和 Claude Code 的钩子，后者需要 Git for Windows。`npx buddy-pet@latest` 会把两者都装上。还没有人在 PC 上试过它们。其他智能体无法接入，[还缺少更多功能](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows)。 |
