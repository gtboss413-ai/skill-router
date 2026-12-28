# Skill Router

**简体中文** · [English](README.en.md)

**直接说任务，让当前模型选择 Skill。** 安装时将一条简短规则写入所选 Agent 的用户指令。重启并新开会话后，即使没有派发 Hook，支持该指令入口的客户端也能让模型按意图选择已有技能。无需另配模型、API Key 或向量服务。

[下载最新版](https://github.com/gtboss413-ai/skill-router/releases/latest) · [支持的 Agent](#支持的-agent) · [Windows 安装](#windows-安装) · [Mac 安装](#mac-安装) · [第一次使用](#第一次使用) · [工作原理](#工作原理) · [常见问题](#常见问题) · [本地向量模型](#本地向量模型)

## 有什么用

假设你的 Agent 里装了代码审查、故障排查和文档写作三个技能。你说“帮我看一下这个 PR 有没有漏掉空值处理，只列问题”，模型可以根据任务选择代码审查。你接着说“把修复方法整理成一段给用户看的说明”，模型可以改用文档写作。你不必每次都记住技能名称。

- **沿用当前模型。** 在 DSH 里由 DSH 当前选用的模型判断，在 Codex 里由 Codex 当前选用的模型判断。切换模型后继续用新模型，无需给路由器单独配置 GPT 或 API Key。
- **少占用上下文。** 路由器不会为选技能再发起一次聊天请求，也不会每轮重复发送整份技能清单。会话指引、候选提示和实际加载的技能正文仍会占用上下文。
- **内置版可离线召回。** v0.3.0 完整安装包自带量化向量模型，自动发现当前 Agent 的技能，不需要另装向量服务。
- **按 Agent 单独安装。** 一次只配置选中的 Agent。安装前能查看路径，改写已有配置前会备份。原有的模型、账号和执行权限保持不变。

> 新电脑只需先装好一个能对话的 Agent。完整包在首次安装时添加只读示例 [router-meeting-notes](assets/router-meeting-notes/SKILL.md)。已有同名目录或技能根目录是符号链接时跳过。不会复制其他 Agent 的技能。

## v0.3.0 完整包安装

**按处理器选择一个 ZIP（约 587 MiB）。** 三个平台的安装包均内置 Qwen3-Embedding-0.6B Q8_0、CPU 推理程序和会议纪要示例。完整解压，保留 `bin/qwen.gguf` 和可执行文件在同一目录。下载、解压和安装副本合计建议预留至少 2 GiB 空间。

Windows x64、Windows ARM64 解压后双击 `setup.cmd`，Apple 芯片 Mac 双击 `setup.command`。选择 Agent，输入 `I`，重启并新建会话。[直接试用](#第一次使用)。

升级时先退出 Agent，从旧包选择 `U` 卸载后再用新包安装。保留用户配置和修改过的示例。若已有 `config.json`，请查看[向量模型优先级](#本地向量模型)。

### [下载 v0.3.0](https://github.com/gtboss413-ai/skill-router/releases/tag/v0.3.0)

| 你的电脑 | 下载含可执行程序的 ZIP | 解压后从这里开始 |
| --- | --- | --- |
| Windows，Intel 或 AMD 处理器 | [skill-router-0.3.0-qwen-windows-x64.zip](https://github.com/gtboss413-ai/skill-router/releases/download/v0.3.0/skill-router-0.3.0-qwen-windows-x64.zip) | 双击 `setup.cmd` |
| Windows，ARM 处理器 | [skill-router-0.3.0-qwen-windows-arm64.zip](https://github.com/gtboss413-ai/skill-router/releases/download/v0.3.0/skill-router-0.3.0-qwen-windows-arm64.zip) | 双击 `setup.cmd` |
| Mac，Apple 芯片（M 系列） | [skill-router-0.3.0-qwen-macos-arm64.zip](https://github.com/gtboss413-ai/skill-router/releases/download/v0.3.0/skill-router-0.3.0-qwen-macos-arm64.zip) | 双击 `setup.command` |

上面三个包都带源码和预编译程序，**无需安装 Rust**。GitHub 自动生成的 `Source code` 归档只有源码。Intel Mac 暂无预编译包，可按[从源码构建](#从源码构建)自行尝试。

预编译程序未经 Windows 代码签名或 Apple 公证。可先对照 [skill-router-0.3.0-qwen-SHA256SUMS.txt](https://github.com/gtboss413-ai/skill-router/releases/download/v0.3.0/skill-router-0.3.0-qwen-SHA256SUMS.txt) 核对下载文件。Windows 在 PowerShell 运行 `Get-FileHash .\skill-router-0.3.0-qwen-*.zip -Algorithm SHA256`，macOS 在终端运行 `shasum -a 256 skill-router-0.3.0-qwen-*.zip`。找到校验文件中对应的文件名，确认摘要一致后再解压。

## 支持的 Agent

Windows 和 macOS 使用相同的安装编号。点击 Agent 名称可查看对应的 Hook 或插件文档。

| 编号 | Agent | 命令行 ID | 用户指令文件（默认位置） |
| --- | --- | --- | --- |
| 1 | [Codex](https://learn.chatgpt.com/docs/hooks) | `codex` | `~/.codex/AGENTS.md` |
| 2 | [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/user/develop/basic/index.md) | `dsh` | `~/.dsh/AGENTS.md` |
| 3 | [TRAE 国内版](https://docs.trae.cn/ide_hook-configuration-reference) | `trae-cn` | `~/.trae-cn/user_rules/skill-router.md` |
| 4 | [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/) | `qwen` | `~/.qwen/QWEN.md` |
| 5 | [Kimi Code](https://moonshotai.github.io/kimi-code/en/customization/hooks) | `kimi` | `~/.kimi-code/AGENTS.md` |
| 6 | [CodeBuddy Code](https://www.codebuddy.ai/docs/cli/hooks) | `codebuddy` | `~/.codebuddy/rules/skill-router.md` |
| 7 | [Qoder 国内版](https://docs.qoder.cn/user-guide/hooks) | `qoder-cn` | `~/.qoder-cn/AGENTS.md` |
| 8 | [Qoder 国际版](https://docs.qoder.com/extensions/hooks) | `qoder` | `~/.qoder/AGENTS.md` |

Codex 已有非空的 `AGENTS.override.md` 时优先用它。安装器会展示实际文件和规则，备份已有内容，仅追加带 `<!--skill-router-->` 标记的一小段。不会改写项目、授予权限或代替你信任 Hook。限制自动调用请使用宿主原生权限，路由器配置只约束路由器的提示。

在 macOS 的隔离账户目录中，用真实 CLI 和本地模拟接口检查了 Codex、DSH（含桌面版自带 CLI）、Qwen Code、Kimi Code 和 CodeBuddy Code 的模型输入。TRAE 和两版 Qoder 验证到文件安装和事件协议。具体客户端、模型和权限会影响是否调用技能。Windows 使用 Wine 测试。另用 Qwen Code 搭配本机 Qwen 3.5 4B 实测，未点名的果园用水异常请求曾触发示例技能。该模型也出现过直接回答的情况，单次成功不能代表所有请求。

## Windows 安装

1. 右键 ZIP，选择“全部解压”。打开解压后的 `skill-router-0.3.0-qwen` 文件夹，确认 `setup.cmd` 和 `bin` 文件夹在同一级。不要单独移动脚本。
2. 双击 `setup.cmd`。输入上表中的 Agent 编号并回车。例如，**DSH 输入 `2`，Codex 输入 `1`**。
3. 核对菜单显示的 Agent、配置文件和程序位置。输入字母 `I` 并回车安装，直接回车取消。安装到当前用户目录，无需管理员权限。
4. 重启 Agent 并新开会话。检查安装器显示的本地候选数量，再按下方方法验证。若要使用额外的 Hook 或插件提示，请在宿主中审核并按需信任。

Windows 上 Kimi Code 和 CodeBuddy Code 的 Hook 需要 Git Bash，TRAE 国内版 Hook 使用 PowerShell。

## Mac 安装

1. 解压 macOS ARM64 包。打开“终端”，输入 `cd` 和一个空格，把包含 `bin` 的解压目录拖到终端里，按回车。
2. 查看版本并打开安装菜单。

   ```sh
   ./bin/skill-router --version
   ./bin/skill-router --setup
   ```

3. 输入 Agent 编号并回车。例如，安装到 Qwen Code 输入 `4`。核对配置和程序路径，再输入字母 `I` 并回车。直接回车取消。
4. 重启 Agent 并新开会话。检查安装器显示的本地候选数量，再按下方方法验证。若要使用额外的 Hook 或插件提示，请在宿主中审核并按需信任。

要给多个 Agent 安装，请为每个 Agent 分别运行一次菜单。**安装完成后，日常只需使用原来的 Agent，无需每次启动安装器。**

## 第一次使用

### 在 Agent 里试一次

在完整包安装后的新会话中发送“请把以下会议记录整理成决策和待办：周五小李交报告。”也可点名 `$router-meeting-notes`。示例会列出负责人、事项和截止日期。下面另用 [irrigation-check](examples/skills/irrigation-check/SKILL.md) 说明已有技能的用法，可替换为自己的技能。

| 想试什么 | 发送给 Agent 的消息 |
| --- | --- |
| 让当前模型自行选择 | 昨天同面积、同作物的三个地块分别用水 20、19、85 吨。请找出异常地块并列出依据，只分析数据。 |
| 明确指定 Skill | 使用 irrigation-check 对比 A、B、C 三个同面积地块昨天的用水量，分别是 20、19、85 吨。请只列异常和依据。 |

查看工具记录，确认模型实际读取了 `SKILL.md` 或调用了原生技能工具。直接答对结果不能证明触发。模型可能跳过技能，尤其是只有技能名、描述不明确、仅允许手动调用或模型不支持工具时。

**安装自检**　在解压目录执行下面的命令。其他 Agent 请将 `codex` 换成表中 ID。

- Windows PowerShell — `.\bin\skill-router.exe --agent codex --doctor`
- macOS — `./bin/skill-router --agent codex --doctor`

`policyInstalled` 检查原生规则，`registered` 检查注册项，`binaryMatches`、`adapterMatches` 检查程序和适配器。`automaticSkills` 是本地候选数，实际可见清单以宿主为准。为 0 时先在 Agent 中确认技能目录和项目。`trust: unknown` 表示安装器未判定信任状态。在 Codex CLI 用 [`/hooks`](https://learn.chatgpt.com/docs/hooks) 审核，使用 `/skills` 核对技能。自检不会调用模型。

全新安装后，确认 `bundledFilesReady` 为 `true`，`embeddingModel` 为 `Qwen3-Embedding-0.6B-Q8_0`。以 Codex 为例，按系统选择下面一条命令。正常情况下，`recall.backend` 为 `semantic`，候选中包含 `router-meeting-notes`。这一步可单独验证本地召回。

```powershell
'{"prompt":"Turn these meeting notes into action items with owners and deadlines."}' | .\bin\skill-router.exe --agent codex --explain
```

```sh
echo '{"prompt":"Turn these meeting notes into action items with owners and deadlines."}' | ./bin/skill-router --agent codex --explain
```

### 试跑随包示例

在含有 `bin` 和 `examples` 的解压目录打开 PowerShell 或终端。以下命令使用随包提供的配置和示例技能，模拟一次点名请求，不注册 Hook，也不调用聊天模型。

**Windows PowerShell**

```powershell
'{"prompt":"$irrigation-check"}' | .\bin\skill-router.exe --config .\examples\router.json --hook
```

**macOS 终端**

```sh
printf '%s\n' '{"prompt":"$irrigation-check"}' | ./bin/skill-router --config examples/router.json --hook
```

输出的 `hookSpecificOutput.additionalContext` 里应包含 `irrigation-check`。独立示例默认模拟 Codex 的 Hook，在其他 Agent 上使用时也不必安装 Codex。把命令里的 `$irrigation-check` 换成 `compare water usage` 再试一次。示例未开启向量服务，普通请求预期返回 `{}`，表示路由器没有追加提示。这里测试的是本地提示生成，Agent 实际调用需要在会话中确认。

## 工作原理

1. **加载规则。** 宿主将用户级规则和已有技能目录提供给模型。存在托管段时，`SessionStart` 不再重复注入。规则缺失时，能派发该事件的 Hook 可补发指引。DSH 由原生用户指令提供规则。
2. **收到请求。** 路由器检查当前可见的技能和显式点名。能唯一识别且允许使用时，给模型提示技能名。未点名时，内置模型可推荐一个候选，独立服务默认最多两个。服务超时或索引未就绪时跳过推荐。
3. **模型决定。** 如果没有本地建议，普通 `UserPromptSubmit` 返回 `{}`。当前模型仍能结合 Agent 自带的技能清单、描述和对话选择技能，也可以直接回答。每个 Agent 的原生工具和权限决定它能实际做什么。

**DSH 的接入方式**　 [本地插件](assets/dsh.mjs) 在 `agent/pre-step` 中处理通过宿主检查的用户文字，只向当前 Agent 提供它可见的候选，复用 [DSH 原生技能工具](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/skill/tool-skill/README.md)。已由原生 `/技能名` 加载的正文、被拒绝的消息、远端工作区和工具输出会跳过。

**Token 开销**　托管段不超过 180 个 UTF-8 字节。关闭向量服务、每个 Agent 放置 100 个测试技能后，8 个适配器各提交 36 次普通请求，288 次均未追加提示。沿用宿主目录，不重复注入整张清单，不增加路由专用聊天请求。宿主可能每轮携带规则，缓存计费和加载技能的成本取决于模型。

## 常见问题

| 现象 | 怎么检查 |
| --- | --- |
| 找不到 `setup.cmd` 或 `bin` | 确认下载的是上表对应平台的 ZIP，并已完整解压。Mac 在包含 `bin` 的目录运行命令。 |
| 安装器显示“配置未变” | 同一版本可以重复运行。核对选中的 Agent 和配置路径，重启 Agent 后在新会话验证。 |
| 安装后看不到技能 | 先检查 Agent 自己的技能列表和下方目录表。项目技能要在对应项目中检查。安装路由器不会给 Agent 增加技能权限。 |
| 本地示例成功，实际会话没有提示 | 核对 Agent 是否派发了 Hook 或启用了插件、是否信任该项，以及运行环境和安装时的用户目录是否相同。普通请求可能没有额外提示。 |
| 没有向量服务，需要另外装吗？ | 不需要。点名和当前模型的原生选择都能使用。向量服务只补充建议。 |
| 安装提示已有不同版本或文件被修改 | 保留现有文件，检查注册项、手动修改和备份。若安装正在进行，请等它结束后再试。 |

## 卸载

- **卸载步骤**　打开解压目录里的安装菜单，选择 Agent，输入 `U` 并回车，然后重启该 Agent。建议保留安装包，方便以后卸载。
- **保留的文件**　用户设置、其他 Hook、缓存和备份会保留。从安装副本执行卸载会保留正在运行的文件。遇到被手动修改的托管项或无法安全合并的配置，安装器会保护原文件。卸载仅移除完整的托管段。请将个人规则写在托管段外。

## 命令行与配置参考

<details>
<summary>用命令行预览、安装和排查</summary>

在解压目录运行。以下以 DSH 为例，换用其他 Agent 时把 `dsh` 换成对应 ID。省略 `--agent` 默认操作 Codex。已通过菜单安装的用户可以跳过 `--install`。

**Windows PowerShell**

```powershell
.\bin\skill-router.exe --agents
.\bin\skill-router.exe --agent dsh --preview
.\bin\skill-router.exe --agent dsh --install
.\bin\skill-router.exe --agent dsh --catalog
# .\bin\skill-router.exe --agent dsh --uninstall
```

**macOS 终端**

```sh
./bin/skill-router --agents
./bin/skill-router --agent dsh --preview
./bin/skill-router --agent dsh --install
./bin/skill-router --agent dsh --catalog
# ./bin/skill-router --agent dsh --uninstall
```

| 命令 | 能确认什么 |
| --- | --- |
| `--preview` | 预览注册内容、配置文件和目标路径，不写入配置。 |
| `--catalog` | 更新本地索引。检查 `skills`、`collisions` 和 `projectWarning`。项目技能需从目标项目目录运行，可使用程序的绝对路径。 |
| `--explain` | 在独立示例里用它替换 `--hook`，检查点名结果 `explicit`、决策方 `decisionBy` 和向量候选 `recall.candidates`。 |
| `--feedback FILE` | Codex 本地会话。区分提示投递与技能正文读取。`completed_with_read_without_hint` 表示未识别到路由提示但观察到完整正文读取的已完成轮次。仅统计可核对路径和内容的记录。 |

预览和索引无法证明 Agent 已实际派发事件。读取技能正文也不能证明其中的脚本执行成功。

</details>

<details>
<summary>配置文件、技能目录与点名规则</summary>

| Agent ID | 用户配置文件 | 项目技能目录 |
| --- | --- | --- |
| `codex` | `~/.codex/hooks.json` | `.codex/skills` |
| `dsh` | `~/.dsh/cordis.patch.yml` | `.dsh/skills` |
| `trae-cn` | `~/.trae-cn/hooks.json` | `.trae/skills` |
| `qwen` | `~/.qwen/settings.json` | `.qwen/skills` |
| `kimi` | `~/.kimi-code/config.toml` | `.kimi-code/skills` |
| `codebuddy` | `~/.codebuddy/settings.json` | `.codebuddy/skills` |
| `qoder-cn` | `~/.qoder-cn/settings.json` | `.qoder/skills` |
| `qoder` | `~/.qoder/settings.json` | `.qoder/skills` |

`~` 表示当前用户目录。支持绝对路径环境变量 `CODEX_HOME`、`DSH_HOME`、`DSH_AGENTS_HOME`、`QWEN_HOME`、`KIMI_CODE_HOME`。安装、运行和卸载时应使用同一组路径。

安装器把程序放入所选 Agent 用户目录下的 `skill-router/bin`。改写已有配置前，原文件会备份至 `skill-router/backups`。备份可能包含凭据，请留在本机。JSON 按事件合并并重新排版，Kimi 追加有边界标记的 TOML 块，DSH 追加 Cordis 顶层列表项。同一 Agent 的安装使用系统文件锁，避免并发覆盖。

默认读取所选 Agent 用户目录下的 `skills` 和表中的项目目录。Codex、DSH、Kimi、Qwen 和两个版本的 Qoder还会检查共享 `.agents/skills`，Codex 另读自己的 `plugins/cache`。DSH 优先读取最近 Git 根目录，支持直接子目录下的 `SKILL.md` 和单个 `名称.md`。其他适配器从当前目录检查到最近 Git 根目录，没有 Git 根时只检查当前目录。文件系统索引只提供候选，宿主自己的可见清单和权限始终优先。

新建技能时，在独立目录的 `SKILL.md` 开头填写 `name` 和 `description`，正文写明执行步骤。优先描述任务、输入和产物。可选的结构化字段见 [示例技能](examples/skills/irrigation-check/SKILL.md)。支持简单顶层字段，`description` 支持单行和常见折叠块。`requires-skills` 和 `conflicts-with` 用单行列表。`side-effects` 用 `read-only`、`none` 或具体副作用。仅手动技能可设 `disable-model-invocation: true` 或在 `agents/openai.yaml` 中声明 `allow_implicit_invocation: false`。复杂 YAML 请先通过 `--catalog` 核对。

显式点名支持 `$name`、`/name`、`use name`、`使用 name`。重复的短名优先匹配完整同名项，插件可用 `$plugin:name`。不能唯一解析的短名不代选。引文、围栏、路径和被否定的点名不构成调用。对于纯材料，建议使用代码围栏或引用标记。

</details>

<details>
<summary>调整候选数量、目录和项目偏好</summary>

不必建立配置文件。需要时创建 `<所选 Agent 用户目录>/skill-router/config.json`，例如 `~/.dsh/skill-router/config.json`。每次调用都会重新读取。也可通过 `--config PATH` 指定一个独立配置。下表中的字段都可省略。

| 字段 | 作用 |
| --- | --- |
| `roots` | 额外技能目录列表，支持相对于配置文件的路径。优先于默认目录。 |
| `maxCandidates` | 默认 2。设为 1 只给最优建议，设为 0 仅保留明确调用。 |
| `disabled`、`manual`、`managed` | 分别禁止、只允许点名、交给已有宿主管理。值均为名称数组。 |
| `prefer` | 候选近似时略微提高指定名称的权重。 |
| `examples`、`preferences` | 给任意标签添加自然语言样例，并将标签偏好关联到已安装技能。空数组可移除内置同名样例。示例见 [router.json](examples/router.json)。 |
| `defaults` | 设为 `false` 关闭内置意图样例和续问策略。配置向量服务后仍可比较技能向量，保护规则持续生效。 |
| `syntax` | 给 `verbs`、`prefixes`、`markedPrefixes`、`deny`、`readOnly`、`private` 追加本地化的指令和限制词。无需填写正则。 |
| `flow` | 按标签配置 `silent`、`inherit` 和 `references`。Codex 中只有意图与指代样例均通过向量判断，并且同一会话里有可信已完成回合时，才会延续阶段。压缩、回滚、记录损坏时放弃承接。详见 [flow.json](assets/flow.json)。 |
| `profiles` | 可选的分类组，结构是组名、标签、样例数组。与意图识别共享向量查询，仅作诊断信息，关闭向量时返回空对象。 |
| `projectSkills` | 设为 `false` 关闭项目技能发现。 |
| `projectSettings` | 默认关闭。开启后，最近的项目配置（如 `.codex/skill-router.json` 或 `.qwen/skill-router.json`）只可添加 `disabled`、`prefer` 或降低 `maxCandidates`。未知字段触发告警并停止自动建议。 |

内置资源编译进二进制，日常个性化请编辑用户配置。`examples/router.json` 的 `roots` 相对该文件解析，如果复制到其他位置，需要同步移动示例目录或改为自己的目录。项目设置不能修改模型、目录或提示正文。

</details>

## 本地向量模型

**v0.3.0 候选排序**　当两个技能得分接近时，路由器会对照技能摘要的排名和第三名的分差。证据充分时只补一个建议。如果已配置 `preferences`，弱意图也可以为一个匹配的技能提供支持，但不会触发阶段切换或继承授权。建议使用更短的 `Consider` 提示，复用同一次向量查询。原本没有建议的请求可能新增提示，实际 Token 总量取决于请求分布和宿主模型。

**内置 Qwen 模型**　安装时校验[模型](https://huggingface.co/Qwen/Qwen3-Embedding-0.6B) 并为已有技能生成索引，请等菜单提示完成。默认无需 Ollama、Python、API Key 或联网下载。索引齐全时，同一安装目录内的连续查询会复用一个本地 CPU 推理进程。首次查询仍需加载模型，空闲约 60 秒后自动退出。macOS 使用 Unix 域套接字，Windows 使用本机命名管道，不监听网络端口，不把查询写入缓存。批量建索引或本机通信不可用时使用单次推理。预置缓存只含公开样例向量。新增大量技能后可用 `--warm` 预热。语义样例对比暂停、撤销、知识问答与执行请求，只能减少候选，不会向对话添加样例。每次最多提示两个候选，仍有误提示、额外上下文和超时风险。宿主对话和信任要求不变。用 `--doctor` 查看模型及文件状态。详见[构建说明](tools/qwen/BUILD.md)。

**可选的 Potion 版（仅源码构建）** 首次安装后没有用户配置文件时，Rust 直接运行 [Potion multilingual 128M](https://huggingface.co/minishlab/potion-multilingual-128M) 的 4 位量化版。模型约 72.4 MiB，使用简化的空白和标点归一化。首次请求在本机计算父子块向量，后续复用缓存。多技能目录要求摘要支持并拉开分差，最多建议一个技能，不确定时由宿主决定。轻量模型在跨语言任务上的召回可能低于专用服务。

运行 `--doctor` 查看 `embeddingModel` 和 `automaticSkills`。内置向量不联网，不发起聊天请求。Agent 对话可能需要网络，技能描述、候选提示和正文可能占用上下文。宿主必须派发 Hook 或插件事件才能收到向量建议。只加载原生指令的客户端由当前模型自行选择。

已有用户 `config.json` 或显式指定 `--config` 时沿用文件设置，缺少 `embedding` 即关闭向量。环境变量 `SKILL_ROUTER_OFFLINE=1` 按历史约定关闭全部向量，正常断网使用无需设置。以下仅适用于可选的独立服务。

1. 准备一个可信的本机服务，确认它支持批量 `POST /v1/embeddings`。使用已加载的向量模型标识。安装器不会下载模型或启动服务。
2. 将下方字段合并到所选 Agent 的 `<Agent 用户目录>/skill-router/config.json`，例如 Codex 用 `~/.codex/skill-router/config.json`，DSH 用 `~/.dsh/skill-router/config.json`。不要覆盖原有设置。
3. 预热后用 `--explain` 查看 `recall.backend` 和 `recall.candidates`。普通请求超时预算默认 115 毫秒，可设为 10–500 毫秒。移除 `embedding` 或给 Agent 设置环境变量 `SKILL_ROUTER_OFFLINE=1` 即可停用。向量服务不可用时仍保留原生规则。

<details>
<summary>可选的本机向量服务与数据处理</summary>

可按本机服务调整以下端口和模型名。

```json
{
  "embedding": {
    "endpoint": "http://127.0.0.1:8080/v1/embeddings",
    "model": "your-local-model"
  },
  "timeoutMs": 115
}
```

只接受数值回环地址、明确端口和 HTTP 路径，不跟随重定向。需返回带 `Content-Length` 的 JSON，`data` 数组含 `index` 和 `embedding`。可指定 `dimensions`。仅兼容支持版本校验的服务时再填 `revision`。本地服务本身如何处理数据由该服务决定，请只连接可信服务。

建议首次启用或大量更新技能后先预热。以下命令在 macOS 解压目录运行，默认使用 Codex 的用户配置。其他 Agent 请在两条命令中都加上相同的 `--agent ID`。若指定 `--config`，预热、查询和诊断应使用同一份配置。

```sh
./bin/skill-router --warm
printf '%s\n' '{"prompt":"帮我简化代码，减少重复逻辑"}' | ./bin/skill-router --explain
```

**Windows PowerShell**

```powershell
.\bin\skill-router.exe --warm
'{"prompt":"Compare orchard water usage"}' | .\bin\skill-router.exe --explain
```

预热成功时 `complete` 为 `true`。每次普通请求至多发出一批向量查询，随批补齐最多三条缺失数据。父块向量未准备好时暂停建议，样例未齐时仅比较技能向量。服务和模型不同，推荐结果也会不同。

**父子块召回**　启用向量后，路由器保留每个 Skill 的摘要向量，并从 `SKILL.md` 正文的标题和段落中提取最多 12 个子块。单个源文件限 64 KiB。分数只取最相似的子块与父块加权比较，重复命中不累加。父块已有明确匹配时，子块需要拉开足够差距才会改变首选。最终只向当前模型提示技能名和必要的阶段或范围限制，不发送子块正文。

- 配置 `"parentChild": false` 可切回仅比较摘要的模式。关闭向量时不会生成子块向量。
- 默认不读取引用文件。设置 `"childReferences": true` 后，可额外读取正文中直接链接的前两个 `references/*.md` 文件，不递归。不要在这些文件中存放敏感内容。
- 首次预热会增加本机向量计算和缓存占用。复用相同内容的向量，修改或重新切分产生的新片段需要重新计算。通过 `--explain` 对比 `recall.children_ready` 和 `recall.children`。父块已齐、子块未齐时先用父块排序。目录很大时可重复运行 `--warm` 直至完成。
- 128 至 65,536 条文档向量全部就绪且维度一致时，路由器会在本地额外保存一份最多 32 MiB 的快照。升级后可先运行 `--warm`，避免首次查询承担建快照的开销。快照缺失或损坏时会回读逐条缓存，内容变化时仅补齐缺失向量。快照不保存查询文本或查询向量。

| `recall.backend` | 诊断含义 |
| --- | --- |
| `disabled` | 向量已关闭，或设置了 `SKILL_ROUTER_OFFLINE=1` |
| `skipped` | 已明确点名、检测到敏感内容、请求无可用内容等，无需向量查询 |
| `warming` | 技能向量尚未齐备。可手动运行 `--warm` |
| `semantic` | 已进行向量判断，未找到合适技能时仍可返回空列表 |
| `degraded` | 服务不可用、响应不符合约定或缓存写入失败。请检查配置和本机服务 |

**本地数据**

预热和在线补齐索引会把缺失的技能摘要、正文子块、已启用的引用片段或分类样例发送至配置的本机向量服务。在线查询还会发送截断后的任务文本。查询向量不落盘。目录索引含技能路径与描述，向量缓存按服务和模型区分。疑似敏感请求会跳过向量查询，仍请勿把密钥放进技能描述或样例。路由不发起额外的聊天模型调用，只有生成提示时才增加宿主上下文。

</details>

## 从源码构建

需要 Rust 1.89 或更高版本。首次构建时 Cargo 可能需要下载锁定的依赖。在仓库根目录执行以下命令。

```sh
cargo build --release --locked
```

默认源码构建不含模型。构建本次发布的 Qwen 版请按 [Qwen 构建说明](tools/qwen/BUILD.md) 操作。构建可选的 Potion 版时，从上方模型页下载 `tokenizer.json`、`model.safetensors` 到同一目录。在装有 NumPy 的构建机上运行下面两条命令。打包脚本校验输入和量化输出的 SHA-256。用户电脑无需 Python。

```sh
python3 tools/pack_model.py /path/to/model
cargo build --release --locked --features bundled
```

macOS 运行 `./target/release/skill-router --setup`，Windows 运行 `.\target\release\skill-router.exe --setup`。用源码试跑时，将独立示例中的 `bin` 换为 `target/release`。

<details>
<summary>开发检查与测试</summary>

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
node tests/dsh.mjs
```

Rust 测试使用临时用户目录和本机模拟向量服务。最后一项 DSH 适配测试使用 Node.js 24 和编译后的程序模拟宿主事件。运行测试无需实际模型、Codex 账号或私人技能库。第三方依赖声明见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。

</details>
