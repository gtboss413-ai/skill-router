//! 按宿主协议生成注册项。仅删除完整匹配的托管项，保留无关设置。
use crate::host::Agent;
use serde_json::{Value, json};
use std::{io, path::Path};

const EVENTS: [&str; 2] = ["SessionStart", "UserPromptSubmit"];
const START: &str = "# >>> skill-router managed hooks";
const END: &str = "# <<< skill-router managed hooks";
fn invalid(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}
fn conflict() -> io::Error {
    invalid("registration changed or duplicated; preserving existing settings")
}

fn literal(path: &str, agent: Agent, windows: bool) -> io::Result<String> {
    if path.contains(char::is_control) {
        return Err(invalid("control character in path"));
    }
    if !windows {
        return Ok(format!("'{}'", path.replace('\'', "'\\''")));
    }
    if path.contains(['%', '!', '"']) || path.starts_with(r"\\") {
        return Err(invalid("use a local Windows path without %, ! or quotes"));
    }
    // Qwen 直接执行 EXE 时不需要 shell 引号，保留原始路径并拒绝宿主占位符替换。
    if agent == Agent::Qwen {
        if path.contains("${") {
            return Err(invalid("ambiguous Qwen executable path"));
        }
        return Ok(path.to_owned());
    }
    // 常规绝对路径可直接交给 PowerShell、cmd 或 Git Bash，避免再启动一层 shell。
    if path
        .chars()
        .all(|ch| ch.is_alphanumeric() || ":/\\-._".contains(ch))
    {
        return Ok(path.replace('\\', "/"));
    }
    match agent {
        Agent::TraeCn | Agent::Codex => Ok(format!("& '{}'", path.replace('\'', "''"))),
        Agent::CodeBuddy => literal(&path.replace('\\', "/"), agent, false),
        _ if path.contains(['$', '\x60']) => Err(invalid("ambiguous Windows shell path")),
        _ => Ok(format!("\"{}\"", path.replace('\\', "/"))),
    }
}

pub enum Registration {
    Groups { item: Value, agent: Agent },
    Block { body: String, kimi: bool },
}

impl Registration {
    pub fn new(agent: Agent, target: &Path) -> io::Result<Self> {
        Self::for_platform(agent, target, cfg!(windows))
    }

    fn for_platform(agent: Agent, target: &Path, windows: bool) -> io::Result<Self> {
        let path = target.to_str().ok_or_else(|| invalid("non-UTF-8 path"))?;
        if agent == Agent::Dsh {
            let module = target.with_file_name("dsh.mjs");
            let name = module
                .to_str()
                .ok_or_else(|| invalid("non-UTF-8 module path"))?;
            if name.contains(char::is_control) {
                return Err(invalid("control character in path"));
            }
            return Ok(Self::Block {
                body: format!(
                    "- insert:\n    - id: skill-router\n      name: '{}'",
                    name.replace('\'', "''")
                ),
                kimi: false,
            });
        }
        let program = literal(path, agent, windows)?;
        let command = format!("{program} --agent {} --hook", agent.id());
        if agent == Agent::Kimi {
            let quoted = serde_json::to_string(&command)?;
            let body = EVENTS
                .map(|event| {
                    format!("[[hooks]]\nevent = \"{event}\"\ncommand = {quoted}\ntimeout = 3")
                })
                .join("\n\n");
            return Ok(Self::Block { body, kimi: true });
        }
        // Qwen 在 Windows 通过 cmd /s /c 再次转义命令中的引号，带空格的用户名会导致派发失败。
        let hook = if windows && agent == Agent::Qwen {
            json!({"type":"command","command":program,"args":["--agent",agent.id(),"--hook"],"timeout":3})
        } else {
            json!({"type":"command","command":command,"timeout":3})
        };
        Ok(Self::Groups {
            item: json!({"hooks":[hook]}),
            agent,
        })
    }

    pub fn preview(&self) -> Value {
        match self {
            Self::Block { body, .. } => json!(body),
            Self::Groups { item, agent } => {
                let mut value = json!({"hooks":{"SessionStart":[item],"UserPromptSubmit":[item]}});
                if *agent == Agent::TraeCn {
                    value["version"] = json!(1);
                }
                value
            }
        }
    }

