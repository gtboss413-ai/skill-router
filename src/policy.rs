//! 由宿主原生加载一次，保持任务语义判断与 Skill 访问权限都在会话中。
use crate::{
    host::Agent,
    install::{existing, fail},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn rule(agent: Agent) -> &'static str {
    match agent {
        Agent::Codex => {
            "Before each task, match visible skills by intent. Read matching SKILL.md first at listed paths only, even if unnamed. Respect scope and manual-only flags."
        }
        Agent::Qwen | Agent::Dsh => {
            "Before each task, if intent clearly matches an available skill, call `skill` FIRST even if unnamed. Skip manual-only skills. Stay in scope."
        }
        Agent::Kimi | Agent::CodeBuddy => {
            "Before each task, if intent clearly matches an available skill, call `Skill` FIRST even if unnamed. Skip manual-only skills. Stay in scope."
        }
        _ => {
            "Before each task, match intent to visible skills. Invoke clear matches first even if unnamed. Respect scope and manual-only skills."
        }
    }
}
const TAG: &str = "<!--skill-router-->";
const LIMIT: u64 = 1024 * 1024;

fn path(agent: Agent, home: &Path) -> io::Result<PathBuf> {
    let name = match agent {
        Agent::TraeCn => "user_rules/skill-router.md",
        Agent::CodeBuddy => "rules/skill-router.md",
        Agent::Qwen => "QWEN.md",
        Agent::Codex => {
            let override_path = home.join("AGENTS.override.md");
            if let Some(bytes) = existing(&override_path, LIMIT)?
                && !String::from_utf8_lossy(&bytes).trim().is_empty()
            {
                return Ok(override_path);
            }
            "AGENTS.md"
        }
        Agent::Dsh | Agent::Kimi | Agent::Qoder | Agent::QoderCn => "AGENTS.md",
    };
    Ok(home.join(name))
}

#[derive(PartialEq)]
pub struct Policy {
    pub file: PathBuf,
    pub before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}

impl Policy {
    pub fn plan(agent: Agent, home: &Path, remove: bool) -> io::Result<Self> {
        let mut file = path(agent, home)?;
        // 安装后新增的 Codex override 会遮蔽原文件。卸载仍须定位到原来的托管段。
        if agent == Agent::Codex && file.ends_with("AGENTS.override.md") {
            let normal = home.join("AGENTS.md");
            if existing(&normal, LIMIT)?
                .is_some_and(|bytes| String::from_utf8_lossy(&bytes).contains(TAG))
            {
                if !remove {
                    return Err(fail(
                        "AGENTS.override.md shadows an installed rule; uninstall before reinstalling",
                    ));
                }
                file = normal;
            }
        }
        if file.parent().is_some_and(Path::is_symlink) {
            return Err(fail("refusing a symbolic link in the instructions path"));
        }
        let before = existing(&file, LIMIT)?;
        let text = std::str::from_utf8(before.as_deref().unwrap_or_default())
            .map_err(|_| fail("expected UTF-8 instructions"))?;
        let block = format!("{TAG}\n{}\n", rule(agent));
        let after = if text.contains(TAG) {
            if text.matches(TAG).count() != 1 || !text.contains(&block) {
                return Err(fail(
                    "managed instructions changed or duplicated; preserving file",
                ));
            }
            if !remove {
                before.clone()
            } else if text == block {
                None
            } else {
                let mut rest = text.replacen(&format!("\n\n{block}"), "", 1);
                if rest.contains(TAG) {
                    rest = rest.replacen(&block, "", 1);
                }
                Some(rest.into_bytes())
            }
        } else if remove {
            before.clone()
        } else {
            let prefix = if before.is_some() { "\n\n" } else { "" };
            let updated = format!("{text}{prefix}{block}");
            if updated.len() as u64 > LIMIT
                || (matches!(agent, Agent::Codex | Agent::TraeCn) && updated.len() > 32768)
            {
                return Err(fail("instructions exceed size budget; preserving file"));
            }
            Some(updated.into_bytes())
        };
        Ok(Self {
            file,
            before,
            after,
        })
    }
    pub fn changed(&self) -> bool {
        self.before != self.after
    }
    pub fn apply(&self, rollback: bool) -> io::Result<()> {
        if !self.changed() {
            return Ok(());
        }
        let (expected, replacement) = if rollback {
            (&self.after, &self.before)
        } else {
            (&self.before, &self.after)
        };
        if self.file.parent().is_some_and(Path::is_symlink)
            || existing(&self.file, LIMIT)? != *expected
        {
            return Err(fail("instructions changed during installation"));
        }
        match replacement {
            Some(bytes) => crate::files::save(&self.file, bytes),
            None => fs::remove_file(&self.file),
        }
    }
}

pub fn installed(agent: Agent) -> bool {
    agent
        .home()
        .and_then(|home| Policy::plan(agent, &home, false))
        .is_ok_and(|policy| !policy.changed())
}
