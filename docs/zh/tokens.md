# Token 用量

`buddy tokens` 告诉你，在这台设备上仍保留着的会话里，你的智能体用了多少 token。计数由 [ccusage](https://github.com/ccusage/ccusage) 完成，这个程序要你自己安装。Buddy 找到它，向它查询，检查它的回答，然后显示出来。理由见[决策 041](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/041-tokens-from-ccusage.md)。

- **这不一定是你用过的全部**。智能体会删除旧会话，Claude Code 默认在 30 天后删除，除非你改过设置。删掉的部分不在这里，除非你[让 Buddy 把它存下来](#a-lifetime-of-tokens)。
- **你不开口，就什么都不存**。在运行 [`buddy tokens on`](#a-lifetime-of-tokens) 之前，Buddy 不记录任何计数，每次运行都重新统计。
- **只在你输入命令时运行**。钩子、视图和同步都不会启动 ccusage。
- **token 不带来任何奖励**。[XP](progression.md) 与它无关。

## 准备

安装 ccusage 20.1.0 或更高版本：

```sh
npm install -g ccusage
```

也可以用 `brew install ccusage`。用 `npx` 或 `bunx` 运行它并不会安装它，所以 Buddy 找不到。Buddy 自己不会安装任何东西。

## 显示什么

```console
$ buddy tokens
Tokens in the sessions that your agents still keep, 2026-12-27 to 2027-01-02 (UTC)

                                input   output cache write cache read    total
Claude Code                      9.5K   507.1K        1.2M      41.1M    42.8M
  claude-opus-4-5-20251101       4.8K   261.4K      643.7K      20.7M    21.7M
  claude-sonnet-4-5-20250929     2.6K   139.7K      353.8K      11.2M    11.7M
  claude-haiku-4-5-20251001      2.2K   106.1K      234.0K       9.1M     9.5M
Codex                          279.1K   118.1K           0       7.0M     7.4M
  gpt-5.5                      279.1K   118.1K           0       7.0M     7.4M

All                            288.6K   625.2K        1.2M      48.1M    50.3M
Last 30 days                   288.6K   625.2K        1.2M      48.1M    50.3M
Today                           59.5K    95.3K      179.3K       7.6M     7.9M

Counted by ccusage 20.1.8, offline. Agents delete old sessions, so this can be less than all you ever used. `buddy tokens on` stores each day.
```

- **四类 token 分开列出**，因为从缓存读取的部分占了总数的大头，却最不能说明做了多少工作。
- **总数可能大于四类之和**。有些智能体会统计不属于这四类的 token，例如推理用的 token。这时表格下方会有一行说明有多少。
- **每一天都按 UTC 计算**，和 [XP](progression.md#rule-set-2) 一样。所以 “Today”（今天）可能从你当天的中途开始。“Last 30 days”（最近 30 天）是今天加上之前的 29 天。
- **列出的是 ccusage 认识的智能体**。在 [Buddy 支持的智能体](agents.md)里，有 Claude Code、Codex、GitHub Copilot CLI、Qwen Code 和 Hermes Agent，没有 CodeBuddy Code、WorkBuddy 和 QwenWork。其他的，例如 OpenCode 或 Gemini CLI，也会显示，名称就是 ccusage 用的名称。
- **没有价格**。ccusage 自己会显示估算值。
- **数字的准确程度取决于 ccusage**。Buddy 不读会话，所以无法拿会话来核对。不过，如果 ccusage 警告有内容读不了，或者可能重复计数，这些警告会列在表格下方。并不是每一条它看不懂的记录都会提到，`ccusage daily --debug` 才会全部列出。

## 累计用量

运行 `buddy tokens on` 后，Buddy 会存下每一天的 token，这样智能体删除会话后，总数仍然保留。在此之前它是关闭的。它会先说明读取什么、存储什么、同步什么，然后问你。`--yes` 表示事先同意。接着，它会把智能体仍保留着的、按 UTC 已经结束的每一天都存下来。

从那以后，`buddy tokens` 显示你所有设备上存下的全部内容，再加上这台设备今天的用量：

```console
$ buddy tokens
Tokens on all your devices, 2026-07-14 to 2027-01-02 (UTC)

                                input   output cache write cache read    total
Claude Code                     61.2K     3.4M        8.1M     283.5M   295.1M
  claude-opus-4-5-20251101      61.2K     3.4M        8.1M     283.5M   295.1M

All                             61.2K     3.4M        8.1M     283.5M   295.1M
Last 30 days                     9.5K   507.1K        1.2M      41.1M    42.8M
Today                             640    35.3K       79.3K       2.6M     2.7M

Stored until 2027-01-01. Today is that of this device alone. Counted by ccusage 20.1.8, offline.
```

- **没有什么会自动运行**。你输入 `buddy tokens` 时才会存储。所以要赶在智能体删除会话之前运行它，对 Claude Code 来说，至少每四周一次。
- **`buddy tokens off` 会停止存储**，只对这台设备有效。已经存下的会保留，`buddy tokens` 重新显示智能体仍保留着的内容，并用一行说明存了多少。命令结束后就不会再存任何内容，即使另一个 `buddy tokens` 还在运行。
- **有了[同步](sync.md)，各设备的日子会加在一起**。哪台设备要存自己的用量，就在哪台上打开。没有打开的设备仍会接收其他设备的日子。
- **每一天都要多运行一次 ccusage**，只此一次。会话有 2.5 GB 时，每天大约要半秒，所以第一次可能要一两分钟。如果你中断了它，或者 ccusage 答不出某一天，下次运行会接着来。
- **如果本设备的日志[可能丢了](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-log-that-lost-something)同步仓库里仍有的内容**，或者这份日志读不了，就什么都不存。这时 `buddy tokens` 会说明怎么办。

### 怎么相加

每台设备各自记录：每个智能体、每个已经结束的日子，一份整天的计数。哪些计数进入总数，由三条规则决定：

1. **同一台设备对同一天的多条记录中，以最新版本的 ccusage 为准，其中再取最高的**。只有当新的计数按这条规则会胜出，而且 ccusage 仍能找到当天的全部内容时，才会再记录一次：记录里的每个会话都在，而且没有一个比原来更早结束。所以，新版 ccusage 也可以把某一天改低，而删除会话从不会让它变低。如果 ccusage 不说明某个会话最后活动的时间，就没人知道它是否完整，这一天便只升不降。[存下来时不带会话](#what-stays-an-estimate)的日子也一样，直到新版 ccusage 能分清其中的会话，而且算出的不比原来少。
2. **只要 ccusage 警告它可能把某个智能体的用量算了两遍，这个智能体已记录的日子就不会升高**。即使它只在被问到这一天时才发出警告，也是如此。它的原话是 “may be counted twice”。这说的是 Codex：如果只剩下分叉出来的会话，原会话的 token 就会移到分叉的那一天。
3. **所有设备的日子相加，只有多台设备共有的会话才只算一次**。仅仅数字相同，从不会让两天被当成同一天。同一个会话的几份副本中，以当天延续得最晚的那份为准，因为它最完整。只有同样完整的副本之间，才看哪个 ccusage 版本更新，然后取最高的数字。ccusage 并不会对每个智能体都说明会话延续到什么时候，例如 Hermes Agent。这样的副本排在有时间的副本之后，它们之间取最高的数字。

记录只会增加，从不修改。无论它们以什么顺序到达，也无论有没有重复到达，总数都一样。理由见[决策 042](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/042-a-lifetime-of-tokens.md)。

### 哪些仍是估算

会话一旦删除，跨越数月和多台设备的总数就不可能精确。下面这些局限是已知的，没有再加规则去掩盖：

| 发生了什么 | 总数会怎样 |
| --- | --- |
| 每台设备只有自己的会话，即使其中一台关机几周 | 没有偏差 |
| 你的主目录搬到或复制到另一台设备，而你从不分叉会话 | 最多低 1 %。如果大多数会话在两台设备上同时继续用上几周，最多低 5 %：两台设备同一天都用的会话，只算其中一部分。 |
| 同上，而你会分叉会话 | 最多高 10 %。如果大多数会话在两台设备上继续用上几周，最多高 15 %。两个分叉共有的部分，ccusage 只算在其中一个上，而在每台设备上可能不是同一个。 |
| 在更新之前，ccusage 一直多算 | 会话还在的日子会得到修正，更早的日子保留错误。如果某一天里有会话是 ccusage 不说明最后活动时间的，例如 Hermes Agent，这一天也保留错误。 |
| ccusage 更新后算得更少 | 总数可能下降 |
| 第一次记录某一天时，Codex 会话的原会话已经不在 | 它的 token 在那一天会算两遍，即使另一台设备有正确的计数 |
| 你手动删除子智能体的文件 | 下一个版本的 ccusage 会算得更少，看上去就像一次修正 |
| Buddy 的数据目录被复制到另一台电脑 | 两台会被当成同一台设备，所以每天只剩下一份计数。[同步会发现这一点](https://github.com/JinyangWang27/buddy/blob/main/docs/sync.md#a-copy-that-is-not-what-this-device-sent)。 |
| 你没有运行 `buddy tokens` 的时间，超过了智能体保留会话的时间 | 中间的日子会缺失 |

- **这些百分比来自模拟**：两三台设备上的 75 天，编造的会话在 30 天后删除，用的是真正的 ccusage。实际使用中可能更糟。
- **如果某一天有一部分是多台设备共有的，按模型的拆分也是估算**。没有人记录哪个会话用了哪个模型，所以每个数字都按同样的比例缩小。
- **对 Qwen Code 的一些会话，ccusage 会把整个会话算在最后一天**。这样的日子存下来时不带会话。如果两台设备共有这样一个会话，就会各算一次，直到新版 ccusage 在两台设备上都分清了会话。如果新版算得更少，这一天就保留原来较高的计数，也仍然不带会话，因为这时没人能分辨那是修正，还是会话被删除了。

## 没有结果时

这时原因写在 stderr，stdout 上什么都没有，退出码是 1。如果已经存了一些日子，它们仍会显示在 stdout 上，只是没有今天的。

| 出了什么问题 | Buddy 怎么做 |
| --- | --- |
| ccusage 不在你的 `PATH` 里 | 给出两种安装方法 |
| 版本低于 20.1.0，或者没有说明自己是哪个版本 | 请你更新。在它之前的最后几个版本给出的字段相同，但 Qwen Code 几乎被算了两遍，Copilot CLI 最新的会话则被漏掉。 |
| 它运行失败，例如找不到 `node` | 显示它说明原因的那一行 |
| 60 秒内没有结束 | 结束它，以及它启动的所有程序 |
| Buddy 看不懂它的回答，或者数字加起来不对 | 一个数字都不显示，因为它们可能是错的 |

如果没有任何会话用过 token，那也是一种结果：它会这样告诉你，退出码是 0。

## 读取什么，什么会离开设备

**ccusage 会读取你的智能体的会话**，里面有你的提示词和代码。Buddy 只得到计数，以及日期、智能体和模型的名称；对要存储的日子，还有每个会话的 ID 和它最后活动的时间。它自己不打开这些文件。

**没有任何内容通过 ccusage 离开设备**。Buddy 让它离线工作，只用它内置的价格和模型名称，并在这次调用中关闭它的遥测。

**运行 `buddy tokens on` 之后，每一天都会写进本设备的[事件日志](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#the-tokens-of-a-day)**。如果你设置了[同步](sync.md)，这份日志的副本会进入你的仓库。所以，能读这个仓库的人，可以看到你每天用哪个智能体、哪个模型用了多少 token，分布在多少个会话里，以及每个会话最后活动的时间。里面没有价格，也没有提示词。每个会话在那里是其 ID 的哈希，它很短，也不是秘密：你[接入的智能体](agents.md#what-is-stored)的事件里就有这个 ID 和项目名称，所以两者可以对上。已经发送的内容会留在仓库里，运行 `buddy tokens off` 之后也一样。

**另外，无论如何都会写一个文件**，即[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)里的 `ccusage/ccusage.json`，里面没有任何设置。否则 ccusage 会采用你当前所在文件夹里的设置，而某个仓库可能带有会漏掉一些日期的设置。你自己给 ccusage 做的设置在这里同样不起作用。

## 供其他程序使用

`buddy tokens --json` 输出一个 JSON 对象，其中是精确的数字：

| 字段 | 值 |
| --- | --- |
| `by` | 由谁统计，例如 `ccusage 20.1.8` |
| `today` | 查询那天的日期，按 UTC |
| `storing` | 这台设备是否在存储自己的日子 |
| `lifetime` | 没有存过任何一天时为 `null`。否则是[存下的全部内容](#a-lifetime-of-tokens)的合计，如果这台设备在存储，还包括今天：`stored_until` 是存下的最后一天，或者 `null`；`all` 是所有日子的 token；`first_day`、`last_day`、`last_30_days`、`used_today` 和 `agents` 与下面相同。 |
| `first_day`、`last_day` | 有 token 的第一天和最后一天。一天都没有时为 `null`。 |
| `kept` | 智能体仍保留的所有会话的 token |
| `last_30_days`、`used_today` | 到今天为止 30 天的 token，以及今天的 token |
| `agents` | 一个列表，用得最多的排在最前。每一项有 `agent`（ccusage 用的名称）、它的 token，以及 `models`，这个列表的每一项有 `model` 和它的 token。 |
| `warnings` | 一个列表，每一项是 ccusage 的一条警告，最多 20 条。通常为空。如果不为空，有些数字可能偏低或偏高。 |

如果 ccusage 没有给出结果，而已经存了一些日子，就只有 `today`、`storing` 和 `lifetime`，退出码是 1。

每处 token 用量都是六个数字：`input`、`output`、`cache_write`、`cache_read`、`other` 和 `total`，其中最后一个是前五个之和。ccusage 不说明 `other` 属于哪个模型，所以它只出现在合计和智能体里，在模型那里始终是 0。
