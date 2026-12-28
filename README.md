# Skill Router 4.3

在 Codex、DeepSeek Harness（DSH）、TRAE 国内版、Qwen Code、Kimi Code、CodeBuddy Code 和 Qoder 中使用同一个 Rust 路由器。**当前会话的模型负责理解任务、选择技能、调用宿主工具并判断结果。** 切换模型后继续用新模型。安装器不设置模型、API 地址、密钥、信任或执行权限。

## 安装

从本仓库 Releases 选择 `4.3.1` 的预编译压缩包。Windows 常见 Intel 或 AMD 电脑选 `windows-x64`，Windows on Arm 选 `windows-arm64`，Apple 芯片 Mac 选 `macos-arm64`。三个包都包含源码。GitHub 自动生成的 Source code 归档只有源码。预编译文件未做 Windows 代码签名或 Apple 公证，可对照发布页校验值或自行编译。

- **Windows** 完整解压，双击 `setup.cmd`，选择 Agent 编号。查看配置文件和安装路径后，输入 `I` 安装、`U` 卸载，直接回车取消。每次只操作所选 Agent，无需管理员权限。
- **macOS** 在解压目录执行 `./bin/skill-router --setup`，菜单相同。
- 重启所选 Agent，核对它的 Hook 或插件管理界面，按需启用并信任。已有的 Skill 由该 Agent 发现和加载。安装路由器不会复制其他 Agent 的技能或授权。
- 从 4.2 或 4.3.0 升级时，先用原发布包的 `--uninstall` 移除旧注册。遇到不同的可执行文件、被手动修改的托管项或无法合并的配置，安装器会停止并保留文件。

命令行也可以逐个设置。以 Windows PowerShell 的 DSH 为例，最后一行仅在卸载时使用。

```powershell
.\bin\skill-router.exe --agents
.\bin\skill-router.exe --agent dsh --preview
.\bin\skill-router.exe --agent dsh --install
.\bin\skill-router.exe --agent dsh --catalog
# .\bin\skill-router.exe --agent dsh --uninstall
```

`--agent` 省略时沿用 `codex`。`--preview` 仅显示拟写入的内容和路径。`--catalog` 会更新本机索引。两者都不能证明宿主已经派发事件。

## 接入位置

