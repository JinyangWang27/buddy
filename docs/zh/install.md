# 安装

你需要 macOS 或 Linux，以及[这些智能体](where-it-works.md)中的至少一个，比如 Claude Code 或 Codex。Windows 用户请看[那里有哪些功能可用](where-it-works.md#platforms)。如果本页的某个命令不存在，请[更新](recovery.md#update)。更新后仍然没有，可能要等下一个发行版。

## 1. 安装程序

**用 npx**，前提是你有 [Node.js](https://nodejs.org) 20 或更高版本。这是最省事的方式，也是这里唯一会同时装上[桌面宠物](desktop.md)的方式：

```sh
npx buddy-pet@latest
```

它不需要管理员权限，装好之后，Buddy 的任何部分都不再需要 Node.js。对找到的每个智能体，它还会询问是否要替你完成[第 3 步](#3-connect-your-agents)，最后列出还需要你自己做的事。如果你已经用其他方式装过 `buddy`，原来那个会保留。详见[它会做什么](npm.md)。

在 Linux 上，宠物需要 Hyprland 或[类似的合成器](desktop.md#on-linux)。GNOME 无法显示它，所以在 GNOME 上请用下面的其他方式。

**用 [Homebrew](https://brew.sh)**，适用于 macOS 或 Linux：

```sh
brew install JinyangWang27/buddy/buddy
```

在 Linux 上，每次运行 `brew upgrade buddy` 之后都要再运行一次 `buddy connect`，因为钩子（hook）里写的是某一个版本的文件夹。

**用 Rust** 1.97 或更高版本。[rustup](https://rustup.rs) 安装程序会装上它，已有旧版本时用 `rustup update` 更新。Rust 还需要 C 链接器：在 macOS 上运行 `xcode-select --install`，在 Debian 和 Ubuntu 上运行 `sudo apt install build-essential`。

```sh
cargo install buddy-cli
```

<details>
<summary><b>手动安装</b>，不用 Node.js、Homebrew 或 Rust</summary>

这些命令需要 `curl` 和管理员密码。它们把程序下载到当前文件夹，检查文件是否完整，再复制到 `/usr/local/bin`。如果你用 fish shell，请先启动 `sh`。

在 macOS 上，Apple 芯片或 Intel 都可以：

```sh
version=0.7.0
target=$(uname -m | sed s/arm64/aarch64/)-apple-darwin
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz.sha256"
shasum -a 256 -c "buddy-$version-$target.tar.gz.sha256" &&
    tar -xzf "buddy-$version-$target.tar.gz" &&
    sudo mkdir -p /usr/local/bin &&
    sudo install "buddy-$version-$target/buddy" /usr/local/bin/
```

在 Linux 上，x86-64 或 64 位 ARM：

```sh
version=0.7.0
target=$(uname -m)-unknown-linux-musl
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/buddy-$version-$target.tar.gz.sha256"
sha256sum -c "buddy-$version-$target.tar.gz.sha256" &&
    tar -xzf "buddy-$version-$target.tar.gz" &&
    sudo mkdir -p /usr/local/bin &&
    sudo install "buddy-$version-$target/buddy" /usr/local/bin/
```

完成后可以删除下载的文件。如果你改用浏览器下载，macOS 可能会拒绝启动程序，因为它没有经过 Apple 公证。运行 `xattr -d com.apple.quarantine` 并加上程序的路径应该能解决，但还没有人试过。

如果你有 [cargo-binstall](https://github.com/cargo-bins/cargo-binstall)，`cargo binstall buddy-cli` 应该会下载同样的压缩包。这也还没有人试过。

</details>

*检查：* `buddy --version` 会输出 `buddy` 和版本号。如果用 npx 安装后找不到命令，它最后列出的清单里有一条命令可以解决，对之后新打开的终端生效。用其他方式安装的，请把 `~/.cargo/bin`（Rust）或 `/usr/local/bin`（手动安装）加进 `PATH`。用 Homebrew 安装的，`brew doctor` 会告诉你缺了什么。如果 cargo 说 `buddy` 已经存在，请看[旧的安装](recovery.md#an-install-from-before-010)。

## 2. 孵化你的 Buddy

**这件事只能做一次**。如果你的 Buddy 已经住在另一台设备上，就不要在这里孵化。[设置同步](features.md#on-several-devices)，那个 Buddy 也会来到这里。如果你使用多台设备，请先[在所有设备上更新 Buddy](sync.md#a-species-that-another-device-does-not-know)。

从这六种里选一种：

![六只像素画宠物排成一排：长着角的翠绿色龙，带金环的灰色铃铛，长着一片叶子的绿色幼苗，带卷尖的蓝色水滴，冒着火焰的橙色煤块，头顶小石子的棕色石头。](../images/species.png)

图中是它们的进化外观。你的 Buddy 一开始是更小的幼年外观，[在你让它进化之后](evolution.md#the-art-of-the-species)才会变成图中的样子，再往后还会更华丽。

可选的有 `dragon`（龙）、`glint`（金）、`sprout`（木）、`ripple`（水）、`ember`（火）和 `pebble`（土）。`buddy watch --species glint` 可以让你在决定之前先看看某一种，在你还没有 Buddy 时显示的是幼年外观，按 `q` 退出。如果看不到清晰的画面，你的终端[可能缺少所需的颜色](#4-watch-it)。把 Long 换成你喜欢的任何名字：

```sh
buddy hatch Long --species dragon
```

不带名字和物种时，`buddy hatch` 会给你一株名叫 Levey 的幼苗，也就是 `sprout`。名字以后可以用 `buddy rename` 更改。物种只能改一次，从 10 级起用 `buddy species` 更改。物种只是外观，你随时可以用 [`buddy look`](features.md#your-own-pet) 显示另一个物种或你自己的宠物。

*检查：* `buddy status` 会输出它的名字、物种和等级。

## 3. 接入你的智能体

如果 npx 已经接入了它们，直接跳到下面重启的那一步。否则，接入你使用的那些。Claude Code：

```sh
buddy connect claude
```

Codex：

```sh
buddy connect codex
```

GitHub Copilot CLI，它应该也涵盖 [VS Code 里的 Copilot](agents.md#copilot-in-vs-code)：

```sh
buddy connect copilot
```

Qwen Code，终端版和桌面应用都用它：

```sh
buddy connect qwen
```

CodeBuddy Code，以及桌面应用 WorkBuddy：

```sh
buddy connect codebuddy
buddy connect workbuddy
```

桌面应用 QwenWork：

```sh
buddy connect qwenwork
```

Hermes Agent，终端版和桌面应用都用它：

```sh
buddy connect hermes
```

每条命令都会列出要加进该智能体设置的钩子，并在写入之前询问 `[y/N]`。请回答 `y`，只按 Enter 不会改动任何东西。钩子是智能体在某件事发生时运行的命令。你的其他设置保持不变，原来的文件会留一份备份。详见[它会改动什么](agents.md#set-it-up)。

**然后重启智能体**，因为已经打开的会话可能还没有用上钩子。Codex 还要求你信任这些钩子：下次启动时它会询问“Hooks need review”（钩子需要审查）。如果错过了，就在 Codex 的输入框里输入 `/hooks`。在你同意之前，Codex 会跳过这些钩子，[Buddy 无法替你同意](agents.md#add-the-codex-hooks)。你在终端里启动 `hermes` 时，Hermes 也会这样询问，[每个钩子问一次](agents.md#connect-hermes-agent)。

*检查：* 再运行一次同样的命令。它会说“Buddy is already connected”（Buddy 已接入）。

## 4. 看看它

**在桌面上**（macOS，或者 Hyprland 及类似的合成器），有会话在等你时，宠物会招手，点一下就会跳转过去。把鼠标指向它可以看到更多信息，右键点击可以打开菜单。如果一个会话已经等了五分钟，它会[提醒你一次](desktop.md#reminders)。在 Mac 上，你可以在它的菜单里开启[一个快捷键](desktop.md#a-key-for-the-next-session)，在任何应用里按下都会跳转到下一个会话。用 npx 安装的，已经有桌面宠物了。用其他方式安装的，运行 `npx buddy-pet@latest` 可以把它装在你的 `buddy` 旁边，用几条[不需要 Node.js 的命令](desktop.md#without-nodejs)也可以。

**在终端里**，在一个窗口、标签页或窗格里运行你的智能体，在旁边另一个里运行：

```sh
buddy watch
```

*检查：* 给你的智能体发一条提示词。它工作时会出现一条小船，完成后会出现一只漂流瓶。按 Enter 打开漂流瓶，按 `q` 退出。如果 Claude Code 请求权限，Buddy 大约六秒后才会招手，因为 Claude Code 要等这么久才会发出通知。

漂流瓶太多？按 `A` 可以一次打开所有已完成会话的漂流瓶，桌面宠物菜单里的 `Open all finished`（打开所有已完成的）也一样。

沙滩需要支持 24 位色（也叫真彩色，truecolor）的终端。如果画面不对，就在那个终端里运行下面的命令，用 tmux 的话，在 tmux 里也运行一次：

```sh
awk 'BEGIN { for (i = 0; i < 64; i++) printf "\033[48;2;%d;%d;%dm ", 244 - 3 * i, 78 + 2 * i, 50 + 2 * i; print "\033[0m" }'
```

它应该输出一条从橙色平滑过渡到绿色的色带。如果看到台阶、条纹或没有颜色，请换一个终端。如果用的是 tmux，可能需要告诉它终端支持这种颜色。

## 5. 把它带进 Claude Code

如果你使用 Claude Code，Buddy 的 mod 会把宠物放到输入框上方。mod 是能在 Claude Code 里绘制内容的插件。它在 2.1.357 和 2.1.358 版本上试过。在终端里打开 Claude Code 会话，把下面这行输入到它的输入框里，不是输入到你的 shell 里：

```text
/plugin install buddy --marketplace JinyangWang27/buddy
```

mod 会在 `PATH` 和 `~/.cargo/bin/buddy` 寻找程序。如果你的程序在别处，请在 `/config` 里设置它的路径。用 npx 安装的，路径是 `~/.local/bin/buddy`，如果那个文件夹已经在你的 `PATH` 里，就不用设置。

*检查：* 宠物出现在输入框上方。如果只有一行文字，[它会说明原因](recovery.md#the-pet-inside-claude-code-is-only-a-line-of-text)。

## 之后

- [什么都没发生？](recovery.md#no-bottles-appear)这里逐一列出可能的问题。
- [更新](recovery.md#update)程序、桌面宠物和 mod。
- [全部移除](recovery.md#remove-everything)，先从智能体设置里的钩子开始。
