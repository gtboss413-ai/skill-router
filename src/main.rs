//! Skill Router — 默认只向宿主输出有用的提示，不执行技能，也不在后台保存提问。
mod catalog;
mod chunks;
mod config;
mod embedding;
mod feedback;
mod files;
mod host;
mod install;
#[cfg(all(feature = "bundled", not(feature = "qwen")))]
mod offline;
#[cfg(feature = "qwen")]
mod qwen;
#[cfg(feature = "qwen")]
use qwen as offline;
mod policy;
mod profile;
mod rank;
mod registration;
mod session;
#[cfg(feature = "bundled")]
mod starter;
mod text;

use host::Agent;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    env,
    error::Error,
    io::{self, Read},
    path::PathBuf,
};

#[derive(Deserialize, Default)]
#[serde(default)]
struct Input {
    #[serde(alias = "user_prompt")]
    prompt: String,
    submitted_prompt: Option<String>,
    #[serde(alias = "hookEventName", alias = "event")]
    hook_event_name: Option<String>,
    // DSH 本次实际可见的名称只会缩小本地建议范围，不会新增或授权技能。
    visible_skills: Option<Vec<String>>,
    cwd: Option<PathBuf>,
    session_id: String,
    transcript_path: Option<PathBuf>,
    // 仅经本地私有适配器传入。公开 Hook 不接受外部指定的选择或跳过标记。
    chosen: Vec<String>,
    skip: bool,
}

#[derive(Default, PartialEq, Clone, Copy)]
enum Mode {
    #[default]
    Hook,
    Explain,
    Catalog,
    Warm,
    Feedback,
}

