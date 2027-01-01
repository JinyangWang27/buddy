# 跳转到窗格

打开漂流瓶时，如果它的会话在本设备上运行，并且位于以下终端，Buddy 就会跳到会话所在的窗格：Rex、tmux 或 cmux，macOS 上的 Terminal 或 iTerm2，Linux 上的 Ghostty，以及 Windows Terminal。其他情况下只显示文字；在 Mac 上，点击桌面宠物仍然可以[把应用带到最前面](#other-terminals-on-a-mac)。各个终端的要求如下：

| 终端 | 跳转的前提 |
| --- | --- |
| Rex | 在应用设置里打开 Remote Control，它默认关闭。不打开的话，窗格会在它的会话里获得焦点，但应用可能仍显示另一个会话。另外，必须恰好有一个已连接的应用，否则要用 `REX_CLIENT` 指定一个。 |
| cmux | 从 cmux 的终端里跳转，没有要求。从外部跳转，需要它的 [Automation mode](#cmux-from-outside)（自动化模式）。 |
| tmux | `buddy watch` 的 `PATH` 里有 `tmux`（用 mod 时看 Claude Code 的 `PATH`），或者 `tmux` 在 Homebrew 或 MacPorts 的安装位置；并且有一个终端连接到同一个 tmux 服务器。连接了多个终端时，由 tmux 选一个。 |
| [iTerm2](#terminal-and-iterm2) | iTerm2 3.5 或更高版本 |
| macOS 的 [Terminal](#terminal-and-iterm2) | 你授予权限，macOS 会询问一次。从 Terminal 的标签页里跳转则不需要。 |
| Ghostty，仅限 Linux | Ghostty 1.4 或更高版本、[Hyprland](#ghostty-on-hyprland)，以及 systemd 的 `busctl` |
| [Windows Terminal](#windows-terminal)，或 Windows 的普通控制台窗口 | 没有要求。Windows [尚不支持](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows)。 |

- 以智能体直接所在的程序为准。因此，在 Rex 里的 tmux 中运行的会话，会在 tmux 里跳转，外层的 Rex 窗格不会获得焦点。
- 终端有五秒钟时间响应；在 Windows 上，窗口另有一秒钟来到最前面。跳转失败时，文字仍会保留。
- cmux 退出后重新打开，恢复的标签页会有新的 surface ID。在会话的下一个事件记录新 ID 之前，跳转到它会失败。
- 从 cmux 终端启动的 Ghostty 窗口会继承 `CMUX_SURFACE_ID`，同时又自称 `ghostty`。其中的会话会记录成那个 cmux surface，这是错的。
- 从源码看，`cmux claude-teams` 通过 `TMUX` 和 `TMUX_PANE` 模拟 tmux，并去掉 `TERM_PROGRAM`。这样的会话会记录成 tmux 窗格，跳转会失败。
- 在 `cmux ssh` 会话里，套接字是一个网络地址，不会记录窗格。
- tmux 从 3.2 版开始设置 `TERM_PROGRAM`。更旧的版本会沿用启动 tmux 服务器的那个终端的值。这时记录的是那个 Rex 或 cmux 的窗格，而不是 tmux 窗格；如果是其他终端，就不记录窗格。
- tmux 服务器重启后，窗格 ID 会重新编号。旧会话在下一个事件之前，可能会跳到错误的窗格。
- 钩子（hook）在每个事件里记下窗格，这项信息[从不同步](agents.md#what-is-stored)。参考文档列出了[它读取的变量和运行的命令](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#the-jump)。

## Terminal 和 iTerm2

跳转会选中会话的标签页，在 iTerm2 里还会选中分屏，并把窗口带到最前面，最小化的窗口也一样。

- **Terminal 需要权限**。那里只有 AppleScript 能选中标签页，而 macOS 不允许一个应用未经你同意就向另一个应用发送 AppleScript。第一次跳转时，macOS 会询问是否允许发起跳转的应用控制 Terminal：用桌面宠物时是 Buddy，否则是运行 `buddy watch` 或 Claude Code 的终端。跳转最多等五秒，但询问会一直留着。允许之后，再跳转一次。以后可以在 System Settings > Privacy & Security > Automation（系统设置 > 隐私与安全性 > 自动化）里更改。**这项权限针对整个 Terminal**，得到权限的应用也能在那里运行命令。Buddy 只读取各标签页的设备、恢复最小化的窗口、选中标签页并把 Terminal 带到最前面，[此外什么也不做](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#the-jump)。
- **iTerm2 不需要权限**。它从 3.5 版开始提供[可以显示某个会话的链接](https://iterm2.com/documentation-url-scheme.html)。更旧的版本会为这个链接新开一个窗口，所以 Buddy 在那里只[把应用带到最前面](#other-terminals-on-a-mac)。
- **如果无法选中标签页**，比如它已关闭，或者你没有允许，点击桌面宠物仍会把应用带到最前面，宠物会说明这不是那个标签页。
- **已关闭的标签页绝不会把你带到另一个标签页**。Terminal 会把已关闭标签页的设备分给新标签页，所以 Buddy 还会比对标签页里第一个进程的启动时间。
- 会话记录事件时，Buddy 才会找到标签页。更新 Buddy 之后，要等到下一个事件。
- 如果会话在 Terminal 或 iTerm2 里的 tmux 中运行，会[在 tmux 里跳转](#jump-to-the-pane)，而不是跳到外层的标签页。在 `screen` 里，则跳到启动它的标签页，前提是它从未分离（detach）过。
- 如果 iTerm2 退出或更新时会话仍在继续，这些会话的上层就不再有应用。即使 iTerm2 可能重新显示这个会话，跳转也会失败，因为它在那里的 ID 可能已经变了。从下一个事件起，这样的会话就没有窗格了。
- 对 Codex 会话，只有 Codex 自己运行钩子时才有效，例如使用 `codex --no-daemon`。如果用的是共享服务器，Buddy 在这里不会去找[文件夹里唯一的 Codex](agents.md#the-pane-of-a-codex-session)。

## Hyprland 上的 Ghostty

跳转会选中会话的标签页和分屏，并把它们的窗口带到最前面，窗口在另一个工作区也可以。

- **需要 Ghostty 1.4**，这是第一个会告诉 shell 自己在哪个 surface 里运行的版本。在更旧的版本里，只显示文字。`ghostty --version` 会显示你的版本。更新之后，请关闭 Ghostty 的所有窗口，再重新打开。
- **需要 Hyprland**。只有合成器知道哪个窗口显示着某个 surface，而 Buddy 只会询问 Hyprland。在其他环境里，跳转会失败，并且什么也不改变。
- **从不根据标题或顺序挑选窗口**。Ghostty 显示那个 surface，它的窗口请求关注，Hyprland 再指出是哪个窗口。另一个窗口响铃时也会请求关注，所以 Buddy 会让 Ghostty 再次显示那个 surface，直到它的窗口获得焦点，并且不再有窗口请求关注。如果等不到这个结果，跳转就会失败。这时 Ghostty 可能已经选中了标签页。
- **被放大的分屏挡住的分屏无法显示**，而 Ghostty 不会说明这一点。这时跳转会失败；即使你在 Buddy 等待期间切换到 Ghostty 的某个窗口，也会失败。但是，如果同一个 Ghostty 的某个窗口一直有焦点，或者在最初的十分之一秒内获得焦点，Buddy 就会把它当成正确的窗口，尽管什么都没有变。期间有窗口响铃时，Buddy 也可能这样认错。
- 在快速终端（quick terminal）里，跳转不起作用，因为 Hyprland 不把它算作窗口。如果前面是 Ghostty 的另一个窗口，Buddy 也察觉不到这一点。
- 大约要半秒才能确认结果，窗口在此之前就已经在最前面了。
- `misc:focus_on_activate` 开或关都可以。
- 如果会话的 shell 已经结束，跳转会失败。会话的下一个事件会记录新位置。
- 从 Ghostty 启动的终端会继承它的变量。Buddy 会检查 shell 是否真的是 Ghostty 的子进程，所以这样的会话没有窗格。
- Codex 会话只有不使用共享服务器时才有窗格，例如使用 `codex --no-daemon`。Buddy 在这里不会去找[文件夹里唯一的 Codex](agents.md#the-pane-of-a-codex-session)。
- 在 macOS 上，Ghostty 里的会话还没有窗格，[只有所在的应用](#other-terminals-on-a-mac)。

## Windows Terminal

跳转会选中会话的标签页，并把它的窗口带到最前面，窗口最小化到任务栏时也可以。不用 Windows Terminal、在自己的控制台窗口里运行的程序，同样可以跳转。

- **多个标签页的标题可能相同**，而 Windows 只提供标签页的标题。所以 Buddy 会在会话标题末尾加上由零宽字符组成的标记，看哪个标签页显示了它，然后再去掉。这需要一点时间，但你看不出来。Buddy 从不因为某个标签页的标题看着对就选它。
- **如果没有标签页显示这个标记，就只把窗口带到最前面**，这次跳转算失败。出现这种情况，可能是你给标签页起了名字，可能是它的配置文件设了 `suppressApplicationTitle`，也可能是会话在没有焦点的分屏里。
- Buddy 无法把焦点交给某个分屏。如果会话正好在有焦点的分屏里，跳转就有效。
- **以管理员身份运行的终端**，只有同样以管理员身份运行的 Buddy 才能访问，否则跳转会失败。
- Windows 只允许用户刚刚用过的程序把窗口带到最前面。点击桌面宠物也算用过。如果 Windows 拒绝，跳转会失败，任务栏上的按钮可能会闪烁。
- 其他终端不会说明哪个窗口显示着会话，例如 VS Code 的终端或 Git Bash 的窗口，所以那里的会话没有窗格。编辑器或其他应用不经终端运行的会话也是如此。WSL 里的会话同样没有窗格，Windows 一侧根本看不到它。
- 标签页关闭后，跳转会失败。

## Mac 上的其他终端

对于不在表里的终端，例如 Wave 或 VS Code 的终端，Buddy 无法选中标签页。但它知道是哪个应用，所以点击[桌面宠物](desktop.md)会把那个应用带到最前面。宠物随后会说明是哪个应用，并告诉你需要自己找到会话。上面一行写着它的智能体和文件夹。

- **没有终端名单**。钩子会查看会话在哪个应用里运行：沿着上层进程找，第一个在程序坞（Dock）里有位置的就是。所以新终端马上就能用；编辑器或其他应用不经终端运行的会话，则会带你到那个应用。这一点[在 Terminal 和 iTerm2 里试过](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#the-jump)。
- **如果找不到应用，就不会有任何窗口来到最前面**，总好过带错一个。通过 SSH 时是这样；`screen` 分离过之后也是这样，因为它的服务器已经脱离了启动它的终端。Zellij 应该也一样，iTerm2 重启后接管的旧标签页也应该如此。
- **你在程序坞里隐藏的终端不会来到最前面**。Buddy 分不清它和其他应用的辅助程序。
- 如果你查看会话用的应用，不是当初启动它的那个，例如用 `screen -x` 或网页终端，来到最前面的是当初那个应用。
- **哪个窗口来到最前面，由应用决定**。有多个窗口时，来的可能不是会话所在的那个。
- 你已经关闭的应用不会重新启动。同一个应用有两份在运行时，由系统选择哪一份来到最前面，这一点没有试过。
- tmux 在表里，所以它的会话有窗格，没有应用。外层的终端留在原处。
- 只有桌面宠物会这样做。在 `buddy watch` 和 Claude Code 里，只显示文字。
- 对 Codex 会话，只有 Codex 自己运行钩子时才有效，例如使用 `codex --no-daemon`。如果用的是共享服务器，Buddy 会去找[文件夹里唯一的 Codex](agents.md#the-pane-of-a-codex-session)，并且只找它的窗格。1.1 及以上版本的 [Hermes](agents.md#the-pane-of-a-hermes-session) 也是如此。

## 从外部跳转到 cmux

默认情况下，cmux 只接受在它自己的终端里启动的进程发来的命令。其他进程会得到 `Access denied - only processes started inside cmux can connect`，所以从 Rex 里的 `buddy watch` 跳转会失败。要允许它，请在 cmux 的 Settings > Automation 里，把 Socket Control Mode 设为“Automation mode”，或者在 `~/.config/cmux/cmux.json` 里设置 `"automation": {"socketControlMode": "automation"}`。**此后，同一个 macOS 用户的所有程序都能控制 cmux**。

cmux 也可以要求密码。它的命令从 `CMUX_SOCKET_PASSWORD` 或 cmux 自己的设置里读取密码。Buddy 从不读取或保存密码，也不会把它作为参数传递。没有正确的密码，跳转会失败。