| Agent 与协议文档 | `--agent` | 默认用户配置 | 项目技能目录 |
| --- | --- | --- | --- |
| [Codex](https://developers.openai.com/codex/hooks/) | `codex` | `~/.codex/hooks.json` | `.codex/skills` |
| [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/user/develop/basic/index.md) | `dsh` | `~/.dsh/cordis.patch.yml` | `.dsh/skills` |
| [TRAE 国内版](https://docs.trae.cn/ide_hook-configuration-reference) | `trae-cn` | `~/.trae-cn/hooks.json` | `.trae/skills` |
| [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/) | `qwen` | `~/.qwen/settings.json` | `.qwen/skills` |
| [Kimi Code](https://moonshotai.github.io/kimi-code/en/customization/hooks) | `kimi` | `~/.kimi-code/config.toml` | `.kimi-code/skills` |
| [CodeBuddy Code](https://www.codebuddy.ai/docs/cli/hooks) | `codebuddy` | `~/.codebuddy/settings.json` | `.codebuddy/skills` |
| [Qoder 国内版](https://docs.qoder.cn/user-guide/hooks) | `qoder-cn` | `~/.qoder-cn/settings.json` | `.qoder/skills` |
| [Qoder](https://docs.qoder.com/extensions/hooks) | `qoder` | `~/.qoder/settings.json` | `.qoder/skills` |

`~` 表示当前用户目录。支持绝对路径环境变量 `CODEX_HOME`、`DSH_HOME`、`DSH_AGENTS_HOME`、`QWEN_HOME`、`KIMI_CODE_HOME`。安装、运行和卸载时使用同一组路径。Windows 下 Kimi Code 和 CodeBuddy Code 需要可用的 Git Bash，TRAE 使用 PowerShell。Qwen Code 采用原生参数列表直接启动程序，避免用户目录含空格时命令被二次转义，已在 0.32.0 验证。自定义 shell、不同客户端版本、禁用 Hook 或未授予信任都可能影响派发。

安装器把当前程序放到对应用户配置旁的 `skill-router/bin`。已有配置在写入前备份至 `skill-router/backups`。备份可能包含原配置中的凭据，请保留在本机。JSON 按事件合并并重新排版，Kimi 追加有边界标记的 TOML 块，DSH 追加 Cordis 顶层列表项。安装同一版本可重复执行。每个宿主使用系统文件锁避免并发覆盖，若提示安装正在运行，请稍后重试。卸载请使用解压目录内的原版程序，会保留用户设置、缓存、备份和其他 Hook。若从安装副本执行卸载，会保留正在运行的文件。

## 路由与模型

1. 普通 Hook 宿主在 `SessionStart` 收到一条简短的选择原则，要求根据意图、上下文和权限选择当前可用技能。`UserPromptSubmit` 收到普通请求时，既没有明确点名也没有向量建议时输出 `{}`。宿主模型仍可通过自己的清单和工具选择 Skill。
2. DSH 使用内嵌的 [本地插件](assets/dsh.mjs) 接入 `agent/pre-step`，复用 DSH 的 [原生技能工具](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/skill/tool-skill/README.md)。它只处理通过宿主检查的用户文字，仅用当前可见技能缩小候选范围。每个活跃 Agent 首次有可用技能时加入一次简短提示。原生 `/技能名` 已加载的正文、被拒绝的消息、远端工作区和工具输出会跳过。插件不改模型选择，也不重复注入技能清单。
3. 点名且可用的技能收到名称提示。可选的本机向量服务可推荐最多两个候选，超时或缓存未就绪时放弃建议。无词频、关键字评分或文本相似度兜底。路由器不额外请求 GPT 或其他对话模型。少量提示会占用上下文，宿主原有的工具调用、技能正文、标题生成和模型请求仍按原方式计量。

例如，装有数据分析技能时，向当前 Agent 询问“对比各地块的灌溉记录，找出异常用水量”。即使电脑上没有向量模型，当前模型仍可根据自己的技能说明决定是否加载。若宿主没有开放对应 Skill 或工具，路由器无法替它执行。`--explain` 的 `decisionBy` 表明决策归属，`recall.candidates` 只表示本机向量建议。最终调用以宿主的工具记录为准。

## 从源码试用

需要 Rust 1.89 或更高版本。第一次构建可能需要 Cargo 下载锁定依赖。以下命令在 macOS 或 Linux 的 shell 中执行，预编译包可直接设置 `router=./bin/skill-router`。

```sh
cargo build --release --locked
router=./target/release/skill-router
"$router" --version
"$router" --agent qwen --preview
printf '%s\n' '{"prompt":"$irrigation-check 查看地块数据"}' |
  "$router" --config examples/router.json --hook
printf '%s\n' '{"prompt":"对比果园各地块的灌溉记录，找出异常用水量"}' |
  "$router" --config examples/router.json --hook
```

第一条请求会提示 `irrigation-check`。第二条没有点名，示例未开启向量服务，结果应为 `{}`。试用不注册 Hook。

## 使用自己的技能

默认读取所选 Agent 用户目录的 `skills` 及表中的项目目录。Codex、DSH、Kimi、Qwen、Qoder 还会检查共享 `.agents/skills`，Codex 另读自己的 `plugins/cache`。DSH 优先读取最近 Git 根目录，支持直接子目录下的 `SKILL.md` 和单个 `名称.md`。其他适配器从当前目录检查到最近 Git 根目录，没有 Git 根时只检查当前目录。文件系统索引只提供候选，宿主自己的可见清单和权限始终优先。

新技能只需要在独立目录的 `SKILL.md` 中填写名字和描述。优先描述任务、输入和产物。可选的结构化字段见 `examples/skills/irrigation-check/SKILL.md`。支持简单顶层字段，`description` 支持单行和常见折叠块。`requires-skills` 和 `conflicts-with` 用单行列表。`side-effects` 用 `read-only`、`none` 或具体副作用。仅手动技能可设 `disable-model-invocation: true` 或在 `agents/openai.yaml` 中声明 `allow_implicit_invocation: false`。复杂 YAML 请先通过 `--catalog` 核对。

显式点名支持 `$name`、`/name`、`use name`、`使用 name`。重复的短名优先匹配完整同名项，插件可用 `$plugin:name`。不能唯一解析的短名不代选。引文、围栏、路径和被否定的点名不构成调用。对于纯材料，建议使用代码围栏或引用标记。

## 按需调整

不必建立配置文件。需要时创建 `<所选 Agent 用户目录>/skill-router/config.json`，每次调用都会重新读取。也可通过 `--config PATH` 指定一个独立配置。下表中的字段都可省略。

| 字段 | 作用 |
| --- | --- |
| `roots` | 额外技能目录列表，支持相对于配置文件的路径。优先于默认目录。 |
| `maxCandidates` | 默认 2。设为 1 只给最优建议，设为 0 仅保留明确调用。 |
| `disabled`、`manual`、`managed` | 分别禁止、只允许点名、交给已有宿主管理。值均为名称数组。 |
| `prefer` | 候选近似时略微提高指定名称的权重。 |
| `examples`、`preferences` | 给任意标签添加自然语言样例，并将标签偏好关联到已安装技能。空数组可移除内置同名样例。示例见 `examples/router.json`。 |
| `defaults` | 设为 `false` 关闭内置意图样例和续问策略。配置向量服务后仍可比较技能向量，保护规则持续生效。 |
| `syntax` | 给 `verbs`、`prefixes`、`markedPrefixes`、`deny`、`readOnly`、`private` 追加本地化的指令和限制词。无需填写正则。 |
| `flow` | 按标签配置 `silent`、`inherit` 和 `references`。只有意图与指代样例均通过向量判断，并且同一会话里有可信已完成回合时，才会延续阶段。压缩、回滚、记录损坏时放弃承接。详见 `assets/flow.json`。 |
| `profiles` | 可选的分类组，结构是组名、标签、样例数组。与意图识别共享向量查询，仅作诊断信息，未接入向量服务时返回空对象。 |
| `projectSkills` | 设为 `false` 关闭项目技能发现。 |
| `projectSettings` | 默认关闭。开启后，最近的项目配置（如 `.codex/skill-router.json` 或 `.qwen/skill-router.json`）只可添加 `disabled`、`prefer` 或降低 `maxCandidates`。未知字段触发告警并停止自动建议。 |

内置资源编译进二进制，日常个性化请编辑用户配置。`examples/router.json` 的 `roots` 相对该文件解析，如果复制到其他位置，需要同步移动示例目录或改为自己的目录。项目设置不能修改模型、目录或提示正文。

## 可选本机向量服务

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

建议首次启用或大量更新技能后先预热。下列命令使用你的用户配置。若指定 `--config`，预热、查询和诊断应使用同一份配置。

```sh
"$router" --warm
printf '%s\n' '{"prompt":"帮我简化代码，减少重复逻辑"}' | "$router" --explain
```

预热成功时 `complete` 为 `true`。每次普通请求至多发出一批向量查询，随批补齐最多三条缺失数据。技能目录未准备好时暂停建议，样例未齐时仅比较技能向量。服务和模型不同，推荐结果也会不同。

| `recall.backend` | 诊断含义 |
| --- | --- |
| `disabled` | 没配置服务，或设置了 `SKILL_ROUTER_OFFLINE=1` |
| `skipped` | 已明确点名、检测到敏感内容、请求无可用内容等，无需向量查询 |
| `warming` | 技能向量尚未齐备。可手动运行 `--warm` |
| `semantic` | 已进行向量判断，未找到合适技能时仍可返回空列表 |
| `degraded` | 服务不可用、响应不符合约定或缓存写入失败。请检查配置和本机服务 |

## 数据和验证

只有启用了向量服务的普通请求才向配置的本机服务发送截断后的任务文本，以及待补齐的技能摘要、分类或追问样例。查询向量不落盘。目录索引含技能路径与描述，向量缓存按服务和模型区分。疑似敏感请求会跳过向量查询，仍请勿把密钥放进技能描述或样例。路由不发起额外的聊天模型调用，只有生成提示时才增加宿主上下文。

Codex 独有的 `--feedback FILE` 可按需核验当前用户会话目录里的单个会话。它分别报告提示投递、技能正文可见和脚本退出码，不训练模型，也不把读取记录视为执行成功。

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
node tests/dsh.mjs
```

Rust 测试使用临时用户目录和本机模拟向量服务。最后一项 DSH 适配测试使用 Node.js 24 和编译后的程序模拟宿主事件。运行测试无需实际模型、Codex 账号或私人技能库。第三方依赖声明见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。
