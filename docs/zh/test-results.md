# 给智能体看的简短测试结果

## 只看失败的测试

`buddy run test-failures` 读取 `cargo test` 的输出，打印各项计数和每一个失败，包括失败的位置和消息。它是给智能体用的，省得它读几百行输出；不想读这么多的人也可以用：

```sh
set -o pipefail
cargo test --no-fail-fast 2>&1 | buddy run test-failures
```

- **`set -o pipefail`** 让 bash 和 zsh 也报告 cargo 的失败。没有它，shell 只看得到 Buddy 的退出码。
- 保留 `2>&1`。编译错误、测试二进制文件的名字，以及 cargo 自己报告某个目标失败的那句话，都写在 stderr 里。缺了这些，没有失败的运行就得不到答案。用 `-q`、`--show-output` 或 `--nocapture` 时也是这样。
- **保留 `--no-fail-fast`**。它一次列出所有二进制文件的失败。没有它，cargo 遇到第一个有失败的二进制文件就停下，答案里也会说明这一点。在几个二进制文件都有失败的[试验](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#whole-tasks)中，被告知使用这个技能的智能体，在较大的项目里不加这个选项需要 15 次请求，加上需要 8 次；在较小的项目里分别是 9 次和 6 次。这是两次测量，用的提示词不同。
- 没有失败时退出码是 0；有测试失败或编译不过时是 1；没有答案时是 2，例如输出被截断，或者其中有正常运行不会出现的行。
- **退出码是 2 时**，stderr 会说明为什么没有答案。紧跟在管道之后，bash 的 `${PIPESTATUS[0]}` 或 zsh 的 `${pipestatus[1]}` 就是 cargo 的退出码，能说明测试是否通过，前提是管道里只运行了一个 cargo。每个 `cargo test` 都要有自己的管道，因为有好几个时只有最后一个算数。这时只靠 `pipefail`，运行成功和失败看到的都是 2。如果不允许命令读取这些变量，就不带管道再运行一次测试，读那条命令的退出码。在用 Claude Code 2.1.358 做的 10 次试验中，智能体每次都尝试读取一次这些变量，[每次都被宿主拒绝](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#when-it-refuses)。
- `--json` 给出同样的内容，供程序读取。
- **省略的内容就没有了**，因为 Buddy 什么都不保存。要看全部输出，就不带管道再运行一次测试。
- 它不需要钩子，不需要有 Buddy，在任何目录都能用。智能体不会自己知道有这个命令。想让你的智能体使用它，就把上面的命令写进给它的指令。在 Claude Code 里，允许 `Bash(cargo test:*)` 和 `Bash(buddy run:*)` 就够运行这条管道了，试的时候没有加 `set -o pipefail`。
- **它给智能体带来的**，是一个列出每个失败名字的简短答案，或者明确拒绝回答。[按完整任务测量](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#whole-tasks)，这意味着测试运行次数比智能体自己做时少，上下文也更小。测量只用了一个模型和两个虚构的小项目，其中较小的那个只测过答案的第一版，那一版在那里大约短 7 %。答案最多 8000 字节，因为在试验中，Claude Code 把失败命令的[较长结果截短](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#what-the-agent-did)到 10,000 个字符。

格式、限制和它读不懂的内容，见[技能](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#first-skill--test-failures)。已在 macOS 上用 zsh 5.9 和 bash 3.2 试过，也由 Claude Code 里的智能体试过。

**对于 Python**，同一个命令也能读 pytest 的输出：

```sh
pytest 2>&1 | buddy run test-failures
```

使用时不要加 `-x`、`-s`、`-qq` 和 `-rA`。pytest-cov 的输出也能读，覆盖率低于 `--cov-fail-under` 算作失败。如果别的插件在输出里加了一段内容，没有失败的运行就得不到答案（退出码 2），有失败时仍能读出来。能读哪些选项的输出，见[技能](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#the-output-of-pytest)。这种格式还没有用智能体测量过。

## 给智能体的一条命令

如果仓库里有[配方](#recipes-in-the-terminal)，而且你已经学习（learn）了它，智能体只需要一条短命令，不用管道，也不用 shell 变量：

```sh
buddy run unit-tests
```

1. 把定义放进仓库，存为 `.buddy/skills/unit-tests.json`：

   ```json
   {
     "v": 1,
     "id": "unit-tests",
     "command": ["cargo", "test", "--no-fail-fast"],
     "reducer": "test-failures"
   }
   ```

2. 在这个仓库里打开终端，运行 `buddy learn unit-tests`。它会显示将要运行什么，然后询问你。这一步智能体不能替你做，而且每台设备、每个克隆都要做一次。
3. 在给智能体的指令里告诉它，例如：“用 `buddy run unit-tests` 运行测试。退出码 0 表示全部通过，1 表示有失败，其他值表示没有结果：请读 stderr。答案本来就很短，请全部读完，不要用 `tail` 或 `head`。”

- **保留最后一句**。在有 15 个失败的试验中，指令里没有这句话时，10 个智能体里有 5 个用 `tail` 截断了答案：[名字在开头时](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#recipe-against-pipe) 5 个里有 2 个，[名字在末尾时](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#after-the-fix) 5 个里有 3 个。加上这句话、名字又在末尾时，5 个里一个也没有。这可能是偶然：即使这句话毫无作用，10 个里有 5 个对 5 个里有 0 个，100 次里也大约会出现 8 次（Fisher 精确检验，单侧）。用 `tail` 截断的答案[通常仍有名字和计数](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#cut-by-the-reader)，但没有每个失败的原因。
- **让智能体单独调用它，或者把它放在一次调用的最后**。如果后面还有别的命令的输出，宿主可能会[把两段输出合在一起，截掉中间](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#cut-by-the-reader)，名字也会随之丢失。这条建议没有用智能体试过。
- 对于 Python，命令可以是 `["uv", "run", "pytest"]` 或 `["./.venv/bin/pytest"]`。[其他写法会被拒绝](#what-an-approval-is)。
- 不用 `pipefail` 也有这些[退出码](#what-a-run-does)，而且只有命令本身的退出码也是 0 时才会得到 0。
- **在智能体里长期允许 `buddy run`，就等于允许你学习过和以后会学习的所有配方**，不管在哪里调用，也不管智能体给它什么环境。请改为允许带名字的完整命令，例如 Claude Code 里的 `Bash(buddy run unit-tests)`。在 [10 次试验](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#recipe-against-pipe)中，这条规则就够运行测试了。
- 如果定义里没有写，**它的时间限制是 10 分钟**。宿主对命令的时间限制可能更短。
- 它自己什么都不写，但命令想写什么就能写什么，和你自己运行时一样。如果沙箱不让 Buddy 访问它的数据目录，它以 3 退出。
- 已在 macOS 上用 Claude Code 里的智能体试过。没有在 Windows 上试过，那里会拒绝配方。

## 终端里的配方

已经实现，是“在你工作的地方使用技能”这一大阶段的第一步。**配方**由两部分组成：一条你本来就会运行的命令，和一个随 Buddy 提供、把命令输出变成简短答案的精简器（reducer）。仓库带来定义，你批准一次，之后一条短命令就能运行它：

```sh
buddy skills            # what is there, and what was learned here
buddy learn unit-tests  # look at it and approve it, only in a terminal
buddy run unit-tests    # run it, also by an agent
buddy forget unit-tests # take the approval back
```

它去掉了智能体在最初的[测量](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#whole-tasks)中遇到的两个麻烦：带管道的长命令，以及被管道掩盖的退出码。[与管道对比测量](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#recipe-against-pipe)时，它没有用更多轮次，但在较大的项目里，5 个智能体中有 2 个用 `tail` 截断了答案，没有看到全部失败。自从[答案的末尾有了名字和计数](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#after-the-fix)，截断答案的智能体也看到了所有失败的名字。

### 定义

每个配方一个文件，放在工作树根目录下的 `.buddy/skills/<id>.json`：

```json
{
  "v": 1,
  "id": "unit-tests",
  "about": "Runs the unit tests and returns the failures",
  "command": ["cargo", "test", "--no-fail-fast"],
  "reducer": "test-failures",
  "timeout_seconds": 300
}
```

| 键 | 规则 |
| --- | --- |
| `v` | 1 |
| `id` | 文件的名字。最多 40 个小写字母、数字和连字符，以字母开头。不能是内置技能的名字。 |
| `about` | 可以省略。最多 200 个字符。 |
| `command` | 程序和最多 99 个参数。不经过 shell，所以其中什么都不会展开。 |
| `reducer` | `test-failures`，目前只有这一个 |
| `timeout_seconds` | 1 到 3600。省略时是 600。 |

- 有其他的键、有重复的键、内容不是 JSON 对象，或者文件超过 8 KiB，都是错误。文件本身或它上层的文件夹是链接，也是错误。
- **不带斜杠的程序**在你批准配方时到 `PATH` 里查找。找到的绝对路径会保存下来，以后运行的就是它，不管那时 `PATH` 是什么。这个路径经过所有链接最终指向的文件也会保存并显示出来。**如果以后它指向了别的文件，就要重新学习这个配方**。有的包管理器把每个版本放在单独的文件夹里，例如 Homebrew，用它们更新之后也是这样。`PATH` 里不是绝对路径文件夹的部分会跳过。程序如果在仓库里，或者指向仓库里，`learn` 时和每次运行时都会被拒绝，因为那样所有工作树用的都会是其中一个工作树里的程序。
- **带斜杠的程序**是从工作树根目录算起的路径，例如 `./scripts/test`。每个工作树运行自己的那一个。指向仓库外的路径会被拒绝，绝对路径也会被拒绝。

### 批准意味着什么

`buddy learn` 显示程序的完整路径、每行一个的参数、精简器、时间限制、仓库，以及回答“是”意味着什么。**提问时附有一份摘要，放得进 24 行 80 列的一屏**，不管定义有多长：程序、它指向什么、参数的个数、上面的完整内容占多少行、仓库，以及回答“是”意味着什么。只有在摘要里，长路径才会从中间截断，并注明少了多少个字符。摘要上方有完整的内容。参数放在引号里，除了可打印的 ASCII，其他字符都写成字符编号。所以空格、控制字符或者长得像别的字母的字母，都藏不住东西。如果这个配方以前用另一份定义学习过，两份都会显示。

- **提问和回答都需要终端**，也没有提前同意的选项。这样智能体就不会无意中自己学习配方。如果智能体能以你的身份运行任何命令，这就挡不住它：它可以造一个终端，或者直接写保存批准的文件。
- **批准只对定义的每一个字节、一个仓库和这台设备有效**。换一个克隆、文件夹的副本或者另一台设备，都会重新询问。改动一个字节也一样。
- **仓库靠它的公共 git 目录的路径来识别**。链接的工作树共用批准，但只限仓库自己列出的那些。如果只是有一个 `.git` 文件指向它，会被拒绝。**如果你删掉一个仓库，又在同一路径放了另一个**，对于同一份定义，批准在那里也有效。
- **每个名字只有一个批准**。如果两个工作树的定义不同，只有最后学习的那个能运行。
- 批准连同整份定义保存在[数据目录](https://github.com/JinyangWang27/buddy/blob/main/docs/architecture.md#data-directory)的 `recipes.json` 里，在 `events/` 之外。如果那个位置是链接或其他不是普通文件的东西，就不会读取它，任何配方都不运行。仓库里或同步来的日志里的任何内容都不算批准。如果数据目录在仓库里面，这个仓库的配方都不运行。仓库的 git 目录、主工作树和它列出的所有工作树都算在里面。
- **对于 Python 项目**，`["uv", "run", "pytest"]` 在每个工作树里都能用，`["./.venv/bin/pytest"]` 在有这个环境的地方也能用。如果激活的环境在仓库里，`["pytest"]` 会被拒绝，因为那样所有工作树用的都会是其中一个的环境。`["./.venv/bin/python", "-m", "pytest"]` 也会被拒绝：那个文件是一个链接，指向仓库外的 Python。
- 子模块、git 目录单独存放的仓库和没有 git 的文件夹，目前都会被拒绝。

**批准是同意，不是隔离**。哪些东西没有固定下来，见[这张表](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#what-a-skill-of-your-own-is)，首先是命令所运行的代码，还有环境。

### 运行时做什么

它只读一次定义，和批准比较，然后启动比较过的内容：在你所在工作树的根目录里，用你的环境，没有输入。stdout 和 stderr 进同一个管道，保持先后顺序。**它从不提问**。答案就是精简器的答案，可以是最多 8000 字节的[文本](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#the-answer-as-text)，也可以是 [JSON](https://github.com/JinyangWang27/buddy/blob/main/docs/skills.md#the-answer-as-json)。什么都不保存，也没有 XP。

**“通过”需要三个见证**：精简器的两道检查，以及命令的退出码 0。如果输出和退出码互相矛盾，不管是哪种矛盾，都没有答案。

| 退出码 | 含义 |
| --- | --- |
| 0 | 精简器和命令都认为一切正常 |
| 1 | 两者都认为有失败 |
| 2 | 没有可信的答案：精简器读不懂输出，输出和命令的退出码矛盾，或者输出超过 8 MiB。stderr 会说明是哪一种，并给出命令的退出码。参数错误也是 2，和其他命令一样。 |
| 3 | 没有在这台设备上为这个仓库学习过，或者无法读取批准 |
| 4 | 定义不是学习过的那一份，或者程序指向的文件和当时不同 |
| 5 | 这里没有配方：没有仓库，仓库被拒绝，没有这个定义，或者定义是链接、太长或不是文本。在 Windows 上总是 5。 |
| 6 | 程序无法启动，或者已经不在原来的位置。对于仓库里的程序，如果它现在指向仓库外，也是 6。 |
| 7 | 程序被信号终止。它启动的东西也会一并终止。 |
| 8 | 到了时间限制仍在运行，所以被终止。如果精简器能看出哪个测试还在运行，stderr 会写出它的名字。 |
| 129, 130, 143 | Buddy 自己收到 SIGHUP、SIGINT 或 SIGTERM，被要求结束。调用它的程序已经不在时，也是 129。 |

从 2 开始，stdout 都是空的，原因写在 stderr 里；对于 3 和 4，还会写出你需要运行的命令。拒绝时不会复述未批准的定义里的任何内容，因为读它的是智能体。`buddy skills` 也不会复述。

- **程序没有终端**。它的 stdin 是空的，而且它在自己单独的会话里运行，所以也打不开 `/dev/tty`。为此，Buddy 用 `buddy-apart` 这个名字再次启动自己的二进制文件，由它离开终端，然后变成那个程序。这个名字不是 Buddy 的命令，对于本来就能运行任何程序的人，也没有多给什么。程序如果要求输入密码或确认，会立刻得不到回答。假如它在 Buddy 的会话里，系统会把它暂停，直到时间限制，而智能体反正也没法回答。
- **程序有自己的进程组**。到了时间限制或收到信号时，整个组会被要求结束，2 秒后强制杀死。已经暂停的程序也不例外。所以卡住的测试二进制文件不会比 cargo 活得更久。自己换到别的进程组或会话的东西则会留下来，例如脚本里 `set -m` 之下的作业。如果 Buddy 自己被 SIGKILL 杀死，程序会继续运行。
- **程序自行结束时留下的、仍在运行的东西**，例如构建服务器，会继续运行，和没有 Buddy 时一样，不管退出码是什么。如果它占着管道不关，Buddy 等 2 秒，然后根据已经写出的内容回答。
- 时间限制始终存在，因为智能体在等一个卡住的测试时，没有别的办法知道它卡住了。宿主自己的限制可能更短。
- **在 Windows 上，`learn` 和 `run` 会拒绝配方**。在那里，要终止命令启动的所有东西，需要用作业对象（job object）。
- 如果答案省略了内容，提示里会给出运行单个测试的命令。它的开头和配方的命令一样，到 `pytest` 或 `cargo test` 为止。如果配方没有直接写出这两者的名字，例如用的是脚本，提示里就只有工具的名字。
