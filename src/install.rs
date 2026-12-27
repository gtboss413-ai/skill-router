//! 只有用户显式运行安装子命令时才编辑 hooks.json。保留其他条目和原始备份，不设置任何信任标志。
use crate::{config, files};
use serde_json::{Value, json};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn fail(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}
fn existing(file: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    if file.is_symlink() {
        return Err(fail("refusing a symbolic link"));
    }
    if !file.try_exists()? {
        return Ok(None);
    }
    files::bounded(file, limit).map(Some)
}

fn hook(path: &Path) -> io::Result<Value> {
    let s = path
        .to_str()
        .ok_or_else(|| fail("non-UTF-8 installation path"))?;
    if s.contains(char::is_control) {
        return Err(fail("invalid path"));
    }
    #[cfg(not(windows))]
    let command = format!("'{}' --hook", s.replace('\'', "'\\''"));
    #[cfg(windows)]
    let command = {
        if s.contains(['%', '!', '"']) {
            return Err(fail("unsupported characters for Windows"));
        }
        format!("\"{s}\" --hook")
    };
    Ok(
        json!({"hooks":[{"type":"command","command":command,"timeout":3,"statusMessage":"Skill Router"}]}),
    )
}

fn edit(input: &[u8], item: &Value, remove: bool) -> io::Result<Option<Vec<u8>>> {
    let mut config: Value = serde_json::from_slice(input)?;
    let root = config
        .as_object_mut()
        .ok_or_else(|| fail("expected hooks object"))?;
    let hooks = root
        .entry("hooks")
        .or_insert(json!({}))
        .as_object_mut()
        .ok_or_else(|| fail("invalid hooks"))?;
    let groups = hooks
        .entry("UserPromptSubmit")
        .or_insert(json!([]))
        .as_array_mut()
        .ok_or_else(|| fail("invalid UserPromptSubmit"))?;
    let command = &item["hooks"][0]["command"];
    let matched = groups.iter().position(|v| v == item);
    if let Some(index) = matched {
        if !remove {
            return Ok(None);
        }
        groups.remove(index);
        if groups.is_empty() {
            hooks.remove("UserPromptSubmit");
        }
    } else {
        if groups
            .iter()
            .filter_map(|g| g["hooks"].as_array())
            .flatten()
            .any(|v| &v["command"] == command)
        {
            return Err(fail("registration was edited; preserving it"));
        }
        if remove {
            return Ok(None);
        }
        groups.push(item.clone());
    }
    let mut bytes = serde_json::to_vec_pretty(&config)?;
    bytes.push(b'\n');
    Ok(Some(bytes))
}

pub fn run(mode: &str) -> io::Result<Value> {
    let home = config::host_home()?;
    let base = home.join("skill-router");
    let bin = base.join("bin");
    if base.is_symlink() || bin.is_symlink() {
        return Err(fail("installation directory is a symbolic link"));
    }
    let target = bin.join(format!("skill-router{}", env::consts::EXE_SUFFIX));
    let file = home.join("hooks.json");
    let item = hook(&target)?;
    if mode == "--preview" {
        return Ok(json!({"target":target,"file":file,"UserPromptSubmit":[item]}));
    }
    let remove = mode == "--uninstall";
    let prior = existing(&file, 4 * 1024 * 1024)?;
    let change = edit(prior.as_deref().unwrap_or(b"{}"), &item, remove)?;
    let source = env::current_exe()?;
    let executable = files::bounded(&source, 128 * 1024 * 1024)?;
    let installed = existing(&target, 128 * 1024 * 1024)?;
    if !remove && installed.as_ref().is_some_and(|old| old != &executable) {
        return Err(fail(
            "another executable exists at the target; preserving it",
        ));
    }
    let mut backup: Option<PathBuf> = None;
    if change.is_some()
        && let Some(bytes) = &prior
    {
        let dir = base.join("backups");
        if dir.is_symlink() {
            return Err(fail("backup directory is a symbolic link"));
        }
        let path = dir.join(format!("hooks-{}.json", files::key(bytes)));
        match existing(&path, 4 * 1024 * 1024)? {
            None => files::save(&path, bytes)?,
            Some(old) if old != *bytes => return Err(fail("backup conflict")),
            _ => {}
        }
        backup = Some(path);
    }
    let copying = !remove && installed.is_none();
    if copying {
        files::executable(&target, &executable)?;
    }
    // 在真正替换前复核快照。并发改动和解析错误均保留用户原文件。
    if let Some(bytes) = &change {
        let write = || -> io::Result<()> {
            if existing(&file, 4 * 1024 * 1024)? != prior {
                return Err(fail("hooks changed during installation"));
            }
            files::save(&file, bytes)
        };
        if let Err(err) = write() {
            if copying && existing(&target, 128 * 1024 * 1024)?.as_ref() == Some(&executable) {
                let _ = fs::remove_file(&target);
            }
            return Err(err);
        }
    }
    let mut removed = false;
    if remove
        && change.is_some()
        && installed.as_ref() == Some(&executable)
        && source.canonicalize()? != target.canonicalize()?
        && existing(&target, 128 * 1024 * 1024)? == installed
    {
        fs::remove_file(&target)?;
        removed = true;
    }
    Ok(
        json!({"registered":!remove,"hooksChanged":change.is_some(),"copied":copying,"removed":removed,
        "backup":backup,"trustChanged":false,"target":target}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversible_registration() {
        let item = hook(Path::new("home with spaces/skill-router")).unwrap();
        let source =
            br#"{"other":7,"hooks":{"UserPromptSubmit":[{"hooks":[{"command":"existing"}]}]}}"#;
        let after = edit(source, &item, false).unwrap().unwrap();
        assert!(edit(&after, &item, false).unwrap().is_none());
        assert_eq!(
            serde_json::from_slice::<Value>(&edit(&after, &item, true).unwrap().unwrap()).unwrap(),
            serde_json::from_slice::<Value>(source).unwrap()
        );
        assert!(edit(b"{", &item, false).is_err());
    }
}
