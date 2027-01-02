# 成长

Buddy 的成长来自它要促成的事：智能体把活干完，有智能体在等时用户会过来。XP 和等级已经实现。`buddy level` 会打印它们，各个[视图](#where-it-shows)会显示等级。[防刷规则](#rule-set-2)也是其中一部分。日志如果被改写，另一台设备[会发现](https://github.com/JinyangWang27/buddy/blob/main/docs/progression.md#another-device-as-a-witness)。等级还对应一个[形态](#a-form)的名字。形态决定物种的外观，以及 `buddy watch` 里和桌面上 Buddy 周围的特效，而[每次进化都由用户启动](evolution.md#ready-and-evolved)。[Mastery](https://github.com/JinyangWang27/buddy/blob/main/docs/progression.md#planned--mastery)（精通）还在计划中。

XP 不存在任何地方，每次都从[事件日志](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#events)算出来。理由见[决策 010](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/010-xp-from-the-event-logs.md)。

## 什么能获得 XP

这是规则集 2。[规则集 1](https://github.com/JinyangWang27/buddy/blob/main/docs/progression.md#the-earlier-rule-set) 没有上限。

| 内容 | 什么时候计入 | XP |
| --- | --- | --- |
| 完成一轮 | 会话记录了 `finished`，而且它的前一个事件不是 `finished`。所以重复报告的结束只得一次。这一轮还必须通过[检查](#rule-set-2)。 | 10 |
| 回应请求 | 会话记录了 `needs_you`，而且它的下一个事件是 `working` 或 `finished`。如果是 `ended`，就什么都得不到。[每天有上限](#rule-set-2)。 | 15 |
| 打开漂流瓶 | `opened` 事件指向日志里的一个 `finished` 或 `needs_you` 事件，而且它所代表的那一轮或那次回应已经计入。每一轮、每次回应只算一个漂流瓶，不管打开了多少次、在哪台设备上打开。 | 5 |

- `working` 事件不得 XP。时间和 token 没有奖励，即使[它们的计数在日志里](tokens.md#a-lifetime-of-tokens)也一样。
- 离开没有惩罚。
- `opened` 事件不算它所指会话的一步，从不算作夹在该会话的两个事件之间。
- 会话事件的顺序，就是它们在所属设备日志里的位置。事件里的时间只决定一轮的时长和算在哪一天。
- [合并规则](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/004-event-logs.md#merge-rules)同样适用。读到两次的事件只算一次。

Buddy 看到的是事件，不是原因。所以计数很接近，但不精确：

- 拒绝请求之后，会话同样会继续，所以被拒绝的请求也算已回应。
- Codex 自己审查请求时，也算已回应，虽然没有问过任何人。Codex [不区分这些情况](agents.md#known-limits-of-codex)。
- 中断 Codex、CodeBuddy Code、WorkBuddy 或 Hermes Agent 会记录 `ended`。这一轮得不到 XP，当时在等的请求也得不到。中断 Claude Code、Copilot CLI 或 Qwen Code 什么都不记录，所以当时在等的请求会在下一次发送提示词时算作已回应。
- 连续几个请求，中间没有别的事件，只算一次回应。
- 如果一轮结束后，有什么东西让会话继续，例如后台子智能体调用了工具，那么下一个 `finished` 算作另一轮。

### 规则集 2

这些检查让刷 XP 更难。理由见[决策 016](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/016-honest-xp.md)。

| 规则 | 值 | 防住什么 |
| --- | --- | --- |
| 日志里有开头的一轮才计入 | — | 只报告结束的脚本 |
| 时间够长的一轮才计入 | 5 秒 | 脚本触发的事件，以及快速循环的琐碎轮次。发出提示词后，如果这一轮不到这个时间就结束，就得不到 XP。 |
| 每个会话每天计入的轮次有上限 | 100 | 循环运行的单个会话 |
| 每台设备每天计入的轮次和回应有上限 | 300 轮和 100 次回应 | 循环运行的许多会话 |
| 漂流瓶所代表的那一轮或那次回应已经计入，漂流瓶才计入，而且每一轮、每次回应最多一个 | — | 什么都打开的脚本 |

- **一轮的开头**，是会话上次完成或结束之后的第一个 `working` 或 `needs_you`。时长从那里算到它的 `finished`。所以请求也能开始一轮：先 `needs_you` 再 `finished`，就是一轮和一次回应。
- **检查按这个顺序进行**：开头，时长，会话的上限，设备的上限。一轮最先没通过的那一项，就是显示出来的原因。
- **只有计入的才占用上限**。太短的一轮不占用会话的 100 轮，超出会话上限的一轮也不占用设备的 300 轮。
- 这些值用一份真实使用的日志核对过。它们可能会改，改时会有新的[规则集编号](https://github.com/JinyangWang27/buddy/blob/main/docs/progression.md#what-follows-from-this)。
- **上限能挡住走正常钩子的粗糙循环**。每次等五秒的脚本，每个设备 ID 每天仍能得到最多 6500 XP：300 轮、100 次回应和 400 个漂流瓶。
- **上限挡不住自己写日志或编造设备的人**。每个编造的设备 ID、每个倒填的日期，以及每个日志随后被带过来的全新 `BUDDY_HOME`，都有自己的上限。[见证](https://github.com/JinyangWang27/buddy/blob/main/docs/progression.md#another-device-as-a-witness)针对的是发送之后被改动的日志。整份编造的新日志看起来是诚实的，而在自己的设备上，没有什么能阻止它。
- **一轮算在哪一天**，看它的 `finished`；**一次回应算在哪一天**，看请求之后的 `working` 或 `finished`。漂流瓶算在它那一轮或那次回应的日期，不管什么时候打开。
- 如果连续几个 `needs_you` 引出一次回应，它们代表同一次回应，所以其中只有一个漂流瓶计入。重复报告的结束也是这样。
- 一天是指 UTC 的一天，取自事件里的时间。如果用本地日期，不同时区的两台设备可能得到不同的总数，[日记](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#the-journal)里就是这样。
- 在设备日志里排在前面的先计入。所以读取日志的顺序没有影响。
- **不计入的事件，除了它自己，不会造成别的损失**。
- 会话属于一台设备。如果另一台设备接着做，在那里就是另一个独立的会话；在一台设备上开始、在另一台上结束的一轮，没有开头。
- [日记](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#the-journal)计入每一个完成的轮次，也包括得不到 XP 的。

**依赖时间的代价**。时钟跳变的设备可能丢掉一轮，或者把它算到另一天；把时钟拨快，会得到新的上限。所有设备的结果仍然一致，因为时间写在事件里。如果一轮看起来在开始之前就结束了，它的时长就是未知，照样计入。只有同一台设备的时间才会互相比较。

## 等级

Buddy 从 1 级、0 XP 开始。从 n 级升到下一级需要 100 × n XP。所以 L 级从 50 × L × (L − 1) XP 开始。没有最高等级。

| 等级 | 起点 |
| --- | --- |
| 1 | 0 |
| 2 | 100 |
| 3 | 300 |
| 4 | 600 |
| 5 | 1000 |
| 10 | 4500 |
| 20 | 19000 |

### 等级解锁什么

| 等级 | 解锁 |
| --- | --- |
| 5 | [桌面宠物的中号尺寸](desktop.md#the-size)。新宠物一开始是小号。 |
| 10 | 大号尺寸，以及给 Buddy 换[另一个物种](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#another-species)，只能换一次 |
| 20 | 小号和大号之间的任意尺寸 |

这些都只是外观。能否使用技能和系统权限，始终与等级无关。尺寸属于一台设备，看不清小宠物的人可以[不靠等级解锁](desktop.md#the-size)。

#### 形态

有七个等级是带名字的里程碑，除了第一个，其余都带来一个[形态](evolution.md#the-forms)。[`buddy level`](#the-command) 会写出两者的名字，[升级的时刻](#where-it-shows)会写出里程碑的名字。

**形态的样子，现在有两部分**：一是物种的外观，在每个视图里都有；二是特效：`buddy watch` 里和桌面上的光晕、灵光和粒子，以及用户让 Buddy 进化时桌面上的迸发。你自己的宠物还可以有[某个形态的精灵图](evolution.md#a-sheet-for-a-form)。[进化](evolution.md)是它的规格说明。

**只升级不会带来新形态**。升级只让进化变成[就绪](evolution.md#ready-and-evolved)，由用户启动它：用 `buddy evolve`，在[桌面宠物的菜单](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#on-the-desktop)里，或者在 Claude Code 里用 `/pet-evolve`。Growth（成长）不带来形态。上面第一张表不变：尺寸只靠等级解锁。

| 等级 | 里程碑 | 用户让 Buddy 进化之后 |
| --- | --- | --- |
| 5 | Growth（成长） | 它的名字。[中号尺寸](#what-a-level-unlocks)这时已经有了。 |
| 10 | Evolution（进化） | 物种的进化外观，在此之前是幼年。每只宠物周围都有光晕 |
| 20 | Awakening（觉醒） | 灵光 |
| 30 | First Ascension（第一次飞升） | 物种的飞升外观。更强的光晕和灵光 |
| 50 | Second Ascension（第二次飞升） | 粒子 |
| 75 | Third Ascension（第三次飞升） | 更强的光晕，双色的灵光，以及更多粒子 |
| 100 | Legendary Ascension（传奇飞升） | 全部变成金色，以及更多粒子 |

你自己的宠物也有这些特效。XP、等级和规则集都不变。

## 在哪里显示

| 视图 | 显示什么 |
| --- | --- |
| `buddy watch` | 天空右端的 `Lv 6 ▰▱▱▱▱▱▱▱`，窗格至少要有 40 列和 10 行。更小的窗格不显示。 |
| [Claude Code 里](claude-code.md#the-level)，输入框上方 | 按钮旁边显示同样的内容 |
| Claude Code 里，用 `/pet` | 同样的内容，加上 XP |
| [桌面宠物](desktop.md#what-it-does) | 同样的内容，加上 XP，在菜单里占一行 |

**点击桌面宠物得到 XP 时**，宠物上方会升起 `+5 XP`。用[前往下一个会话的快捷键](desktop.md#a-key-for-the-next-session)时，以及点菜单里的 `Go to session`（转到会话）之后也会。点 `Open all finished`（打开所有已完成的）之后，升起的是所有漂流瓶的总和。它只是这次点击本身得到的 XP，按上面的规则算出。所以太短的一轮不会升起什么，还在等你的会话也暂时没有：你回应之后，它的漂流瓶才得到 XP。

进度条有八格。一格完成了才会填上，所以永远看不到满格。

如果视图开着的时候**等级上升**，等级的位置会显示 `Level 7!`，持续十秒。如果跨过了[里程碑](#a-form)，就写出它的名字，例如 `Level 30 · First Ascension`；放不下名字时，显示 `Level 30!`。桌面宠物在自己旁边显示，有[解锁的尺寸](#what-a-level-unlocks)时也一并写出：`Level 5 · Growth · medium size unlocked`（已解锁中号尺寸）。`buddy watch`、mod 和桌面宠物还会说明什么已经[就绪](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#how-a-user-learns-of-it)，例如 `Level 30 · First Ascension ready`。在用户让 Buddy 进化之前，`buddy watch` 和 mod 里的等级后面一直有一个静止的 `✦`，桌面宠物旁边有一颗小星星。

- 视图以它看到的第一个等级为起点。打开视图从不会庆祝。
- 如果打开视图时[有一部分日志读不了](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#what-cannot-be-read)，等级一开始会偏低。等日志能读了，视图就从那时的等级继续，这也不算新消息。损坏的行被修复时也一样。如果碰巧在同样这两次查看日志之间升了级，那时也不会提示。如果整个文件夹都读不了，里面的日志后来一份一份恢复，那么只有第一次找到其中一些的那次查看才这样处理：其余的日志和新设备的日志无法区分。
- 一次升好几级，例如同步之后，只算一个时刻，显示最新的等级和其中最新的里程碑。
- 丢失后又回来的等级不算新消息，例如日志被删除又恢复。
- 因为规则更新而下降的等级也不算新消息。视图要重新启动才会用上新程序，然后从新的等级开始。
- 需要你的会话优先。即使正在显示升级，Buddy 也照常招手，漂流瓶也照常漂来。
- `buddy level` 没有这样的时刻。它什么都不记。

## 命令

`buddy level` 打印：

```text
Level 6 · Hatchling
1570 XP, 530 more for level 7
2930 more for Evolution at level 10
155 turns finished, 1 request answered, 1 bottle opened
Not counted: 12 turns under 5 seconds, 40 turns over the limit of a session for one day, 9 bottles opened
```

第一行有[形态](evolution.md#the-forms)的称号，第三行是下一个里程碑。从 100 级起没有下一个里程碑，也就没有这一行。如果有进化就绪，第二行会是[关于它的一行](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#where-forms-show-in-commands)：`Ready: Evolution, with buddy evolve`（已就绪：Evolution，用 buddy evolve）。最后一行只列出实际存在的项，如果全部计入，就没有这一行。

`buddy level --json` 向 stdout 写一个 JSON 对象：

| 字段 | 含义 |
| --- | --- |
| `rules` | 规则集的编号，目前是 2 |
| `level` | 等级 |
| `xp` | XP 总数 |
| `level_xp` | 当前等级开始时的总数 |
| `next_level_xp` | 下一级开始时的总数 |
| `form` | Buddy [已经进化到](evolution.md#ready-and-evolved)的[形态](evolution.md#the-forms)的键，从不高于它的等级 |
| `ready` | 已就绪的进化，下一个排在最前，每个都有形态的 `key` 和 `title`，以及它的 `milestone`。没有时为空。 |
| `next_milestone` | 下一个里程碑：它的 `name`、`level` 和 `xp`，后者是它开始时的总数。从 100 级起是 `null`。 |
| `finished` | 计入的已完成轮次 |
| `answered` | 计入的已回应请求 |
| `opened` | 计入的已打开漂流瓶 |
| `not_counted` | 没有得到 XP 的，见下文 |
| `gaps` | 只在有一部分日志读不了时才有，和 [`buddy status --json`](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#the-buddy) 里一样 |

`not_counted` 总是有下面所有的键，每个都是一个数字。一轮归入第一个符合的键：

| 键 | 计什么 |
| --- | --- |
| `turns_without_start` | 日志里没有开头的轮次 |
| `turns_too_short` | 不到 5 秒的轮次 |
| `turns_over_session_limit` | 超出所属会话一天上限的轮次 |
| `turns_over_device_limit` | 超出所属设备一天上限的轮次 |
| `answers_over_device_limit` | 超出所属设备一天上限的回应 |
| `bottles` | 打开了但没有得到 XP 的漂流瓶：它那一轮或那次回应没有计入，或者同一轮、同一次回应的另一个漂流瓶已经计入。请求的漂流瓶在请求得到回应之前也算在这里。 |

打开的漂流瓶如果不在任何日志里，就不算在其中。它的日志以后可能还会到。

这个命令不写文件，也不启动同步。没有任何日志时，是 1 级、0 XP。如果[有一部分日志读不了](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#what-cannot-be-read)，它根据其余的日志回答，并说明这一点。
