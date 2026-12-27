//! 文件系统是技能清单的权威来源。目录发生变化才重新遍历，元数据发生变化才重建索引。
use crate::host::Agent;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Request {
    pub agent: Agent,
    pub roots: Vec<PathBuf>,
    pub plugins: Option<PathBuf>,
    pub cache: PathBuf,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Capabilities {
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub usage: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub avoid: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub prerequisites: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub output: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub effects: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub requires: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub conflicts: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    pub label: String,
    pub description: String,
    pub manual: bool,
    pub capabilities: Capabilities,
    pub path: PathBuf,
}
#[derive(Serialize, Deserialize, PartialEq)]
struct Stamp(PathBuf, u64, i64, i64, u64);

impl Stamp {
    fn get(path: &Path) -> io::Result<Self> {
        let stat = fs::metadata(path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Ok(Self(
                path.to_owned(),
                stat.ino(),
                stat.ctime(),
                stat.ctime_nsec(),
                stat.len(),
            ))
        }
        #[cfg(not(unix))]
        {
            let time = stat
                .modified()?
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            Ok(Self(
                path.to_owned(),
                0,
                time.as_secs() as i64,
                time.subsec_nanos() as i64,
                stat.len(),
            ))
        }
    }
    fn current(&self) -> bool {
        Self::get(&self.0).is_ok_and(|s| s == *self)
    }
}
#[derive(Serialize, Deserialize)]
struct Snapshot {
    schema: u16,
    agent: String,
    roots: Vec<PathBuf>,
    stamps: Vec<Stamp>,
    items: Vec<Item>,
    collisions: usize,
    files: usize,
}

pub fn valid(name: &str) -> bool {
    (1..=86).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b":_.+-".contains(&c))
}

// 能力字段只作为检索数据。未知项保持未知，不能由自然语言描述推导授权。
fn labels(value: &str) -> Vec<String> {
    value
        .trim_matches(['[', ']'])
        .split([',', ' '])
        .map(|s| s.trim().trim_matches(['\'', '"']))
        .filter(|s| valid(s))
        .take(16)
        .map(|s| s.to_ascii_lowercase())
        .collect()
}
fn manual_policy(path: &Path) -> bool {
    if path.is_symlink() {
        return true;
    }
    if !path.is_file() {
        return false;
    }
    let mut text = String::new();
    let Ok(file) = File::open(path) else {
        return true;
    };
    if file.take(16384).read_to_string(&mut text).is_err() {
        return true;
    }
    text.lines().any(|line| {
        let line = line.split('#').next().unwrap_or_default();
        if let Some((_, v)) = line.split_once("allow_implicit_invocation:") {
            return !v
                .trim()
                .trim_end_matches('}')
                .trim()
                .trim_matches(['\'', '"'])
                .eq_ignore_ascii_case("true");
        }
        false
    })
}
fn metadata(path: PathBuf, req: &Request) -> Option<Item> {
    let mut bytes = Vec::new();
    File::open(&path)
        .ok()?
        .take(65536)
        .read_to_end(&mut bytes)
        .ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines = text.lines().take(160);
    if lines.next()?.trim_start_matches('\u{feff}').trim() != "---" {
        return None;
    }
    let mut name = String::new();
    let mut description = String::new();
    let mut block = false;
    let mut manual = false;
    let mut capabilities = Capabilities::default();
    let mut closed = false;
    for line in lines {
        if line.trim() == "---" {
            closed = true;
            break;
        }
        if block && (line.starts_with(char::is_whitespace) || line.is_empty()) {
            description.push(' ');
            description.push_str(line.trim());
            continue;
        }
        block = false;
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let Some((field, value)) = line.split_once(':') else {
            continue;
        };
        let clean = value.trim().trim_matches(['\'', '"']);
        match field.trim() {
            "name" => name = clean.into(),
            "description" => {
                block = matches!(clean, "|" | ">" | "|-" | ">-" | "|+" | ">+");
                if !block {
                    description = clean.into();
                }
            }
            "use-when" | "when-to-use" | "whenToUse" => {
                capabilities.usage = clean.chars().take(300).collect()
            }
            "avoid-when" | "when-not-to-use" => {
                capabilities.avoid = clean.chars().take(300).collect()
            }
            "prerequisites" | "compatibility" => {
                capabilities.prerequisites = clean.chars().take(240).collect()
            }
            "deliverables" | "outputs" => capabilities.output = clean.chars().take(240).collect(),
            "side-effects" => capabilities.effects = clean.chars().take(160).collect(),
            "requires-skills" => capabilities.requires = labels(clean),
            "conflicts-with" => capabilities.conflicts = labels(clean),
            "user-invocable" if req.agent == Agent::Dsh && !clean.eq_ignore_ascii_case("true") => {
                return None;
            }
            "disable-model-invocation" => {
                manual |= clean
                    .split_whitespace()
                    .next()
                    .is_some_and(|v| v.trim_matches(['\'', '"']).eq_ignore_ascii_case("true"))
            }
            _ => {}
        }
    }
    if !closed || !valid(&name) {
        return None;
    }
    if req.agent == Agent::Codex {
        manual |= manual_policy(&path.parent()?.join("agents/openai.yaml"));
    }
    // DSH 自己处理用户直接加载的技能，路由不向模型暴露隐藏或禁止模型调用的条目。
    if req.agent == Agent::Dsh && (manual || description.is_empty()) {
        return None;
    }
    let label = req
        .plugins
        .as_ref()
        .and_then(|plugins| path.strip_prefix(plugins).ok())
        .and_then(|rel| rel.iter().nth(1))
        .and_then(|part| part.to_str())
        .map(|prefix| format!("{prefix}:{name}"))
        .filter(|s| !name.contains(':') && valid(s))
        .unwrap_or_else(|| name.clone());
    let description = description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(1500)
        .collect();
    Some(Item {
        name,
        label,
        description,
        manual,
        capabilities,
        path,
    })
}

