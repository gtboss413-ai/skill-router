//! Skill Router — 默认只向宿主输出有用的提示，不执行技能，也不在后台保存提问。
mod catalog;
mod config;
mod embedding;
mod feedback;
mod files;
mod install;
mod profile;
mod rank;
mod session;
mod text;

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
    let mut args = env::args_os().skip(1);
    if args.len() == 1
        && let Some(mode) = env::args_os().nth(1)
        && let Some(cmd @ ("--install" | "--uninstall" | "--preview")) = mode.to_str()
    {
        return Ok(install::run(cmd)?);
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
            "--version" | "-V" => return Ok(json!({"version":env!("CARGO_PKG_VERSION")})),
            "--help" | "-h" => {
                return Ok(
                    json!({"usage":"skill-router [--config PATH] [--hook | --explain | --catalog | --warm | --feedback FILE | --version] or --preview | --install | --uninstall","stdin":"--hook and --explain take UserPromptSubmit JSON","defaults":"explicit only without embeddings, no history writes, no automatic execution"}),
                );
            }
            _ => return Err("unknown option".into()),
        }
    }
    let input: Input =
        if matches!(mode, Mode::Hook | Mode::Explain) || mode == Mode::Catalog && bridge {
            let mut bytes = Vec::new();
            io::stdin().take(2_097_153).read_to_end(&mut bytes)?;
            if bytes.len() > 2_097_152 {
                return Err("payload too large".into());
            }
            serde_json::from_slice(&bytes)?
        } else {
            Input::default()
        };
    if mode == Mode::Hook && !bridge && input.prompt.trim().is_empty() {
        return Ok(json!({}));
    }
    let cwd = input
        .cwd
        .filter(|dir| dir.is_absolute())
        .unwrap_or(env::current_dir()?);
    let rt = config::load(settings.as_deref(), &cwd, storage)?;
    let catalog = catalog::read(rt.index.clone())?;
    let items = &catalog.skills;
    if let Some(file) = transcript {
        return feedback::inspect(&rt.home, &file, items);
    }
    if mode == Mode::Catalog && !bridge {
        let names:Vec<_>=items.iter().map(|s|json!({"label":s.label,"manual":!rank::automatic(s,&rt),"disabled":rank::listed(s,&rt.options.disabled)})).collect();
        return Ok(
            json!({"skills":names,"sources":catalog.source_count,"collisions":catalog.collisions,"refreshed":catalog.refreshed,"projectWarning":rt.project_warning}),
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
    let previous = if !skip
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
            json!({"profiles":recall.profiles,"version":env!("CARGO_PKG_VERSION"),"explicit":facts.explicit,"private":facts.private,
            "material":facts.material,"readOnly":facts.read_only,"recall":recall,"stage":stage,"previous":previous,
            "projectWarning":rt.project_warning,"installed":items.len(),"collisions":catalog.collisions}),
        );
    }
    let mut msg = String::from("SKILL ROUTE V4:");
    if let Some(name) = facts.explicit {
        msg.push_str(&format!(" Auto-invoke \"{name}\". Respect user scope."));
    } else if !recall.candidates.is_empty() {
        msg.push_str(&format!(
            " Optional only (verify fit and scope): {}.",
            recall.candidates.join(", ")
        ));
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
    Ok(json!({"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":msg}}))
}

fn main() {
    match run() {
        Ok(value) => println!("{value}"),
        Err(err) => {
            if env::args_os()
                .skip(1)
                .any(|a| matches!(a.to_str(), Some("--install" | "--uninstall" | "--preview")))
            {
                eprintln!("Installation: {err}");
                std::process::exit(2);
            }
            if env::args_os().skip(1).any(|v| {
                matches!(
                    v.to_str(),
                    Some("--bridge" | "--explain" | "--catalog" | "--warm" | "--feedback")
                )
            }) {
                eprintln!("Router unavailable. Check options, local configuration and input.");
                std::process::exit(2);
            }
            println!("{{}}");
        }
    }
}