    pub fn edit(&self, prior: Option<&[u8]>, remove: bool) -> io::Result<Option<Vec<u8>>> {
        if remove && prior.is_none() {
            return Ok(None);
        }
        match self {
            Self::Groups { item, agent } => groups(prior.unwrap_or(b"{}"), item, *agent, remove),
            Self::Block { body, kimi } => block(prior.unwrap_or_default(), body, *kimi, remove),
        }
    }
}

fn groups(input: &[u8], item: &Value, agent: Agent, remove: bool) -> io::Result<Option<Vec<u8>>> {
    let mut config: Value = serde_json::from_slice(input)?;
    let root = config
        .as_object_mut()
        .ok_or_else(|| invalid("expected settings object"))?;
    if agent == Agent::TraeCn && root.entry("version").or_insert(json!(1)).as_u64() != Some(1) {
        return Err(invalid("unsupported TRAE hook version"));
    }
    let hooks = root
        .entry("hooks")
        .or_insert(json!({}))
        .as_object_mut()
        .ok_or_else(|| invalid("invalid hooks"))?;
    let expected = &item["hooks"][0];
    let command = expected["command"].as_str().ok_or_else(conflict)?;
    let flags = format!(" --agent {} --hook", agent.id());
    let exe = command.strip_suffix(&flags).unwrap_or(command);
    let mut matches = 0;
    for event in EVENTS {
        let entries = hooks
            .entry(event)
            .or_insert(json!([]))
            .as_array_mut()
            .ok_or_else(|| invalid("invalid hook group"))?;
        let hits = entries.iter().filter(|v| *v == item).count();
        if hits > 1
            || entries
                .iter()
                .filter(|v| *v != item)
                .filter_map(|g| g["hooks"].as_array())
                .flatten()
                .any(|hook| {
                    // 手改的程序、参数及 4.3.0 的整行命令都保留，避免重复注册或误删。
                    hook["command"]
                        .as_str()
                        .is_some_and(|line| line.contains(exe) || line.contains(&flags))
                        || expected["args"].is_array() && hook["args"] == expected["args"]
                })
        {
            return Err(conflict());
        }
        matches += hits;
        if remove {
            entries.retain(|v| v != item);
            if entries.is_empty() {
                hooks.remove(event);
            }
        } else if hits == 0 {
            entries.push(item.clone());
        }
    }
    if matches == 1 {
        return Err(conflict());
    }
    if remove == (matches == 0) {
        return Ok(None);
    }
    let mut bytes = serde_json::to_vec_pretty(&config)?;
    bytes.push(b'\n');
    Ok(Some(bytes))
}

// TOML 使用正式解析器验证，不重新序列化账户字段。DSH 只追加独立的顶层列表条目。
fn block(input: &[u8], body: &str, kimi: bool, remove: bool) -> io::Result<Option<Vec<u8>>> {
    let original = std::str::from_utf8(input).map_err(|_| invalid("expected UTF-8 settings"))?;
    let marker = format!("\n{START}\n{body}\n{END}\n");
    // 部分新建 DSH 配置仅有空数组。以注释保留原始空白，卸载时原样还原。
    const EMPTY: &str = "# skill-router original empty list ";
    if !kimi && !remove && original.trim() == "[]" {
        return Ok(Some(
            format!("{EMPTY}{}{marker}", serde_json::to_string(original)?).into_bytes(),
        ));
    }
    let hits = original.matches(&marker).count();
    if hits > 1 || original.matches(START).count() != hits || original.matches(END).count() != hits
    {
        return Err(conflict());
    }
    let other = original.replacen(&marker, "", 1);
    if !kimi
        && hits == 1
        && let Some(saved) = other.strip_prefix(EMPTY)
    {
        let prior: String = serde_json::from_str(saved).map_err(|_| conflict())?;
        if prior.trim() != "[]" {
            return Err(conflict());
        }
        return Ok(remove.then(|| prior.into_bytes()));
    }
    if kimi {
        check_toml(original)?;
        if other.contains("--agent kimi --hook") {
            return Err(conflict());
        }
    } else {
        let mut content = other
            .lines()
            .filter(|s| !s.trim().is_empty() && !s.trim_start().starts_with('#'));
        if other.contains("id: skill-router") || other.contains("dsh.mjs") {
            return Err(conflict());
        }
        if content.any(|s| !(s.starts_with(' ') || s.starts_with("- ") || s == "-")) {
            return Err(invalid(
                "expected DSH YAML block sequence; use --preview for manual integration",
            ));
        }
    }
    if remove == (hits == 0) {
        return Ok(None);
    }
    let output = if remove {
        other
    } else {
        format!("{original}{marker}")
    };
    if kimi {
        check_toml(&output)?;
    }
    Ok(Some(output.into_bytes()))
}

