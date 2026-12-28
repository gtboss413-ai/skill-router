# Skill Router

[简体中文](README.md) · **English**

**Describe the task in your own words.** The installer adds a short rule to the selected agent’s user instructions. Restart and open a new session. Clients that load these instructions can use their current model to select existing skills even when hooks do not run. No separate model, API key or embedding service is required.

[Latest release](https://github.com/gtboss413-ai/skill-router/releases/latest) · [Supported agents](#supported-agents) · [Windows](#install-on-windows) · [macOS](#install-on-macos) · [First run](#first-run) · [How it works](#how-it-works) · [Troubleshooting](#troubleshooting) · [Local embeddings](#local-embeddings)

## Why use Skill Router?

Suppose your agent has skills for code review, debugging, and documentation. Ask it to “Check this PR for missing null checks. List the findings only.” The model can pick the review skill. Follow up with “Write a short explanation of the fix for our users,” and it can switch to the documentation skill. You don't have to remember either skill's name.

- **Keep using your chosen model.** In DeepSeek Harness (DSH), the active DSH model makes the decision. In Codex, the active Codex model does. Switch models in your agent and the router follows along. There's no separate GPT account or API key to configure for routing.
- **Keep routing overhead small.** The router makes no extra chat request to select a skill and doesn't resend the full skill catalog with every prompt. Session guidance, hints, and any skills the agent loads still use context.
- **Offline retrieval in the bundled build.** The full v0.3.0 package includes a quantized embedding model and discovers skills visible to your agent. No separate embedding service is required.
- **Set up one agent at a time.** Review the paths before installing. The installer backs up existing configuration files before changing them and leaves your account, model, and permissions alone.

> Start with an agent that can answer prompts. The full package adds a read-only [router-meeting-notes](assets/router-meeting-notes/SKILL.md) starter on first install. It skips occupied paths and symlinked skill roots. It never copies skills from other agents.

## Install the full v0.3.0 package

**Download one ZIP for your processor (about 587 MiB).** All three packages include Qwen3-Embedding-0.6B Q8_0, a CPU engine and a meeting-notes skill. Extract the whole ZIP and keep `bin/qwen.gguf` next to the executable. Allow at least 2 GiB free for the archive, extracted files and installed copy.

Extract the Windows x64 or ARM64 ZIP and open `setup.cmd`. On Apple silicon Macs open `setup.command`. Select your agent, type `I`, restart and open a new session. [Try it](#first-run).

For upgrades, quit the agent and use `U` in the old package before installing the new one. Existing configuration and edited starter files are preserved. See [model precedence](#local-embeddings) if you have a `config.json`.

### [Download v0.3.0](https://github.com/gtboss413-ai/skill-router/releases/tag/v0.3.0)

| Computer | Download with prebuilt binary | After extracting |
| --- | --- | --- |
| Windows, Intel or AMD processor | [skill-router-0.3.0-qwen-windows-x64.zip](https://github.com/gtboss413-ai/skill-router/releases/download/v0.3.0/skill-router-0.3.0-qwen-windows-x64.zip) | Double-click `setup.cmd` |
| Windows on Arm | [skill-router-0.3.0-qwen-windows-arm64.zip](https://github.com/gtboss413-ai/skill-router/releases/download/v0.3.0/skill-router-0.3.0-qwen-windows-arm64.zip) | Double-click `setup.cmd` |
| Mac with Apple silicon (M series) | [skill-router-0.3.0-qwen-macos-arm64.zip](https://github.com/gtboss413-ai/skill-router/releases/download/v0.3.0/skill-router-0.3.0-qwen-macos-arm64.zip) | Double-click `setup.command` |

**No Rust installation required.** Each ZIP includes the executable, model and source. GitHub's automatic `Source code` archives contain only the source. There's no prebuilt Intel Mac binary. Intel Mac users can try [building from source](#build-from-source).

The prebuilt binaries are unsigned on Windows and have not been notarized by Apple. You can check your download against the [skill-router-0.3.0-qwen-SHA256SUMS.txt](https://github.com/gtboss413-ai/skill-router/releases/download/v0.3.0/skill-router-0.3.0-qwen-SHA256SUMS.txt). Run `Get-FileHash .\skill-router-0.3.0-qwen-*.zip -Algorithm SHA256` in PowerShell or `shasum -a 256 skill-router-0.3.0-qwen-*.zip` on macOS. Match the hash to the line for your filename before extracting.

## Supported agents

The menu numbers are the same on Windows and macOS. Each agent name links to its hook or plugin documentation.

| Menu | Agent | CLI ID | Default user instructions |
| --- | --- | --- | --- |
| 1 | [Codex](https://learn.chatgpt.com/docs/hooks) | `codex` | `~/.codex/AGENTS.md` |
| 2 | [DeepSeek Harness (DSH)](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/user/develop/basic/index.md) | `dsh` | `~/.dsh/AGENTS.md` |
| 3 | [TRAE China](https://docs.trae.cn/ide_hook-configuration-reference) | `trae-cn` | `~/.trae-cn/user_rules/skill-router.md` |
| 4 | [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/features/hooks/) | `qwen` | `~/.qwen/QWEN.md` |
| 5 | [Kimi Code](https://moonshotai.github.io/kimi-code/en/customization/hooks) | `kimi` | `~/.kimi-code/AGENTS.md` |
| 6 | [CodeBuddy Code](https://www.codebuddy.ai/docs/cli/hooks) | `codebuddy` | `~/.codebuddy/rules/skill-router.md` |
| 7 | [Qoder China](https://docs.qoder.cn/user-guide/hooks) | `qoder-cn` | `~/.qoder-cn/AGENTS.md` |
| 8 | [Qoder International](https://docs.qoder.com/extensions/hooks) | `qoder` | `~/.qoder/AGENTS.md` |

Codex uses an existing nonempty `AGENTS.override.md` in preference to `AGENTS.md`. Setup shows the path and rule, backs up existing content and appends a block marked `<!--skill-router-->`. It leaves project files, permissions and hook trust unchanged. Enforce invocation restrictions in the host. Router settings control only router hints.

We checked model inputs with isolated home directories on macOS using real CLIs and a mock endpoint for Codex, DSH (including its bundled desktop CLI), Qwen Code, Kimi Code and CodeBuddy Code. TRAE and both Qoder editions have file installation and event tests only. Actual calls depend on the client, model and permissions. Windows testing uses Wine. In a separate trial with Qwen Code and a local Qwen 3.5 4B model, a request to audit orchard irrigation readings loaded the bundled skill by intent. The same model sometimes answered directly. A single example cannot establish an activation rate.

## Install on Windows

1. Right-click the ZIP and choose **Extract All**. Open the extracted `skill-router-0.3.0-qwen` folder. Keep `setup.cmd` next to the `bin` folder.
2. Double-click `setup.cmd`. Enter the number from the table and press Enter. For example, choose **`2` for DSH** or **`1` for Codex**.
3. Check the agent name, configuration file, and install path. Type the letter `I` and press Enter to install. Press Enter without typing anything to cancel. Setup runs under your user account and needs no administrator privileges.
4. Restart the agent and open a new session. Check the local candidate count printed by setup, then try the test below. For optional hook or plugin hints, review the integration in your agent before trusting it.

On Windows, the Kimi Code and CodeBuddy Code hooks require Git Bash. TRAE China hooks use PowerShell.

## Install on macOS

1. Extract the macOS ARM64 ZIP. Open Terminal, type `cd` followed by a space, drag the extracted folder containing `bin` into Terminal, then press Return.
2. Check the version and open the setup menu.

   ```sh
   ./bin/skill-router --version
   ./bin/skill-router --setup
   ```

3. Enter the agent number and press Return. For example, choose `4` for Qwen Code. Check the paths, type the letter `I` and press Return to install. Press Return on an empty line to cancel.
4. Restart the agent and open a new session. Check the local candidate count printed by setup, then try the test below. For optional hook or plugin hints, review the integration in your agent before trusting it.

Repeat setup for each agent you want to use. **After installation, just start your agent as usual.** You don't need to run the installer again for each session.

## First run

### Try it in your agent

In a new session, try “Turn these meeting notes into action items with owners and deadlines. Lee will deliver the report on Friday.” You can also name `$router-meeting-notes`. The examples below use [irrigation-check](examples/skills/irrigation-check/SKILL.md). Substitute any existing skill.

| Goal | Send this to your agent |
| --- | --- |
| Let the model choose | Yesterday, three equal-sized plots growing the same crop used 20, 19, and 85 tonnes of water. Identify the outlier and explain your reasoning. Only analyze the data. |
| Ask for a specific skill | Use irrigation-check to compare yesterday's water use on equal-sized plots A, B, and C. They used 20, 19, and 85 tonnes respectively. List only anomalies and supporting evidence. |

Check tool history for a read of `SKILL.md` or a native skill call. A correct answer alone does not prove activation. A model may skip skills, especially with names alone, ambiguous descriptions, manual-only restrictions or no tool support.

**Check installation** in the extracted directory. Replace `codex` with the relevant ID.

- Windows PowerShell — `.\bin\skill-router.exe --agent codex --doctor`
- macOS — `./bin/skill-router --agent codex --doctor`

`policyInstalled` checks the native rule, `registered` checks registration, and `binaryMatches` and `adapterMatches` check local files. `automaticSkills` counts local candidates. The host controls what the model sees. If zero, check its skill directories and the current project. `trust: unknown` means the installer cannot establish trust. In Codex CLI review [`/hooks`](https://learn.chatgpt.com/docs/hooks) and inspect `/skills`. Diagnostics make no model calls.

For a fresh install, check that `bundledFilesReady` is `true` and `embeddingModel` is `Qwen3-Embedding-0.6B-Q8_0`. A local test after installing for Codex should return `semantic` in `recall.backend` and suggest `router-meeting-notes`. This checks retrieval independently of the agent.

```powershell
'{"prompt":"Turn these meeting notes into action items with owners and deadlines."}' | .\bin\skill-router.exe --agent codex --explain
```

```sh
echo '{"prompt":"Turn these meeting notes into action items with owners and deadlines."}' | ./bin/skill-router --agent codex --explain
```

### Try the bundled example

Open PowerShell or Terminal in the extracted folder containing `bin` and `examples`. These commands simulate an explicit request using the bundled skills and configuration. They don't register hooks or call a chat model.

**Windows PowerShell**

```powershell
'{"prompt":"$irrigation-check"}' | .\bin\skill-router.exe --config .\examples\router.json --hook
```

**macOS Terminal**

```sh
printf '%s\n' '{"prompt":"$irrigation-check"}' | ./bin/skill-router --config examples/router.json --hook
```

Look for `irrigation-check` in `hookSpecificOutput.additionalContext`. This example simulates a Codex hook by default and works without Codex installed.

Now replace `$irrigation-check` with `compare water usage` and run the command again. The example has no embedding service configured, so the expected result is `{}`. That means the router added no hint. To verify actual skill use, check a live agent session.

## How it works

1. **Load instructions.** The agent supplies its user instructions and native skill catalog. When the managed rule exists, `SessionStart` skips duplicate guidance. If missing, hosts that dispatch this hook can receive a fallback. DSH uses its native user instructions.
2. **You submit a request.** The router checks for an explicit skill name. If the name resolves to one eligible skill, the hint includes its name. Without an explicit request, the built-in model can suggest one skill and a configured service can suggest up to two. If the service times out or the index isn't ready, the router skips suggestions.
3. **The model decides.** With no hint to add, the router returns `{}` for an ordinary `UserPromptSubmit` event. The model can still choose a skill from its own catalog using descriptions and conversation context, or answer directly. The agent's tools and permissions determine what it can do.

**DSH integration.** The [local plugin](assets/dsh.mjs) handles user text at `agent/pre-step` after DSH checks the message. It limits suggestions to skills visible to the active agent and uses [DSH's native skill tool](https://github.com/deepseek-ai/deepseek-harness/blob/master/packages/skill/tool-skill/README.md). It skips rejected messages, remote workspaces, tool output, and skill content already loaded through a native `/skill-name` command.

**Token overhead.** The installed block is at most 180 UTF-8 bytes. With embeddings off and 100 test skills per agent, all 288 ordinary submissions (36 per adapter) produced no extra hint. The router reuses the native catalog without copying it or issuing another chat request. The host may include instructions each turn. Caching and skill content costs vary by model.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| `setup.cmd` or `bin` is missing | Download the ZIP for your platform from the table above and extract the entire archive. On macOS, run the command from the folder containing `bin`. |
| Setup says “No change” | Running setup again with the same version is safe. Check the selected agent and paths, restart the agent, and try a new session. |
| A skill is missing | Check the agent's own skill list and the directories below. Open the relevant project to test project skills. Installing the router doesn't grant access to new skills. |
| The standalone example works but a live session shows no hint | Check hook dispatch, plugin enablement, trust settings, and whether the agent uses the same home directory as setup. Ordinary requests may produce no extra hint. |
| Do I need an embedding service? | No. Explicit requests and the model's own skill selection work without one. Embeddings only add suggestions. |
| Setup detects a different version or modified files | Keep the existing files and check the registration, local edits, and backups. If another installation is in progress, wait for it to finish and retry. |

## Uninstall

- **Uninstall steps.** Open the setup menu in the extracted folder, select the agent, enter `U`, and restart the agent. Keep the ZIP in case you need it later.
- **What stays on disk.** Uninstall keeps user settings, other hooks, caches, and backups. Uninstalling from the installed copy leaves the running executable in place. The installer preserves manually edited entries and files it can't safely merge. Only an intact managed block is removed. Keep your own edits outside it.

## CLI and configuration reference

<details>
<summary>Preview changes, install from the CLI, and diagnose routing</summary>

Run these commands in the extracted folder. Replace `dsh` with another agent's CLI ID as needed. Omitting `--agent` selects Codex. Skip `--install` if you already used the menu.

**Windows PowerShell**

```powershell
.\bin\skill-router.exe --agents
.\bin\skill-router.exe --agent dsh --preview
.\bin\skill-router.exe --agent dsh --install
.\bin\skill-router.exe --agent dsh --catalog
# .\bin\skill-router.exe --agent dsh --uninstall
```

**macOS Terminal**

```sh
./bin/skill-router --agents
./bin/skill-router --agent dsh --preview
./bin/skill-router --agent dsh --install
./bin/skill-router --agent dsh --catalog
# ./bin/skill-router --agent dsh --uninstall
```

| Option | What it tells you |
| --- | --- |
| `--preview` | Shows the proposed registration, configuration file, and target path without writing the configuration. |
| `--catalog` | Updates the local index. Check `skills`, `collisions`, and `projectWarning`. To inspect project skills, run it from the project directory using the absolute path to the executable. |
| `--explain` | Replace `--hook` in the standalone example to inspect the requested skill (`explicit`), who decides (`decisionBy`), and any embedding suggestions (`recall.candidates`). |
| `--feedback FILE` | Codex transcripts only. Separates hint delivery from file reads. `completed_with_read_without_hint` counts completed turns with a verified full skill read but no detected router hint. Only matching paths and content count. |

Preview and catalog output can't establish that the agent dispatched an event. Reading a skill doesn't establish that its scripts ran successfully.

</details>

<details>
<summary>Configuration files, skill directories, and explicit requests</summary>

| Agent ID | User configuration | Project skill directory |
| --- | --- | --- |
| `codex` | `~/.codex/hooks.json` | `.codex/skills` |
| `dsh` | `~/.dsh/cordis.patch.yml` | `.dsh/skills` |
| `trae-cn` | `~/.trae-cn/hooks.json` | `.trae/skills` |
| `qwen` | `~/.qwen/settings.json` | `.qwen/skills` |
| `kimi` | `~/.kimi-code/config.toml` | `.kimi-code/skills` |
| `codebuddy` | `~/.codebuddy/settings.json` | `.codebuddy/skills` |
| `qoder-cn` | `~/.qoder-cn/settings.json` | `.qoder/skills` |
| `qoder` | `~/.qoder/settings.json` | `.qoder/skills` |

`~` means your home directory. The router supports absolute paths in `CODEX_HOME`, `DSH_HOME`, `DSH_AGENTS_HOME`, `QWEN_HOME`, and `KIMI_CODE_HOME`. Use the same paths for installation, normal use, and removal.

The installer copies the program to `skill-router/bin` under the selected agent's home. Before rewriting an existing configuration, it saves a copy in `skill-router/backups`. Backups may contain credentials. Keep them local. The installer merges JSON by event and reformats it, appends a marked TOML block for Kimi, and adds a top-level Cordis list entry for DSH. A per-agent file lock prevents concurrent installs from overwriting each other.

By default, the router reads the `skills` folder under the agent's home and the project directories above. Codex, DSH, Kimi, Qwen, and both editions of Qoder also check shared `.agents/skills` directories. Codex also checks its `plugins/cache`. DSH checks the nearest Git root or the current directory if there is no Git root. It supports `SKILL.md` in direct subdirectories and standalone `name.md` files. Other adapters check from the working directory up to the nearest Git root, or only the working directory if there is none. The index supplies candidates. The agent controls visibility and permissions.

To create a skill, give it its own directory. Add `name` and `description` at the top of `SKILL.md` and describe the steps in the body. Include the task, inputs, and expected output. See the [example skill](examples/skills/irrigation-check/SKILL.md) for optional fields.

The router understands simple top-level fields, including single-line descriptions and common folded blocks. Use single-line lists for `requires-skills` and `conflicts-with`. For `side-effects`, use `read-only`, `none`, or a specific effect. To require an explicit request, set `disable-model-invocation: true` or declare `allow_implicit_invocation: false` in `agents/openai.yaml`. Check complex YAML with `--catalog`.

Explicit requests include `$name`, `/name`, `use name`, and `使用 name`. Exact names take priority. Use `$plugin:name` to qualify a plugin skill. The router won't choose between ambiguous short names. Quoted material, fenced code, paths, and negated requests don't count as invocations. Use a block quote or code fence when pasting reference material.

</details>

<details>
<summary>Candidate limits, custom directories, and project preferences</summary>

Configuration is optional. The router reads `<agent home>/skill-router/config.json` on each invocation, for example `~/.dsh/skill-router/config.json`. Use `--config PATH` to select a separate configuration file. All fields below are optional.

| Field | Behavior |
| --- | --- |
| `roots` | Additional skill directories, checked before default directories. Relative paths resolve from the configuration file. |
| `maxCandidates` | Defaults to 2. Use 1 for the best suggestion only, or 0 to keep only explicit requests in router hints. |
| `disabled`, `manual`, `managed` | Lists of skills to exclude from routing, require by name, or leave to the host, respectively. |
| `prefer` | Gives the listed skills a small advantage when candidate scores are close. |
| `examples`, `preferences` | Add natural-language examples for labels and associate labels with installed skills. An empty array can remove built-in examples for that label. See [router.json](examples/router.json). |
| `defaults` | Set to `false` to turn off built-in intent examples and follow-up rules. Skill embeddings can still be compared if configured. Safeguards stay active. |
| `syntax` | Extend `verbs`, `prefixes`, `markedPrefixes`, `deny`, `readOnly`, and `private` with local phrases. No regular expressions required. |
| `flow` | Configure `silent`, `inherit`, and `references` by label. Codex can carry a phase forward when both intent and reference examples match through embeddings and a trusted completed turn exists in the same session. Compaction, rollback, or damaged records stop inheritance. See [flow.json](assets/flow.json). |
| `profiles` | Optional groups of labels and examples. They share the intent embedding query and provide diagnostics only. Without embeddings, the result is an empty object. |
| `projectSkills` | Set to `false` to disable project skill discovery. |
| `projectSettings` | Off by default. When enabled, the nearest project configuration (such as `.codex/skill-router.json` or `.qwen/skill-router.json`) may only add `disabled` or `prefer` entries or lower `maxCandidates`. Unknown fields trigger a warning and suspend automatic suggestions. |

Built-in resources ship in the binary. Customize behavior in your user configuration. If you move `examples/router.json`, move its skills directory too or adjust `roots`. Project settings can't change models, directories, or hint text.

</details>

## Local embeddings

**How v0.3.0 ranks candidates** — For close matches, the router checks whether the skill summary supports the leader and whether the top two stand apart from the third. It can then suggest one skill. If you configure `preferences`, a tentative intent can support a single matching skill without changing the phase or carrying over approval. Shorter `Consider` hints reuse the same embedding query. Previously silent requests may now get a hint, so total token use depends on the workload and host model.

**Built-in Qwen model.** Setup verifies the [model](https://huggingface.co/Qwen/Qwen3-Embedding-0.6B) and indexes existing skills. Wait for it to finish. No Ollama, Python, API key or runtime download is required by default. Once indexed, consecutive queries share a CPU worker per installation. The first query loads the model. The worker exits after about 60 idle seconds. It uses a Unix domain socket on macOS or a local named pipe on Windows. It opens no network port and never caches queries. Indexing batches and requests without local IPC use one-shot inference. Only public examples are precomputed. Run `--warm` after adding many skills. Paired semantic examples distinguish requests for action from pauses, cancellation and background questions. They can only suppress suggestions and are never sent to chat. Up to two hints can cost tokens, time out or suggest the wrong skill. Agent trust and connectivity requirements still apply. Check files with `--doctor`. See [build instructions](tools/qwen/BUILD.md).

**Optional Potion build (source only).** Rust runs a 4-bit derivative of [Potion multilingual 128M](https://huggingface.co/minishlab/potion-multilingual-128M) with simplified whitespace and punctuation normalization. The model adds about 72.4 MiB. The first prompt computes local parent and child vectors. Later calls reuse the cache. In larger catalogs the router requires supporting summary evidence and a clear lead, offering at most one candidate. Cross-language recall can be lower than with a dedicated service.

Run `--doctor` to check `embeddingModel` and `automaticSkills`. Built-in embeddings need no network or chat request. The agent may still need connectivity. Skill descriptions, suggestions and loaded text can consume context. Vector hints require hook or plugin dispatch. Clients that only load native instructions rely on the current model.

An existing user `config.json` or explicit `--config` takes precedence. Omitting `embedding` in that file disables vectors. The legacy `SKILL_ROUTER_OFFLINE=1` switch disables all embeddings. Leave it unset for normal offline use. The instructions below apply to an optional separate service.

1. Use a trusted local service supporting batched `POST /v1/embeddings`. Supply the ID of a loaded embedding model. Setup does not download models or start servers.
2. Merge the fields below into `<agent home>/skill-router/config.json`, such as `~/.codex/skill-router/config.json` or `~/.dsh/skill-router/config.json`. Preserve existing settings.
3. Warm the cache, then use `--explain` to check `recall.backend` and `recall.candidates`. Normal requests default to a 115 ms budget, adjustable from 10 to 500 ms. Remove `embedding` or set `SKILL_ROUTER_OFFLINE=1` in the agent environment to disable it. Native instructions remain available when the service is down.

<details>
<summary>Optional local embeddings and data handling</summary>

Use your local service port and model ID below.

```json
{
  "embedding": {
    "endpoint": "http://127.0.0.1:8080/v1/embeddings",
    "model": "your-local-model"
  },
  "timeoutMs": 115
}
```

The endpoint must use HTTP, a numeric loopback address, an explicit port, and a path. The router doesn't follow redirects. Responses must provide `Content-Length` and a JSON `data` array with `index` and `embedding` for each item. You may specify `dimensions`. Only set `revision` if your service supports revision checks. Use a trusted service because it controls how it handles the data it receives.

Warm the cache after enabling embeddings or making large changes to your skills. Run these commands in the extracted macOS folder. They use the Codex user configuration by default. For another agent, add the same `--agent ID` to both commands. If you use `--config`, use the same file for warm-up, queries, and diagnostics.

```sh
./bin/skill-router --warm
printf '%s\n' '{"prompt":"Simplify this code and remove duplication"}' | ./bin/skill-router --explain
```

**Windows PowerShell**

```powershell
.\bin\skill-router.exe --warm
'{"prompt":"Compare orchard water usage"}' | .\bin\skill-router.exe --explain
```

A successful warm-up reports `complete: true`. Each ordinary request sends at most one batch of embedding queries, filling up to three missing entries in that batch. Suggestions pause until parent vectors are ready. If example vectors are incomplete, the router compares only skill vectors. Results depend on the embedding model and service.

**Parent and child retrieval** uses each skill summary alongside up to 12 passages taken from headings and paragraphs in `SKILL.md`. Each source file is limited to 64 KiB. The best passage contributes to the skill score once. A confident parent match requires a clear margin to displace. The chat model receives skill names and applicable phase or scope hints only. Passages stay out of the chat prompt.

- Set `"parentChild": false` to use summaries alone. No child vectors are computed when embeddings are disabled.
- Reference files are off by default. With `"childReferences": true`, the router can also read the first two directly linked `references/*.md` files without recursion. Keep sensitive data out of these files.
- The first warm-up costs more local computation and disk space. Unchanged text reuses cached vectors. Compare `recall.children_ready` with `recall.children` in `--explain`. When all parent vectors are ready but some child vectors are missing, ranking falls back to parents. For large catalogs, repeat `--warm` until complete.
- With 128 to 65,536 document vectors ready and all dimensions matching, the router saves an additional local snapshot if it fits within 32 MiB. Run `--warm` after upgrading to build it before the first query. Missing or corrupt snapshots fall back to individual cache files. Only missing vectors need to be computed when content changes. The snapshot contains no query text or query vectors.

| `recall.backend` | Meaning |
| --- | --- |
| `disabled` | Embeddings are disabled, or `SKILL_ROUTER_OFFLINE=1` is set. |
| `skipped` | No query was needed, for example because the user named a skill, the prompt appeared sensitive, or there was no usable text. |
| `warming` | Some skill vectors are missing. Run `--warm` to populate them. |
| `semantic` | The router compared embeddings. The candidate list can still be empty. |
| `degraded` | The service was unavailable, its response was incompatible, or the cache write failed. Check the configuration and local service. |

**Local data.** Warm-up and online indexing send missing skill summaries, body passages, enabled reference excerpts and examples to the configured local embedding service. Online queries also send truncated task text. It doesn't save query vectors to disk. The index contains skill paths and descriptions. The embedding cache is separate for each service and model. The router skips embedding queries for suspected sensitive prompts. Keep secrets out of skill descriptions and examples.

</details>

## Build from source

Use Rust 1.89 or later. Cargo may need to download the locked dependencies on the first build. From the repository root, run the following command.

```sh
cargo build --release --locked
```

The default build omits model weights. To reproduce the release, follow the [Qwen build instructions](tools/qwen/BUILD.md). For the optional Potion build, download `tokenizer.json` and `model.safetensors` from the model page above into one folder. Run these commands on a build machine with NumPy. The packer verifies SHA-256 digests of both inputs and the quantized output. End users need no Python.

```sh
python3 tools/pack_model.py /path/to/model
cargo build --release --locked --features bundled
```

On macOS, run `./target/release/skill-router --setup`. On Windows, run `.\target\release\skill-router.exe --setup`. For the standalone example, replace `bin` with `target/release` in the executable path.

<details>
<summary>Development checks and tests</summary>

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --locked
node tests/dsh.mjs
```

Rust tests use temporary home directories and a mock local embedding service. The DSH adapter test uses Node.js 24 and the compiled executable to simulate agent events. These tests require no live model, Codex account, or private skill library. See [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt) for third-party notices.

</details>
