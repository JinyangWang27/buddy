# 同步

**目前只有一种传输方式：git 仓库。设置一次，之后 Buddy 自动同步**。测试覆盖的是同一块磁盘上的两台设备和一个仓库。两台真实设备也[同步成功过](https://github.com/JinyangWang27/buddy/blob/main/docs/tried-live.md#sync)。

## 用 GitHub 设置

从 0.4.0 版起，一条命令就能完成，每台设备上都一样：

```sh
buddy sync setup
```

它使用 [GitHub 自己的程序](https://cli.github.com) `gh` 和其中已登录的账号，查找该账号的仓库 `buddy-events`。

| 它找到 | 结果 |
| --- | --- |
| 没有这个仓库 | 先询问，然后创建一个私有仓库并与它同步。这就是第一台设备。 |
| 一个私有仓库，是空的、存有 Buddy 的日志，或只有[它的默认分支](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#the-default-branch) | 告诉你有几台设备的日志在那里，询问，然后与它同步 |
| 仓库不是私有的、存有别的内容，或已改名、换了所有者 | 拒绝，不做任何改动。如果它是私有的，而你仍要用它，可以用 [`buddy sync git`](#use-a-git-repository)。 |
| 没有 `gh`，或其中没有登录 | 写出步骤，包括用 `gh` 的和手动的，并以退出码 1 结束 |
| 这台设备已经设置过同步 | 告诉你同步的是哪个仓库，并同步一次。这时既不询问，也不需要 `gh`。 |

询问之前，它会说明仓库里能看到什么。只有 `y` 或 `yes` 算同意。`--yes` 表示预先同意；没有终端时，不带它就什么都不会做。Buddy 只在这里检查仓库是否私有，之后不再检查，用 `buddy sync git` 时也不检查。

**如果你已有一台设备在和另一个名称的仓库同步**，其他设备也用那个仓库，命令是 [`buddy sync git`](#use-a-git-repository)。`buddy sync setup` 找不到它，会再建一个，这样两组设备就互相看不见了。

**在第二台设备上，先运行它，再孵化**。这样你的 Buddy 会随第一次同步到来。如果你已经在那里孵化了，两台设备上都[以较早的 Buddy 为准](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/011-identity-from-the-event-logs.md)。

**`gh` 只负责查找和创建仓库**。同步本身走的是 [git 仓库](#use-a-git-repository)那一套，所以 git 需要自己的登录。地址采用 `gh` 所设的类型，`https://` 或 ssh。`gh auth login` 通常会把 git 也设置好。如果 git 进不去，命令会告诉你。这时仓库已经建好，也已记住，所以照提示做，然后再运行一次 `buddy sync setup`：

- 用 `https://` 时，`gh auth setup-git` 让 git 使用 `gh` 的登录。它会改动你的 git 设置，所以 Buddy 把这一步留给你。
- 用 ssh 时，`ssh -T git@github.com` 可以看出 GitHub 是否认识这台设备的密钥。

如果仓库已经没了，或者选错了，先运行 `buddy sync off`。之后命令会重新查找。

**如果 GitHub 拒绝创建仓库**，通常是因为已有一个同名仓库，而 `gh` 的登录无权看到它。`gh auth refresh -s repo` 可以让它看到你的私有仓库。

`GH_TOKEN` 或类似变量里的 `gh` 登录不算数，原因见[下文](#use-a-git-repository)。

## 使用 git 仓库

创建一个空的私有仓库，比如在 GitHub 上。它必须允许对 `device/*` [强制推送](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#if-the-host-refuses-the-forced-push)，新仓库通常都允许。然后在每台设备上运行：

```sh
buddy sync git git@github.com:you/buddy-events.git
```

它会记住仓库并同步。第一台发送内容的设备还会给空仓库建立[默认分支](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#the-default-branch)。从此 Buddy [自动同步](#syncing-by-itself)。其余的事用这些命令：

| 命令 | 作用 |
| --- | --- |
| `buddy sync setup` | 查找或创建 [GitHub 上的仓库](#set-it-up-with-github)并使用它 |
| `buddy sync status` | 显示[同步的状况](#what-buddy-sync-status-shows) |
| `buddy sync` | 立即同步。接收其他设备的日志，发送这台设备的日志，并用一行说明结果 |
| `buddy sync git <URL>` | 改用另一个仓库，并忘掉从旧仓库获取的内容。地址不变时，重新构建本地仓库。 |
| `buddy sync restore` | 把这台设备的日志中仓库有而设备缺少的部分[取回来](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-lost-something)，然后同步。如果差异不止这些，会[先询问](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#before-something-is-replaced)，所以脚本里需要 `--yes`。 |
| `buddy sync keep` | 用这里的日志[替换](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#keep-the-log-of-this-device)仓库里这台设备的日志。总是先询问。 |
| `buddy sync off` | 忘掉仓库。已收到的日志留在设备上，仓库保持原样。 |

Buddy 运行的是你自己的 `git`（2.31 或更高版本），使用你的凭据助手和 ssh 设置。git 本身不会询问密码，既不在终端里问，也不会弹出 askpass 程序的窗口。没有访问权限，同步就会失败，所以请先设置好。另外两者仍可能询问。凭据助手可以打开自己的窗口。`ssh` 不会打开窗口（从 OpenSSH 8.4 起），但可能在终端里询问密钥的口令，或问你是否信任某台主机，直到[超时](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#the-git-transport)。用 ssh agent 并让主机成为已知主机，就能避免。地址可以是 `https://`、`ssh://`、`user@host:path`、`file://` 或本地路径。

同步以设备的身份登录，从哪个会话发起都一样。因此，只存在于某个终端或智能体会话环境变量里的登录不会传给 git：`GH_TOKEN`、`GITHUB_TOKEN`、`GH_ENTERPRISE_TOKEN` 和 `GITHUB_ENTERPRISE_TOKEN`。`gh` 的凭据助手会优先用这些变量，从这样的会话发起同步，登录的账号就可能无权看到仓库，而 GitHub 会报告“not found”（找不到）。如果你只有这种变量里的登录，请改用 ssh 地址，或用 `gh auth login` 或其他凭据助手保存一个登录。

这些命令失败时，在 stderr 输出一行，退出码为 1。这一行之前可能还有几行，说明哪些日志被跳过。`buddy sync status` 即使[以 1 结束](#what-buddy-sync-status-shows)，也把回答写到 stdout。如果其他设备的某份日志被拒绝，`buddy sync` 会在 stderr 写出是哪一份和原因，[其余的照常同步](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-is-skipped)。

## 自动同步

没有服务，也不安装任何东西。钩子（hook）负责发送，视图负责接收。理由见[决策 008](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/008-who-runs-sync.md)。

- **发送**：钩子记录了事件，用 `buddy open` 或在 `buddy watch` 里打开了漂流瓶，Buddy 孵化、改名、更换物种或进化，或者 [`buddy tokens`](tokens.md#a-lifetime-of-tokens) 存下某一天的用量时，Buddy 会在后台启动一次同步。钩子不等它，也不会因它而失败。
- **接收**：`buddy watch` 或 `buddy frames` 运行期间，距上次同步满 30 秒就启动一次新的。一台设备上的所有视图共用一份上次同步的记录，所以十个 Claude Code 会话的同步次数和一个一样多。没有视图时，在这台设备发送内容之前，什么都不会获取。每次同步都既发送又接收。

| 间隔 | 时长 |
| --- | --- |
| 新事件的第一次同步之前 | 没有，或下一行间隔的剩余时间 |
| 一次同步与为新事件进行的下一次同步之间 | 3 秒 |
| 视图运行期间，两次同步之间 | 30 秒 |
| 失败之后 | 30 秒，之后每次加倍，最长 10 分钟 |

后台同步是同一个程序以一个隐藏命令再运行一次。它不占用钩子的任何管道，不输出任何内容，也没有终端。所以 git 和 ssh 都不会在你工作时突然问你什么。需要回答的操作会直接失败，原因可以在状态里看到。凭据助手仍可能打开自己的窗口。

**一次只有一个**：请求就是一个空文件 `sync.wanted`。同步在读日志之前先删掉它，所以之后记录的事件会再次发出请求。一次同步期间无论有多少请求，后面都只再同步一次。由一个后台进程持有 `sync-background.lock`，处理所有请求。期间启动的其他进程会立即结束。

**没有网络时**：事件照常记录，请求也一直保留。后台进程按失败后的间隔等待并重试，总共约 15 分钟。间隔一旦达到 10 分钟，它就结束。此后，下一个事件或打开着的视图会再试，但要等间隔过去。手动同步从不等待间隔；如果它失败，间隔从头算起。它没能发送的事件会在后台重试。如果你中断它，仍以上一次的结果为准。

**如果后台进程被杀掉**：进程被立即终止，或机器重启时，正在处理的请求就丢了。那时没有任何程序在运行，无法记住它，所以也没有为这种情况保存什么。这台设备上的下一个事件或下一个打开的视图会发送整份日志，那个事件也随之发出。

### `buddy sync status` 显示什么

```text
Sync is set up with github.com:you/buddy-events.git.
It last worked 12m ago.
The latest attempt failed 1m ago: git fetch failed: Could not resolve host: github.com
```

最后一行只在最近一次尝试失败时出现。显示的地址不含登录信息。如果这台设备的日志[丢了内容](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-lost-something)，或者副本[不是它发送的那份](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-copy-that-is-not-what-this-device-sent)，会多出一行；[要到下次同步才能确定](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#between-two-syncs)时也会。这一行与 `buddy status`、`buddy hatch`、`buddy rename`、`buddy species` 和 `buddy evolve` 依据同一份记录，所以说法从不矛盾。如果上次同步扣下了日志没有发送，这一行写的是日志 `was not sent`（未发送），否则写它 `needs attention`（需要处理）。每有一份日志[因这台设备上的故障被跳过](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-is-skipped)，就再多一行。如果同步已设置、最近一次尝试成功或还没有尝试过，并且以上几种行都没有出现，退出码是 0，否则是 1。如果上次同步扣下了日志，但现在已经什么都不缺，会有一行说明，退出码是 0。如果 `buddy status` 提到了[被重写的日志](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-was-rewritten)，最后会有一行指向那里。这不是故障，不影响退出码。因仓库中的内容而被拒绝的日志在这里不提，只有 `buddy sync` 会提。

## 同步哪些内容

只有[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)中 `events/` 里日志的副本。每台设备在那里写一个文件，以自己的设备 ID 命名。绝不要同步整个数据目录。里面有设备 ID，两台设备如果 ID 相同，就会写同一个文件。里面还有：设备名称，它只通过[事件](#labels)传到其他设备；仓库的地址；最近几次同步的记录；以及这台设备各会话所在的终端窗格，它们在别处毫无意义。运行过 [`buddy tokens on`](tokens.md#a-lifetime-of-tokens) 之后，日志里还有你每天用了多少 token。[你给会话起的名称](agents.md#name-your-sessions)也在那里，它们应当留在这台设备上。

## 为什么复制文件是安全的

- 每个文件只有一个写入方，所以不会有冲突的修改。
- 状态是所有文件的并集，与顺序无关。
- 重复的事件 ID 只算一次，所以重复或重叠的副本没有害处。
- 不完整的最后一行会等其余部分到齐。文件被替换或变小时，Buddy 会重新读取。

[合并规则](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/004-event-logs.md#merge-rules)是每种传输方式都依赖的约定。

## 标签

Buddy 从不记录主机名。每台设备另有一个名称，它的事件用 `device_label` 带着这个名称。默认是 `device-` 加上设备 ID 的前四个字符。`buddy device-name <NAME>` 可以改名，`buddy device-name` 会显示它。

在这条规则之前写的日志里仍有主机名。Buddy 不会在设备上重写它们。**因此，每种传输方式都必须遵守一条规则：离开设备的内容，每一行都带当前的设备名称，以前写的行也不例外**。所以，传输方式发送的是这台设备日志的副本，其中的标签已经替换，绝不发送日志本身。`sync` 里的 `exchange` 为所有传输方式生成这份副本。

在设备本地，`buddy watch`、`buddy open` 和 `buddy frames` 显示漂流瓶时也遵守这条规则。这台设备的事件以当前名称显示，不管那一行写的是什么。其他设备的事件以它所带的名称显示。名称每次都重新读取，所以新名称会在你打开下一个漂流瓶时出现，在 Claude Code 里则是一秒之内。

每个会话工作目录的名称仍会随日志一起传送。收到日志的每台设备都能看到，传输服务的提供方也能看到。对于用户自己的私有仓库，这一点可以接受。

## 其他设备不认识的物种

**孵化龙之前，先在每台设备上更新 Buddy**。龙出现之前的版本会跳过这样的孵化：

- 它们会说还没有 Buddy，并显示一株没有名字的幼苗。在那里运行 `buddy hatch` 会孵化出第二只 Buddy。
- **什么都不会丢**。它们照常接收含有龙的日志，既不改动，也不发回。会话、漂流瓶和等级都是对的。
- 更新之后，龙在那里也是 Buddy，因为以最早的孵化为准。后来孵化的第二只 Buddy，以及它得到的任何名字，都不算数。

从有龙的版本起，遇到更高版本才有的物种就不再有这种问题：Buddy 保留名字，[画成一株幼苗](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#the-buddy)，`buddy status` 会说更高的版本可能认识它。

**[后来变成龙](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#another-species)的 Buddy 也没有这种问题**。不认识这一变化的版本会继续显示原来的物种。