fn run() -> Result<Value, Box<dyn Error>> {
    let mut raw: Vec<_> = env::args_os().skip(1).collect();
    let mut agent = Agent::Codex;
    if let Some(pos) = raw.iter().position(|v| v == "--agent") {
        agent = raw
            .get(pos + 1)
            .and_then(|v| v.to_str())
            .and_then(Agent::parse)
            .ok_or("unknown agent; see --agents")?;
        raw.drain(pos..=pos + 1);
    }
    let mut args = raw.into_iter();
    if args.len() == 1
        && let Some(mode) = args.as_slice().first()
        && let Some(cmd @ ("--install" | "--uninstall" | "--preview" | "--doctor")) = mode.to_str()
    {
        return Ok(install::run(agent, cmd)?);
    }
    let mut mode = Mode::Hook;
    let mut settings = None;
    let mut transcript = None;
    let mut bridge = false;
    let mut storage = None;
    while let Some(arg) = args.next() {
        match arg.to_str().ok_or("invalid argument")? {
            "--config" => settings = Some(PathBuf::from(args.next().ok_or("missing config")?)),
            "--bridge" => bridge = true,
            "--storage" if bridge => {
                storage = Some((
                    PathBuf::from(args.next().ok_or("missing index")?),
                    PathBuf::from(args.next().ok_or("missing cache")?),
                ))
            }
            "--catalog" => mode = Mode::Catalog,
            "--warm" => mode = Mode::Warm,
            "--explain" => mode = Mode::Explain,
            "--feedback" => {
                mode = Mode::Feedback;
                transcript = Some(PathBuf::from(args.next().ok_or("missing path")?));
            }
            "--hook" => mode = Mode::Hook,
            "--agents" => {
                return Ok(
                    json!({"agents":host::ALL.map(|a|json!({"id":a.id(),"title":a.title(),"home":a.dir(),"file":a.file()})),"decisionBy":host::DECISION}),
                );
            }
            "--version" | "-V" => return Ok(json!({"version":env!("CARGO_PKG_VERSION")})),
            "--help" | "-h" => {
                return Ok(
                    json!({"usage":"skill-router [--agent ID] [--config PATH] [--hook | --explain | --catalog | --warm | --feedback FILE | --version] or --agents | --setup | --doctor | --preview | --install | --uninstall","stdin":"--hook and --explain take SessionStart or UserPromptSubmit JSON","defaultAgent":"codex","decisionBy":host::DECISION}),
                );
            }
            _ => return Err("unknown option".into()),
        }
    }
    if agent != Agent::Codex && (bridge || transcript.is_some()) {
        return Err("Codex-specific option".into());
    }
    let mut input: Input =
        if matches!(mode, Mode::Hook | Mode::Explain) || mode == Mode::Catalog && bridge {
            let mut bytes = Vec::new();
            io::stdin().take(2_097_153).read_to_end(&mut bytes)?;
            if bytes.len() > 2_097_152 {
                return Err("payload too large".into());
            }
            if agent == Agent::Kimi {
                // Kimi 的输入包含文字、媒体和工具等多种片段。仅接收用户文字，忽略附件与工具结果。
                let mut data: Value = serde_json::from_slice(&bytes)?;
                if let Some(parts) = data.get("prompt").and_then(Value::as_array) {
                    let text = parts
                        .iter()
                        .filter(|part| part["type"] == "text")
                        .filter_map(|part| part["text"].as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    data["prompt"] = Value::String(text);
                }
                serde_json::from_value(data)?
            } else {
                serde_json::from_slice(&bytes)?
            }
        } else {
            Input::default()
        };
    if !bridge && matches!(mode, Mode::Hook | Mode::Explain) {
        match input.hook_event_name.as_deref() {
            Some("SessionStart") => {
                return Ok(if policy::installed(agent) {
                    json!({})
                } else {
                    context("SessionStart", policy::rule(agent))
                });
            }
            Some("UserPromptSubmit") | None => {}
            _ => return Ok(json!({})),
        }
        if agent == Agent::Qwen
            && let Some(original) = input.submitted_prompt
        {
            input.prompt = original;
        }
    }
    if mode == Mode::Hook && !bridge && input.prompt.trim().is_empty() {
        return Ok(json!({}));
    }
    let cwd = input
        .cwd
        .filter(|dir| dir.is_absolute())
        .unwrap_or(env::current_dir()?);
    let rt = config::load(agent, settings.as_deref(), &cwd, storage)?;
    let mut catalog = catalog::read(rt.index.clone())?;
    if agent == Agent::Dsh
        && let Some(visible) = input.visible_skills
    {
        let names: std::collections::HashSet<_> = visible.into_iter().collect();
        catalog.skills.retain(|s| names.contains(&s.name));
    }
    let items = &catalog.skills;
    if let Some(file) = transcript {
        return feedback::inspect(&rt.home, &file, items);
    }
    if mode == Mode::Catalog && !bridge {
        let names:Vec<_>=items.iter().map(|s|json!({"label":s.label,"manual":!rank::automatic(s,&rt),"disabled":rank::listed(s,&rt.options.disabled)})).collect();
        return Ok(
            json!({"agent":agent.id(),"decisionBy":host::DECISION,"skills":names,"sources":catalog.source_count,"collisions":catalog.collisions,"refreshed":catalog.refreshed,"projectWarning":rt.project_warning}),
        );
    }
    let mut facts = text::parse(&input.prompt, items, &rt.options.syntax);
    let usable = |name: &str| {
        items
            .iter()
            .any(|s| s.label.eq_ignore_ascii_case(name) && rank::enabled(s, &facts, &rt))
    };
    if facts.explicit.as_deref().is_some_and(|s| !usable(s)) {
        facts.explicit = None;
        facts.unresolved = true;
    }
    let available: Vec<_> = items
        .iter()
        .filter(|s| {
            rank::enabled(s, &facts, &rt)
                && (rank::automatic(s, &rt)
                    || facts.explicit.as_ref().is_some_and(|n| rank::named(s, n)))
        })
        .flat_map(|s| [&s.name, &s.label])
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if mode == Mode::Catalog {
        return Ok(
            json!({"profiles":{},"facts":facts,"available":available,"count":items.len(),"sourceCount":catalog.source_count,
        "collisions":catalog.collisions,"refreshed":catalog.refreshed,"limit":rt.options.max_candidates,"projectWarning":rt.project_warning}),
        );
    }
    let chosen = if bridge { input.chosen } else { Vec::new() };
    let skip = facts.explicit.is_some()
        || facts.unresolved
        || bridge && input.skip
        || (!bridge && (available.is_empty() || rt.options.max_candidates == Some(0)));
    let mut recall = rank::retrieve(&rt, items, &facts, &chosen, mode == Mode::Warm, skip);
    if mode == Mode::Warm {
        return Ok(
            json!({"summary":recall,"skills":items.len(),"complete":recall.ready==recall.total && recall.backend=="warm","offline":rt.options.embedding.is_none()}),
        );
    }
    let flow = rt.options.flow.get(&recall.intent);
    let referential = flow.is_some_and(|f| !f.silent && recall.referential);
    let previous = if agent == Agent::Codex
        && !skip
        && !facts.material
        && facts.extensions.is_empty()
        && facts.text.chars().count() <= 64
        && referential
    {
        input
            .transcript_path
            .as_ref()
            .and_then(|p| session::prior(&rt.home, &input.session_id, p))
    } else {
        None
    };
    let mut stage = if flow.is_some_and(|f| f.silent || f.inherit) {
        String::new()
    } else {
        recall.intent.clone()
    };
    // 只继承已验证的阶段标签，不传递技能、权限或文件范围。
    if let Some(prev) = &previous {
        recall.follow = true;
        if flow.is_some_and(|f| f.inherit) {
            stage = prev.to_owned();
        }
        recall.candidates.clear();
    }
    if bridge || mode == Mode::Explain {
        return Ok(
            json!({"agent":agent.id(),"decisionBy":host::DECISION,"profiles":recall.profiles,"version":env!("CARGO_PKG_VERSION"),"explicit":facts.explicit,"private":facts.private,
            "material":facts.material,"readOnly":facts.read_only,"recall":recall,"stage":stage,"previous":previous,
            "projectWarning":rt.project_warning,"installed":items.len(),"collisions":catalog.collisions}),
        );
    }
    let mut msg = String::from("SKILL ROUTE V4:");
    if let Some(name) = facts.explicit {
        if agent == Agent::Codex {
            msg.push_str(&format!(" Auto-invoke \"{name}\". Respect user scope."));
        } else {
            msg.push_str(&format!(
                " Requested \"{name}\". Check availability and scope before loading."
            ));
        }
    } else if !recall.candidates.is_empty() {
        msg.push_str(&format!(" Consider {}.", recall.candidates.join(", ")));
    } else if !recall.follow {
        return Ok(json!({}));
    }
    if !stage.is_empty() {
        msg.push_str(&format!(" Phase hint={stage}."));
    }
    if recall.follow {
        msg.push_str(" Follow-up, no inherited approval.");
    }
    if facts.read_only {
        msg.push_str(" Read-only.");
    }
    Ok(context("UserPromptSubmit", &msg))
}

fn context(event: &str, text: &str) -> Value {
    json!({"hookSpecificOutput":{"hookEventName":event,"additionalContext":text}})
}

fn main() {
    if env::args_os()
        .skip(1)
        .eq([std::ffi::OsString::from("--setup")])
    {
        if let Err(err) = install::setup() {
            eprintln!("Installation: {err}");
            std::process::exit(2);
        }
        return;
    }
    match run() {
        Ok(value) => println!("{value}"),
        Err(err) => {
            if env::args_os().skip(1).any(|a| {
                matches!(
                    a.to_str(),
                    Some("--install" | "--uninstall" | "--preview" | "--doctor")
                )
            }) {
                eprintln!("Installation: {err}");
                std::process::exit(2);
            }
            if (!env::args_os().any(|v| v == "--hook") && env::args_os().any(|v| v == "--agent"))
                || env::args_os().skip(1).any(|v| {
                    matches!(
                        v.to_str(),
                        Some("--bridge" | "--explain" | "--catalog" | "--warm" | "--feedback")
                    )
                })
            {
                eprintln!("Router unavailable. Check options, local configuration and input.");
                std::process::exit(2);
            }
            println!("{{}}");
        }
    }
}
