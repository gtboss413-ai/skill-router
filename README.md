# Codex Skill Router

Rust CLI for Codex `UserPromptSubmit`. Explicit skill names work offline. Optional semantic suggestions use a loopback embedding service. No keyword fallback, bundled model, or extra chat completion.

一个给 Codex 提供简短 Skill 提示的 Rust 工具。它从本机发现 `SKILL.md`，不执行技能，不授予权限，也不把整份技能正文塞进上下文。

## 4.2 的选择规则

| 输入或环境 | 路由行为 |
| --- | --- |
| 明确点名已安装的 `$skill-name`、`/skill-name` 或 `使用 skill-name` | 校验名称、禁用和否定条件，再给出点名提示。无需模型 |
| 普通请求，未配置向量服务 | 输出 `{}`，交给宿主处理，不追加上下文 |
| 普通请求，本机向量服务可用 | 按向量相似度推荐最多两个候选，受技能依赖、冲突、只读范围和偏好约束 |
| 服务超时、返回无效数据，或当前技能的向量还没准备好 | 跳过自动推荐。已有缓存不能替代本轮查询向量 |

4.2 已移除双字切分、关键词评分、词频统计和文字样例相似度。自然语言样例只有在转换为向量后才参加分类。显式调用语法、否定、敏感内容和副作用限制仅用于识别用户指令和约束范围。仓库不附带模型，也不会自动下载模型。

## 快速试用

从源码运行需要 Rust 1.88 或更高版本。第一次构建可能需要 Cargo 下载锁定依赖。以下命令使用 macOS 或 Linux 的 shell。

```sh
cargo build --release --locked
router=./target/release/skill-router
"$router" --version
```

如果你使用 Apple 芯片 Mac 的预编译包，解压后进入包根目录并设置 `router=./bin/skill-router` 即可。该二进制没有做 Apple 开发者公证。Windows 自行编译时可执行文件名为 `skill-router.exe`。

在同一个终端里试两条请求。试用不会登记 Hook。

```sh
printf '%s\n' '{"prompt":"$irrigation-check 查看地块数据"}' |
  "$router" --config examples/router.json --hook
printf '%s\n' '{"prompt":"对比果园各地块的灌溉记录，找出异常用水量"}' |
  "$router" --config examples/router.json --hook
```

第一条明确点名，结果包含 `Auto-invoke "irrigation-check"`。第二条没有点名，示例配置也未开启向量服务，结果应为 `{}`。将 `--hook` 换成 `--explain` 可以看到 `recall.backend` 和 `recall.candidates`。

## 安装与卸载

确认 `--catalog` 列出的技能以及 `--preview` 显示的安装路径和命令，再运行安装命令。

```sh
"$router" --catalog
"$router" --preview
"$router" --install
```

安装会复制当前可执行文件到 `$CODEX_HOME/skill-router/bin`，并登记一项 `UserPromptSubmit`。未设置 `CODEX_HOME` 时默认使用 `~/.codex`。原有 Hook 会保留，写入前会备份已有文件到 `skill-router/backups`。重复安装同一文件不会登记第二条。若目标已有不同的可执行文件，请先用原版本卸载。请避免同时安装功能相同的路由。

工具不会修改 `config.toml` 或信任状态。在宿主提供的 Hook 管理界面核对命令并按需信任。实际派发取决于宿主，`--catalog` 和 `--explain` 只验证本程序。

卸载时，从原构建目录或分发包运行 `"$router" --uninstall`。它只移除未被改写的注册项和与当前程序一致的已安装副本。若使用正在运行的安装副本卸载，会保留该文件。用户设置、缓存、备份和其他 Hook 都会保留。

## 使用自己的技能

默认读取 `$CODEX_HOME/skills`、`~/.agents/skills`、`$CODEX_HOME/plugins/cache` 和工作目录至最近 Git 根目录中的 `.codex/skills`、`.agents/skills`。无 Git 根时只检查当前目录。每次检查文件变化，更新后下次直接生效。插件缓存是候选来源，最终可用性由宿主确认。

新技能只需要在独立目录的 `SKILL.md` 中填写名字和描述。优先描述任务、输入和产物。可选的结构化字段见 `examples/skills/irrigation-check/SKILL.md`。支持简单顶层字段，`description` 支持单行和常见折叠块。`requires-skills` 和 `conflicts-with` 用单行列表。`side-effects` 用 `read-only`、`none` 或具体副作用。仅手动技能可设 `disable-model-invocation: true` 或在 `agents/openai.yaml` 中声明 `allow_implicit_invocation: false`。复杂 YAML 请先通过 `--catalog` 核对。

显式点名支持 `$name`、`/name`、`use name`、`使用 name`。重复的短名优先匹配完整同名项，插件可用 `$plugin:name`。不能唯一解析的短名不代选。引文、围栏、路径和被否定的点名不构成调用。对于纯材料，建议使用代码围栏或引用标记。

## 按需调整

不必建立配置文件。需要时创建 `$CODEX_HOME/skill-router/config.json`，每次调用都会重新读取。也可通过 `--config PATH` 指定一个独立配置。下表中的字段都可省略。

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
| `projectSettings` | 默认关闭。开启后，最近的 `.codex/skill-router.json` 只可添加 `disabled`、`prefer` 或降低 `maxCandidates`。未知字段触发告警并停止自动建议。 |

内置资源编译进二进制，日常个性化请编辑用户配置。`examples/router.json` 的 `roots` 相对该文件解析，如果复制到其他位置，需要同步移动示例目录或改为自己的目录。项目设置不能修改模型、目录或提示正文。

## 可选本机向量服务

自动推荐需要你自己的本机向量服务。若已有兼容的本地向量接口，可以在用户配置中加入以下字段。模型名和端口请按实际服务填写。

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

普通请求只向配置的本机服务发送截断后的任务文本，以及待补齐的技能摘要、分类或追问样例。查询向量不落盘。目录索引含技能路径与描述，向量缓存按服务和模型区分。疑似敏感请求会跳过向量查询，仍请勿把密钥放进技能描述或样例。路由不发起额外的聊天模型调用，只有生成提示时才增加宿主上下文。

`--feedback FILE` 可按需核验当前用户会话目录里的单个会话。它分别报告提示投递、技能正文可见和脚本退出码，不训练模型，也不把读取记录视为执行成功。

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

测试使用临时用户目录和本机模拟向量服务。运行测试无需实际模型、Codex 账号或私人技能库。第三方依赖声明见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)。
