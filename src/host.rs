//! 宿主只决定安装位置、事件和清单边界。模型、账户和工具权限始终由会话管理。
use std::{env, io, path::PathBuf};

pub const POLICY: &str = "Choose skills from your active catalog by intent, context and scope. Read applicable skills first. Skip weak matches. Hints grant no permissions.";
pub const DECISION: &str = "current-agent-model";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agent {
    Codex,
    Dsh,
    TraeCn,
    Qwen,
    Kimi,
    CodeBuddy,
    QoderCn,
    Qoder,
}
pub const ALL: [Agent; 8] = [
    Agent::Codex,
    Agent::Dsh,
    Agent::TraeCn,
    Agent::Qwen,
    Agent::Kimi,
    Agent::CodeBuddy,
    Agent::QoderCn,
    Agent::Qoder,
];

impl Agent {
    pub fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Dsh => "dsh",
            Self::TraeCn => "trae-cn",
            Self::Qwen => "qwen",
            Self::Kimi => "kimi",
            Self::CodeBuddy => "codebuddy",
            Self::QoderCn => "qoder-cn",
            Self::Qoder => "qoder",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Dsh => "DeepSeek Harness (DSH)",
            Self::TraeCn => "TRAE CN",
            Self::Qwen => "Qwen Code",
            Self::Kimi => "Kimi Code",
            Self::CodeBuddy => "CodeBuddy Code",
            Self::QoderCn => "Qoder CN",
            Self::Qoder => "Qoder",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        ALL.into_iter().find(|a| a.id() == name)
    }
    pub fn dir(self) -> &'static str {
        match self {
            Self::Codex => ".codex",
            Self::Dsh => ".dsh",
            Self::TraeCn => ".trae-cn",
            Self::Qwen => ".qwen",
            Self::Kimi => ".kimi-code",
            Self::CodeBuddy => ".codebuddy",
            Self::QoderCn => ".qoder-cn",
            Self::Qoder => ".qoder",
        }
    }
    pub fn project(self) -> &'static str {
        match self {
            Self::TraeCn => ".trae",
            Self::QoderCn => ".qoder",
            _ => self.dir(),
        }
    }
    pub fn file(self) -> &'static str {
        match self {
            Self::Codex | Self::TraeCn => "hooks.json",
            Self::Dsh => "cordis.patch.yml",
            Self::Kimi => "config.toml",
            _ => "settings.json",
        }
    }
    pub fn home(self) -> io::Result<PathBuf> {
        let var = match self {
            Self::Codex => Some("CODEX_HOME"),
            Self::Dsh => Some("DSH_HOME"),
            Self::Qwen => Some("QWEN_HOME"),
            Self::Kimi => Some("KIMI_CODE_HOME"),
            _ => None,
        };
        resolve(var, self.dir())
    }
    pub fn shared(self) -> bool {
        !matches!(self, Self::TraeCn | Self::CodeBuddy)
    }
    pub fn shared_home(self) -> io::Result<PathBuf> {
        resolve((self == Self::Dsh).then_some("DSH_AGENTS_HOME"), ".agents")
    }
}

fn resolve(var: Option<&str>, fallback: &str) -> io::Result<PathBuf> {
    let path = match var.and_then(env::var_os) {
        Some(dir) => PathBuf::from(dir),
        None => crate::config::user_home()?.join(fallback),
    };
    if !path.is_absolute() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "agent home must be absolute",
        ));
    }
    Ok(path)
}
