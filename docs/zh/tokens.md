# Token 用量

`buddy tokens` 告诉你，在这台设备上仍保留着的会话里，你的智能体用了多少 token。计数由 [ccusage](https://github.com/ccusage/ccusage) 完成，这个程序要你自己安装。Buddy 找到它，向它查询，检查它的回答，然后显示出来。理由见[决策 041](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/041-tokens-from-ccusage.md)。

- **这不一定是你用过的全部**。智能体会删除旧会话，Claude Code 默认在 30 天后删除，除非你改过设置。删掉的部分不在这里。
- **什么都不保存**。Buddy 不记录任何计数，每次运行都重新统计，所以也没有什么可同步的。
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

Counted by ccusage 20.1.8, offline. Agents delete old sessions, so this can be less than all you ever used.
```

- **四类 token 分开列出**，因为从缓存读取的部分占了总数的大头，却最不能说明做了多少工作。
- **总数可能大于四类之和**。有些智能体会统计不属于这四类的 token，例如推理用的 token。这时表格下方会有一行说明有多少。
- **每一天都按 UTC 计算**，和 [XP](progression.md#rule-set-2) 一样。所以 “Today”（今天）可能从你当天的中途开始。“Last 30 days”（最近 30 天）是今天加上之前的 29 天。
- **列出的是 ccusage 认识的智能体**。在 [Buddy 支持的智能体](agents.md)里，有 Claude Code、Codex、GitHub Copilot CLI、Qwen Code 和 Hermes Agent，没有 CodeBuddy Code、WorkBuddy 和 QwenWork。其他的，例如 OpenCode 或 Gemini CLI，也会显示，名称就是 ccusage 用的名称。
- **没有价格**。ccusage 自己会显示估算值。
- **数字的准确程度取决于 ccusage**。Buddy 不读会话，所以无法拿会话来核对。不过，如果 ccusage 警告有内容读不了，或者可能重复计数，这些警告会列在表格下方。并不是每一条它看不懂的记录都会提到，`ccusage daily --debug` 才会全部列出。

## 没有结果时

这时原因写在 stderr，stdout 上什么都没有，退出码是 1。

| 出了什么问题 | Buddy 怎么做 |
| --- | --- |
| ccusage 不在你的 `PATH` 里 | 给出两种安装方法 |
| 版本低于 20.1.0，或者没有说明自己是哪个版本 | 请你更新。在它之前的最后几个版本给出的字段相同，但 Qwen Code 几乎被算了两遍，Copilot CLI 最新的会话则被漏掉。 |
| 它运行失败，例如找不到 `node` | 显示它说明原因的那一行 |
| 60 秒内没有结束 | 结束它，以及它启动的所有程序 |
| Buddy 看不懂它的回答，或者数字加起来不对 | 一个数字都不显示，因为它们可能是错的 |

如果没有任何会话用过 token，那也是一种结果：它会这样告诉你，退出码是 0。

## 读取什么，什么会离开设备

**ccusage 会读取你的智能体的会话**，里面有你的提示词和代码。Buddy 只得到计数，以及日期、智能体和模型的名称。它自己不打开这些文件。

**没有任何内容离开设备**。Buddy 让 ccusage 离线工作，只用它内置的价格和模型名称，并在这次调用中关闭它的遥测。

**只写一个文件**，即[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)里的 `ccusage/ccusage.json`，里面没有任何设置。否则 ccusage 会采用你当前所在文件夹里的设置，而某个仓库可能带有会漏掉一些日期的设置。你自己给 ccusage 做的设置在这里同样不起作用。

## 供其他程序使用

`buddy tokens --json` 输出一个 JSON 对象，其中是精确的数字：

| 字段 | 值 |
| --- | --- |
| `by` | 由谁统计，例如 `ccusage 20.1.8` |
| `today` | 查询那天的日期，按 UTC |
| `first_day`、`last_day` | 有 token 的第一天和最后一天。一天都没有时为 `null`。 |
| `kept` | 智能体仍保留的所有会话的 token |
| `last_30_days`、`used_today` | 到今天为止 30 天的 token，以及今天的 token |
| `agents` | 一个列表，用得最多的排在最前。每一项有 `agent`（ccusage 用的名称）、它的 token，以及 `models`，这个列表的每一项有 `model` 和它的 token。 |
| `warnings` | 一个列表，每一项是 ccusage 的一条警告，最多 20 条。通常为空。如果不为空，有些数字可能偏低或偏高。 |

每处 token 用量都是六个数字：`input`、`output`、`cache_write`、`cache_read`、`other` 和 `total`，其中最后一个是前五个之和。ccusage 不说明 `other` 属于哪个模型，所以它只出现在合计和智能体里，在模型那里始终是 0。
