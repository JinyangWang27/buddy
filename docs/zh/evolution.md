# 进化

Buddy 有七种形态，一种接着一种。[等级](progression.md#level)到了，进化就会**就绪**，而**开始进化的是用户**：运行 `buddy evolve`，用桌面宠物的菜单，或者在 Claude Code 里输入 `/pet-evolve`。每个物种画了三种美术形态：幼年、进化和飞升。所有宠物都有随形态增强的特效，[你自己的宠物](claude-code.md#your-own-pet)也有，不需要任何新的美术素材。

**本页内容都已实现，只差物种的[更高分辨率精灵图](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#sheets-of-higher-resolution)**，那是[各个开发阶段](https://github.com/JinyangWang27/buddy/blob/main/docs/roadmap.md#the-slices-of-forms)中的第九个，也是最后一个。其他部分是在 0.6.0 之后完成的，还没有进入任何发行版。

为什么有这些形态，见[决策 035](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/035-forms-by-level.md)；为什么要手动进化，见[决策 038](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/038-an-evolution-is-started-by-the-user.md)。两篇都写明了哪些事由谁决定。本页只描述行为和约定，不提代码的任何部分。

**它只是外观**。没有任何命令、技能、权限或尺寸取决于形态。身份、XP 和同步都保持原样。

## 里程碑

升级曲线和[规则集 2](progression.md#rule-set-2) 不变。等级 L 从 50 × L × (L − 1) XP 开始。计入的一轮连同打开的漂流瓶得 15 XP，一次回应得 20 XP。

下表列出达到某个等级需要多少天，只算有工作的日子，向上取整。这些日子的用量是假设的：

| 等级 | 起点 | 轻度：每天 10 轮、2 次回应（190 XP） | 常规：40 轮、10 次回应（800 XP） | 重度：120 轮、25 次回应（2300 XP） | 达到单台设备的每日上限（6500 XP） |
| --- | --- | --- | --- | --- | --- |
| 5 | 1000 | 6 | 2 | 1 | 1 |
| 10 | 4500 | 24 | 6 | 2 | 1 |
| 20 | 19000 | 100 | 24 | 9 | 3 |
| 30 | 43500 | 229 | 55 | 19 | 7 |
| 50 | 122500 | 645 | 154 | 54 | 19 |
| 75 | 277500 | 1461，即 4 年 | 347 | 121 | 43 |
| 100 | 495000 | 2606，即约 7 年 | 619 | 216 | 77 |

- **常规的一天**就是[规则集 2 的验收测试](https://github.com/JinyangWang27/buddy/blob/main/docs/roadmap.md#after-v01)所用的那一天：3 个会话，共 40 轮、10 次回应。
- **这些等级与曲线相配**。常规使用时，第一周就有两个，一个月内再来一个。之后每个相隔一个月以上，最后一个要一年多才到。
- **轻度使用时，Evolution（进化）一个月内就会到来**。前两个里程碑定得早，就是为了这一点。
- **每天刷到上限的脚本 11 周就能到 100 级**，用多台设备还会更快。这可以接受，因为形态只是外观。

## 形态

| 起始等级 | 里程碑 | 键 | 称号 | 物种画成 |
| --- | --- | --- | --- | --- |
| 1 | — | `hatchling` | Hatchling（幼崽） | 幼年 |
| 5 | Growth（成长） | — | — | — |
| 10 | Evolution（进化） | `evolved` | Evolved（已进化） | 进化 |
| 20 | Awakening（觉醒） | `awakened` | Awakened（已觉醒） | 进化 |
| 30 | First Ascension（第一次飞升） | `ascended` | Ascended（已飞升） | 飞升 |
| 50 | Second Ascension（第二次飞升） | `ascended-2` | Ascended II（已飞升 II） | 飞升 |
| 75 | Third Ascension（第三次飞升） | `ascended-3` | Ascended III（已飞升 III） | 飞升 |
| 100 | Legendary Ascension（传奇飞升） | `legendary` | Legendary（传奇） | 飞升 |

**全部已实现**。最后一列的详情见[物种的美术](#the-art-of-the-species)。

- **称号是形态的名字**，用在 `buddy level` 和数据流里。里程碑则用在[升到该等级的那一刻](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#when-the-level-crosses-a-milestone)。
- **键永远不变**，因为其他程序会读取它。
- **Growth 没有形态**。到了 5 级，桌面宠物会长到中号，和现在一样。
- **[各种尺寸和其他物种](progression.md#what-a-level-unlocks)仍在原来的等级解锁**。
- **任何视图都不会先闪出另一种形态**。`buddy watch` 和 `buddy frames` 的第一幅画面就是正确的形态，选定的形态也是如此，有[各形态精灵图](#a-sheet-for-a-form)的宠物也是如此。
- **形态就是用户让 Buddy [进化到的那一种](#ready-and-evolved)**，但不超过等级允许的范围。视图画的就是它，除非这台设备[选定了另一种](#choose-a-form)。
- **里程碑也是进化的名字**，命令或视图说明什么已就绪时用它，[桌面宠物的菜单](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#on-the-desktop)也用它。
- **Growth 不带来任何进化**，各种尺寸和其他物种也不需要进化。
- **事件、`form.json` 和宠物的 `pet.json` 里存的都是键**。任何形态都不能叫 `latest`，这个词[另有含义](#choose-a-form)。

## 就绪与已进化

**已实现**。

- **形态已达到**：Buddy 到了它的等级。
- **Buddy 已进化到某个形态**：有一个针对该形态或更高形态的 [`evolved`](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#once-for-each-buddy) 事件。也就是说，一个事件对它的形态和所有更低的形态都算数。
- **Buddy 拥有的形态**取两者中较低的：等级对应的形态，和它进化到过的最高形态。没有任何事件时，就是 `hatchling`。
- **进化已就绪**：它的形态已达到，而 Buddy 还没有进化到它。没有 Buddy，就没有谁可以进化：形态是 `hatchling`，无论什么等级都没有进化就绪。

**光有等级不会带来新形态**。如果没有涵盖该形态的事件，到了它的等级也不会改变形态，不会触发迸发。Buddy 曾经进化到的形态，会随等级一起回来，不另外显示文字，也没有迸发。

### 执行进化

`buddy evolve` 只走**一步**：按等级顺序，进化到下一个已就绪的形态。[桌面宠物菜单](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#on-the-desktop)里的 `Begin <milestone>`（开始某个里程碑）和 Claude Code 里的 `/pet-evolve` 运行的是同一个命令。如果有几个已就绪，每个都要单独调用或点击一次。

```text
First Ascension: Levey is now Ascended
Ready: Second Ascension, with buddy evolve
```

只有还有别的进化就绪时，才有第二行。如果还有好几个，这一行就和 [`buddy level` 的那一行](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#where-forms-show-in-commands)一样。如果因为[选定过形态](#choose-a-form)，这台设备显示的不是 Buddy 拥有的形态，最后会有一行说明：``This device shows the form Hatchling. See the new one with `buddy look --form latest` ``。`buddy evolve --json` 向 stdout 写一个 JSON 对象：

| 字段 | 含义 |
| --- | --- |
| `v` | 回答的版本，目前是 1 |
| `evolved` | 刚完成的那一步：其形态的 `key` 和 `title`，以及作为其名字的 `milestone` |
| `form` | Buddy 现在拥有的形态，含 `key` 和 `title`。它就是 `evolved` 里的形态，除非这期间日志里来了别的内容，例如一次更早的孵化。 |
| `drawn` | 只有因为[选定过形态](#choose-a-form)，这台设备显示的不是 `form` 时才有：所显示形态的 `key` 和 `title` |
| `ready` | 仍然就绪的形态，按等级顺序排列，每个都有形态的 `key` 和 `title`，以及作为进化名字的 `milestone`。没有就是空的。 |

- **没有进化就绪时，命令会失败**，并指出 Buddy 既没有达到、也没有进化到的最低形态：`nothing to evolve: Evolution is ready at level 10`。如果 30 级及以下的进化都做完了，就是 `nothing to evolve: Second Ascension is ready at level 50`，即使等级后来下降了也一样。如果没有这样的形态，就是 `nothing to evolve: Levey has had every evolution`。
- **`buddy evolve FORM` 只在指定的那一步正是下一个就绪的进化时才执行**，`FORM` 是形态的键，例如 `buddy evolve ascended`。否则命令失败，并说明现在是什么形态：`First Ascension is not the next evolution: Levey is now Ascended`。没有进化就绪时，它说的也是这句话。`hatchling` 没有里程碑，所以用键来称呼。如果 `FORM` 不是任何形态的键，命令会先于其他一切拒绝它，并且不重复它的内容：`no form has this key. Those to evolve to are evolved, awakened, ascended, ascended-2, ascended-3, legendary`。桌面宠物会传入菜单项所代表的形态的键。所以，菜单过时了也好，双击了也好，都不会执行菜单项所写之外的一步。
- **两个同时的调用会依次执行**，和所有为 Buddy 写事件的命令一样。第二个能看到第一个完成的那一步。如果还有进化就绪，它就执行下一步，否则失败。
- **如果日志写不进去，命令失败**，什么都不会改变，和 `buddy rename` 一样。
- **每次失败**的退出码都是 1，不写事件，在 stderr 上有一行说明。用了 `--json` 时，stdout 保持为空。
- **它不会先问你**。调用它的人就是想要这个形态，而且它不会拿走任何东西。
- **没有 Buddy，或者部分日志读不了时，它会像 [`buddy rename`](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#the-buddy) 一样失败**。完成之后它会重新读取日志，如果 Buddy 拥有的形态不是刚进化到的那个，例如因为来了一次更早的孵化，它会说出来：`First Ascension is recorded, but Momo is now Hatchling`。如果这时有日志读不了了，命令仍然成功，并说明该事件[已记录，但可能不算数](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#interrupted-writes)。此时 `--json` 里的 `form` 和 `ready` 是 `null`，`drawn` 则不写。无论有没有 `--json`，stderr 上都有一行指出哪些内容读不了。
- **`/pet-evolve` 不接受键**，它的回答就是 `buddy evolve` 说的话，失败时也包括原因。输入两次就走两步。后面跟了别的内容时，它什么都不做，只说明用法：`Type /pet-evolve alone. It does the next evolution that is ready.`
- **它不赚 XP**，也不产生漂流瓶。和任何事件一样，它会结束[打盹](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#napping)。

### 重播

**已实现**。桌面宠物菜单里的 `Play again`（重播）是一个子菜单，列出直到 Buddy 拥有的形态为止的各次进化，用里程碑称呼，最高的在最前面。它是一个列表，而不是只重播最后一次的单个菜单项，因为一口气进化了几次的人可能想看其中任何一次。只是就绪的进化不在里面；等级掉下去的进化，会随等级一起回来。

| 时间 | 显示什么 |
| --- | --- |
| 前一秒 | 进化前的外观，带着那个形态的特效 |
| 接着十秒 | 进化后的外观，以及这次进化的名字。一开始会播放[迸发](#the-effects)。 |
| 之后 | 宠物回到没有重播时本该有的样子，包括星星、数字和文字 |

- **它不写入、不改变任何东西**，这台设备和其他设备都一样。其他视图都不会显示它。
- **它显示宠物现在在这两个形态下的外观**，可以是物种，也可以是你自己的宠物，不管有没有[各形态的精灵图](#a-sheet-for-a-form)。[选定的形态](#choose-a-form)在这里不起作用，播完之后恢复。
- **在这两种外观下，宠物都保持静止**，就像休息时那样。这十一秒里它不招手也不打盹，但仍然会跳、会倾斜。会话的数量、气泡和点击宠物都和平时一样。在重播结束之前，点击的判定以没有重播时宠物该有的轮廓为准。
- **星星和数字**[位于所显示外观的旁边](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#where-the-star-and-the-number-stand)，星星用的是该外观的颜色。菜单栏里的图标保持不变。
- **[进化那一刻](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#when-the-user-evolves-the-buddy)的规则同样适用**：有会话在等时也会播放，特效关闭时没有迸发，减弱动态效果时换成静止的闪光。
- **再点一次**会重新开始，取代上一次。点击之前正在显示的消息，例如新等级，会随点击结束。之后来的等级会取代进化的名字。
- **凡是改变宠物样子的事都会结束它**，并且立刻显示出来：用户自己进行的进化连同它的迸发，换成另一只宠物、另一种形态，或者关闭、打开特效。宠物被隐藏或变灰时，它也会结束。之后不会接着播。如果选定的是 `hatchling`，特效开或关时数据流看起来都一样，所以这时切换特效不会结束它。
- **拖动不会结束它**。拖动期间外观照样变化，名字则从放下时开始显示，前提是它的时间还没过。
- **没人看得见它的时候，子菜单是灰的**：宠物被隐藏或变灰时，以及 `buddy desktop off` 之后。没有任何进化时，或者 `buddy` 版本较旧时，它也是灰的。
- **如果无法播放**，例如因为菜单过时了，宠物会说明原因。

**外观和颜色都来自 `buddy`**，应用自己不保存对照表。`buddy frames --again KEY` 写出[数据流的几条消息](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#an-evolution-that-is-played-again)，然后结束，命令里的键是进化后那个形态的键。它会再次检查 Buddy 是否真的到了那一步，所以不能用它绕过等级。

## 选择形态

**已实现**。一个形态画出来的是它的特效和称号，物种还有[该形态的外观](#the-art-of-the-species)，你自己的宠物则还有为该形态准备的[精灵图](#a-sheet-for-a-form)。

| 命令 | 作用 |
| --- | --- |
| `buddy look --form KEY` | 在这台设备上显示这个形态，前提是 Buddy 已进化到它，而且等级够 |
| `buddy look --form latest` | 显示 Buddy 拥有的形态，和没有选择时一样 |
| `buddy look --effects off` | 这台设备上不显示特效。形态照样变化。 |
| `buddy look --effects on` | 重新显示特效，和没有选择时一样 |

- **检查发生在你选择的时候**，而不是显示形态的时候，和[换一个物种](https://github.com/JinyangWang27/buddy/blob/main/docs/domain-model.md#another-species)一样。还没达到的形态会被拒绝，并告诉你需要的等级；已就绪的形态也会被拒绝，并提示 `buddy evolve`。不属于任何形态的键同样被拒绝，并列出所有的键。每种情况的退出码都是 1，stderr 上有一行说明，而且什么都不会改变：

```text
buddy look: Ascended II needs level 50. The form on this device stays as it was
```

- **没有 Buddy 时**，只能选 `hatchling`。
- **如果部分日志读不了**，就按已知的内容决定。拒绝时会指出缺了什么。
- **之后等级下降，选定的形态也会保留**。即使 Buddy 没有进化到它，它也会显示，例如因为少了一份日志，或者有人手写了这个文件。`buddy level` 报告的仍然是 Buddy 拥有的形态。
- **Buddy 进化时，选定的形态也会保留**，哪怕在此之前它就是最新的形态。物种保持选定形态的外观，进化那一刻的效果在它周围播放；`hatchling` 本身没有特效，但在它周围也会播放。`buddy evolve` 会[另外说明](#evolve)这台设备显示的是另一种形态。
- **两项选择都存在[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)的 `form.json` 里**，这个文件只有几个字节，永远不会离开这台设备。它是一个 JSON 对象，例如 `{"form":"evolved","effects":false}`。缺少某个字段表示没有选择，所以 `--effects on` 会去掉 `effects`，`--form latest` 会去掉 `form`。Buddy 不认识的字段，例如来自更新版本的，会留在原位，值也照原样保留。如果文件会因此超过 1024 字节，命令失败，什么都不改变。一个字段都不剩时，文件会被删除。
- **无论画的是什么，它们都有效**。[外观](claude-code.md#one-look-for-every-view)有自己的文件 `look.json`。所以换外观和 `buddy look --reset` 都不会改变形态或特效，形态和特效也从不改变画的是哪只宠物。
- **每一项都是单独的命令**。`--form` 和 `--effects` 不能与 `buddy look` 的其他选项同用，也不能彼此同用。不带选项的 `buddy look` 还会说明选定了哪种形态（如果选过），以及特效已关闭（如果关了）。
- **无意义的 `form.json` 当作不存在**，`buddy status` 会说明。以下情况也一样：`form` 不是文本；`form.json` 是链接，或者是其他不是文件的东西；文件超过 1024 字节。这时等于没有选定形态，特效是打开的，已打开的视图也是如此。`--form` 和 `--effects` 这两个命令，任何一个都能让这个文件重新生效，除非它是文件夹：无意义的字段会去掉，其他的保留。如果系统读不了这个文件，或者数据目录不在了，两个命令都会失败，什么都不改变，已打开的视图则保持现状。
- **这个版本不认识的 `form`**，例如来自更新的版本，当作没有选择形态。特效的值保持不变，`buddy status` 会说这个版本不认识选定的形态。`--effects` 不动这个字段，`--form` 则会替换或去掉它。
- **两个命令同时运行时，两项选择都会保留**。一个会等另一个，最多等一秒，超时就失败，什么都不改变。视图从不等待。
- **每个已打开的视图都会跟着变**，大约在半秒之内，即使打开它时指定了宠物或物种也一样。
- **在这个功能之前的 Buddy** 会忽略这个文件，显示的和以前一样。
- **`buddy watch` 和 `buddy frames` 没有选择形态的选项**，否则就能绕过等级。`buddy frames --again` [只播放 Buddy 有过的进化](#play-it-again)。

`buddy status --json` 有一个 `forms` 字段，供桌面宠物的菜单使用：

| 字段 | 含义 |
| --- | --- |
| `all` | 所有形态，按等级顺序排列，每个都有 `key`、`title`、`level`、`reached` 和 `evolved`。等级已到时 `reached` 为 `true`。Buddy 已[进化到它](#ready-and-evolved)时 `evolved` 为 `true`，即使眼下等级不够也一样；对 `hatchling` 则始终为 `true`。`milestone` 是其进化的名字，供 [`Play again`](#play-it-again) 使用，对 `hatchling` 为 `null`。 |
| `ready` | 已就绪的形态，按等级顺序排列，每个都有形态的 `key` 和 `title`，以及作为进化名字的 `milestone`。第一个就是下一步。没有就是空的。 |
| `chosen` | 选定形态的键；没有选择，或者这个版本不认识它时，为 `null` |
| `is_chosen_unknown` | 如果 `form.json` 里写的是这个版本不认识的形态，为 `true`，否则为 `false` |
| `drawn` | 视图所画形态的键：有选定的就是选定的，否则是 Buddy 拥有的 |
| `effects` | 运行 `buddy look --effects off` 之后为 `false`，否则为 `true` |
| `why_not` | 用一行说明 `form.json` 为什么不算数；如果它算数或者不存在，为 `null` |

桌面宠物的菜单运行的也是 `buddy look`，所以做出选择后，这台设备上的每个视图都会改变。菜单里有带勾选标记的 `Effects`（特效），还有子菜单 `Form`（形态），其中是 `Latest`（最新）和所有形态：

- **标记**在选定的形态上，没有选择时在 `Latest` 上。
- **不能选的是灰色的**。还没达到的形态旁边写着等级，和[尺寸](desktop.md#the-size)一样，例如 `Ascended (from level 30)`；已就绪的会写明：`Awakened (ready)`。选定的形态如果等级不够了，也是灰色的，但保留标记。
- **如果命令失败**，例如因为菜单过时了，宠物会说明原因。
- **如果 `buddy` 还没有 `chosen`**，子菜单是灰的。

## 物种的美术

**已实现**。每个物种在三种美术形态下各有一个外观，每个外观都有醒着、招手和打盹的样子，在 `buddy watch`、Claude Code 里和桌面上都能看到。它们随 Buddy 一起提供，是它自己的设计，不含任何另有许可证的内容。

**外观跟随所画的形态**：这台设备上有[选定的形态](#choose-a-form)就用它，否则用 [Buddy 拥有的形态](#ready-and-evolved)。光有等级不会改变外观。没有选择时，一个 30 级但从未进化过的 Buddy 是幼年的。第一次和第二次进化之后是进化的外观，第三次之后是飞升的外观。如果等级下降，外观随形态一起退回，等级回来时它也回来。

运行 `buddy look --form hatchling` 之后，已飞升的 Buddy 在这台设备上画成幼年，`--form latest` 则让飞升的外观回来。

**0.6.0 版的六个外观就是进化形态，一个像素都没变**。每个物种新增了一个幼年外观和一个飞升外观，共 12 个。

| 物种 | 幼年 | 进化，与 0.6.0 相同 | 飞升 |
| --- | --- | --- | --- |
| `sprout` | 还待在壳里的种子，带一片卷曲的叶子 | 带一片叶子的幼苗 | 五片叶子围着一朵粉色的花，像一顶冠，脚边有小叶子 |
| `ripple` | 尖端弯曲的露珠 | 带一个小卷的水滴 | 浪尖在头顶翻卷的波浪，带浅色泡沫 |
| `ember` | 带小火苗的火星 | 带火焰的暖炭 | 更高的火，有一对扬起的火翼和发光的肚子 |
| `glint` | 带金色圆钮的小铃铛 | 带金环的铃铛 | 镶着一颗蓝色宝石的风铃，下面垂着小棒，整个被一圈金色光环围住 |
| `pebble` | 一颗小卵石，上面搁着一块碎石片 | 一块顶着几颗小石头的石头 | 一座小山：山峰和巨石围着脸，长着苔藓 |
| `dragon` | 刚孵化的小龙，有刚冒头的角和短短的尾巴 | 一条小龙 | 一条长龙，龙角丰满，有龙须，盘绕着一颗珍珠 |

`awakened` 的宠物用进化的外观，`ascended` 之后所有形态的宠物都用飞升的外观。区分这些形态的是它们的特效。

**更新之后，物种在第一次[进化](#ready-and-evolved)之前画成幼年**，无论等级多少，而以前画的是进化的外观。这个 Buddy 的其他一切都不变。

## 你自己的宠物

**它不用改动就能参与**，有同样的形态、同样的进化时刻和同样的特效，进化的方式也一样。如果你愿意，它还可以随形态改变形状，周围用你选的颜色。这些都已实现。

### 某个形态的精灵图

**已实现**。如果你希望它的形状也改变，就多给它几张精灵图。`pet.json` 可以在 `forms` 里按形态的键列出它们：

```json
{
  "spritesheetPath": "spritesheet.png",
  "forms": { "evolved": "evolved.png", "ascended": "ascended.png" },
  "aura": "#66ccff"
}
```

- **使用的是不高于所画形态的最高形态的精灵图**，没有就用 `spritesheetPath` 的。按上面的文件，觉醒的宠物用 `evolved.png`。幼崽始终用主精灵图，也就是 `spritesheetPath` 的那张，不管 `forms` 里怎么写。
- **每张精灵图的[布局](claude-code.md#the-files-of-a-pet)都一样，要通过的检查也一样**。这个文件夹和以前一样[不受信任](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/006-your-own-pet.md#reading-it)：每个文件都必须在文件夹里面，也不做任何转换。Buddy 不认识的键会跳过，不是对象的 `forms` 当作不存在。
- **某张精灵图读不了时，用的是 `spritesheetPath` 的那张**，而不是更低形态的。只要所画的形态要用那张精灵图，`buddy status` 就会说明原因：`sheet of pet cat for the form Evolved not used: its sprite sheet is missing`。桌面宠物的菜单和 `buddy look` 也会说明；`buddy watch` 则在你退出之后说明，前提是它最后一次读取宠物时情况如此。数据流里没有为此发出的 `notice`，因为宠物还是画出来了。
- **主精灵图画不出来的宠物，在任何形态下都不画**，即使该形态的精灵图没有问题。主精灵图就是宠物本身，其他的只改变它的形状。这时由一个物种代替，和[任何读不了的宠物](claude-code.md#your-own-pet)一样。
- **精灵图再多，视图也不会多占内存**。除了要检查的主精灵图，它只读取所画的那一张，留在内存里的也只有这一张。所画的形态改变时，已打开的视图会换到下一张，打开时指定了这只宠物的视图也一样，数据流则像[外观改变](https://github.com/JinyangWang27/buddy/blob/main/docs/integration-reference.md#a-look-that-changes)之后那样继续。如果下一个形态用的是同一张精灵图，就不会重新发送图片。如果主精灵图正代替着一张坏的精灵图，而下一个形态用的就是主精灵图，也不会重新发送。
- **如果 `pet.json` 恰好在那时读不了**，已打开的视图会保留现有的精灵图，等能读了再换。
- **精灵图从不同步**，和宠物的其他一切一样。

`buddy pet add SHEET --id NAME --form evolved` 给已有的宠物添加一张精灵图。如果没有这只宠物，或者它的主精灵图画不出来，命令会失败，什么都不写入。`--id` 是必需的，因为光看文件名很难知道这是谁的精灵图。之后宠物的文件夹里就有了这张未经改动的精灵图，名为 `evolved.png` 或 `evolved.webp`，`pet.json` 会写上它，其余保持原样。替换任何已有的文件之前，命令都会先问，即使没有形态用到那个文件，就像 [`buddy pet add`](claude-code.md#add-a-pet) 对待宠物那样；`--yes` 表示预先同意。如果这个形态原来的精灵图是另一个名字，那个文件会留在文件夹里，不再使用。如果它已经有同一张精灵图，就什么都不写，也什么都不问。**它从不替换 `spritesheetPath` 指定的文件**。如果一只手工制作的宠物，主精灵图就叫 `evolved.png`，命令会失败，说明原因，什么都不改变，直到那个文件改了名。用了 `--yes` 也是如此，`spritesheetPath` 通过链接指向那个文件时也是如此。另一个形态用到的文件同样受到保护，包括不带 `--form` 的 `buddy pet add` 本来会替换的 `spritesheet.png`。两个调用同时进行时，两张精灵图都会保留：一个会等另一个，最多等五秒，超时就失败，什么都不改变。精灵图放好之后，如果 Buddy 还没有到会显示它的形态，命令会说明从哪个形态开始显示。命令还会把这只宠物选为外观。跟随外观的已打开视图随后会重新读取宠物，如果新精灵图正是它们的形态要用的，就显示出来。用 `--pet` 或在 mod 的选项里指定了这只宠物的视图不跟随外观。要等它的形态变成另一个、而且那个形态用的精灵图与正在画的不同，或者等它重新启动，它才会用上新的精灵图。

不属于任何形态的键会先于其他一切被拒绝，只有一行说明，退出码为 1，并且不重复键的内容。`hatchling` 也一样，因为它用的是主精灵图：``a hatchling always has the main sheet, which is added without `--form` ``。两种情况都会列出可以有精灵图的键。

**替换宠物的主精灵图时，`forms` 和 `aura` 会保留**。这里说的是不带 `--form` 的 `buddy pet add`。在这个功能之前的版本会把两者从 `pet.json` 里去掉，那些精灵图就留在文件夹里，不再使用。添加的是文件夹时，只取其中的主精灵图，[和任何宠物一样](claude-code.md#add-a-pet)。带 `--form` 时，那张精灵图就成为该形态的精灵图。

ChatGPT 和 Codex 应该会跳过它们不认识的键。这还有待验证。Buddy 从不写入它们的宠物。

[制作宠物的提示词](make-a-pet.md#the-prompt)里有一段讲各形态的精灵图和颜色。

### 特效的颜色

**已实现**。它取宠物休息时最常见的鲜明色相。

- **只有色相来自宠物**。颜色的亮度和浓度始终相同，这样白天和夜里都看得清。深蓝的宠物和浅蓝的宠物，颜色是一样的。
- **灰、黑、白没有鲜明的色相**，浅淡的颜色也没有。如果宠物只有这些颜色，就用 [`glint`](#the-effects) 的白色。
- **透明的部分不算**。
- **它取自所画的精灵图**，所以某个形态的精灵图换了颜色，特效的颜色也不同。

**`pet.json` 里的 `aura` 可以指定另一种颜色**，写成 `#` 加六位十六进制数字，对所有形态有效。它会照原样使用，无论多深多浅，只是接近白色的颜色[在桌面上会变深](#the-effects)。写成别的就当作不存在，也没有命令会提示。到了 Legendary，宠物和所有宠物一样用金色。

## 特效

特效有三种，每种的强度从 0 到 3，另外还有一种瞬间的特效。前三种已在 `buddy watch` 和桌面上实现，用于所画的形态。迸发已在桌面上实现，也只用于桌面。**从现在起，视觉特效只给桌面宠物增加**，这是[项目所有者的决定](https://github.com/JinyangWang27/buddy/blob/main/docs/decisions/035-forms-by-level.md#who-decided)。`buddy watch` 现在画的就是最终的样子，mod 则不画任何特效。

| 特效 | 它是什么 |
| --- | --- |
| `glow` | 剪影周围一圈静止的光边（光晕） |
| `aura` | 在它周围缓缓升起的光缕（灵光） |
| `particles` | 几颗上升的光点（粒子） |
| `burst` | 从剪影向外扩散并变暗的光，带几点火花（迸发）。只在桌面上有，用户让 Buddy [进化](#evolve)时播放一秒半 |

一个形态就是一行数字：

| 形态 | `glow` | `aura` | `particles` | 颜色 |
| --- | --- | --- | --- | --- |
| `hatchling` | 0 | 0 | 0 | — |
| `evolved` | 1 | 0 | 0 | 一种 |
| `awakened` | 1 | 1 | 0 | 一种 |
| `ascended` | 2 | 2 | 0 | 一种 |
| `ascended-2` | 2 | 2 | 1 | 一种 |
| `ascended-3` | 3 | 3 | 2 | 两种 |
| `legendary` | 3 | 3 | 3 | 两种，金色 |

`Colors`（颜色）一列指灵光和粒子的颜色。在两种视图里，光晕和灵光越强，范围越远；粒子越强，光点越多：4、7 或 10 颗。这些数字还可能微调，但从一个形态到下一个，哪一项都不能变小。

- **这些数字和形态的名字只定义一次**。其他程序从 `buddy status --json` 获取名字，从[数据流](https://github.com/JinyangWang27/buddy/blob/main/docs/evolution.md#in-the-stream)获取数字，自己不保存对照表。
- **物种的颜色**见下表。你自己的宠物，颜色[来自宠物本身](#the-color-of-its-effects)，除非它的 `pet.json` 指定了一种。到了 Legendary，都是金色。
- **光晕是该颜色的浅色调**，向白色靠近五分之四，你自己的宠物也一样。如果直接用原色，同色宠物旁边的光边看起来就像宠物的一部分，边缘像是糊了。到了 Legendary，只有宠物周围的第一圈用金色的这种浅色调，再往外的光晕就是金色本身。
- **在桌面上，浅色光晕的第一圈之外，还有形态主色的一层淡影**，到光晕之外一圈处消失。桌面宠物的背后可能是任何东西，在浅色背景上，光靠浅色调几乎看不见。有了它，在离宠物两圈的地方，每个物种的 `evolved` 光晕与白色、与黑色的距离都不小于 45。Legendary 没有淡影，因为它的光晕在那里已经是金色；`buddy watch` 也没有。
- **在桌面上，接近白色的颜色会变深**，例如 `glint` 的颜色、没有鲜明色相的自制宠物的颜色，或者 `aura` 同样很浅的自制宠物的颜色。色相保持不变，而且只加深到在白色桌面上看得出来为止：稀薄的地方，例如淡影，与白色的距离为 160；浓密的地方，例如光点，为 75。光边保持原样，所以迸发的火花在 `glint` 旁边的白色背景上几乎看不出来，因为它们用的是光边的颜色。其他物种和 Legendary 的颜色离白色够远，保持不变，`buddy watch` 也不变。
- **宠物周围的第一圈属于光晕**。光晕在那里几乎不透明，再往外逐渐淡去。光缕从这一圈之后开始，所以轮廓始终清晰。只有光点和迸发的火花可以越过它。
- **光边与宠物的边缘分得清**。在物种至少 90% 的边缘处，无论白天还是夜里，两种颜色的距离都不小于 45。这是红、绿、蓝空间里的直线距离，黑与白在其中相距 442。距离更近的只是小块地方，例如 `sprout` 两脚之间浅色的肚子。每个形态都是如此。你自己的宠物不做这项检查：几乎全白的宠物，光边会和它自己的颜色很接近。
- **形态有两种颜色时**，第二种是同一色相的较浅颜色，向白色靠近一半，金色也是如此。光缕浓密的地方颜色更浅，光点则全是浅色。
- **特效不取决于它围着的是什么**。它只根据宠物的剪影、时间，以及形态的数字和颜色算出来，从不改变宠物的任何像素。所以，剪影相同的物种和自制宠物，只要颜色也相同，特效就一样；新增形态或宠物也不需要新的特效种类。
- **剪影、时间和数字相同，画面就相同**，看起来随机的部分也是如此。对迸发来说，时间从它开始时算起。
- **迸发用的是形态的颜色**，前沿是光晕的浅色调，后面是主色。

| 物种 | 特效的颜色 | 灵光和粒子 | 光晕 |
| --- | --- | --- | --- |
| `glint` | 抛光金属的白色 | `#e8f0fc` | `#fbfcff` |
| `sprout` | 叶绿色 | `#54be4c` | `#ddf2dc` |
| `ripple` | 水蓝色 | `#3a86f6` | `#d8e7fe` |
| `ember` | 火焰橙 | `#ff7624` | `#ffe4d4` |
| `pebble` | 暖赭色 | `#d48e28` | `#f7e9d4` |
| `dragon` | 龙鳞的翡翠绿 | `#46b084` | `#daf0e7` |
| 全部，到了 Legendary | 金色，以及较浅的一种 | `#ffc83c`、`#ffe39d` | `#fff4d8`，第一圈之外为 `#ffc83c` |

在一天中的任何时候，每种颜色都能和宠物身后的沙滩、大海区分开。

### 什么时候安静下来

终端不知道系统的减弱动态效果设置，所以只有桌面会遵循它；对 `buddy watch`，可以用 `buddy look --effects off`。

| 什么时候 | 还剩什么 |
| --- | --- |
| 有会话在等 | 光晕 |
| 宠物在打盹 | 光晕 |
| 桌面宠物是灰的，因为数据流已结束或正重新开始 | 光晕，也是灰的 |
| 用户正在给桌面宠物换[另一种尺寸](desktop.md#the-size) | 与减弱动态效果时一样 |
| `buddy watch` 在安静的窗格里，即不足 80 列或 24 行 | 什么都没有 |
| 桌面上，系统设置为减弱动态效果 | 光晕，迸发则换成时长相同的静止闪光 |
| `buddy look --effects off` | 什么都没有，也没有迸发 |

**有会话在等，或者宠物在打盹，都不妨碍迸发播放**，因为这是用户要求的。这时数据流同样会要求播放它。播放中有会话开始等待，也不会打断它。宠物和平时一样，立刻招手并显示数字。光缕和光点仍按上表保持安静。

**被打断的迸发之后不会接着播**。宠物变灰时就会打断它。`--effects off` 不会打断它。**宠物被拖动时，进化会等着**，连同它的迸发和名字，直到宠物被放下；如果那时不显示它的形态，这次进化就不再提起。如果那时特效已经关闭，就只显示名字。如果选定的是 `hatchling`，特效开或关时数据流看起来都一样，所以迸发照样播放。如果同一次拖动期间还升到了新等级，就显示升级的文字来代替名字，迸发仍然播放。

## 限制

- mod 不画任何特效。
- 两台设备可能显示不同的形态，直到双方都有最新的日志，并且版本相同。
- 你自己的宠物只有特效会变，除非它有[各形态的精灵图](#a-sheet-for-a-form)。
- 手写日志的人可以得到[任何等级](https://github.com/JinyangWang27/buddy/blob/main/docs/progression.md#honest-xp)，也就可以得到任何形态。
- 通过同步得到进化的设备，会直接显示新形态，不作任何说明。
- 如果数据流恰好在进化的同一刻重新开始，这次进化不会演示出来。
- 手写的 `evolved` 事件不会带来超出等级的形态。
