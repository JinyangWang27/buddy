# Buddy

**你的 Claude Code、Codex 和[其他智能体](where-it-works.md)会话里，哪一个在等你？Buddy 会告诉你，并带你过去**。它恰好是一只宠物：可以浮在你的窗口上方，可以站在终端里的沙滩上，也可以待在 Claude Code 的输入框上方。它支持 macOS 和 Linux，其中 Linux 上的悬浮宠物需要 Hyprland 或类似的合成器。Windows 还在试用阶段。

![一条像素画风格的翠绿色龙，长着金色的角，坐在沙滩上。一只装着红色信件的漂流瓶漂上岸，龙招了招手。瓶子打开后，一行文字说会话“harbor”在等你。第二只瓶子来自一个已完成的会话。随后太阳落下，夜幕降临，新的一天开始。](../images/demo.gif)

*在终端里：有会话需要你时，龙会招手，一只漂流瓶靠岸。按 Enter 打开它，[在部分终端里](where-it-works.md)还会直接跳转到那个会话。小船是正在工作的会话。画面由真实的程序绘制，事件是虚构的。*

![龙在 Claude Code 的输入框上方招手。旁边有两行文字：“claude · harbor · studio — waiting for you · just now”（在等你，刚刚）和“claude · kite · studio — finished · just now”（已完成，刚刚），下面是一个“Open”（打开）按钮。](../images/claude-code-band.gif)

*在 Claude Code 的输入框上方。画面在 Claude Code 里实录，会话同样是虚构的。*

- **看一眼就够，不用逐个窗格去找**。每个需要你或已完成的会话都会送来一只漂流瓶，最紧急的排在最前面。会话在哪个终端里都行，在[你的其他设备](features.md#on-several-devices)上也行。
- **点一下宠物，或在终端里按 Enter，就能跳转到会话**。前提是会话在本机上，并且运行在 [Rex](https://www.superlogical.com/rex)、[cmux](https://cmux.com)、[tmux](https://github.com/tmux/tmux/wiki)、[iTerm2](https://iterm2.com)、macOS 自带的“终端”里，或 Hyprland 上的 [Ghostty](https://ghostty.org) 里。其中有几个[需要先设置](where-it-works.md)。在其他终端里，漂流瓶会告诉你是哪个会话。
- **它是私密的**。Buddy 没有服务器，也从不保存提示词、消息或工具输入。它只[在你的设备上](agents.md#what-is-stored)记录会话做了什么、在什么时候，以及会话所在文件夹的名字和你给会话起的名字。除非你设置了同步，否则什么都不会离开这台设备。
- **宠物可以是你自己的**。龙是六种内置宠物之一。你也可以添加[自己的宠物](features.md#your-own-pet)，比如在 ChatGPT 或 Codex 里做的那只。

**它还很年轻**。[更新日志](https://github.com/JinyangWang27/buddy/blob/main/CHANGELOG.md)写明了每个版本带来了什么，[实测记录](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md)写明了哪些功能在真实的程序里确认可用，哪些没有。
