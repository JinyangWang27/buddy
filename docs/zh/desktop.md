# 桌面上的 Buddy

一个透明的小窗口，浮在所有其他窗口之上，里面的宠物和 Claude Code、`buddy watch` 里的是同一只。有会话在等你时，它会招手。点它一下，就会打开最紧急的漂流瓶并跳转到对应的会话，和在 `buddy watch` 里按 Enter 一样。为什么这样设计，见[决策 020](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/020-the-pet-on-the-desktop.md)。

它可以在 macOS 11 或更高版本上运行，在 Linux 上需要 [Hyprland](#on-linux)，[在 Windows 上处于试用阶段](#on-windows)。**第一个带桌面宠物的发行版是 0.3.0**。你可以[直接安装](#install)，也可以[自己构建](https://github.com/JinyangWang27/buddy/blob/main/desktop/README.md#build-and-run)。

## 安装

三个系统都一样，需要 [Node.js](https://nodejs.org) 20 或更高版本：

```sh
npx buddy-pet@latest
```

这会装上宠物；如果你还没有 `buddy`，也会一并装上。更新用同一条命令，在 Mac 上也可以[在菜单里点一下](#updates)。要卸载，运行 `npx buddy-pet@latest remove`。它具体做了什么，见[这里](npm.md)。

### 不用 Node.js

宠物需要同版本或更新的 `buddy`，所以请先[安装它](install.md)，并接入你的智能体。Windows 的命令在下面，两者一起装。`buddy` 版本较旧时，宠物仍能运行，但旧版做不到的事它也做不到：点击之后，终端可能仍留在你正在看的应用后面，菜单也有一部分是灰色的。

这些命令不需要管理员权限。它们把宠物下载到当前文件夹，检查文件是否完整，再放进你的主目录。如果你用 fish shell，请先启动 `sh`。要更新，先从菜单退出宠物，再换上新版本号重新运行这些命令。

**在 macOS 上**，Apple 芯片或 Intel 均可：

```sh
version=0.7.0
name=buddy-desktop-$version-universal-apple-darwin
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/$name.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/$name.tar.gz.sha256"
shasum -a 256 -c "$name.tar.gz.sha256" &&
    tar -xzf "$name.tar.gz" &&
    mkdir -p ~/Applications &&
    rm -rf ~/Applications/Buddy.app &&
    mv "$name/Buddy.app" ~/Applications/ &&
    open ~/Applications/Buddy.app
```

**在 Linux 上**，支持 x86-64 或 64 位 ARM。宠物需要几个系统库。在 Arch Linux 和 Omarchy 上：

```sh
sudo pacman -S --needed webkit2gtk-4.1 gtk-layer-shell libayatana-appindicator xdg-utils
```

在 Ubuntu 24.04 或更高版本上：

```sh
sudo apt install libwebkit2gtk-4.1-0 libgtk-layer-shell0 libayatana-appindicator3-1 xdg-utils
```

然后安装宠物：

```sh
version=0.7.0
name=buddy-desktop-$version-$(uname -m)-unknown-linux-gnu
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/$name.tar.gz"
curl -fLO "https://github.com/JinyangWang27/buddy/releases/download/v$version/$name.tar.gz.sha256"
sha256sum -c "$name.tar.gz.sha256" &&
    tar -xzf "$name.tar.gz" &&
    mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/128x128/apps &&
    install "$name/buddy-desktop" ~/.local/bin/ &&
    cp "$name/buddy-desktop.png" ~/.local/share/icons/hicolor/128x128/apps/ &&
    sed "s|^Exec=|Exec=$HOME/.local/bin/|" "$name/buddy-desktop.desktop" > ~/.local/share/applications/buddy-desktop.desktop
```

从你的启动器里启动它，名字是 Buddy；也可以运行 `~/.local/bin/buddy-desktop`。

**在 Windows 上**，用 PowerShell，需要 x64。这会把 `buddy` 也装上：

```powershell
& {
    $ErrorActionPreference = 'Stop'
    $version = '0.7.0'
    $release = "https://github.com/JinyangWang27/buddy/releases/download/v$version"
    $pet = "$env:LOCALAPPDATA\Programs\buddy-desktop"
    foreach ($name in "buddy-$version-x86_64-pc-windows-msvc", "buddy-desktop-$version-x86_64-pc-windows-msvc") {
        curl.exe -fLO "$release/$name.zip"
        curl.exe -fLO "$release/$name.zip.sha256"
        $sum = (-split (Get-Content "$name.zip.sha256"))[0]
        if ((Get-FileHash "$name.zip").Hash -ne $sum) { throw "$name.zip did not arrive whole" }
        tar.exe -xf "$name.zip"
    }
    New-Item -ItemType Directory -Force "$HOME\.local\bin", $pet | Out-Null
    Copy-Item "buddy-$version-*\buddy.exe" "$HOME\.local\bin\"
    Copy-Item "buddy-desktop-$version-*\buddy-desktop.exe" $pet
    & "$pet\buddy-desktop.exe"
}
```

然后用 `& "$HOME\.local\bin\buddy.exe" connect claude` 接入 Claude Code。这一步需要 Git for Windows。

*检查*：宠物站在主屏幕的右下角，右键点击会打开菜单。如果它是灰色的，把鼠标指向它，它会说明原因。

像上面那样用 `curl` 下载的，启动时系统不会询问。**用浏览器下载的文件会带上标记，系统会先问你**：

- **macOS** 会问一次，是否打开这个来自互联网的应用。打开之前，请先在访达（Finder）里把 `Buddy.app` 移到存放应用程序的文件夹，因为 `Open at login`（登录时打开）会记住它的位置。[从 0.6.0 起，它经过签名和公证](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/031-signing-the-desktop-pet-for-macos.md)。更旧的版本 macOS 会拒绝打开。在你尝试打开之后的大约一小时内，系统设置的“隐私与安全性”里会有 `Open Anyway`（仍要打开）。运行 `xattr -dr com.apple.quarantine ~/Applications/Buddy.app` 效果相同。
- **Windows** 会显示“Windows protected your PC”（Windows 已保护你的电脑），因为宠物在 Windows 上没有签名。先点 `More info`（更多信息），再点 `Run anyway`（仍要运行），就能启动。
- **Smart App Control**（智能应用控制）在一些 Windows 11 电脑上是开启的。不管宠物是怎么下载的，它都会拒绝，而且[不能为单个应用设置例外](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions)。

[CI](https://github.com/JinyangWang27/buddy/blob/main/.github/workflows/desktop-archives.yml) 会用刚构建好的归档文件运行这些命令：在 Apple 芯片和 Intel 的 macOS 上，在纯净的 Arch Linux 和 Ubuntu 里，以及在 Windows Server 上。它不测试用浏览器下载的情况。`npx buddy-pet@latest` 还在一台 Linux 服务器上运行过。[目前](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#install)还没有人反馈过在自己的电脑上安装的结果，哪种装法都没有。

### 卸载

用 npx 安装的，运行 `npx buddy-pet@latest remove`。手动卸载时，如果你在菜单里打开过 `Open at login`，先把它关掉，再选 `Quit Buddy`（退出 Buddy）。然后删除这些文件：

| 系统 | 宠物本身 | 它生成的文件 |
| --- | --- | --- |
| macOS | `~/Applications/Buddy.app` | `~/Library/Application Support`、`~/Library/Caches` 和 `~/Library/WebKit` 里的 `com.github.jinyangwang27.buddy.desktop` |
| Linux | `~/.local/bin/buddy-desktop`、`~/.local/share/applications/buddy-desktop.desktop` 和 `~/.local/share/icons/hicolor/128x128/apps/buddy-desktop.png` | `~/.config` 和 `~/.local/share` 里的 `com.github.jinyangwang27.buddy.desktop` |
| Windows | `%LOCALAPPDATA%\Programs\buddy-desktop` 里的 `buddy-desktop.exe` | `%APPDATA%` 和 `%LOCALAPPDATA%` 里的 `com.github.jinyangwang27.buddy.desktop` |

每一行里的第一个文件夹存放宠物的[设置](#settings)，其余的属于负责绘制它的 WebView。

`buddy`、它的钩子和数据[要另外删除](recovery.md#remove-everything)。

## 它会做什么

| 操作 | 结果 |
| --- | --- |
| 有会话开始等你 | 宠物招手，并用红色显示在等你的会话数。如果之前没有会话在等，它还会跳一下。没有会话在等时，灰色的数字是已完成的会话数。 |
| 会话已经等了五分钟 | 如果没有人打开过它的漂流瓶，会有[一条通知](#reminders) |
| 会话完成，或等级提升 | 它蹲一下，再跳两下，大约一秒。有会话在等或你正在拖动它时除外。 |
| 等级提升 | 它会用十秒钟告诉你；如果跨过了[里程碑](progression.md#a-form)，还会带上里程碑的名字，例如 `Level 30 · First Ascension ready`（30 级 · 第一次飞升就绪）。 |
| 进化就绪 | 它的左上角出现[一颗小星星](#evolve-the-buddy)，菜单的第一项是 `Begin First Ascension`（开始第一次飞升），或者轮到的其他进化。 |
| 你在这里或用 `buddy evolve` [让 Buddy 进化](#evolve-the-buddy) | 一道光从它身上迸发出来，持续一秒半，之后它周围就有了新形态的[特效](#the-effects)。它会用十秒钟显示这次进化的名字。 |
| 等级达到 5、10 或 20 | 它还会告诉你解锁了哪种[大小](#the-size)，例如 `Level 5 · Growth · medium size unlocked`（5 级 · 成长 · 已解锁中号）。在 5 级和 10 级，随等级长大的宠物会立刻换成新的大小。 |
| 时不时 | 大约每 25 到 60 秒，它会伸个懒腰。打盹时、有会话在等时或光标在它身上时除外。 |
| 鼠标指向宠物 | 气泡里会显示最多五个漂流瓶的文字、有多少会话在工作、所有漂流瓶都打开后还有多少会话在等；如果有一部分日志读不了，还会显示 `some logs unread`（部分日志未读取）。 |
| 点击 | 即 `buddy open --raise`：打开最紧急的漂流瓶，跳转到它的窗格，并把终端带到最前面。在 Mac 上，[其他终端](#the-jump-from-the-desktop)会来到最前面，但不会跳转。一分钟内再点一次，就会去下一个在等你的会话。双击算一次点击。[这个漂流瓶带来的 XP](progression.md#where-it-shows) 会从宠物身上升起，例如 `+5 XP`。如果你为那个会话[记过笔记](notes.md#a-note-that-comes-back)，它会显示在漂流瓶的文字下面，例如 `note: check the lock file too`（笔记：也检查一下锁文件），只占一行，不超过气泡的最大宽度。 |
| 拖动 | 移动宠物。拖动时它悬在空中晃荡，落地时会被压扁一下。之后它就留在那块屏幕的那个位置，不管它的气泡或大小怎么变，重启后也一样。那块屏幕不在时，它站在主屏幕的右下角。 |
| 菜单 | 如果有进化就绪，第一项是[下一次进化](#evolve-the-buddy)。接着是名字，[等级](progression.md#where-it-shows)和 XP，在等、已完成和在工作的会话数，[Claude Code 的限额](status-line.md#the-limits-of-claude-code)（如果你设置过），当前画的是哪只宠物以及原因，还有数据目录。再往下是[打开所有已完成的](#open-all-finished-bottles)、[记笔记](#take-a-note)、[前往会话](#go-to-a-session)、[更换宠物](#change-the-pet)、[形态](#evolve-the-buddy)、[重播](#evolve-the-buddy)、[隐藏](#on-and-off)、[提醒我](#reminders)、大小、[特效](#the-effects)、[在此设备上显示](#on-and-off)、登录时打开、[用快捷键前往下一个会话](#a-key-for-the-next-session)、[从 shell 读取 `BUDDY_HOME`](#settings)、设置、[检查更新](#updates)（宠物、程序和 mod）、重启和退出。 |

如果系统设置了减弱动态效果，宠物就不会晃荡、跳跃或伸懒腰，点击得到的 XP 会显示但不上升，特效只留下光晕，迸发换成一次静止的闪光。宠物仍然会招手。

凡是没有宠物也没有文字的地方，鼠标都会穿透到后面的窗口，特效上也是如此。

靠近屏幕边缘时，气泡和那行文字会移到有空间的一侧，宠物留在原地。

如果 `buddy frames` 结束了，或者发来了应用读不懂的内容，宠物会变灰，鼠标指向它时会说明原因。应用会在一秒后重新启动它，之后每次等待的时间翻倍，最长一分钟。宠物一动不动并不是故障：数据流只写出有变化的部分。

## 提醒

如果这台设备上的某个会话已经等了五分钟，还没有人打开它的漂流瓶，宠物会发一条系统通知，内容是漂流瓶里的文字。点击通知会前往那个会话，和从[菜单](#go-to-a-session)前往一样。菜单里的 `Remind me`（提醒我）可以把时间改成 2 分钟或 15 分钟，或者从不提醒。为什么这样设计，见[决策 032](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/032-reminding-of-a-session-that-waits.md)。

- **每次等待只提醒一次**。会话继续运行后又来问你，算新的一次。已完成的会话从不提醒。
- **只提醒这台设备上的会话**，这样几台互相[同步](sync.md)的设备不会都来提醒同一个会话。没有装宠物的设备上的会话，不会有提醒。
- **早已等够时间的不提醒**：如果你启动宠物或改选时间时，会话已经等了那么久，就不会提醒。
- **宠物隐藏或关闭时，它保持安静**。等它回来，会提醒仍在等你的会话。
- **批准之后，提醒可能不准**。会话在[工具执行完之前](agents.md#known-limits-of-codex)都算在等你。所以你批准的构建如果超过五分钟，也会带来一条提醒。
- **macOS 会问一次**是否允许 Buddy 显示通知，时间是宠物第一次启动时。如果你当时拒绝了，可以在系统设置的“通知”里允许，声音也在那里关。用 `cargo run` 启动的，没有通知。
- 在 Linux 上，需要有通知服务在运行，例如 mako 或 dunst。**在 Windows 上还没有通知**，菜单里也没有 `Remind me`。
- **通知不会撤回**，即使会话在此期间已经继续运行。这时点击它，会告诉你这一点。通知里有项目名、设备名和[会话名](agents.md#name-your-sessions)；如果你的系统在锁屏上显示通知，那里也看得到。
- `buddy` 的版本早于这项功能时，没有提醒。

## 前往会话

点击宠物会打开最紧急的会话。菜单里的 `Go to session`（前往会话）最多列出五个：先是在等你的，等得最久的在最前面，然后是已完成的。点其中一个，就会用 `buddy open --id` 打开它并跳转过去。如果它在此期间已经继续运行，宠物会告诉你，不会去打开别的会话。宠物隐藏时，由一个窗口来告诉你。

在指针处打开的菜单，打开期间列表保持不变。从图标打开的菜单，在你看的时候可能会变，从第一个有差异的会话往下都可能变。如果 `buddy` 的数据流里没有 `sessions`，这一项是灰色的；没有这样的会话时也是灰色的。

## 前往下一个会话的快捷键

菜单里的 `Next session with ⌃⇧⌘B`（用 ⌃⇧⌘B 前往下一个会话）会启用一个快捷键。在任何应用里按下它，都相当于点一下宠物：前往下一个在等你的会话；一分钟内再按一次，就去再下一个。间隔不到半秒的两次快捷键算一次，和双击一样。在等你的会话的漂流瓶都打开之后，它也会打开已完成会话的漂流瓶，点击也是这样。

**你不打开，它就是关闭的**，因为宠物占用的快捷键，其他所有应用都用不了。它不需要任何权限。

- **在 Mac 上**，是 Control、Shift、Command 加 B。在 Windows 上是 `Ctrl+Alt+Shift+B`，菜单里也这样写。
- **要换一个快捷键**，在[设置](#settings)里设置 `shortcut`，例如 `"Ctrl+Alt+J"`，再选 `Restart`（重启）。先写 Ctrl、Alt、Shift、Cmd 或 Win，再写一个字母、数字、F1 到 F20、Space、方向键（`Up`、`Down`、`Left`、`Right`）、`Home`、`End`、`PageUp` 或 `PageDown`。字母和数字必须搭配 Ctrl 或 Cmd，只有 F1 到 F20 可以单独使用，这样不会妨碍你打字。在 Mac 上，字母指的是它在美式键盘上的位置。在 Windows 上，有些键盘用 Ctrl 加 Alt 输入字符，例如德语键盘上加 Q 是 `@`，请避开这些组合。
- **如果快捷键不起作用**，例如被另一个应用独占了，菜单和宠物旁边的一行文字会告诉你，并说明原因。每次 `Restart` 之后，以及你把它关掉再打开时，宠物都会重试。在 Mac 上，并非每个应用都会独占：如果对方允许共用，宠物也能收到这个快捷键，就不会说什么。macOS 自己使用的快捷键，可能会分给宠物，却仍然传不到它那里，这时按下去什么也不会发生。
- **宠物隐藏时它也有效**，用 `buddy desktop off` 关闭时也一样，只要应用还开着。这时如果没有会话在等，或者跳转失败，会有一个窗口告诉你。

[在 Linux 上](#on-linux)，快捷键由你的桌面来绑定。

## 打开所有已完成的漂流瓶

菜单里的 `Open all finished`（打开所有已完成的）会用 `buddy open --finished` 打开每个已完成会话的漂流瓶，包括你所有设备上的。它不会前往任何会话。宠物会告诉你打开了多少个（隐藏时除外），并把它们的 XP 合成一个总数升起来。在等你的会话，漂流瓶会保留，所以你不会漏掉。这个操作不能撤销，但漂流瓶只是消息，会话本身不受影响。

多于一个时，这一项会写明数量，例如 `Open all 8 finished`（打开全部 8 个已完成的）。没有已完成的会话时，它是灰色的。如果 `buddy` 还不支持，宠物会请你更新，什么也不会打开。

## 记笔记

菜单里的 `Take a note…`（记笔记）会打开一个带输入框的小窗口。你在那里输入的内容会通过 `buddy note` 写进[你的笔记文件](notes.md)。选 `General notes`（通用笔记）时，它不属于任何会话，也不会在别处显示。在输入框下面的 `For:`（记给）里选一个 Claude Code 会话，笔记还会随该会话的下一个漂流瓶再次出现。

- **Enter 保存，Shift+Enter 换行，Esc 关闭窗口**。之后你会回到之前所在的应用。
- **`For:` 列出这台设备上的会话**：在等你的、在工作的、已完成的和空闲的，并写明各自此刻在做什么。没有会话，或者 `buddy` 版本较旧时，它只有 `General notes` 一项。每保存一条笔记，它就回到 `General notes`。还没收到过提示词（包括恢复之后还没收到），或三天没有消息的会话[不在列表里](notes.md#list-the-sessions)。按 Tab 可以移到列表，在列表里按 Enter 不会保存。
- **窗口在宠物旁边打开**；宠物隐藏或关闭时，则在主屏幕上打开。再选一次这一项，会把它带到最前面。永远不会有第二个。
- **保存之后**，窗口关闭，宠物会告诉你。宠物隐藏或关闭时，只有窗口关闭。
- **如果笔记无法保存**，窗口会留着，你的文字也在，并说明原因。
- **如果没有保存就关闭窗口**，下次打开时文字和你选的会话都还在，直到 Buddy 退出。如果那个会话已经不在列表里，会显示 `not active now`（现在不活跃），笔记仍然会为它保留。在 Mac 上，在窗口里按 `Cmd+Q` 也会退出 Buddy，宠物也随之消失。更新和崩溃同样会丢失文字，因为它不会存在别的地方。菜单里的 `Restart`（重启）会保留它。

宠物自己从不抢走键盘焦点，只有这个窗口会。详见[笔记](notes.md#from-the-desktop-pet)。

## 更换宠物

宠物画的是 `buddy frames` 在不带 `--pet` 和 `--species` 时画的内容，所以和 `buddy watch` 里的一样。每个物种有[三种外观](evolution.md#the-art-of-the-species)，由当前画的形态决定：Buddy 已经进化到的形态，或者[你选的形态](evolution.md#choose-a-form)。菜单里的 `Change pet`（更换宠物）会列出所有物种和[你自己的宠物](claude-code.md#your-own-pet)，当前画的那只带有标记。它运行的是 [`buddy look`](claude-code.md#one-look-for-every-view)，所以**这台设备上的每个视图都会跟着变**，宠物自己不另存选择。如果你自己的宠物读不出来，宠物会说明原因，什么都不会变。

- 要回到完全没有选择的状态，在终端里运行 `buddy look --reset`。
- 如果你有好几只自己的宠物，却没有选定一只，菜单会说明为什么画的是物种。
- 有哪些可选、标记在哪一个，每分钟重新查询一次。光标移到宠物上时也会查询；除 Linux 外，移到菜单图标上时也会。
- 如果 `buddy` 的 `buddy status --json` 里没有 `looks`，这一项是灰色的。
- **菜单的图标显示同一只宠物**，并随它一起变，物种换了外观时也会变。不管宠物在做什么，图标都不动；宠物隐藏时，图标也还在。在 `buddy frames` 说明宠物的样子之前，图标是应用自带的幼苗。如果 `buddy` 的数据流里没有 `still`，图标就不会跟着宠物变。应用本身在访达和启动器里始终是幼苗图标。

## 大小

**新宠物是小号，会随[等级](progression.md#level)长大**。5 级解锁中号，10 级解锁大号，20 级解锁小号到大号之间的任意大小。如果解锁时宠物正在运行，它会告诉你，并在 5 级和 10 级时换成新的大小。菜单里的 `Size`（大小）列出这些选项，未解锁的是灰色，并标出所需等级。

- **要设成任意大小**，在那里选 `Any size…`（任意大小…）。然后向上拖动宠物把它变大，向下拖动把它变小，合适时松手。只点一下则保持不变。它的脚留在原地，靠近屏幕边缘时除外：那时它会先为最大的大小腾出空间。你自己的宠物可以平滑缩放。物种按整数像素绘制，所以在 Retina 屏幕上有九种大小，在 100 % 缩放的屏幕上有五种。
- **要保持现在的大小**，在那里关掉 `Grow with the level`（随等级长大）。选择另一种大小也会关掉它。之后升级仍会解锁新的大小，但宠物保持不变。
- **如果你看不清小宠物**，可以一次解锁所有大小：选 `Edit settings…`（编辑设置…），把 `"all_sizes": false` 这一行改成 `"all_sizes": true`，保存文件，再选 `Restart`。然后在菜单里选择大小。
- **如果你在大小需要解锁之前就有了宠物**，它会保留原来的大小，更小的也都可用，更大的随等级解锁。除非你选 `Grow with the level`，否则它不会自己长大。
- **解锁过的会一直保留**，等级下降也一样。解锁只对这台设备有效。在另一台设备上，新宠物从小号开始，等[同步](sync.md)把日志带过来后，就会变成应有的大小。

为什么这样设计，见[决策 033](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/033-sizes-by-level.md)。

## 让 Buddy 进化

从 10 级起，有些等级会让[一次进化](evolution.md#ready-and-evolved)就绪。进化不会自动播放，要由你来开始。

- **宠物左上角的小星星**表示有进化就绪。[幼年宠物的星星也离它很近](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#where-the-star-and-the-number-stand)，会话数也是如此。在 macOS 11.0 到 11.2 上，两者都留在图片的角上，因为那里的 WebView 没法把它们往里移。星星不会动，关掉特效后也还在，点击会穿透它。
- **`Begin <milestone>`**（开始某个里程碑）这时是菜单的第一项，例如 `Begin Evolution`（开始进化）。点它会运行 `buddy evolve`，并指定这一项代表的形态。如果有几次进化就绪，每次都要单独点一下。所以一次点击只会执行它写明的那一步；如果已经没有可做的，宠物会说明原因。
- **迸发**会立刻播放，即使有会话在等，因为这是你要求的。会话数照常显示。在这台设备的终端里运行 `buddy evolve` 也会播放。[同步](sync.md)从另一台设备带来的进化只改变形态。特效关闭时，宠物只说出名字。
- **宠物隐藏或变灰时**，这一项也是灰色的，因为你看不到进化的过程。
- **菜单里的 `Form`**（形态）让宠物显示已经进化到的某个形态。最上面的 `Latest`（最新）会跟随每次进化。标记在你选的那一项上。Buddy 还没有进化到的形态是灰色的，旁边标着等级或 `(ready)`（就绪）。它运行的是 [`buddy look --form`](evolution.md#choose-a-form)，所以这台设备上的每个视图都会跟着变。如果你在选了另一个形态时让 Buddy 进化，迸发会围绕那个形态播放，形态保持不变。如果 `buddy` 还不支持，这个子菜单是灰色的。
- **菜单里的 `Play again`**（重播）列出 Buddy 经历过的进化，最高的在最前面。点一下会[再播放一次](evolution.md#play-it-again)：先是进化前的外观，然后是迸发，再是进化后的外观和名字，持续十秒。之后宠物恢复原样。这不会写入任何内容，其他视图也不会显示。你自己触发一次进化、换宠物或形态、隐藏宠物，都会让重播立刻结束。没有经历过进化时，宠物隐藏或变灰时，以及 `buddy` 还不支持时，这个子菜单是灰色的。
- **点击宠物**仍然是打开最紧急的漂流瓶。
- **`buddy` 版本较旧时**，既没有星星，也没有这一项。

## 特效

Buddy [进化](evolution.md#evolve)之后（等级从 10 级起允许进化），宠物周围会有光晕；后面的进化还会带来上升的光缕和光点。它们随[形态](evolution.md#the-forms)增强，强度和颜色由数据流给出。它们看起来和 `buddy watch` 里的一样，你自己的宠物也是如此，只有[接近白色](evolution.md#the-effects)的颜色例外。特效画在宠物后面，就在它跳跃时用到的那块空间里。它们在脚的周围也会合拢，而 `buddy watch` 在那里什么都不画。窗口为此留出了空间，这部分可能伸到屏幕边缘之外或程序坞（Dock）后面，所以宠物站的位置和没有特效时一样低。

- **菜单里的 `Effects`**（特效）可以关闭和打开它们。它运行的是 [`buddy look --effects`](claude-code.md#one-look-for-every-view)，所以 `buddy watch` 会跟着变，应用自己不另存设置。如果你是在终端里改的，菜单里的标记会在一分钟内跟上，或者在光标移到宠物上时跟上。
- **浅色边缘之外，还有一圈淡淡的阴影，取形态的颜色**，这样光晕在浅色背景上也看得见。`glint` 的颜色接近白色，所以它的阴影是浅灰色。`buddy watch` 没有这圈阴影，Legendary 也不需要。
- **有会话在等或宠物打盹时**，只留下光晕；如果你正好在这时让 Buddy 进化，还会有[迸发](#evolve-the-buddy)。
- **`buddy` 版本较旧时**，没有特效，这一项是灰色的。

## 开与关

应用开着时，`buddy desktop off` 会在这台设备上隐藏宠物，`buddy desktop on` 让它重新显示。菜单里的 `Show on this device`（在此设备上显示）运行的是同样的命令。如果你在宠物关闭时打开应用，它会问你要不要打开宠物；登录时自动启动则不会问。如果 `buddy` 的版本早于 `buddy desktop`，`Show on this device` 是灰色的，宠物总是显示。

菜单里的 `Hide`（隐藏）是应用自己的功能，不会动这个开关：它把宠物隐藏 30 分钟、1 小时或 2 小时，到时间宠物会自己回来，即使电脑在此期间睡眠过。那里的 `Show now`（立即显示）可以提前结束隐藏，再次打开应用也可以。

## 更新

菜单里的 `Check for updates…`（检查更新…）会更新宠物、程序 `buddy` 和 [Claude Code 里的 mod](claude-code.md#update-the-mod)。它向 GitHub 查询最新的发行版，向 Claude Code 查询有没有安装 mod，然后列出它会更新什么。**只有你点它时才会查询，在你选择 `Update`（更新）之前什么都不会更新**。GitHub 不会得知你或你的会话的任何信息。

**Mac 上的宠物**：它会下载新版本，检查它是否由同一位开发者签名并经过 Apple 公证，然后替换自己，片刻后回来。如果出了任何问题，宠物会告诉你，原来的应用会保留或恢复。

**程序**由当初安装它的工具来更新，期间你可以照常使用宠物：

| 你的 `buddy` | 点击之后 |
| --- | --- |
| 在 `~/.local/bin` 里，也就是 npx 放它的地方 | 在 Mac 上，它和宠物一起更新。 |
| 来自 cargo | `cargo install` 会编译新版本，需要几分钟。用 `--git` 或 `--path` 安装的，也会被它替换。 |
| 来自 Homebrew | 运行 `brew upgrade buddy`。Homebrew 要在发布一段时间之后才有新版本。在那之前，宠物会说它仍是旧版本。 |
| 在其他任何地方，或者是指向你自己构建的程序的链接 | 宠物会告诉你它版本较旧、该怎么更新，但不会动它。它仍会提供更新 mod。 |

- **mod** 只有在为你这个用户安装时才会更新，只为某个项目安装的不会。更新之后，在已打开的会话里输入 `/reload-plugins`。更新的是 Claude Code 默认配置目录里的那一个；如果启动宠物时设置了 `CLAUDE_CONFIG_DIR`，就是那个目录里的。其他目录请用[那些命令](claude-code.md#update-the-mod)。没有办法知道 mod 是不是旧的。所以当其他部分都是最新时，宠物会这样告诉你，并提供 `Update the mod`（更新 mod）。
- **如果其中一个失败**，其他的会继续。宠物会说明原因，`Copy the command`（复制命令）会给你要输入的命令。
- **如果你在此期间退出宠物**，cargo 会停下来，旧程序保留不变。Homebrew 和 Claude Code 会做完已经开始的步骤。再点一次，就会更新剩下的部分。
- **在 Linux 和 Windows 上**，宠物不能替换自己。`Copy the command` 会把 `npx buddy-pet@latest` 放进剪贴板，粘贴到终端里运行即可。发布后的几分钟内，它装上的可能仍是上一个版本。宠物是最新版本之后，再点一次，就会像在 Mac 上那样更新程序和 mod。
- **在 Linux 上用 Homebrew 时**，之后要再运行一次 `buddy connect`，因为钩子里写的是某一个版本的文件夹。
- **在 Windows 上**，正在运行的程序不能被替换，所以宠物会告诉你 cargo 的命令。只有当 Claude Code 是 `claude.exe` 时，它才找得到 mod，从 npm 安装的不行。
- **npx 的命令也适用于**你自己构建的应用，以及你直接从下载文件夹打开的应用，macOS 不允许后者修改自己。npx 会把宠物放进 `~/Applications`，所以别处的副本请删掉。
- **刚发布时**，文件最多可能要等一小时才齐全。这时宠物会告诉你。
- 这需要 `curl`，macOS 和 Windows 都自带。

第一个带这项功能的发行版是 0.6.0。要从更旧的版本升级上来，再运行一次 `npx buddy-pet@latest`。在 0.7.0 及更早版本里，点击只会更新宠物和 `~/.local/bin` 里的 `buddy`。宠物怎么判断新版本是真的，见[决策 034](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/034-updates-on-a-click.md)；其他部分会向谁查询，见[决策 043](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/043-one-click-for-all-three.md)。

## 在 Linux 上

它需要支持 `wlr-layer-shell` 协议的 Wayland 合成器，桌面栏和启动器就是靠这个协议浮在窗口之上的。它在 [Hyprland](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#the-pet-on-the-desktop) 里试过。其他一些合成器也有这个协议：在 Sway 里只在没有屏幕的情况下试过，在 KDE Plasma 里完全没试过。**在 GNOME 和 X11 上，应用会说明它无法在那里浮动，然后退出**。`buddy watch` 在任何终端里都能显示同一只宠物。

要构建它，你需要 Rust 1.97 或更高版本。除了[运行所需的库](#install)，在 Arch Linux 和 Omarchy 上还需要 `base-devel`；在 Ubuntu 24.04 或更高版本上，需要 `build-essential`、`pkg-config`、`libwebkit2gtk-4.1-dev` 和 `libgtk-layer-shell-dev`。在[仓库](https://github.com/JinyangWang27/buddy)的 `desktop/` 文件夹里运行：

```sh
cargo build --release -p buddy-desktop
target/release/buddy-desktop
```

不管你是怎么得到它的，都要在 Hyprland 里面启动：从启动器、终端或 Hyprland 的配置里都行。上面表格里的内容在这里同样适用，区别如下：

- **菜单**通过右键点击宠物打开。如果你的桌面栏有托盘，托盘里也有菜单。Hyprland 本身没有托盘。如果宠物被隐藏了，再启动一次应用就能让它回来。菜单打开时，宠物站着不动。
- **主屏幕**是合成器报告的第一块屏幕，因为 Wayland 没有主屏幕的概念。在你拖动宠物之前，以及它所在的屏幕不在时，它都站在那里。它不会为你的桌面栏留出空间。
- **点击从不抢走键盘焦点**，你正在输入的窗口不受影响。只有[记笔记](#take-a-note)的窗口会。
- **记笔记的窗口**在哪里打开由合成器决定，因为 Wayland 不让应用自己摆放窗口。Hyprland 很可能会像对待其他窗口一样把它平铺，这一点还没有人试过。你可以为标题 `Take a note` 写一条规则，让它浮动。
- **在空的工作区里，一次拖动横向只能移动大约 200 点**。那里没有窗口，Hyprland 会在宠物自己的 surface 边缘结束拖动。宠物停在到达的位置，再拖一次就行。
- **宠物会显示在全屏窗口之上**。只要宠物在那台显示器上，Hyprland 就不能把全屏窗口直接送到屏幕，这对游戏有影响。菜单里的 `Hide` 可以解决。
- **`Open at login`** 会写入 `~/.config/autostart/Buddy.desktop`。Hyprland 自己不读取那个文件夹。如果你的桌面会话也不读取，就在 Hyprland 的配置里用 `--at-login` 启动应用，例如 `exec-once = ~/.local/bin/buddy-desktop --at-login`。
- **菜单里没有[前往下一个会话的快捷键](#a-key-for-the-next-session)**，因为 Wayland 不让应用拿到别的应用的快捷键。请在 Hyprland 的配置里绑定一个，例如 `bind = SUPER CTRL, B, exec, ~/.local/bin/buddy-desktop --next`。它会让已经打开的宠物去跳转；如果没有打开的，就启动一个，再按一次才会前往会话。
- **跳转**对 tmux 有效，和在 macOS 上一样，也支持 [Hyprland 里的 Ghostty 1.4 或更高版本](jump.md#ghostty-on-hyprland)。Rex 和 cmux 只在 macOS 上试过。在其他任何终端里，宠物显示漂流瓶的文字。

## 设置

`Edit settings…` 会打开应用文件夹里的 `settings.json`。这个文件夹是 `~/Library/Application Support/com.github.jinyangwang27.buddy.desktop/`，在 Linux 上是 `~/.config/com.github.jinyangwang27.buddy.desktop/`。改完后选 `Restart`。如果文件读不了，宠物会告诉你，而且绝不会覆盖它：这时你在菜单里的改动只保留到退出为止。宠物站的位置记在旁边的 `position.json` 里。这两个文件的内容都不会进入 Buddy 的数据目录，也不会同步。如果你用 `chmod` 禁止电脑上的其他用户访问其中某个文件，宠物写入之后它仍然如此。

| 字段 | 含义 |
| --- | --- |
| `buddy` | `buddy` 的路径。如果它不在 `PATH` 上，不在 `~/.cargo/bin` 或 `~/.local/bin` 里，也不在 Homebrew 放它的地方（`/opt/homebrew/bin`、`/usr/local/bin` 或 `/home/linuxbrew/.linuxbrew/bin`），就需要设置 |
| `buddy_home` | 数据目录，作为 `BUDDY_HOME` 传下去。如果你的 shell 设置了 `BUDDY_HOME`，就要设置它：从访达打开的应用看不到这个变量，读取的数据目录会和你的钩子写入的不同。菜单里的 `Read BUDDY_HOME from your shell`（从 shell 读取 BUDDY_HOME）会替你填好：它像终端那样启动一次你的 shell，并加载 `.zshrc` 或 `.bashrc`。 |
| `all_sizes` | `true` 会在任何等级解锁[所有大小](#the-size)。适合看不清小宠物的人。 |
| `unlocked`、`grows` | 由宠物维护：[等级已经解锁了什么](#the-size)，以及它是否自己长大。未解锁的 `size` 不算数；在解锁“任意大小”之前，`height` 也不算数。 |
| `height` | 由宠物维护：你用 `Any size…` 设定的高度，从 64 到 128 点。它会取代 `size`。 |
| `rex_client` | 作为 `REX_CLIENT` 传下去，用于连接了多个 Rex 应用的情况 |
| `shortcut` | [前往下一个会话的快捷键](#a-key-for-the-next-session)，不用默认快捷键时设置 |
| `shortcut_on` | 这个快捷键是否启用，和菜单里的一致 |
| `size` | `small`、`medium` 或 `large`：高 64、96 或 128 点 |
| `remind_after` | 多少分钟后[提醒](#reminders)，不写则为 5。从 0 起的任何整数都可以，`0` 表示从不提醒。 |

## 从桌面跳转

每种终端需要什么，见[指南](jump.md)。从桌面跳转时，这些更重要：

- **Rex** 需要在设置里打开 Remote Control。没有打开时，宠物会在你点击后告诉你。
- **cmux** 会拒绝来自它的终端之外的程序，除非你在 cmux 的 Settings > Automation 里打开 Automation 模式。这会允许你的 macOS 用户的所有程序控制 cmux，所以由你决定，Buddy 从不改动它。没有打开时，宠物会显示漂流瓶的文字，并把 cmux 照原样带到最前面。
- **tmux** 会切换它的客户端，但外面是哪个终端并不知道，所以不会把它带到最前面。宠物会把 `/opt/homebrew/bin` 和 `/usr/local/bin` 加进它启动的进程的 `PATH`，所以能找到用 Homebrew 安装的 tmux。
- **Terminal** 需要[你授予权限](jump.md#terminal-and-iterm2)。第一次点击时，macOS 会问是否允许 Buddy 控制 Terminal。这个询问会一直留着，但点击最多只等五秒，所以允许之后请再点一次。没有权限时，Terminal 会照原样来到最前面，宠物也会告诉你。
- **iTerm2** 需要 3.5 或更高版本，不需要权限。
- **Mac 上的其他任何终端**，例如 Wave 或 VS Code 里的终端，会照原样来到最前面。不用终端来运行智能体的应用，例如 WorkBuddy，应该也是这样。Buddy 没法在那里选中标签页或会话。宠物会告诉你，[由你自己去找那个会话](jump.md#other-terminals-on-a-mac)。

## 在 Windows 上

宠物是一样的，上面说的也都适用，区别如下：

- **它的菜单在任务栏的通知区域**，可能藏在那里的箭头后面，右键点击宠物也能打开。宠物在任务栏上没有按钮。
- 宠物会在 `PATH` 上以及 `%USERPROFILE%\.cargo\bin` 和 `%USERPROFILE%\.local\bin` 里寻找 `buddy`。设置在 `%APPDATA%\com.github.jinyangwang27.buddy.desktop\` 里。
- **还没有[提醒](#reminders)**。
- **菜单里没有 `Read BUDDY_HOME from your shell`**，因为应用得到的用户变量和终端一样。如果只有 PowerShell 或 Git Bash 的配置文件设置了 `BUDDY_HOME`，请在设置里填写 `buddy_home`。
- **点击会跳转到会话的标签页**（在 [Windows Terminal](jump.md#windows-terminal) 里），或者跳转到它的控制台窗口。如果 Buddy 分不清是哪个标签页，会把它的窗口带到最前面，并在气泡里说明。在其他终端里的会话，例如 VS Code 的终端，没有窗格。
- **WSL 里的会话不会显示**。它的钩子写入 WSL 里的数据目录，而宠物读取的是 Windows 的数据目录。
- 宠物需要 Microsoft 的 WebView2，Windows 11 和较新的 Windows 10 都自带。

Buddy 本身在 Windows 上能做什么，见[架构](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#windows)。它用于 Claude Code 的钩子需要 Git for Windows，其他智能体目前还不能接入。
