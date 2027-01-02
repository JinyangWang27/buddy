# buddy-pet

安装 [Buddy](https://github.com/JinyangWang27/buddy) 和它的桌面宠物。**你的 Claude Code、Codex 和其他智能体会话里，哪一个在等你？Buddy 会告诉你，并带你过去**。宠物浮在所有窗口上方，有会话需要你时会招手，点击它就会跳转到那个会话。

```sh
npx buddy-pet@latest
```

安装时需要 Node.js 20 或更高版本，装好之后就不再需要。它支持 macOS 11 或更高版本，也支持 Linux，但合成器必须是带有 `wlr-layer-shell` 的 Wayland 合成器，比如 Hyprland。Windows 还在试用阶段。GNOME 无法显示宠物。

## 它会做什么

1. **从 [GitHub 上的发行版](https://github.com/JinyangWang27/buddy/releases)下载程序**，并把每个文件与本包里的校验和比对。只要有一个不一致，就什么都不安装。
2. **把程序放进你的主目录**，不需要管理员权限：

   | 系统 | 宠物 | `buddy` |
   | --- | --- | --- |
   | macOS | `~/Applications/Buddy.app` | `~/.local/bin/buddy` |
   | Linux | `~/.local/bin/buddy-desktop`，并在启动器里添加一项 | `~/.local/bin/buddy` |
   | Windows | `%LOCALAPPDATA%\Programs\buddy-desktop`，并在“开始”菜单里添加一项 | `%USERPROFILE%\.local\bin\buddy.exe` |

   如果你已经用 Homebrew、cargo 或其他方式装了 `buddy`，就保留原来那个，不会再装第二个。如果它比宠物旧，安装程序会告诉你怎么更新。如果这些位置上已有别的东西，就什么都不安装，原有的东西也保持不动。
3. **启动宠物**。在 Linux 上，它会先检查宠物需要的库是否齐全。如果缺少，就给出安装它们的命令。
4. **为你使用的每个智能体运行 `buddy connect`**。这个命令会列出要加进该智能体设置的钩子（hook），问过你之后才写入。在 Windows 上只支持 Claude Code，它的钩子需要 Git for Windows。
5. **告诉你还剩哪些事要自己做**：给你的 Buddy 选名字和物种，重启已打开的会话，如果你有多台设备，再运行 [`buddy sync setup`](sync.md#set-it-up-with-github)。

安装程序不向任何地方发送任何内容，本包也没有依赖，没有安装脚本。这些程序里，只有 macOS 版宠物从 0.6.0 起带有[签名](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/031-signing-the-desktop-pet-for-macos.md)。其他程序照样能启动，因为不是用浏览器下载的文件不会被打上标记。只有“智能应用控制”（Smart App Control）会拒绝它们，部分 Windows 11 电脑开启了这项功能。

## 更新和移除

```sh
npx buddy-pet@latest
npx buddy-pet@latest remove
```

第一条命令会替换已安装的程序，宠物正在运行时也可以。从 0.6.0 起，在 Mac 上[在宠物的菜单里点一下](desktop.md#updates)也能完成更新。0.7.0 之后，这一次点击还会更新来自 cargo 或 Homebrew 的 `buddy`，以及 Claude Code 里的 mod。第二条命令会列出将要移除的内容，并征求你的同意。在移除之前，它会先用 `buddy disconnect` 把钩子从你的智能体里去掉，这一步也会询问。如果还有另一个 `buddy` 需要这些钩子，就跳过这一步。你的 Buddy 的历史和等级会保留，命令会告诉你它们在哪里。

`--yes` 表示预先同意所有问题，包括添加钩子。

## 无法访问 GitHub 时

`BUDDY_PET_FROM` 可以为发行版的文件指定另一个来源：一个文件夹，或一个末尾不带斜杠的地址。校验和仍以本包里的为准。如果你在代理后面，请设置 `HTTPS_PROXY`，同时设置 `NODE_USE_ENV_PROXY=1`，Node.js 从 22.21 起支持后者。