fn check_toml(text: &str) -> io::Result<()> {
    toml::from_str::<toml::Table>(text)
        .map(|_| ())
        .map_err(|_| invalid("invalid or conflicting Kimi TOML"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shell_escaping() {
        let path = r"C:\新 User's\.demo\router.exe";
        assert_eq!(
            literal(path, Agent::TraeCn, true).unwrap(),
            r"& 'C:\新 User''s\.demo\router.exe'"
        );
        assert_eq!(
            literal(path, Agent::Kimi, true).unwrap(),
            r#""C:/新 User's/.demo/router.exe""#
        );
        assert_eq!(
            literal(path, Agent::CodeBuddy, true).unwrap(),
            r"'C:/新 User'\''s/.demo/router.exe'"
        );
        for path in ["bad\nfile", "foo%a%", "bad!", r"\\server\x"] {
            assert!(literal(path, Agent::Qwen, true).is_err());
        }
    }
    #[test]
    fn qwen_windows_uses_native_argv_and_protects_edits() {
        let path = r"C:\新 User's Folder\.qwen\skill-router\bin\skill-router.exe";
        let registration = Registration::for_platform(Agent::Qwen, Path::new(path), true).unwrap();
        let preview = registration.preview();
        for event in EVENTS {
            let entry = &preview["hooks"][event][0]["hooks"][0];
            assert_eq!(entry["command"], path);
            assert_eq!(entry["args"], json!(["--agent", "qwen", "--hook"]));
        }
        let installed = registration.edit(None, false).unwrap().unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&installed).unwrap(),
            preview
        );
        assert!(
            registration
                .edit(Some(&installed), false)
                .unwrap()
                .is_none()
        );
        let mut edited = preview.clone();
        edited["hooks"]["SessionStart"][0]["hooks"][0]["args"][2] = json!("--explain");
        let mut moved = preview;
        moved["hooks"]["SessionStart"][0]["hooks"][0]["command"] = json!("other.exe");
        let legacy = json!({"hooks":{"SessionStart":[{"hooks":[{
            "type":"command","command":"old.exe --agent qwen --hook","timeout":3
        }]}]}});
        for collision in [edited, moved, legacy] {
            for remove in [false, true] {
                assert!(
                    registration
                        .edit(Some(&serde_json::to_vec(&collision).unwrap()), remove)
                        .is_err()
                );
            }
        }
        assert!(registration.edit(Some(&installed), true).unwrap().is_some());
    }

    #[test]
    fn reversible_registration() {
        let registration =
            Registration::new(Agent::Codex, Path::new("home with spaces/skill-router")).unwrap();
        let source =
            br#"{"other":7,"hooks":{"UserPromptSubmit":[{"hooks":[{"command":"existing"}]}]}}"#;
        let after = registration.edit(Some(source), false).unwrap().unwrap();
        assert!(registration.edit(Some(&after), false).unwrap().is_none());
        assert_eq!(
            serde_json::from_slice::<Value>(
                &registration.edit(Some(&after), true).unwrap().unwrap()
            )
            .unwrap(),
            serde_json::from_slice::<Value>(source).unwrap()
        );
        assert!(registration.edit(Some(b"{"), false).is_err());
    }
}
