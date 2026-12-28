# Skill Router

**简体中文** · [English](README.en.md)

**让你正在使用的 Agent 按任务选择 Skill。** 直接描述需求，或点名想用的技能。Skill Router 是一个本地 Rust 程序，通过 Hook 或插件向当前模型提供简短提示。具体读哪个 Skill、调用什么工具，由模型结合对话和权限决定。

[下载最新版](https://github.com/gtboss413-ai/codex-skill-router/releases/latest) · [支持的 Agent](#支持的-agent) · [Windows 安装](#windows-安装) · [Mac 安装](#mac-安装) · [第一次使用](#第一次使用) · [工作原理](#工作原理) · [常见问题](#常见问题)

## 有什么用

假设你的 Agent 里装了代码审查、故障排查和文档写作三个技能。你说“帮我看一下这个 PR 有没有漏掉空值处理，只列问题”，模型可以根据任务选择代码审查。你接着说“把修复方法整理成一段给用户看的说明”，模型可以改用文档写作。你不必每次都记住技能名称。

- **沿用当前模型。** 在 DSH 里由 DSH 当前选用的模型判断，在 Codex 里由 Codex 当前选用的模型判断。切换模型后继续用新模型，无需给路由器单独配置 GPT 或 API Key。
- **少占用上下文。** 路由器不会为选技能再发起一次聊天请求，也不会每轮重复发送整份技能清单。会话指引、候选提示和实际加载的技能正文仍会占用上下文。
- **默认不依赖向量模型。** 电脑上没有向量服务也能使用。需要额外候选时，可接入已有的本机向量服务。路由器不会按关键词出现次数或字面相似度给技能打分。
- **按 Agent 单独安装。** 一次只配置选中的 Agent。安装前能查看路径，改写已有配置前会备份。原有的模型、账号和执行权限保持不变。

> 开始前，请先装好你要使用的 Agent，并确认它能正常对话、能看到所需的 Skill。路由器不会复制其他 Agent 的技能，也不会自动安装示例技能。还没有技能也能先[试跑随包示例](#试跑随包示例)。

## 下载 v4.3.1

| 你的电脑 | 下载含可执行程序的 ZIP | 解压后从这里开始 |
| --- | --- | --- |
| Windows，Intel 或 AMD 处理器 | [Windows x64](https://github.com/gtboss413-ai/codex-skill-router/releases/download/v4.3.1/codex-skill-router-4.3.1-windows-x64-source.zip) | 双击 `setup.cmd` |
| Windows，ARM 处理器 | [Windows ARM64](https://github.com/gtboss413-ai/codex-skill-router/releases/download/v4.3.1/codex-skill-router-4.3.1-windows-arm64-source.zip) | 双击 `setup.cmd` |
| Mac，Apple 芯片（M 系列） | [macOS ARM64](https://github.com/gtboss413-ai/codex-skill-router/releases/download/v4.3.1/codex-skill-router-4.3.1-macos-arm64-source.zip) | 在终端运行 `./bin/skill-router --setup` |

上面三个包都带源码和预编译程序，**无需安装 Rust**。GitHub 自动生成的 `Source code` 归档只有源码。Intel Mac 暂无预编译包，可按[从源码构建](#从源码构建)自行尝试。

预编译程序未经 Windows 代码签名或 Apple 公证。可先对照 [SHA-256 校验清单](https://github.com/gtboss413-ai/codex-skill-router/releases/download/v4.3.1/codex-skill-router-4.3.1-SHA256SUMS.txt)核对下载文件。已安装旧版的用户请先看[升级与卸载](#升级与卸载)。

## 支持的 Agent

Windows 和 macOS 使用相同的安装编号。点击 Agent 名称可查看对应的 Hook 或插件文档。

| 编号 | Agent | 命令行 ID | 验证范围 |
| --- | --- | --- | --- |
| 1 | [Codex](https://learn.chatgpt.com/docs/hooks) | `codex` | CLI 会话指引与点名提示 |
| 2 | [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/user/develop/basic/index.md) | `dsh` | 原生技能工具，含 Windows x64 / ARM64 |
| 3 | [TRAE 国内版](https://docs.trae.cn/ide_hook-configuration-reference) | `trae-cn` | 配置和事件协议，未验证界面派发 |
| 4 | [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/) | `qwen` | 原生技能工具，含 Windows x64 / ARM64 |
| 5 | [Kimi Code](https://moonshotai.github.io/kimi-code/en/customization/hooks) | `kimi` | 原生技能工具，含 Windows x64 |
| 6 | [CodeBuddy Code](https://www.codebuddy.ai/docs/cli/hooks) | `codebuddy` | 原生技能工具，含 Windows x64 |
| 7 | [Qoder 国内版](https://docs.qoder.cn/user-guide/hooks) | `qoder-cn` | CLI 技能发现，未验证模型调用 |
| 8 | [Qoder 国际版](https://docs.qoder.com/extensions/hooks) | `qoder` | 配置和事件协议，未验证模型调用 |

真实 CLI 测试使用本地模拟模型接口，验证了提示传递或技能工具调用，未评估线上模型选对技能的概率。macOS 使用 Apple 芯片原生环境，Windows x64 和 ARM64 使用 Wine，尚未在 Windows 实机上验证。

## Windows 安装

1. 右键 ZIP，选择“全部解压”。打开解压后的 `codex-skill-router-4.3.1` 文件夹，确认 `setup.cmd` 和 `bin` 文件夹在同一级。不要单独移动脚本。
2. 双击 `setup.cmd`。输入上表中的 Agent 编号并回车。例如，**DSH 输入 `2`，Codex 输入 `1`**。
3. 核对菜单显示的 Agent、配置文件和程序位置。输入字母 `I` 并回车安装，直接回车取消。安装到当前用户目录，无需管理员权限。
4. 看到“设置已更新”后重启对应 Agent，检查它的 Hook 或插件设置。确认路径和内容后，按需启用并信任，打开新会话。

Windows 上 Kimi Code 和 CodeBuddy Code 需要可用的 Git Bash，TRAE 国内版使用 PowerShell。v4.3.1 修复了 Qwen Code 在带空格的路径下启动 Hook 的问题，已用 Qwen Code 0.32.0 验证。

## Mac 安装

1. 解压 macOS ARM64 包。打开“终端”，输入 `cd` 和一个空格，把包含 `bin` 的解压目录拖到终端里，按回车。
2. 查看版本并打开安装菜单。

   ```sh
   ./bin/skill-router --version
   ./bin/skill-router --setup
   ```

3. 输入 Agent 编号并回车。例如，安装到 Qwen Code 输入 `4`。核对配置和程序路径，再输入字母 `I` 并回车。直接回车取消。
4. 重启对应 Agent，检查 Hook 或插件是否启用并受信任，再打开新会话。

要给多个 Agent 安装，请为每个 Agent 分别运行一次菜单。**安装完成后，日常只需使用原来的 Agent，无需每次启动安装器。**

## 第一次使用

### 在 Agent 里试一次

先从 Agent 的技能列表中选一个已安装、适合只读任务的技能。下面以仓库里的 [irrigation-check](examples/skills/irrigation-check/SKILL.md) 为例。如果你的 Agent 没有这个技能，请换成自己的技能名和任务，或直接运行下一节的独立示例。

| 想试什么 | 发送给 Agent 的消息 |
| --- | --- |
| 让当前模型自行选择 | 昨天同面积、同作物的三个地块分别用水 20、19、85 吨。请找出异常地块并列出依据，只分析数据。 |
| 明确指定 Skill | 使用 irrigation-check 对比 A、B、C 三个同面积地块昨天的用水量，分别是 20、19、85 吨。请只列异常和依据。 |

查看 Agent 的工具记录，确认它是否读取了对应的 `SKILL.md` 或调用了原生技能工具。模型直接算出 C 地块用水偏高，也可能没有调用技能。要核对路由器本身是否参与，再看该次 Hook 或插件记录。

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

1. **会话开始。** 支持 Hook 的 Agent 通过 `SessionStart` 接收简短指引，让模型根据任务意图、上下文和权限选择可用技能。DSH 通过插件在首次有可用技能且符合条件的消息中加入指引。
2. **收到请求。** 路由器检查当前可见的技能和显式点名。能唯一识别且允许使用时，给模型提示技能名。未点名时，只有启用了本机向量服务才会额外推荐候选，默认最多两个。服务超时或索引未就绪时跳过推荐。
3. **模型决定。** 如果没有本地建议，普通 `UserPromptSubmit` 返回 `{}`。当前模型仍能结合 Agent 自带的技能清单、描述和对话选择技能，也可以直接回答。每个 Agent 的原生工具和权限决定它能实际做什么。

**DSH 的接入方式**　 [本地插件](assets/dsh.mjs) 在 `agent/pre-step` 中处理通过宿主检查的用户文字，只向当前 Agent 提供它可见的候选，复用 [DSH 原生技能工具](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/skill/tool-skill/README.md)。已由原生 `/技能名` 加载的正文、被拒绝的消息、远端工作区和工具输出会跳过。

**Token 开销**　 v4.3.1 的会话指引为 145 个 UTF-8 字节。未开启向量服务时，在 8 个适配器上各测试 36 条未点名的普通提交事件，288 次均返回 `{}`。这只统计路由器追加的内容，实际 Token 用量取决于模型、会话和加载的技能。

## 常见问题

| 现象 | 怎么检查 |
| --- | --- |
| 找不到 `setup.cmd` 或 `bin` | 确认下载的是上表对应平台的 ZIP，并已完整解压。Mac 在包含 `bin` 的目录运行命令。 |
| 安装器显示“配置未变” | 同一版本可以重复运行。核对选中的 Agent 和配置路径，重启 Agent 后在新会话验证。 |
| 安装后看不到技能 | 先检查 Agent 自己的技能列表和下方目录表。项目技能要在对应项目中检查。安装路由器不会给 Agent 增加技能权限。 |
| 本地示例成功，实际会话没有提示 | 核对 Agent 是否派发了 Hook 或启用了插件、是否信任该项，以及运行环境和安装时的用户目录是否相同。普通请求可能没有额外提示。 |
| 没有向量服务，需要另外装吗？ | 不需要。点名和当前模型的原生选择都能使用。向量服务只补充建议。 |
| 安装提示已有不同版本或文件被修改 | 保留现场，检查旧版注册、手动修改和备份，按下面的升级步骤操作。若提示安装正在运行，请等当前安装结束后再试。 |

## 升级与卸载

- **卸载 4.3.x**　用原版本解压目录里的安装菜单，选中 Agent，输入 `U` 并回车，再重启该 Agent。请保留原 ZIP，方便以后操作。
- **升级到 4.3.1**　先用旧版移除对应注册。4.3.0 用菜单卸载，4.2 用原程序的 `--uninstall`。随后用新版菜单安装并重启。
- **保留的文件**　用户设置、其他 Hook、缓存和备份会保留。从安装副本执行卸载会保留正在运行的文件。遇到被手动修改的托管项或无法安全合并的配置，安装器会保护原文件。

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
| `--feedback FILE` | 仅限 Codex。读取当前用户会话目录中的单个会话，分别报告提示投递、技能正文可见和脚本退出码。不会训练模型。 |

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
| `profiles` | 可选的分类组，结构是组名、标签、样例数组。与意图识别共享向量查询，仅作诊断信息，未接入向量服务时返回空对象。 |
| `projectSkills` | 设为 `false` 关闭项目技能发现。 |
| `projectSettings` | 默认关闭。开启后，最近的项目配置（如 `.codex/skill-router.json` 或 `.qwen/skill-router.json`）只可添加 `disabled`、`prefer` 或降低 `maxCandidates`。未知字段触发告警并停止自动建议。 |

内置资源编译进二进制，日常个性化请编辑用户配置。`examples/router.json` 的 `roots` 相对该文件解析，如果复制到其他位置，需要同步移动示例目录或改为自己的目录。项目设置不能修改模型、目录或提示正文。

</details>

<details>
<summary>可选的本机向量服务与数据处理</summary>

Rust 端的向量推荐需要本机向量服务。宿主模型的原生选择不依赖此服务。若已有兼容的本地向量接口，可以在用户配置中加入以下字段。模型名和端口请按实际服务填写。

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

预热成功时 `complete` 为 `true`。每次普通请求至多发出一批向量查询，随批补齐最多三条缺失数据。技能目录未准备好时暂停建议，样例未齐时仅比较技能向量。服务和模型不同，推荐结果也会不同。

| `recall.backend` | 诊断含义 |
| --- | --- |
| `disabled` | 没配置服务，或设置了 `SKILL_ROUTER_OFFLINE=1` |
| `skipped` | 已明确点名、检测到敏感内容、请求无可用内容等，无需向量查询 |
| `warming` | 技能向量尚未齐备。可手动运行 `--warm` |
| `semantic` | 已进行向量判断，未找到合适技能时仍可返回空列表 |
| `degraded` | 服务不可用、响应不符合约定或缓存写入失败。请检查配置和本机服务 |

**本地数据**

只有启用了向量服务的普通请求才向配置的本机服务发送截断后的任务文本，以及待补齐的技能摘要、分类或追问样例。查询向量不落盘。目录索引含技能路径与描述，向量缓存按服务和模型区分。疑似敏感请求会跳过向量查询，仍请勿把密钥放进技能描述或样例。路由不发起额外的聊天模型调用，只有生成提示时才增加宿主上下文。

</details>

## 从源码构建

需要 Rust 1.89 或更高版本。首次构建时 Cargo 可能需要下载锁定的依赖。在仓库根目录执行以下命令。

```sh
cargo build --release --locked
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
