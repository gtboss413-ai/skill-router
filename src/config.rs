//! 用户选模型和目录。项目只可调整候选偏好、减少提示或禁用技能，不能改模型或注入指令。
use crate::{catalog, files, host::Agent};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, io,
    net::SocketAddr,
    path::{Path, PathBuf},
};

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Provider {
    pub endpoint: String,
    pub model: String,
    #[serde(default)]
    pub revision: Option<String>,
    #[serde(default)]
    pub dimensions: Option<usize>,
}

impl Provider {
    pub fn address(&self) -> Option<(SocketAddr, &str)> {
        let (authority, path) = self.endpoint.strip_prefix("http://")?.split_once('/')?;
        let addr: SocketAddr = authority.parse().ok()?;
        if !addr.ip().is_loopback()
            || path.is_empty()
            || path.len() > 256
            || !path
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"/._-".contains(&c))
            || self.model.trim().is_empty()
            || self.model.len() > 200
            || self.dimensions.is_some_and(|n| !(1..=16384).contains(&n))
        {
            return None;
        }
        Some((addr, path))
    }
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Flow {
    pub silent: bool,
    pub inherit: bool,
    pub references: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Options {
    pub embedding: Option<Provider>,
    pub parent_child: Option<bool>,
    pub child_references: bool,
    pub timeout_ms: Option<u64>,
    pub max_candidates: Option<usize>,
    pub roots: Vec<PathBuf>,
    pub disabled: Vec<String>,
    pub manual: Vec<String>,
    pub managed: Vec<String>,
    pub defaults: Option<bool>,
    pub prefer: Vec<String>,
    pub preferences: BTreeMap<String, Vec<String>>,
    pub syntax: crate::text::Syntax,
    pub flow: BTreeMap<String, Flow>,
    pub profiles: crate::profile::Profile,
    pub examples: BTreeMap<String, Vec<String>>,
    pub project_skills: Option<bool>,
    pub project_settings: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Overlay {
    disabled: Vec<String>,
    prefer: Vec<String>,
    max_candidates: Option<usize>,
}

pub struct Runtime {
    pub home: PathBuf,
    pub options: Options,
    pub index: catalog::Request,
    pub cache: PathBuf,
    pub project_warning: bool,
}

fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}
fn read<T: serde::de::DeserializeOwned>(path: &Path) -> io::Result<T> {
    serde_json::from_slice(&files::bounded(path, 512 * 1024)?)
        .map_err(|_| invalid("invalid settings"))
}
pub fn user_home() -> io::Result<PathBuf> {
    env::home_dir()
        .filter(|p| p.is_absolute())
        .ok_or_else(|| invalid("missing home"))
}
pub fn load(
    agent: Agent,
    settings: Option<&Path>,
    cwd: &Path,
    storage: Option<(PathBuf, PathBuf)>,
) -> io::Result<Runtime> {
    let home = agent.home()?;
    let user = user_home()?;
    let base = home.join("skill-router");
    let default = base.join("config.json");
    let path = settings.unwrap_or(&default);
    let configured = settings.is_some() || path.try_exists()?;
    let mut options: Options = if configured {
        read(path)?
    } else {
        Options::default()
    };
    if options.defaults != Some(false) {
        let mut flow: BTreeMap<String, Flow> =
            serde_json::from_str(include_str!("../assets/flow.json")).expect("validated flow");
        flow.append(&mut options.flow);
        options.flow = flow;
    }
    if options.flow.iter().any(|(key, v)| {
        !catalog::valid(key)
            || v.references.len() > 128
            || v.references.iter().any(|s| s.len() > 512)
    }) {
        return Err(invalid("invalid continuity examples"));
    }
    let mut syntax = crate::text::Syntax::bundled();
    syntax.extend(options.syntax);
    options.syntax = syntax;
    if options
        .embedding
        .as_ref()
        .is_some_and(|p| p.address().is_none())
    {
        return Err(invalid("expected local HTTP embedding endpoint and model"));
    }
    if options.examples.values().map(Vec::len).sum::<usize>() > 256
        || options
            .examples
            .iter()
            .any(|(name, lines)| !catalog::valid(name) || lines.iter().any(|v| v.len() > 2048))
    {
        return Err(invalid("invalid intent examples"));
    }
    if options.profiles.len() > 16
        || options.profiles.iter().any(|(id, labels)| {
            !catalog::valid(id)
                || labels.len() > 64
                || labels.iter().any(|(name, lines)| {
                    !catalog::valid(name)
                        || lines.len() > 128
                        || lines.iter().any(|line| line.len() > 512)
                })
        })
    {
        return Err(invalid("invalid profiles"));
    }
    // 仅安装版默认启用内置模型。显式配置和旧版禁用开关始终优先。
    #[cfg(feature = "bundled")]
    if !configured
        && base
            .join("bin")
            .join(format!("skill-router{}", env::consts::EXE_SUFFIX))
            .is_file()
    {
        options.embedding = Some(crate::offline::provider());
    }
    if env::var("SKILL_ROUTER_OFFLINE").as_deref() == Ok("1") {
        options.embedding = None;
    }
    let mut limit = options.max_candidates.unwrap_or(2).min(2);
    let mut roots = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |dir: PathBuf| {
        if dir.is_dir() && seen.insert(dir.clone()) {
            roots.push(dir);
        }
    };
    for custom in &options.roots {
        add(path.parent().unwrap_or(&base).join(custom));
    }
    let mut project_warning = false;
    let mut overlay = false;
    if cwd.is_absolute() && cwd.is_dir() {
        // macOS 上 /var 等路径可能是符号链接。比较真实边界，同时保留原路径作为索引键。
        let user_real = user.canonicalize().unwrap_or_else(|_| user.clone());
        let project = cwd
            .ancestors()
            .take_while(|p| p.parent().is_some())
            .find(|p| p.join(".git").exists())
            .unwrap_or(cwd);
        for dir in cwd.ancestors() {
            let Ok(boundary) = dir.canonicalize() else {
                break;
            };
            if boundary == user_real || dir.parent().is_none() {
                break;
            }
            if options.project_skills != Some(false) && (agent != Agent::Dsh || dir == project) {
                for nested in [Some(agent.project()), agent.shared().then_some(".agents")]
                    .into_iter()
                    .flatten()
                {
                    let candidate = dir.join(nested).join("skills");
                    if !candidate.is_symlink()
                        && candidate
                            .canonicalize()
                            .ok()
                            .is_some_and(|p| p.starts_with(&boundary))
                    {
                        add(candidate);
                    }
                }
            }
            let location = dir.join(agent.project()).join("skill-router.json");
            if options.project_settings == Some(true) && !overlay && location.is_file() {
                overlay = true;
                if !location.is_symlink()
                    && location
                        .canonicalize()
                        .is_ok_and(|p| p.starts_with(&boundary))
                    && let Ok(cfg) = read::<Overlay>(&location)
                {
                    options.disabled.extend(cfg.disabled);
                    options.prefer.extend(cfg.prefer);
                    limit = limit.min(cfg.max_candidates.unwrap_or(limit));
                } else {
                    project_warning = true;
                    limit = 0;
                }
            }
            if dir == project {
                break;
            }
        }
    }
    add(home.join("skills"));
    if agent.shared() {
        add(agent.shared_home()?.join("skills"));
    }
    let plugins = (agent == Agent::Codex).then(|| home.join("plugins/cache"));
    if let Some(dir) = &plugins {
        add(dir.clone());
    }
    options.max_candidates = Some(limit);
    let (index, cache) = storage.unwrap_or_else(|| (base.join("index.json"), base.join("cache")));
    if !index.is_absolute() || !cache.is_absolute() {
        return Err(invalid("absolute paths required"));
    }
    Ok(Runtime {
        home,
        options,
        cache,
        index: catalog::Request {
            agent,
            roots,
            plugins,
            cache: index,
        },
        project_warning,
    })
}