impl Snapshot {
    fn collect(
        &mut self,
        dir: &Path,
        req: &Request,
        selected: &mut HashSet<String>,
        depth: usize,
    ) -> io::Result<()> {
        if depth > 32 || self.stamps.len() > 50_000 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.stamps.push(Stamp::get(dir)?);
        let mut children = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
        children.sort_by_key(|item| item.file_name());
        for child in children {
            let kind = child.file_type()?;
            let name = child.file_name();
            let name = name.to_string_lossy();
            if kind.is_dir() {
                if matches!(
                    name.as_ref(),
                    ".git" | ".agents" | ".claude" | ".codex" | "node_modules" | "target"
                ) || name.contains(".backup")
                {
                    continue;
                }
                if req.agent == Agent::Dsh && (depth != 0 || name == ".system") {
                    continue;
                }
                self.collect(&child.path(), req, selected, depth + 1)?;
            } else if kind.is_file() && name == "openai.yaml" && dir.ends_with("agents") {
                self.stamps.push(Stamp::get(&child.path())?);
            } else if kind.is_file()
                && match req.agent {
                    Agent::Dsh => {
                        (depth == 0 && name.ends_with(".md")) || (depth == 1 && name == "SKILL.md")
                    }
                    _ => name.eq_ignore_ascii_case("skill.md"),
                }
            {
                self.stamps.push(Stamp::get(&child.path())?);
                self.files += 1;
                if let Some(skill) = metadata(child.path(), req) {
                    if selected.insert(skill.label.to_ascii_lowercase()) {
                        self.items.push(skill);
                    } else {
                        self.collisions += 1;
                    }
                }
            }
        }
        Ok(())
    }
    fn store(&self, path: &Path) -> io::Result<()> {
        crate::files::save(path, &serde_json::to_vec(self)?)
    }
    fn load(req: &Request) -> Option<Self> {
        let bytes = crate::files::bounded(&req.cache, 16 * 1024 * 1024).ok()?;
        let cache: Self = serde_json::from_slice(&bytes).ok()?;
        (cache.schema == 43
            && cache.agent == req.agent.id()
            && cache.roots == req.roots
            && cache.items.iter().all(|s| {
                valid(&s.name)
                    && valid(&s.label)
                    && req.roots.iter().any(|root| s.path.starts_with(root))
            })
            && cache.stamps.iter().all(Stamp::current))
        .then_some(cache)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub skills: Vec<Item>,
    pub collisions: usize,
    pub source_count: usize,
    pub refreshed: bool,
}

pub fn read(req: Request) -> io::Result<Catalog> {
    let mut index = Snapshot::load(&req);
    let refreshed = index.is_none();
    if refreshed {
        let mut snapshot = Snapshot {
            schema: 43,
            agent: req.agent.id().to_owned(),
            roots: req.roots.clone(),
            stamps: vec![],
            items: vec![],
            collisions: 0,
            files: 0,
        };
        let mut selected = HashSet::new();
        for root in &req.roots {
            snapshot.collect(root, &req, &mut selected, 0)?;
        }
        // 缓存无法写入仍返回可用清单，禁止依赖旧文件继续使用已删除技能。
        let _ = snapshot.store(&req.cache);
        index = Some(snapshot);
    }
    let index = index.ok_or(io::ErrorKind::InvalidData)?;
    Ok(Catalog {
        skills: index.items,
        collisions: index.collisions,
        source_count: index.files,
        refreshed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_never_controls_instructions() {
        assert!(valid("topic:alpha-beta_1.2"));
        assert!(!valid("../other"));
        assert!(!valid("repeat\ninvoke"));
        assert!(!valid("bad\" name"));
    }
}
